use serde_json::json;
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) const JOURNAL_FILE_NAME: &str = "session-events.jsonl";
const MAX_BYTES: u64 = 1024 * 1024;

pub(crate) struct Journal {
    file: Option<Mutex<File>>,
}

impl Journal {
    pub(crate) fn new(data_dir: &Path) -> Self {
        let file = fs::create_dir_all(data_dir).ok().and_then(|()| {
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(data_dir.join(JOURNAL_FILE_NAME))
                .ok()
        });
        Self {
            file: file.map(Mutex::new),
        }
    }

    pub(crate) fn record(&self, event: &str, elapsed_ms: u128) {
        let Some(file) = &self.file else { return };
        let Ok(mut file) = file.lock() else { return };
        let Ok(length) = file.metadata().map(|metadata| metadata.len()) else {
            return;
        };
        if length >= MAX_BYTES {
            return;
        }
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let Ok(mut line) = serde_json::to_vec(&json!({
            "timestamp_ms": timestamp_ms,
            "elapsed_ms": elapsed_ms,
            "event": event,
            "process_id": std::process::id(),
        })) else {
            return;
        };
        line.push(b'\n');
        if length.saturating_add(line.len() as u64) <= MAX_BYTES {
            let _ = file.write_all(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "crossdeck-journal-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn appends_jsonl_and_stops_at_cap() {
        let dir = temp_dir("cap");
        let journal = Journal::new(&dir);
        journal.record("connected", 42);
        let path = dir.join(JOURNAL_FILE_NAME);
        let bytes = fs::read(&path).unwrap();
        let value: serde_json::Value =
            serde_json::from_slice(bytes.strip_suffix(b"\n").unwrap()).unwrap();
        assert_eq!(value["event"], "connected");
        assert_eq!(value["elapsed_ms"], 42);
        assert!(value["timestamp_ms"].as_u64().is_some());
        assert_eq!(value["process_id"], std::process::id());

        drop(journal);
        OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(MAX_BYTES)
            .unwrap();
        Journal::new(&dir).record("disconnected", 100);
        assert_eq!(fs::metadata(&path).unwrap().len(), MAX_BYTES);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn setup_error_does_not_break_recording_caller() {
        let parent = temp_dir("error");
        fs::create_dir_all(&parent).unwrap();
        let not_a_dir = parent.join("file");
        fs::write(&not_a_dir, b"x").unwrap();
        let journal = Journal::new(&not_a_dir);
        journal.record("started", 0);
        fs::remove_dir_all(parent).unwrap();
    }
}
