//! Data models and progress estimators for CrossDeck file transfer.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Instant;

pub const DEFAULT_CHUNK_SIZE: usize = 2 * 1024 * 1024; // 2 MiB
pub const MAX_CHUNK_SIZE: usize = 4 * 1024 * 1024; // 4 MiB
pub const MIN_CHUNK_SIZE: usize = 64 * 1024; // 64 KiB

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferState {
    Queued,
    Transferring,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl TransferState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Transferring => "Transferring",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferDirection {
    Outgoing,
    Incoming,
}

impl TransferDirection {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Outgoing => "Outgoing",
            Self::Incoming => "Incoming",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferPriority {
    High,
    Normal,
    Low,
}

impl TransferPriority {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Normal => "Normal",
            Self::Low => "Low",
        }
    }

    /// Stream priority integer for Quinn (higher integer = higher scheduling priority)
    pub fn quic_priority(&self) -> i32 {
        match self {
            Self::High => 5,
            Self::Normal => 0,
            Self::Low => -5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    pub relative_path: String,
    pub size: u64,
    pub sha256: String,
    pub blake3: String,
    pub modified: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransferManifest {
    pub transfer_id: String,
    pub sender_device_id: String,
    pub receiver_device_id: String,
    pub title: String,
    pub total_bytes: u64,
    pub total_files: u32,
    pub files: Vec<FileEntry>,
    pub created_at: u64,
    pub priority: TransferPriority,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChunkHeader {
    pub transfer_id: String,
    pub file_index: u32,
    pub offset: u64,
    pub data_len: u32,
    pub is_last_chunk: bool,
    pub chunk_sha256: [u8; 32],
    pub chunk_blake3: [u8; 32],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferProgress {
    pub transfer_id: String,
    pub direction: TransferDirection,
    pub state: TransferState,
    pub title: String,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub files_completed: u32,
    pub total_files: u32,
    pub current_file: Option<String>,
    pub current_file_index: u32,
    pub current_file_bytes: u64,
    pub current_file_total_bytes: u64,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub error: Option<String>,
    pub save_path: Option<String>,
}

/// Rolling window speed tracker over a 3-second interval for stable speed and ETA calculations.
pub struct SpeedTracker {
    samples: VecDeque<(Instant, u64)>,
    window_duration_secs: f64,
}

impl Default for SpeedTracker {
    fn default() -> Self {
        Self::new(3.0)
    }
}

impl SpeedTracker {
    pub fn new(window_duration_secs: f64) -> Self {
        Self {
            samples: VecDeque::with_capacity(32),
            window_duration_secs,
        }
    }

    pub fn record_progress(&mut self, bytes_transferred: u64) {
        let now = Instant::now();
        self.samples.push_back((now, bytes_transferred));

        // Drop samples older than window_duration_secs
        while let Some(&(time, _)) = self.samples.front() {
            if now.duration_since(time).as_secs_f64() > self.window_duration_secs
                && self.samples.len() > 2
            {
                self.samples.pop_front();
            } else {
                break;
            }
        }
    }

    /// Computes transfer speed in bytes per second.
    pub fn current_speed_bps(&self) -> u64 {
        if self.samples.len() < 2 {
            return 0;
        }
        let (first_time, first_bytes) = *self.samples.front().unwrap();
        let (last_time, last_bytes) = *self.samples.back().unwrap();

        let elapsed = last_time.duration_since(first_time).as_secs_f64();
        if elapsed <= 0.001 || last_bytes <= first_bytes {
            return 0;
        }

        let delta_bytes = last_bytes - first_bytes;
        (delta_bytes as f64 / elapsed) as u64
    }

    /// Estimates remaining seconds until completion.
    pub fn estimate_eta_seconds(&self, total_bytes: u64, bytes_transferred: u64) -> Option<u64> {
        let speed = self.current_speed_bps();
        if speed == 0 || bytes_transferred >= total_bytes {
            return None;
        }
        let remaining_bytes = total_bytes - bytes_transferred;
        Some(remaining_bytes / speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn speed_tracker_calculates_bps() {
        let mut tracker = SpeedTracker::new(2.0);
        tracker.record_progress(0);
        sleep(Duration::from_millis(100));
        tracker.record_progress(10_000_000); // 10 MB in ~0.1 s = ~100 MB/s

        let speed = tracker.current_speed_bps();
        assert!(speed > 50_000_000, "Speed {} should be > 50 MB/s", speed);

        let eta = tracker.estimate_eta_seconds(20_000_000, 10_000_000);
        assert!(eta.is_some());
    }
}
