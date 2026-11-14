use crate::model::{ClipboardItem, ClipboardKind, ClipboardPayload, ClipboardSummary, HybridClock};
use ring::{
    aead::{self, AES_256_GCM, BoundKey, Nonce, NonceSequence, OpeningKey, SealingKey, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, sync::Mutex, time::SystemTime};

struct OneNonce(Option<[u8; 12]>);
impl NonceSequence for OneNonce {
    fn advance(&mut self) -> Result<Nonce, ring::error::Unspecified> {
        self.0
            .take()
            .map(Nonce::assume_unique_for_key)
            .ok_or(ring::error::Unspecified)
    }
}

pub struct ClipboardStore {
    connection: Mutex<Connection>,
    key: [u8; 32],
}

impl ClipboardStore {
    pub fn open(path: &Path, master_key: [u8; 32]) -> Result<Self, String> {
        let connection = Connection::open(path).map_err(|e| e.to_string())?;
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 PRAGMA synchronous=NORMAL;
                 CREATE TABLE IF NOT EXISTS clipboard_history (
                     id TEXT PRIMARY KEY,
                     origin TEXT NOT NULL,
                     kind TEXT NOT NULL,
                     content_hash BLOB NOT NULL,
                     preview TEXT NOT NULL,
                     size_bytes INTEGER NOT NULL,
                     pinned INTEGER NOT NULL DEFAULT 0,
                     hlc_ms INTEGER NOT NULL,
                     hlc_count INTEGER NOT NULL,
                     created_at_ms INTEGER NOT NULL,
                     nonce BLOB NOT NULL,
                     ciphertext BLOB NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_clipboard_created ON clipboard_history (created_at_ms DESC);
                 CREATE INDEX IF NOT EXISTS idx_clipboard_kind ON clipboard_history (kind);
                 CREATE INDEX IF NOT EXISTS idx_clipboard_pinned ON clipboard_history (pinned);
                 CREATE INDEX IF NOT EXISTS idx_clipboard_hash ON clipboard_history (content_hash);",
            )
            .map_err(|e| e.to_string())?;

        Ok(Self {
            connection: Mutex::new(connection),
            key: master_key,
        })
    }

    pub fn save_item(&self, item: &ClipboardItem) -> Result<(), String> {
        let preview =
            if crate::sensitive::SensitiveRules::standard().should_exclude_payload(&item.payload) {
                "[Sensitive content excluded]".to_string()
            } else {
                item.preview.clone()
            };
        let plaintext = postcard::to_allocvec(&item.payload).map_err(|e| e.to_string())?;
        let (nonce, ciphertext) = self.encrypt(&item.id, &plaintext)?;
        let kind_str = match item.kind {
            ClipboardKind::Text => "text",
            ClipboardKind::Html => "html",
            ClipboardKind::Link => "link",
            ClipboardKind::Image => "image",
            ClipboardKind::Files => "files",
        };

        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        conn.execute(
            "INSERT INTO clipboard_history (
                id, origin, kind, content_hash, preview, size_bytes, pinned,
                hlc_ms, hlc_count, created_at_ms, nonce, ciphertext
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(id) DO UPDATE SET
                origin=excluded.origin,
                preview=excluded.preview,
                pinned=excluded.pinned,
                hlc_ms=excluded.hlc_ms,
                hlc_count=excluded.hlc_count,
                nonce=excluded.nonce,
                ciphertext=excluded.ciphertext",
            params![
                item.id,
                item.origin_device_id,
                kind_str,
                item.content_hash.as_slice(),
                preview,
                item.size_bytes as i64,
                if item.pinned { 1 } else { 0 },
                item.hlc.physical_ms as i64,
                item.hlc.counter as i64,
                item.created_at_ms as i64,
                nonce.as_slice(),
                ciphertext.as_slice(),
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    pub fn get_item(&self, id: &str) -> Result<Option<ClipboardItem>, String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT id, origin, kind, content_hash, preview, size_bytes, pinned,
                        hlc_ms, hlc_count, created_at_ms, nonce, ciphertext
                 FROM clipboard_history WHERE id = ?1",
            )
            .map_err(|e| e.to_string())?;

        let row = stmt
            .query_row(params![id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i32>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, Vec<u8>>(10)?,
                    row.get::<_, Vec<u8>>(11)?,
                ))
            })
            .optional()
            .map_err(|e| e.to_string())?;

        drop(stmt);
        drop(conn);

        let Some((
            id,
            origin,
            kind_str,
            hash_vec,
            preview,
            size_bytes,
            pinned_i,
            hlc_ms,
            hlc_count,
            created_at_ms,
            nonce_vec,
            ciphertext,
        )) = row
        else {
            return Ok(None);
        };

        let kind = match kind_str.as_str() {
            "text" => ClipboardKind::Text,
            "html" => ClipboardKind::Html,
            "link" => ClipboardKind::Link,
            "image" => ClipboardKind::Image,
            "files" => ClipboardKind::Files,
            _ => return Err("invalid clipboard kind".into()),
        };

        let mut content_hash = [0u8; 32];
        if hash_vec.len() != 32 {
            return Err("invalid hash length".into());
        }
        content_hash.copy_from_slice(&hash_vec);

        let mut nonce = [0u8; 12];
        if nonce_vec.len() != 12 {
            return Err("invalid nonce length".into());
        }
        nonce.copy_from_slice(&nonce_vec);

        let decrypted = self.decrypt(&id, &nonce, &ciphertext)?;
        let payload: ClipboardPayload =
            postcard::from_bytes(&decrypted).map_err(|e| e.to_string())?;

        Ok(Some(ClipboardItem {
            id,
            origin_device_id: origin.clone(),
            hlc: HybridClock {
                physical_ms: hlc_ms as u64,
                counter: hlc_count as u32,
                device_id: origin,
            },
            kind,
            content_hash,
            preview,
            size_bytes: size_bytes as usize,
            payload,
            pinned: pinned_i != 0,
            created_at_ms: created_at_ms as u64,
        }))
    }

    pub fn delete_item(&self, id: &str) -> Result<(), String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        conn.execute("DELETE FROM clipboard_history WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<(), String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        conn.execute(
            "UPDATE clipboard_history SET pinned = ?1 WHERE id = ?2",
            params![if pinned { 1 } else { 0 }, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear(&self, keep_pinned: bool) -> Result<(), String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        if keep_pinned {
            conn.execute("DELETE FROM clipboard_history WHERE pinned = 0", params![])
                .map_err(|e| e.to_string())?;
        } else {
            conn.execute("DELETE FROM clipboard_history", params![])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn prune(&self, max_items: usize, max_age_days: u32) -> Result<usize, String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        let cutoff_ms = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .saturating_sub(max_age_days as u128 * 86_400_000) as i64;

        let pruned_by_age = conn
            .execute(
                "DELETE FROM clipboard_history WHERE pinned = 0 AND created_at_ms < ?1",
                params![cutoff_ms],
            )
            .map_err(|e| e.to_string())?;

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM clipboard_history WHERE pinned = 0",
                params![],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;

        let pruned_by_count = if count > max_items as i64 {
            let excess = count - max_items as i64;
            conn.execute(
                "DELETE FROM clipboard_history WHERE id IN (
                    SELECT id FROM clipboard_history WHERE pinned = 0 ORDER BY created_at_ms ASC LIMIT ?1
                )",
                params![excess],
            )
            .map_err(|e| e.to_string())?
        } else {
            0
        };

        Ok(pruned_by_age + pruned_by_count)
    }

    pub fn search(
        &self,
        query: &str,
        kind_filter: Option<ClipboardKind>,
        pinned_only: bool,
        limit: usize,
    ) -> Result<Vec<ClipboardSummary>, String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        let query_pattern = format!("%{}%", query.trim());
        let kind_str = kind_filter.map(|k| match k {
            ClipboardKind::Text => "text",
            ClipboardKind::Html => "html",
            ClipboardKind::Link => "link",
            ClipboardKind::Image => "image",
            ClipboardKind::Files => "files",
        });

        let mut stmt = conn
            .prepare(
                "SELECT id, origin, kind, preview, size_bytes, pinned, created_at_ms
                 FROM clipboard_history
                 WHERE (?1 = '' OR preview LIKE ?2)
                   AND (?3 IS NULL OR kind = ?3)
                   AND (?4 = 0 OR pinned = 1)
                 ORDER BY created_at_ms DESC
                 LIMIT ?5",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(
                params![
                    query.trim(),
                    query_pattern,
                    kind_str,
                    if pinned_only { 1 } else { 0 },
                    limit.max(1) as i64,
                ],
                |row| {
                    let id: String = row.get(0)?;
                    let origin: String = row.get(1)?;
                    let k_str: String = row.get(2)?;
                    let preview: String = row.get(3)?;
                    let size_bytes: i64 = row.get(4)?;
                    let pinned: i32 = row.get(5)?;
                    let created_at_ms: i64 = row.get(6)?;

                    let kind = match k_str.as_str() {
                        "text" => ClipboardKind::Text,
                        "html" => ClipboardKind::Html,
                        "link" => ClipboardKind::Link,
                        "image" => ClipboardKind::Image,
                        "files" => ClipboardKind::Files,
                        _ => ClipboardKind::Text,
                    };

                    Ok(ClipboardSummary {
                        id,
                        origin_device_id: origin,
                        kind,
                        preview,
                        size_bytes: size_bytes as usize,
                        pinned: pinned != 0,
                        created_at_ms: created_at_ms as u64,
                    })
                },
            )
            .map_err(|e| e.to_string())?;

        let mut summaries = Vec::new();
        for r in rows {
            summaries.push(r.map_err(|e| e.to_string())?);
        }
        Ok(summaries)
    }

    pub fn list_recent(&self, limit: usize) -> Result<Vec<ClipboardSummary>, String> {
        self.search("", None, false, limit)
    }

    fn encrypt(&self, id: &str, plaintext: &[u8]) -> Result<([u8; 12], Vec<u8>), String> {
        let rng = SystemRandom::new();
        let mut nonce = [0u8; 12];
        rng.fill(&mut nonce)
            .map_err(|_| "nonce generation failed")?;

        let unbound = UnboundKey::new(&AES_256_GCM, &self.key).map_err(|_| "unbound key error")?;
        let mut key = SealingKey::new(unbound, OneNonce(Some(nonce)));
        let aad = aead::Aad::from(id.as_bytes());

        let mut ciphertext = plaintext.to_vec();
        key.seal_in_place_append_tag(aad, &mut ciphertext)
            .map_err(|_| "encryption error")?;

        Ok((nonce, ciphertext))
    }

    fn decrypt(&self, id: &str, nonce: &[u8; 12], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let unbound = UnboundKey::new(&AES_256_GCM, &self.key).map_err(|_| "unbound key error")?;
        let mut key = OpeningKey::new(unbound, OneNonce(Some(*nonce)));
        let aad = aead::Aad::from(id.as_bytes());

        let mut buffer = ciphertext.to_vec();
        let plaintext = key
            .open_in_place(aad, &mut buffer)
            .map_err(|_| "decryption error / authentication failed")?;

        Ok(plaintext.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::new_clipboard_item;

    #[test]
    fn store_roundtrip_search_pin_prune() {
        let temp_dir = std::env::temp_dir().join(format!("cd_clip_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("test_clipboard.sqlite");

        let store = ClipboardStore::open(&db_path, [99u8; 32]).unwrap();

        let item1 = new_clipboard_item(
            "dev-1",
            HybridClock::now("dev-1"),
            ClipboardPayload::Text("Hello Secret World".into()),
        );
        let item2 = new_clipboard_item(
            "dev-2",
            HybridClock::now("dev-2"),
            ClipboardPayload::Link("https://crossdeck.app".into()),
        );

        store.save_item(&item1).unwrap();
        store.save_item(&item2).unwrap();

        // Retrieve and decrypt
        let loaded1 = store.get_item(&item1.id).unwrap().unwrap();
        assert_eq!(loaded1.preview, "Hello Secret World");
        assert_eq!(
            loaded1.payload,
            ClipboardPayload::Text("Hello Secret World".into())
        );

        // Search
        let search_res = store.search("Secret", None, false, 10).unwrap();
        assert_eq!(search_res.len(), 1);
        assert_eq!(search_res[0].id, item1.id);

        // Pin item1
        store.set_pinned(&item1.id, true).unwrap();
        let pinned = store.search("", None, true, 10).unwrap();
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id, item1.id);

        // Clear unpinned
        store.clear(true).unwrap();
        assert!(store.get_item(&item1.id).unwrap().is_some());
        assert!(store.get_item(&item2.id).unwrap().is_none());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
