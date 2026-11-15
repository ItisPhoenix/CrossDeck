//! High-level transfer engine orchestrating chunk streaming, hash verification,
//! and resumability across Windows and Android.
use crate::hasher::{compute_chunk_hashes, hash_file_path};
use crate::model::{
    ChunkHeader, FileEntry, SpeedTracker, TransferDirection, TransferManifest, TransferPriority,
    TransferProgress, TransferState,
};
use crate::security::{resolve_safe_path, sanitize_relative_path, unique_destination_path};
use crate::store::TransferStore;
use std::collections::HashMap;
use std::fs::{File, OpenOptions, create_dir_all};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct ActiveTransfer {
    pub paused: Arc<AtomicBool>,
    pub cancelled: Arc<AtomicBool>,
    pub progress: Arc<Mutex<TransferProgress>>,
    pub speed_tracker: Arc<Mutex<SpeedTracker>>,
    pub local_paths: Vec<PathBuf>,
}

pub type ProgressCallback = Arc<dyn Fn(TransferProgress) + Send + Sync>;

pub struct TransferManager {
    store: Arc<TransferStore>,
    download_dir: Arc<RwLock<PathBuf>>,
    active: Arc<RwLock<HashMap<String, ActiveTransfer>>>,
    on_progress: Arc<Mutex<Option<ProgressCallback>>>,
    on_completed: Arc<Mutex<Option<ProgressCallback>>>,
}

impl TransferManager {
    pub fn new(data_dir: &Path, default_download_dir: PathBuf) -> Result<Arc<Self>, String> {
        let store = Arc::new(TransferStore::open(data_dir)?);
        create_dir_all(&default_download_dir)
            .map_err(|e| format!("cannot create download directory: {}", e))?;

        Ok(Arc::new(Self {
            store,
            download_dir: Arc::new(RwLock::new(default_download_dir)),
            active: Arc::new(RwLock::new(HashMap::new())),
            on_progress: Arc::new(Mutex::new(None)),
            on_completed: Arc::new(Mutex::new(None)),
        }))
    }

    pub fn set_download_dir(&self, new_dir: PathBuf) -> Result<(), String> {
        create_dir_all(&new_dir).map_err(|e| format!("cannot create download dir: {}", e))?;
        let mut dir = self.download_dir.write().map_err(|_| "lock poisoned")?;
        *dir = new_dir;
        Ok(())
    }

    pub fn get_download_dir(&self) -> PathBuf {
        self.download_dir
            .read()
            .map(|d| d.clone())
            .unwrap_or_else(|_| PathBuf::from("."))
    }

    pub fn store(&self) -> Arc<TransferStore> {
        self.store.clone()
    }

    pub fn on_progress(&self, cb: Arc<dyn Fn(TransferProgress) + Send + Sync>) {
        if let Ok(mut slot) = self.on_progress.lock() {
            *slot = Some(cb);
        }
    }

    pub fn on_completed(&self, cb: Arc<dyn Fn(TransferProgress) + Send + Sync>) {
        if let Ok(mut slot) = self.on_completed.lock() {
            *slot = Some(cb);
        }
    }

    /// Creates a manifest for a set of files or directories to send.
    pub fn create_manifest(
        sender_id: &str,
        receiver_id: &str,
        paths: &[PathBuf],
        priority: TransferPriority,
    ) -> Result<(TransferManifest, Vec<PathBuf>), String> {
        let mut files = Vec::new();
        let mut ordered_local_paths = Vec::new();
        let mut total_bytes: u64 = 0;

        for path in paths {
            if !path.exists() {
                return Err(format!("path does not exist: {}", path.display()));
            }

            if path.is_file() {
                let file_name = path
                    .file_name()
                    .ok_or("invalid file name")?
                    .to_string_lossy()
                    .into_owned();
                let (size, sha256, blake3) = hash_file_path(path)?;
                total_bytes += size;

                files.push(FileEntry {
                    relative_path: file_name,
                    size,
                    sha256,
                    blake3,
                    modified: None,
                });
                ordered_local_paths.push(path.clone());
            } else if path.is_dir() {
                let dir_name = path
                    .file_name()
                    .ok_or("invalid folder name")?
                    .to_string_lossy()
                    .into_owned();

                // Recursively scan directory
                for entry in walk_directory(path)? {
                    let rel_from_dir = entry
                        .strip_prefix(path)
                        .map_err(|e| e.to_string())?
                        .to_string_lossy()
                        .replace('\\', "/");
                    let relative_path = format!("{}/{}", dir_name, rel_from_dir);

                    let (size, sha256, blake3) = hash_file_path(&entry)?;
                    total_bytes += size;

                    files.push(FileEntry {
                        relative_path,
                        size,
                        sha256,
                        blake3,
                        modified: None,
                    });
                    ordered_local_paths.push(entry);
                }
            }
        }

        if files.is_empty() {
            return Err("no files found to transfer".into());
        }

        let title = if files.len() == 1 {
            files[0].relative_path.clone()
        } else {
            format!("{} items ({} files)", files[0].relative_path, files.len())
        };

        let manifest = TransferManifest {
            transfer_id: uuid::Uuid::now_v7().to_string(),
            sender_device_id: sender_id.to_string(),
            receiver_device_id: receiver_id.to_string(),
            title,
            total_bytes,
            total_files: files.len() as u32,
            files,
            created_at: now_timestamp(),
            priority,
        };

        Ok((manifest, ordered_local_paths))
    }

    /// Registers an outgoing transfer and initializes tracking.
    pub fn register_outgoing(
        &self,
        manifest: &TransferManifest,
        local_paths: Vec<PathBuf>,
    ) -> Result<ActiveTransferHandle, String> {
        self.store
            .insert_or_replace_transfer(manifest, TransferDirection::Outgoing, None)?;

        let progress = Arc::new(Mutex::new(TransferProgress {
            transfer_id: manifest.transfer_id.clone(),
            direction: TransferDirection::Outgoing,
            state: TransferState::Transferring,
            title: manifest.title.clone(),
            bytes_transferred: 0,
            total_bytes: manifest.total_bytes,
            files_completed: 0,
            total_files: manifest.total_files,
            current_file: manifest.files.first().map(|f| f.relative_path.clone()),
            current_file_index: 0,
            current_file_bytes: 0,
            current_file_total_bytes: manifest.files.first().map(|f| f.size).unwrap_or(0),
            speed_bps: 0,
            eta_seconds: None,
            error: None,
            save_path: None,
        }));

        let active = ActiveTransfer {
            paused: Arc::new(AtomicBool::new(false)),
            cancelled: Arc::new(AtomicBool::new(false)),
            progress: progress.clone(),
            speed_tracker: Arc::new(Mutex::new(SpeedTracker::default())),
            local_paths,
        };

        let handle = ActiveTransferHandle {
            transfer_id: manifest.transfer_id.clone(),
            paused: active.paused.clone(),
            cancelled: active.cancelled.clone(),
            progress: progress.clone(),
            speed_tracker: active.speed_tracker.clone(),
        };

        let mut map = self.active.write().map_err(|_| "lock poisoned")?;
        map.insert(manifest.transfer_id.clone(), active);

        Ok(handle)
    }

    /// Handles an incoming transfer offer: validates paths and calculates resume offsets.
    pub fn handle_incoming_offer(
        &self,
        manifest: &TransferManifest,
    ) -> Result<Vec<(u32, u64)>, String> {
        let base_dir = self
            .download_dir
            .read()
            .map_err(|_| "lock poisoned")?
            .clone();

        // 1. Strict path validation: reject traversal or escape
        for file in &manifest.files {
            sanitize_relative_path(&file.relative_path)?;
        }

        // 2. Insert into database
        self.store.insert_or_replace_transfer(
            manifest,
            TransferDirection::Incoming,
            Some(&base_dir.to_string_lossy()),
        )?;

        // 3. Inspect existing partial files to determine resume offsets
        let mut resume_offsets = Vec::new();
        let mut total_existing_bytes: u64 = 0;

        for (idx, file) in manifest.files.iter().enumerate() {
            let target_path = resolve_safe_path(&base_dir, &file.relative_path)?;
            let part_path = target_path.with_extension(format!(
                "{}.part",
                target_path
                    .extension()
                    .map(|e| e.to_string_lossy())
                    .unwrap_or_default()
            ));

            let mut offset: u64 = 0;
            if part_path.exists() {
                if let Ok(meta) = part_path.metadata() {
                    let len = meta.len();
                    if len < file.size {
                        offset = len;
                        total_existing_bytes += offset;
                    }
                }
            } else if target_path.exists()
                && let Ok(meta) = target_path.metadata()
                && meta.len() == file.size
            {
                // Already complete
                offset = file.size;
                total_existing_bytes += offset;
            }
            resume_offsets.push((idx as u32, offset));
        }

        // 4. Setup active tracking
        let progress = Arc::new(Mutex::new(TransferProgress {
            transfer_id: manifest.transfer_id.clone(),
            direction: TransferDirection::Incoming,
            state: TransferState::Transferring,
            title: manifest.title.clone(),
            bytes_transferred: total_existing_bytes,
            total_bytes: manifest.total_bytes,
            files_completed: 0,
            total_files: manifest.total_files,
            current_file: manifest.files.first().map(|f| f.relative_path.clone()),
            current_file_index: 0,
            current_file_bytes: 0,
            current_file_total_bytes: manifest.files.first().map(|f| f.size).unwrap_or(0),
            speed_bps: 0,
            eta_seconds: None,
            error: None,
            save_path: Some(base_dir.to_string_lossy().into_owned()),
        }));

        let active = ActiveTransfer {
            paused: Arc::new(AtomicBool::new(false)),
            cancelled: Arc::new(AtomicBool::new(false)),
            progress,
            speed_tracker: Arc::new(Mutex::new(SpeedTracker::default())),
            local_paths: Vec::new(),
        };

        let mut map = self.active.write().map_err(|_| "lock poisoned")?;
        map.insert(manifest.transfer_id.clone(), active);

        Ok(resume_offsets)
    }

    /// Writes an incoming chunk to disk and validates integrity.
    pub fn write_incoming_chunk(
        &self,
        header: &ChunkHeader,
        data: &[u8],
    ) -> Result<TransferProgress, String> {
        // 1. Verify chunk hash
        let (expected_sha, expected_blake) = compute_chunk_hashes(data);
        if expected_sha != header.chunk_sha256 || expected_blake != header.chunk_blake3 {
            return Err("chunk integrity check failed: hash mismatch".into());
        }

        // 2. Retrieve manifest
        let manifest = self
            .store
            .get_manifest(&header.transfer_id)?
            .ok_or("transfer manifest not found")?;

        let file_entry = manifest
            .files
            .get(header.file_index as usize)
            .ok_or("file index out of bounds")?;

        let base_dir = self
            .download_dir
            .read()
            .map_err(|_| "lock poisoned")?
            .clone();
        let target_path = resolve_safe_path(&base_dir, &file_entry.relative_path)?;
        let part_path = target_path.with_extension(format!(
            "{}.part",
            target_path
                .extension()
                .map(|e| e.to_string_lossy())
                .unwrap_or_default()
        ));

        // Create parent directories if needed
        if let Some(parent) = part_path.parent() {
            create_dir_all(parent).map_err(|e| format!("cannot create parent dir: {}", e))?;
        }

        // 3. Write chunk at given offset
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&part_path)
            .map_err(|e| format!("cannot open part file: {}", e))?;

        file.seek(SeekFrom::Start(header.offset))
            .map_err(|e| format!("seek failed: {}", e))?;
        file.write_all(data)
            .map_err(|e| format!("write chunk failed: {}", e))?;
        file.flush().map_err(|e| format!("flush failed: {}", e))?;

        // 4. Update file progress
        let file_bytes_now = header.offset + data.len() as u64;
        let is_file_done = header.is_last_chunk && file_bytes_now >= file_entry.size;

        if is_file_done {
            drop(file);
            // Verify complete file hashes
            let (actual_size, sha256_hex, blake3_hex) = hash_file_path(&part_path)?;
            if actual_size != file_entry.size
                || sha256_hex != file_entry.sha256
                || blake3_hex != file_entry.blake3
            {
                return Err(format!(
                    "full file checksum verification failed for {}: expected sha256={}, got={}",
                    file_entry.relative_path, file_entry.sha256, sha256_hex
                ));
            }

            // Rename .part to unique final path
            let final_path = unique_destination_path(&target_path);
            std::fs::rename(&part_path, &final_path).map_err(|e| {
                format!(
                    "failed to finalize file {}: {}",
                    file_entry.relative_path, e
                )
            })?;

            self.store.update_file_progress(
                &header.transfer_id,
                header.file_index,
                file_entry.size,
                TransferState::Completed,
            )?;
        } else {
            self.store.update_file_progress(
                &header.transfer_id,
                header.file_index,
                file_bytes_now,
                TransferState::Transferring,
            )?;
        }

        // 5. Update overall progress & speed
        let mut progress_snapshot = None;
        if let Ok(active_map) = self.active.read()
            && let Some(active) = active_map.get(&header.transfer_id)
            && let Ok(mut prog) = active.progress.lock()
        {
            prog.bytes_transferred += data.len() as u64;
            prog.current_file_bytes = file_bytes_now;
            prog.current_file_index = header.file_index;
            prog.current_file = Some(file_entry.relative_path.clone());
            prog.current_file_total_bytes = file_entry.size;

            if is_file_done {
                prog.files_completed += 1;
            }

            if let Ok(mut tracker) = active.speed_tracker.lock() {
                tracker.record_progress(prog.bytes_transferred);
                prog.speed_bps = tracker.current_speed_bps();
                prog.eta_seconds =
                    tracker.estimate_eta_seconds(prog.total_bytes, prog.bytes_transferred);
            }

            if prog.bytes_transferred >= prog.total_bytes
                || prog.files_completed >= prog.total_files
            {
                prog.state = TransferState::Completed;
                self.store.update_transfer_progress(
                    &header.transfer_id,
                    prog.bytes_transferred,
                    prog.files_completed,
                    TransferState::Completed,
                )?;
            }

            progress_snapshot = Some(prog.clone());
        }

        let snap = progress_snapshot.unwrap_or_else(|| TransferProgress {
            transfer_id: header.transfer_id.clone(),
            direction: TransferDirection::Incoming,
            state: if is_file_done {
                TransferState::Completed
            } else {
                TransferState::Transferring
            },
            title: manifest.title,
            bytes_transferred: file_bytes_now,
            total_bytes: manifest.total_bytes,
            files_completed: if is_file_done { 1 } else { 0 },
            total_files: manifest.total_files,
            current_file: Some(file_entry.relative_path.clone()),
            current_file_index: header.file_index,
            current_file_bytes: file_bytes_now,
            current_file_total_bytes: file_entry.size,
            speed_bps: 0,
            eta_seconds: None,
            error: None,
            save_path: Some(base_dir.to_string_lossy().into_owned()),
        });

        if let Some(cb) = self.on_progress.lock().ok().and_then(|g| g.clone()) {
            cb(snap.clone());
        }
        if snap.state == TransferState::Completed
            && let Some(cb) = self.on_completed.lock().ok().and_then(|g| g.clone())
        {
            cb(snap.clone());
        }

        Ok(snap)
    }

    /// Reads an outgoing chunk from a local file.
    pub fn read_outgoing_chunk(
        &self,
        local_path: &Path,
        transfer_id: &str,
        file_index: u32,
        offset: u64,
        max_chunk_size: usize,
    ) -> Result<(ChunkHeader, Vec<u8>), String> {
        let mut file = File::open(local_path)
            .map_err(|e| format!("cannot open local file {}: {}", local_path.display(), e))?;
        let total_file_size = file
            .metadata()
            .map_err(|e| format!("cannot read metadata: {}", e))?
            .len();

        file.seek(SeekFrom::Start(offset))
            .map_err(|e| format!("seek failed: {}", e))?;

        let to_read = ((total_file_size - offset) as usize).min(max_chunk_size);
        let mut buffer = vec![0u8; to_read];
        file.read_exact(&mut buffer)
            .map_err(|e| format!("read failed: {}", e))?;

        let is_last_chunk = (offset + to_read as u64) >= total_file_size;
        let (chunk_sha256, chunk_blake3) = compute_chunk_hashes(&buffer);

        let header = ChunkHeader {
            transfer_id: transfer_id.to_string(),
            file_index,
            offset,
            data_len: to_read as u32,
            is_last_chunk,
            chunk_sha256,
            chunk_blake3,
        };

        Ok((header, buffer))
    }

    /// Updates local progress for outgoing chunk transmission.
    pub fn record_outgoing_chunk_sent(
        &self,
        transfer_id: &str,
        file_index: u32,
        bytes_sent: usize,
        is_file_last: bool,
    ) {
        if let Ok(active_map) = self.active.read()
            && let Some(active) = active_map.get(transfer_id)
            && let Ok(mut prog) = active.progress.lock()
        {
            prog.bytes_transferred += bytes_sent as u64;
            prog.current_file_bytes += bytes_sent as u64;
            prog.current_file_index = file_index;
            if is_file_last {
                prog.files_completed += 1;
            }

            if let Ok(mut tracker) = active.speed_tracker.lock() {
                tracker.record_progress(prog.bytes_transferred);
                prog.speed_bps = tracker.current_speed_bps();
                prog.eta_seconds =
                    tracker.estimate_eta_seconds(prog.total_bytes, prog.bytes_transferred);
            }

            if prog.bytes_transferred >= prog.total_bytes
                || prog.files_completed >= prog.total_files
            {
                prog.state = TransferState::Completed;
                let _ = self.store.update_transfer_progress(
                    transfer_id,
                    prog.bytes_transferred,
                    prog.files_completed,
                    TransferState::Completed,
                );
            }

            if let Some(cb) = self.on_progress.lock().ok().and_then(|g| g.clone()) {
                cb(prog.clone());
            }
        }
    }

    pub fn pause_transfer(&self, transfer_id: &str) -> Result<(), String> {
        if let Ok(active_map) = self.active.read()
            && let Some(active) = active_map.get(transfer_id)
        {
            active.paused.store(true, Ordering::Release);
            if let Ok(mut prog) = active.progress.lock() {
                prog.state = TransferState::Paused;
            }
            self.store
                .update_transfer_state(transfer_id, TransferState::Paused, None)?;
            return Ok(());
        }
        Err("active transfer not found".into())
    }

    pub fn resume_transfer(&self, transfer_id: &str) -> Result<(), String> {
        if let Ok(active_map) = self.active.read()
            && let Some(active) = active_map.get(transfer_id)
        {
            active.paused.store(false, Ordering::Release);
            if let Ok(mut prog) = active.progress.lock() {
                prog.state = TransferState::Transferring;
            }
            self.store
                .update_transfer_state(transfer_id, TransferState::Transferring, None)?;
            return Ok(());
        }
        Err("active transfer not found".into())
    }

    pub fn cancel_transfer(&self, transfer_id: &str, reason: &str) -> Result<(), String> {
        if let Ok(active_map) = self.active.read()
            && let Some(active) = active_map.get(transfer_id)
        {
            active.cancelled.store(true, Ordering::Release);
            if let Ok(mut prog) = active.progress.lock() {
                prog.state = TransferState::Cancelled;
                prog.error = Some(reason.to_string());
            }
            self.store.update_transfer_state(
                transfer_id,
                TransferState::Cancelled,
                Some(reason),
            )?;
            return Ok(());
        }
        Err("active transfer not found".into())
    }

    pub fn get_progress(&self, transfer_id: &str) -> Option<TransferProgress> {
        if let Ok(active_map) = self.active.read()
            && let Some(active) = active_map.get(transfer_id)
            && let Ok(prog) = active.progress.lock()
        {
            return Some(prog.clone());
        }
        self.store.get_transfer(transfer_id).ok().flatten()
    }

    pub fn list_transfers(&self, limit: usize) -> Result<Vec<TransferProgress>, String> {
        self.store.list_transfers(limit)
    }
}

pub struct ActiveTransferHandle {
    pub transfer_id: String,
    pub paused: Arc<AtomicBool>,
    pub cancelled: Arc<AtomicBool>,
    pub progress: Arc<Mutex<TransferProgress>>,
    pub speed_tracker: Arc<Mutex<SpeedTracker>>,
}

fn walk_directory(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("cannot read dir {}: {}", dir.display(), e))?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_file() {
            files.push(path);
        } else if path.is_dir() {
            let mut sub = walk_directory(&path)?;
            files.append(&mut sub);
        }
    }
    Ok(files)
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
    fn manager_creates_manifest_and_streams_chunks() {
        let temp = tempfile::tempdir().unwrap();
        let download_dir = temp.path().join("downloads");
        let data_dir = temp.path().join("data");
        create_dir_all(&data_dir).unwrap();

        let manager = TransferManager::new(&data_dir, download_dir.clone()).unwrap();

        // Create sample source files
        let src_dir = temp.path().join("source");
        create_dir_all(&src_dir).unwrap();
        let file1 = src_dir.join("hello.txt");
        std::fs::write(&file1, b"CrossDeck 3.0 file transfer test payload").unwrap();

        let (manifest, local_paths) = TransferManager::create_manifest(
            "sender-pc",
            "receiver-phone",
            std::slice::from_ref(&file1),
            TransferPriority::High,
        )
        .unwrap();

        assert_eq!(manifest.total_files, 1);
        assert_eq!(manifest.files[0].relative_path, "hello.txt");

        let handle = manager.register_outgoing(&manifest, local_paths).unwrap();
        assert_eq!(handle.transfer_id, manifest.transfer_id);

        // Simulate incoming on receiver side
        let resume_offsets = manager.handle_incoming_offer(&manifest).unwrap();
        assert_eq!(resume_offsets, vec![(0, 0)]);

        // Read outgoing chunk
        let (header, chunk_bytes) = manager
            .read_outgoing_chunk(&file1, &manifest.transfer_id, 0, 0, 1024 * 1024)
            .unwrap();
        assert_eq!(header.data_len as usize, chunk_bytes.len());
        assert!(header.is_last_chunk);

        // Write incoming chunk
        let progress = manager.write_incoming_chunk(&header, &chunk_bytes).unwrap();
        assert_eq!(progress.state, TransferState::Completed);

        // Verify target file exists in download dir
        let expected_download = download_dir.join("hello.txt");
        assert!(expected_download.exists());
        assert_eq!(
            std::fs::read(&expected_download).unwrap(),
            b"CrossDeck 3.0 file transfer test payload"
        );
    }
}
