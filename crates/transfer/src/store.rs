//! SQLite persistent store for transfer history, state tracking, and resumability.
use crate::model::{
    FileEntry, TransferDirection, TransferManifest, TransferPriority, TransferProgress,
    TransferState,
};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct TransferStore {
    conn: Mutex<Connection>,
    _db_path: PathBuf,
}

impl TransferStore {
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        let db_path = data_dir.join("transfers.sqlite");
        let conn = Connection::open(&db_path)
            .map_err(|e| format!("cannot open transfers database: {}", e))?;

        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             
             CREATE TABLE IF NOT EXISTS transfers (
                 id TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 direction TEXT NOT NULL,
                 sender_id TEXT NOT NULL,
                 receiver_id TEXT NOT NULL,
                 total_bytes INTEGER NOT NULL,
                 total_files INTEGER NOT NULL,
                 priority TEXT NOT NULL,
                 state TEXT NOT NULL,
                 bytes_transferred INTEGER NOT NULL,
                 files_completed INTEGER NOT NULL,
                 save_path TEXT,
                 error TEXT,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );

             CREATE TABLE IF NOT EXISTS transfer_files (
                 transfer_id TEXT NOT NULL,
                 file_index INTEGER NOT NULL,
                 relative_path TEXT NOT NULL,
                 size INTEGER NOT NULL,
                 sha256 TEXT NOT NULL,
                 blake3 TEXT NOT NULL,
                 bytes_transferred INTEGER NOT NULL,
                 state TEXT NOT NULL,
                 PRIMARY KEY (transfer_id, file_index),
                 FOREIGN KEY (transfer_id) REFERENCES transfers(id) ON DELETE CASCADE
             );

             CREATE INDEX IF NOT EXISTS idx_transfers_created_at ON transfers(created_at DESC);",
        )
        .map_err(|e| format!("failed to initialize transfers schema: {}", e))?;

        Ok(Self {
            conn: Mutex::new(conn),
            _db_path: db_path,
        })
    }

    pub fn insert_or_replace_transfer(
        &self,
        manifest: &TransferManifest,
        direction: TransferDirection,
        save_path: Option<&str>,
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("failed to begin transaction: {}", e))?;

        let now = now_timestamp();

        tx.execute(
            "INSERT INTO transfers (
                 id, title, direction, sender_id, receiver_id, total_bytes, total_files,
                 priority, state, bytes_transferred, files_completed, save_path, error,
                 created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, NULL, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
                 state = excluded.state,
                 priority = excluded.priority,
                 save_path = coalesce(excluded.save_path, transfers.save_path),
                 updated_at = excluded.updated_at;",
            params![
                manifest.transfer_id,
                manifest.title,
                direction.as_str(),
                manifest.sender_device_id,
                manifest.receiver_device_id,
                manifest.total_bytes as i64,
                manifest.total_files as i64,
                manifest.priority.as_str(),
                TransferState::Queued.as_str(),
                0i64,
                0i64,
                save_path,
                manifest.created_at as i64,
                now as i64
            ],
        )
        .map_err(|e| format!("failed to insert transfer header: {}", e))?;

        for (idx, file) in manifest.files.iter().enumerate() {
            tx.execute(
                "INSERT INTO transfer_files (
                     transfer_id, file_index, relative_path, size, sha256, blake3,
                     bytes_transferred, state
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(transfer_id, file_index) DO NOTHING;",
                params![
                    manifest.transfer_id,
                    idx as u32,
                    file.relative_path,
                    file.size as i64,
                    file.sha256,
                    file.blake3,
                    0i64,
                    TransferState::Queued.as_str()
                ],
            )
            .map_err(|e| format!("failed to insert transfer file {}: {}", idx, e))?;
        }

        tx.commit()
            .map_err(|e| format!("failed to commit transfer transaction: {}", e))
    }

    pub fn update_transfer_state(
        &self,
        id: &str,
        state: TransferState,
        error: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        let now = now_timestamp();
        conn.execute(
            "UPDATE transfers SET state = ?1, error = ?2, updated_at = ?3 WHERE id = ?4;",
            params![state.as_str(), error, now as i64, id],
        )
        .map_err(|e| format!("failed to update transfer state: {}", e))?;
        Ok(())
    }

    pub fn update_transfer_progress(
        &self,
        id: &str,
        bytes_transferred: u64,
        files_completed: u32,
        state: TransferState,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        let now = now_timestamp();
        conn.execute(
            "UPDATE transfers SET bytes_transferred = ?1, files_completed = ?2, state = ?3, updated_at = ?4 WHERE id = ?5;",
            params![bytes_transferred as i64, files_completed as i64, state.as_str(), now as i64, id],
        )
        .map_err(|e| format!("failed to update transfer progress: {}", e))?;
        Ok(())
    }

    pub fn update_file_progress(
        &self,
        transfer_id: &str,
        file_index: u32,
        bytes_transferred: u64,
        state: TransferState,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        conn.execute(
            "UPDATE transfer_files SET bytes_transferred = ?1, state = ?2 WHERE transfer_id = ?3 AND file_index = ?4;",
            params![bytes_transferred as i64, state.as_str(), transfer_id, file_index],
        )
        .map_err(|e| format!("failed to update file progress: {}", e))?;
        Ok(())
    }

    pub fn get_resumed_offsets(&self, transfer_id: &str) -> Result<Vec<(u32, u64)>, String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT file_index, bytes_transferred FROM transfer_files 
                 WHERE transfer_id = ?1 ORDER BY file_index ASC;",
            )
            .map_err(|e| format!("prepare statement failed: {}", e))?;

        let rows = stmt
            .query_map(params![transfer_id], |row| {
                let idx: u32 = row.get(0)?;
                let bytes: i64 = row.get(1)?;
                Ok((idx, bytes as u64))
            })
            .map_err(|e| format!("query map failed: {}", e))?;

        let mut offsets = Vec::new();
        for r in rows {
            offsets.push(r.map_err(|e| e.to_string())?);
        }
        Ok(offsets)
    }

    pub fn get_manifest(&self, transfer_id: &str) -> Result<Option<TransferManifest>, String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        let mut header_stmt = conn
            .prepare(
                "SELECT id, sender_id, receiver_id, title, total_bytes, total_files, priority, created_at
                 FROM transfers WHERE id = ?1;",
            )
            .map_err(|e| format!("prepare failed: {}", e))?;

        let mut header_rows = header_stmt
            .query_map(params![transfer_id], |row| {
                let id: String = row.get(0)?;
                let sender: String = row.get(1)?;
                let receiver: String = row.get(2)?;
                let title: String = row.get(3)?;
                let total_bytes: i64 = row.get(4)?;
                let total_files: i64 = row.get(5)?;
                let priority_str: String = row.get(6)?;
                let created_at: i64 = row.get(7)?;

                let priority = match priority_str.as_str() {
                    "High" => TransferPriority::High,
                    "Low" => TransferPriority::Low,
                    _ => TransferPriority::Normal,
                };

                Ok((
                    id,
                    sender,
                    receiver,
                    title,
                    total_bytes as u64,
                    total_files as u32,
                    priority,
                    created_at as u64,
                ))
            })
            .map_err(|e| format!("query failed: {}", e))?;

        let Some(header) = header_rows.next() else {
            return Ok(None);
        };
        let (id, sender, receiver, title, total_bytes, total_files, priority, created_at) =
            header.map_err(|e| e.to_string())?;

        let mut files_stmt = conn
            .prepare(
                "SELECT relative_path, size, sha256, blake3 FROM transfer_files
                 WHERE transfer_id = ?1 ORDER BY file_index ASC;",
            )
            .map_err(|e| format!("files prepare failed: {}", e))?;

        let file_rows = files_stmt
            .query_map(params![transfer_id], |row| {
                let size_i64: i64 = row.get(1)?;
                Ok(FileEntry {
                    relative_path: row.get(0)?,
                    size: size_i64 as u64,
                    sha256: row.get(2)?,
                    blake3: row.get(3)?,
                    modified: None,
                })
            })
            .map_err(|e| format!("files query failed: {}", e))?;

        let mut files = Vec::new();
        for f in file_rows {
            files.push(f.map_err(|e| e.to_string())?);
        }

        Ok(Some(TransferManifest {
            transfer_id: id,
            sender_device_id: sender,
            receiver_device_id: receiver,
            title,
            total_bytes,
            total_files,
            files,
            created_at,
            priority,
        }))
    }

    pub fn get_transfer(&self, transfer_id: &str) -> Result<Option<TransferProgress>, String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT id, direction, state, title, bytes_transferred, total_bytes,
                        files_completed, total_files, error, save_path
                 FROM transfers WHERE id = ?1;",
            )
            .map_err(|e| format!("prepare failed: {}", e))?;

        let mut rows = stmt
            .query_map(params![transfer_id], |row| {
                let id: String = row.get(0)?;
                let direction_str: String = row.get(1)?;
                let state_str: String = row.get(2)?;
                let title: String = row.get(3)?;
                let bytes_transferred: i64 = row.get(4)?;
                let total_bytes: i64 = row.get(5)?;
                let files_completed: i64 = row.get(6)?;
                let total_files: i64 = row.get(7)?;
                let error: Option<String> = row.get(8)?;
                let save_path: Option<String> = row.get(9)?;

                let direction = if direction_str == "Outgoing" {
                    TransferDirection::Outgoing
                } else {
                    TransferDirection::Incoming
                };

                let state = match state_str.as_str() {
                    "Transferring" => TransferState::Transferring,
                    "Paused" => TransferState::Paused,
                    "Completed" => TransferState::Completed,
                    "Failed" => TransferState::Failed,
                    "Cancelled" => TransferState::Cancelled,
                    _ => TransferState::Queued,
                };

                Ok(TransferProgress {
                    transfer_id: id,
                    direction,
                    state,
                    title,
                    bytes_transferred: bytes_transferred as u64,
                    total_bytes: total_bytes as u64,
                    files_completed: files_completed as u32,
                    total_files: total_files as u32,
                    current_file: None,
                    current_file_index: 0,
                    current_file_bytes: 0,
                    current_file_total_bytes: 0,
                    speed_bps: 0,
                    eta_seconds: None,
                    error,
                    save_path,
                })
            })
            .map_err(|e| format!("query failed: {}", e))?;

        if let Some(res) = rows.next() {
            Ok(Some(res.map_err(|e| e.to_string())?))
        } else {
            Ok(None)
        }
    }

    pub fn list_transfers(&self, limit: usize) -> Result<Vec<TransferProgress>, String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT id, direction, state, title, bytes_transferred, total_bytes,
                        files_completed, total_files, error, save_path
                 FROM transfers ORDER BY created_at DESC LIMIT ?1;",
            )
            .map_err(|e| format!("prepare failed: {}", e))?;

        let rows = stmt
            .query_map(params![limit as i64], |row| {
                let id: String = row.get(0)?;
                let direction_str: String = row.get(1)?;
                let state_str: String = row.get(2)?;
                let title: String = row.get(3)?;
                let bytes_transferred: i64 = row.get(4)?;
                let total_bytes: i64 = row.get(5)?;
                let files_completed: i64 = row.get(6)?;
                let total_files: i64 = row.get(7)?;
                let error: Option<String> = row.get(8)?;
                let save_path: Option<String> = row.get(9)?;

                let direction = if direction_str == "Outgoing" {
                    TransferDirection::Outgoing
                } else {
                    TransferDirection::Incoming
                };

                let state = match state_str.as_str() {
                    "Transferring" => TransferState::Transferring,
                    "Paused" => TransferState::Paused,
                    "Completed" => TransferState::Completed,
                    "Failed" => TransferState::Failed,
                    "Cancelled" => TransferState::Cancelled,
                    _ => TransferState::Queued,
                };

                Ok(TransferProgress {
                    transfer_id: id,
                    direction,
                    state,
                    title,
                    bytes_transferred: bytes_transferred as u64,
                    total_bytes: total_bytes as u64,
                    files_completed: files_completed as u32,
                    total_files: total_files as u32,
                    current_file: None,
                    current_file_index: 0,
                    current_file_bytes: 0,
                    current_file_total_bytes: 0,
                    speed_bps: 0,
                    eta_seconds: None,
                    error,
                    save_path,
                })
            })
            .map_err(|e| format!("query failed: {}", e))?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r.map_err(|e| e.to_string())?);
        }
        Ok(list)
    }

    pub fn delete_transfer(&self, transfer_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        conn.execute("DELETE FROM transfers WHERE id = ?1;", params![transfer_id])
            .map_err(|e| format!("failed to delete transfer: {}", e))?;
        Ok(())
    }

    pub fn clear_transfers(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "database lock poisoned")?;
        conn.execute(
            "DELETE FROM transfers WHERE state IN ('Completed', 'Cancelled', 'Failed');",
            [],
        )
        .map_err(|e| format!("failed to clear completed transfers: {}", e))?;
        Ok(())
    }
}

fn now_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let store = TransferStore::open(temp.path()).unwrap();

        let manifest = TransferManifest {
            transfer_id: "test-uuid-001".into(),
            sender_device_id: "sender-pc".into(),
            receiver_device_id: "phone-1".into(),
            title: "report.pdf".into(),
            total_bytes: 1024,
            total_files: 1,
            files: vec![FileEntry {
                relative_path: "report.pdf".into(),
                size: 1024,
                sha256: "aabbcc".into(),
                blake3: "ddeeff".into(),
                modified: None,
            }],
            created_at: 1000,
            priority: TransferPriority::Normal,
        };

        store
            .insert_or_replace_transfer(&manifest, TransferDirection::Incoming, Some("/downloads"))
            .unwrap();

        let progress = store.get_transfer("test-uuid-001").unwrap().unwrap();
        assert_eq!(progress.total_bytes, 1024);
        assert_eq!(progress.state, TransferState::Queued);

        store
            .update_transfer_progress("test-uuid-001", 512, 0, TransferState::Transferring)
            .unwrap();
        let updated = store.get_transfer("test-uuid-001").unwrap().unwrap();
        assert_eq!(updated.bytes_transferred, 512);
        assert_eq!(updated.state, TransferState::Transferring);

        let manifest_read = store.get_manifest("test-uuid-001").unwrap().unwrap();
        assert_eq!(manifest_read.files.len(), 1);
        assert_eq!(manifest_read.files[0].relative_path, "report.pdf");

        let list = store.list_transfers(10).unwrap();
        assert_eq!(list.len(), 1);

        store.delete_transfer("test-uuid-001").unwrap();
        assert!(store.get_transfer("test-uuid-001").unwrap().is_none());
    }
}
