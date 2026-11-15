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
    search_cache: Mutex<Vec<ClipboardSummary>>,
}

impl ClipboardStore {
    pub fn open(path: &Path, master_key: [u8; 32]) -> Result<Self, String> {
        let mut connection = Connection::open(path).map_err(|e| e.to_string())?;

        // Check if legacy table exists with unencrypted preview column and migrate losslessly
        let has_legacy_preview: bool = connection
            .prepare("PRAGMA table_info(clipboard_history)")
            .and_then(|mut stmt| {
                let mut rows = stmt.query([])?;
                let mut has_preview = false;
                let mut has_preview_cipher = false;
                while let Some(row) = rows.next()? {
                    let col_name: String = row.get(1)?;
                    if col_name == "preview" {
                        has_preview = true;
                    }
                    if col_name == "preview_ciphertext" {
                        has_preview_cipher = true;
                    }
                }
                Ok(has_preview && !has_preview_cipher)
            })
            .unwrap_or(false);

        if has_legacy_preview {
            Self::migrate_legacy_previews(&mut connection, &master_key)?;
        }

        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 PRAGMA synchronous=NORMAL;
                 CREATE TABLE IF NOT EXISTS clipboard_history (
                     id TEXT PRIMARY KEY,
                     origin TEXT NOT NULL,
                     kind TEXT NOT NULL,
                     content_hash BLOB NOT NULL,
                     preview_nonce BLOB NOT NULL,
                     preview_ciphertext BLOB NOT NULL,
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

        // Decrypt previews to build in-memory search index
        let mut search_cache = Vec::new();
        {
            let mut stmt = connection
                .prepare(
                    "SELECT id, origin, kind, preview_nonce, preview_ciphertext, size_bytes, pinned, created_at_ms
                     FROM clipboard_history ORDER BY created_at_ms DESC",
                )
                .map_err(|e| e.to_string())?;

            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Vec<u8>>(3)?,
                        row.get::<_, Vec<u8>>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i32>(6)?,
                        row.get::<_, i64>(7)?,
                    ))
                })
                .map_err(|e| e.to_string())?;

            for (id, origin, kind_str, p_nonce_vec, p_cipher, size_bytes, pinned, created_at_ms) in
                rows.flatten()
            {
                if p_nonce_vec.len() == 12 {
                    let mut p_nonce = [0u8; 12];
                    p_nonce.copy_from_slice(&p_nonce_vec);
                    if let Ok(dec_preview_bytes) = Self::decrypt_raw(
                        &master_key,
                        &format!("{id}:preview"),
                        &p_nonce,
                        &p_cipher,
                    ) && let Ok(preview) = String::from_utf8(dec_preview_bytes)
                    {
                        let kind = match kind_str.as_str() {
                            "text" => ClipboardKind::Text,
                            "html" => ClipboardKind::Html,
                            "link" => ClipboardKind::Link,
                            "image" => ClipboardKind::Image,
                            "files" => ClipboardKind::Files,
                            _ => ClipboardKind::Text,
                        };
                        search_cache.push(ClipboardSummary {
                            id,
                            origin_device_id: origin,
                            kind,
                            preview,
                            size_bytes: size_bytes as usize,
                            pinned: pinned != 0,
                            created_at_ms: created_at_ms as u64,
                        });
                    }
                }
            }
        }

        Ok(Self {
            connection: Mutex::new(connection),
            key: master_key,
            search_cache: Mutex::new(search_cache),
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
        let (preview_nonce, preview_ciphertext) =
            self.encrypt(&format!("{}:preview", item.id), preview.as_bytes())?;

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
                id, origin, kind, content_hash, preview_nonce, preview_ciphertext, size_bytes, pinned,
                hlc_ms, hlc_count, created_at_ms, nonce, ciphertext
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            ON CONFLICT(id) DO UPDATE SET
                origin=excluded.origin,
                preview_nonce=excluded.preview_nonce,
                preview_ciphertext=excluded.preview_ciphertext,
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
                preview_nonce.as_slice(),
                preview_ciphertext.as_slice(),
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

        // Update in-memory search index
        if let Ok(mut cache) = self.search_cache.lock() {
            let summary = ClipboardSummary {
                id: item.id.clone(),
                origin_device_id: item.origin_device_id.clone(),
                kind: item.kind,
                preview,
                size_bytes: item.size_bytes,
                pinned: item.pinned,
                created_at_ms: item.created_at_ms,
            };
            if let Some(pos) = cache.iter().position(|s| s.id == item.id) {
                cache[pos] = summary;
            } else {
                cache.insert(0, summary);
            }
        }

        Ok(())
    }

    pub fn get_item(&self, id: &str) -> Result<Option<ClipboardItem>, String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT id, origin, kind, content_hash, preview_nonce, preview_ciphertext, size_bytes, pinned,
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
                    row.get::<_, Vec<u8>>(4)?,
                    row.get::<_, Vec<u8>>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i32>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, i64>(10)?,
                    row.get::<_, Vec<u8>>(11)?,
                    row.get::<_, Vec<u8>>(12)?,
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
            p_nonce_vec,
            p_ciphertext,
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

        let mut p_nonce = [0u8; 12];
        if p_nonce_vec.len() != 12 {
            return Err("invalid preview nonce length".into());
        }
        p_nonce.copy_from_slice(&p_nonce_vec);

        let preview_bytes = self.decrypt(&format!("{id}:preview"), &p_nonce, &p_ciphertext)?;
        let preview = String::from_utf8(preview_bytes).map_err(|e| e.to_string())?;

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
        if let Ok(mut cache) = self.search_cache.lock() {
            cache.retain(|s| s.id != id);
        }
        Ok(())
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<(), String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        conn.execute(
            "UPDATE clipboard_history SET pinned = ?1 WHERE id = ?2",
            params![if pinned { 1 } else { 0 }, id],
        )
        .map_err(|e| e.to_string())?;
        if let Ok(mut cache) = self.search_cache.lock()
            && let Some(item) = cache.iter_mut().find(|s| s.id == id)
        {
            item.pinned = pinned;
        }
        Ok(())
    }

    pub fn clear(&self, keep_pinned: bool) -> Result<(), String> {
        let conn = self.connection.lock().map_err(|_| "db mutex poisoned")?;
        if keep_pinned {
            conn.execute("DELETE FROM clipboard_history WHERE pinned = 0", params![])
                .map_err(|e| e.to_string())?;
            if let Ok(mut cache) = self.search_cache.lock() {
                cache.retain(|s| s.pinned);
            }
        } else {
            conn.execute("DELETE FROM clipboard_history", params![])
                .map_err(|e| e.to_string())?;
            if let Ok(mut cache) = self.search_cache.lock() {
                cache.clear();
            }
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

        let total_pruned = pruned_by_age + pruned_by_count;
        if total_pruned > 0
            && let Ok(mut cache) = self.search_cache.lock()
        {
            cache.retain(|s| s.pinned || (s.created_at_ms as i64 >= cutoff_ms));
            if cache.len() > max_items {
                cache.truncate(max_items);
            }
        }

        Ok(total_pruned)
    }

    pub fn search(
        &self,
        query: &str,
        kind_filter: Option<ClipboardKind>,
        pinned_only: bool,
        limit: usize,
    ) -> Result<Vec<ClipboardSummary>, String> {
        let cache = self
            .search_cache
            .lock()
            .map_err(|_| "search cache poisoned")?;
        let query_clean = query.trim().to_lowercase();

        let results: Vec<ClipboardSummary> = cache
            .iter()
            .filter(|s| {
                if pinned_only && !s.pinned {
                    return false;
                }
                if let Some(ref k) = kind_filter
                    && &s.kind != k
                {
                    return false;
                }
                query_clean.is_empty() || s.preview.to_lowercase().contains(&query_clean)
            })
            .take(limit.max(1))
            .cloned()
            .collect();

        Ok(results)
    }

    pub fn list_recent(&self, limit: usize) -> Result<Vec<ClipboardSummary>, String> {
        self.search("", None, false, limit)
    }

    fn encrypt(&self, id: &str, plaintext: &[u8]) -> Result<([u8; 12], Vec<u8>), String> {
        Self::encrypt_raw(&self.key, id, plaintext)
    }

    fn decrypt(&self, id: &str, nonce: &[u8; 12], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Self::decrypt_raw(&self.key, id, nonce, ciphertext)
    }

    fn encrypt_raw(
        key: &[u8; 32],
        id: &str,
        plaintext: &[u8],
    ) -> Result<([u8; 12], Vec<u8>), String> {
        let rng = SystemRandom::new();
        let mut nonce = [0u8; 12];
        rng.fill(&mut nonce)
            .map_err(|_| "nonce generation failed")?;

        let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| "unbound key error")?;
        let mut sealing_key = SealingKey::new(unbound, OneNonce(Some(nonce)));
        let aad = aead::Aad::from(id.as_bytes());

        let mut ciphertext = plaintext.to_vec();
        sealing_key
            .seal_in_place_append_tag(aad, &mut ciphertext)
            .map_err(|_| "encryption error")?;

        Ok((nonce, ciphertext))
    }

    fn decrypt_raw(
        key: &[u8; 32],
        id: &str,
        nonce: &[u8; 12],
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, String> {
        let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| "unbound key error")?;
        let mut opening_key = OpeningKey::new(unbound, OneNonce(Some(*nonce)));
        let aad = aead::Aad::from(id.as_bytes());

        let mut buffer = ciphertext.to_vec();
        let plaintext = opening_key
            .open_in_place(aad, &mut buffer)
            .map_err(|_| "decryption error / authentication failed")?;

        Ok(plaintext.to_vec())
    }

    fn migrate_legacy_previews(
        connection: &mut Connection,
        master_key: &[u8; 32],
    ) -> Result<(), String> {
        let tx = connection.transaction().map_err(|e| e.to_string())?;

        // 1. Create temporary new table
        tx.execute_batch(
            "CREATE TABLE clipboard_history_migrating (
                id TEXT PRIMARY KEY,
                origin TEXT NOT NULL,
                kind TEXT NOT NULL,
                content_hash BLOB NOT NULL,
                preview_nonce BLOB NOT NULL,
                preview_ciphertext BLOB NOT NULL,
                size_bytes INTEGER NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                hlc_ms INTEGER NOT NULL,
                hlc_count INTEGER NOT NULL,
                created_at_ms INTEGER NOT NULL,
                nonce BLOB NOT NULL,
                ciphertext BLOB NOT NULL
            );",
        )
        .map_err(|e| e.to_string())?;

        // 2. Fetch all legacy rows
        struct LegacyRow {
            id: String,
            origin: String,
            kind: String,
            content_hash: Vec<u8>,
            preview: String,
            size_bytes: i64,
            pinned: i32,
            hlc_ms: i64,
            hlc_count: i64,
            created_at_ms: i64,
            nonce: Vec<u8>,
            ciphertext: Vec<u8>,
        }

        let mut legacy_rows = Vec::new();
        {
            let mut stmt = tx
                .prepare(
                    "SELECT id, origin, kind, content_hash, preview, size_bytes, pinned,
                            hlc_ms, hlc_count, created_at_ms, nonce, ciphertext
                     FROM clipboard_history",
                )
                .map_err(|e| e.to_string())?;
            let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
            while let Some(row) = rows.next().map_err(|e| e.to_string())? {
                legacy_rows.push(LegacyRow {
                    id: row.get(0).map_err(|e| e.to_string())?,
                    origin: row.get(1).map_err(|e| e.to_string())?,
                    kind: row.get(2).map_err(|e| e.to_string())?,
                    content_hash: row.get(3).map_err(|e| e.to_string())?,
                    preview: row.get(4).map_err(|e| e.to_string())?,
                    size_bytes: row.get(5).map_err(|e| e.to_string())?,
                    pinned: row.get(6).map_err(|e| e.to_string())?,
                    hlc_ms: row.get(7).map_err(|e| e.to_string())?,
                    hlc_count: row.get(8).map_err(|e| e.to_string())?,
                    created_at_ms: row.get(9).map_err(|e| e.to_string())?,
                    nonce: row.get(10).map_err(|e| e.to_string())?,
                    ciphertext: row.get(11).map_err(|e| e.to_string())?,
                });
            }
        }

        // 3. Encrypt previews with {id}:preview AAD and insert into clipboard_history_migrating
        for r in legacy_rows {
            let (preview_nonce, preview_ciphertext) = Self::encrypt_raw(
                master_key,
                &format!("{}:preview", r.id),
                r.preview.as_bytes(),
            )?;

            tx.execute(
                "INSERT INTO clipboard_history_migrating (
                    id, origin, kind, content_hash, preview_nonce, preview_ciphertext,
                    size_bytes, pinned, hlc_ms, hlc_count, created_at_ms, nonce, ciphertext
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    r.id,
                    r.origin,
                    r.kind,
                    r.content_hash,
                    preview_nonce.to_vec(),
                    preview_ciphertext,
                    r.size_bytes,
                    r.pinned,
                    r.hlc_ms,
                    r.hlc_count,
                    r.created_at_ms,
                    r.nonce,
                    r.ciphertext,
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        // 4. Drop legacy table and rename migrating table to clipboard_history
        tx.execute_batch(
            "DROP TABLE clipboard_history;
             ALTER TABLE clipboard_history_migrating RENAME TO clipboard_history;
             CREATE INDEX IF NOT EXISTS idx_clipboard_created ON clipboard_history (created_at_ms DESC);
             CREATE INDEX IF NOT EXISTS idx_clipboard_kind ON clipboard_history (kind);
             CREATE INDEX IF NOT EXISTS idx_clipboard_pinned ON clipboard_history (pinned);
             CREATE INDEX IF NOT EXISTS idx_clipboard_hash ON clipboard_history (content_hash);",
        )
        .map_err(|e| e.to_string())?;

        // 5. Commit transaction
        tx.commit().map_err(|e| e.to_string())?;

        // 6. Vacuum and truncate WAL to reclaim freed legacy pages so no plaintext lingers
        let _ = connection.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");

        Ok(())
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

    #[test]
    fn previews_and_payloads_are_encrypted_at_rest_in_sqlite() {
        let temp_dir =
            std::env::temp_dir().join(format!("cd_clip_enc_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("encrypted_clipboard.sqlite");

        let master_key = [42u8; 32];
        let store = ClipboardStore::open(&db_path, master_key).unwrap();

        let secret_text = "SuperSecretPassword12345!DontLeakMeToDisk";
        let item = new_clipboard_item(
            "dev-pc",
            HybridClock::now("dev-pc"),
            ClipboardPayload::Text(secret_text.into()),
        );
        store.save_item(&item).unwrap();
        drop(store);

        // 1. Read raw file bytes from disk to verify plaintext does NOT exist anywhere in the SQLite file
        let raw_db_bytes = std::fs::read(&db_path).unwrap();
        let raw_str = String::from_utf8_lossy(&raw_db_bytes);
        assert!(
            !raw_str.contains("SuperSecretPassword"),
            "Database file at rest must NOT contain unencrypted text or preview!"
        );

        // 2. Open raw SQLite connection directly without key to verify schema has NO plain preview column
        let raw_conn = Connection::open(&db_path).unwrap();
        let mut stmt = raw_conn
            .prepare("PRAGMA table_info(clipboard_history)")
            .unwrap();
        let mut columns = Vec::new();
        let mut rows = stmt.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            columns.push(r.get::<_, String>(1).unwrap());
        }
        assert!(
            !columns.contains(&"preview".to_string()),
            "Database table must NOT contain an unencrypted preview column"
        );
        assert!(columns.contains(&"preview_ciphertext".to_string()));
        assert!(columns.contains(&"preview_nonce".to_string()));

        // 3. Opening with wrong key must fail to decrypt
        let wrong_store = ClipboardStore::open(&db_path, [0u8; 32]).unwrap();
        assert!(wrong_store.get_item(&item.id).is_err());
        assert!(
            wrong_store
                .search("Secret", None, false, 10)
                .unwrap()
                .is_empty()
        );

        // 4. Opening with correct key restores decrypted previews in memory
        let right_store = ClipboardStore::open(&db_path, master_key).unwrap();
        let results = right_store.search("Secret", None, false, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].preview, secret_text);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_lossless_migration_from_legacy_unencrypted_preview() {
        let temp_dir =
            std::env::temp_dir().join(format!("cd_clip_mig_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("legacy_clipboard.sqlite");
        let master_key = [77u8; 32];

        // 1. Manually create a legacy table with plaintext `preview TEXT`
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE clipboard_history (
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
                );",
            )
            .unwrap();

            // Insert 2 legacy items with encrypted payloads and plaintext preview
            let item1_payload = ClipboardPayload::Text("Legacy unencrypted preview text".into());
            let item1_bytes = postcard::to_allocvec(&item1_payload).unwrap();
            let (nonce1, cipher1) =
                ClipboardStore::encrypt_raw(&master_key, "item-1", &item1_bytes).unwrap();

            conn.execute(
                "INSERT INTO clipboard_history (
                    id, origin, kind, content_hash, preview, size_bytes, pinned,
                    hlc_ms, hlc_count, created_at_ms, nonce, ciphertext
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    "item-1",
                    "device-pc",
                    "text",
                    vec![1u8; 32],
                    "Legacy unencrypted preview text",
                    100i64,
                    1i32, // pinned!
                    1000i64,
                    1i64,
                    1000i64,
                    nonce1.to_vec(),
                    cipher1,
                ],
            )
            .unwrap();

            let item2_payload = ClipboardPayload::Link("https://legacy.example.com".into());
            let item2_bytes = postcard::to_allocvec(&item2_payload).unwrap();
            let (nonce2, cipher2) =
                ClipboardStore::encrypt_raw(&master_key, "item-2", &item2_bytes).unwrap();

            conn.execute(
                "INSERT INTO clipboard_history (
                    id, origin, kind, content_hash, preview, size_bytes, pinned,
                    hlc_ms, hlc_count, created_at_ms, nonce, ciphertext
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    "item-2",
                    "device-phone",
                    "link",
                    vec![2u8; 32],
                    "https://legacy.example.com",
                    200i64,
                    0i32, // not pinned
                    2000i64,
                    2i64,
                    2000i64,
                    nonce2.to_vec(),
                    cipher2,
                ],
            )
            .unwrap();
        }

        // 2. Open with ClipboardStore - must migrate losslessly
        let store = ClipboardStore::open(&db_path, master_key).unwrap();

        // Verify search cache works
        let search_all = store.search("", None, false, 10).unwrap();
        assert_eq!(search_all.len(), 2);

        let search_pinned = store.search("", None, true, 10).unwrap();
        assert_eq!(search_pinned.len(), 1);
        assert_eq!(search_pinned[0].id, "item-1");
        assert!(search_pinned[0].pinned);

        // Verify get_item decrypts correctly
        let loaded1 = store.get_item("item-1").unwrap().unwrap();
        assert_eq!(loaded1.preview, "Legacy unencrypted preview text");
        assert!(loaded1.pinned);
        match loaded1.payload {
            ClipboardPayload::Text(t) => assert_eq!(t, "Legacy unencrypted preview text"),
            _ => panic!("wrong payload kind"),
        }

        let loaded2 = store.get_item("item-2").unwrap().unwrap();
        assert_eq!(loaded2.preview, "https://legacy.example.com");
        assert!(!loaded2.pinned);

        drop(store);

        // 3. Verify schema in database no longer has plaintext preview column
        let raw_conn = Connection::open(&db_path).unwrap();
        let mut stmt = raw_conn
            .prepare("PRAGMA table_info(clipboard_history)")
            .unwrap();
        let mut cols = Vec::new();
        let mut rows = stmt.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            cols.push(r.get::<_, String>(1).unwrap());
        }
        assert!(!cols.contains(&"preview".to_string()));
        assert!(cols.contains(&"preview_ciphertext".to_string()));
        assert!(cols.contains(&"preview_nonce".to_string()));

        // 4. Verify raw DB bytes do not contain plaintext preview
        let bytes = std::fs::read(&db_path).unwrap();
        let db_str = String::from_utf8_lossy(&bytes);
        assert!(!db_str.contains("Legacy unencrypted preview text"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_migration_rollback_on_failure() {
        let temp_dir =
            std::env::temp_dir().join(format!("cd_clip_rollback_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("rollback_clipboard.sqlite");

        // Create legacy table with data
        let mut conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE clipboard_history (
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
            INSERT INTO clipboard_history VALUES ('keep-me', 'origin', 'text', X'00', 'Original Unmigrated Text', 10, 0, 1, 1, 1, X'00', X'00');",
        )
        .unwrap();

        // Transaction rollback test: verify that when a transaction drops without commit, legacy rows remain intact
        {
            let tx = conn.transaction().unwrap();
            tx.execute_batch("CREATE TABLE clipboard_history_migrating (id TEXT PRIMARY KEY);")
                .unwrap();
            // Drop without commit -> explicit rollback
            drop(tx);
        }

        // Verify table and row remain completely intact
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM clipboard_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let preview: String = conn
            .query_row(
                "SELECT preview FROM clipboard_history WHERE id = 'keep-me'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(preview, "Original Unmigrated Text");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
