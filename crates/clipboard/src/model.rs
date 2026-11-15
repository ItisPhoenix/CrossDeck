use blake3::Hasher;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardKind {
    Text,
    Html,
    Link,
    Image,
    Files,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    pub path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardPayload {
    Text(String),
    Html {
        html: String,
        plain_text: Option<String>,
    },
    Link(String),
    Image {
        mime_type: String,
        data: Vec<u8>,
        width: Option<u32>,
        height: Option<u32>,
        thumbnail: Option<Vec<u8>>,
    },
    Files {
        files: Vec<FileEntry>,
        total_size: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HybridClock {
    pub physical_ms: u64,
    pub counter: u32,
    pub device_id: String,
}

impl HybridClock {
    pub fn now(device_id: &str) -> Self {
        let physical_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        Self {
            physical_ms,
            counter: 0,
            device_id: device_id.to_string(),
        }
    }

    pub fn tick(&mut self, remote: Option<&HybridClock>) {
        let physical_now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        match remote {
            None => {
                if physical_now > self.physical_ms {
                    self.physical_ms = physical_now;
                    self.counter = 0;
                } else {
                    self.counter = self.counter.saturating_add(1);
                }
            }
            Some(remote) => {
                let max_phys = physical_now.max(self.physical_ms).max(remote.physical_ms);
                if max_phys == self.physical_ms && max_phys == remote.physical_ms {
                    self.counter = self.counter.max(remote.counter).saturating_add(1);
                } else if max_phys == self.physical_ms {
                    self.counter = self.counter.saturating_add(1);
                } else if max_phys == remote.physical_ms {
                    self.counter = remote.counter.saturating_add(1);
                } else {
                    self.counter = 0;
                }
                self.physical_ms = max_phys;
            }
        }
    }
}

impl PartialOrd for HybridClock {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HybridClock {
    fn cmp(&self, other: &Self) -> Ordering {
        self.physical_ms
            .cmp(&other.physical_ms)
            .then_with(|| self.counter.cmp(&other.counter))
            .then_with(|| self.device_id.cmp(&other.device_id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub origin_device_id: String,
    pub hlc: HybridClock,
    pub kind: ClipboardKind,
    pub content_hash: [u8; 32],
    pub preview: String,
    pub size_bytes: usize,
    pub payload: ClipboardPayload,
    pub pinned: bool,
    pub created_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardSummary {
    pub id: String,
    pub origin_device_id: String,
    pub kind: ClipboardKind,
    pub preview: String,
    pub size_bytes: usize,
    pub pinned: bool,
    pub created_at_ms: u64,
}

pub fn compute_hash(payload: &ClipboardPayload) -> [u8; 32] {
    let mut hasher = Hasher::new();
    match payload {
        ClipboardPayload::Text(text) => {
            hasher.update(b"text:");
            hasher.update(text.as_bytes());
        }
        ClipboardPayload::Html { html, plain_text } => {
            hasher.update(b"html:");
            hasher.update(html.as_bytes());
            if let Some(plain) = plain_text {
                hasher.update(b"|plain:");
                hasher.update(plain.as_bytes());
            }
        }
        ClipboardPayload::Link(link) => {
            hasher.update(b"link:");
            hasher.update(link.trim().as_bytes());
        }
        ClipboardPayload::Image {
            mime_type, data, ..
        } => {
            hasher.update(b"image:");
            hasher.update(mime_type.as_bytes());
            hasher.update(data);
        }
        ClipboardPayload::Files { files, total_size } => {
            hasher.update(b"files:");
            hasher.update(&total_size.to_le_bytes());
            for f in files {
                hasher.update(f.name.as_bytes());
                hasher.update(&f.size.to_le_bytes());
            }
        }
    }
    *hasher.finalize().as_bytes()
}

pub fn safe_truncate_chars(s: &str, max_chars: usize) -> String {
    if let Some((idx, _)) = s.char_indices().nth(max_chars) {
        format!("{}...", &s[..idx])
    } else {
        s.to_string()
    }
}

pub fn make_preview(payload: &ClipboardPayload) -> (ClipboardKind, String, usize) {
    match payload {
        ClipboardPayload::Text(text) => {
            if crate::sensitive::SensitiveRules::standard().should_exclude_text(text) {
                return (
                    ClipboardKind::Text,
                    "[Sensitive content excluded]".to_string(),
                    0,
                );
            }
            let trimmed = text.trim();
            let preview = safe_truncate_chars(trimmed, 120);
            (ClipboardKind::Text, preview, text.len())
        }
        ClipboardPayload::Html { html, plain_text } => {
            let plain = plain_text.as_deref().unwrap_or(html);
            if crate::sensitive::SensitiveRules::standard().should_exclude_text(plain) {
                return (
                    ClipboardKind::Html,
                    "[Sensitive content excluded]".to_string(),
                    0,
                );
            }
            let preview = plain.trim();
            let preview = safe_truncate_chars(preview, 120);
            (ClipboardKind::Html, preview, html.len())
        }
        ClipboardPayload::Link(url) => {
            let trimmed = url.trim();
            (ClipboardKind::Link, trimmed.to_string(), trimmed.len())
        }
        ClipboardPayload::Image {
            data,
            mime_type,
            width,
            height,
            ..
        } => {
            let dims = match (width, height) {
                (Some(w), Some(h)) => format!(" ({w}x{h})"),
                _ => String::new(),
            };
            let preview = format!("Image {mime_type}{dims}");
            (ClipboardKind::Image, preview, data.len())
        }
        ClipboardPayload::Files { files, total_size } => {
            let names: Vec<&str> = files.iter().take(3).map(|f| f.name.as_str()).collect();
            let more = if files.len() > 3 {
                format!(" +{} more", files.len() - 3)
            } else {
                String::new()
            };
            let preview = format!("{}: {}{}", files.len(), names.join(", "), more);
            (ClipboardKind::Files, preview, *total_size as usize)
        }
    }
}

pub fn new_clipboard_item(
    origin_device_id: &str,
    hlc: HybridClock,
    payload: ClipboardPayload,
) -> ClipboardItem {
    let (kind, preview, size_bytes) = make_preview(&payload);
    let content_hash = compute_hash(&payload);
    let id = Uuid::now_v7().to_string();
    let created_at_ms = hlc.physical_ms;

    ClipboardItem {
        id,
        origin_device_id: origin_device_id.to_string(),
        hlc,
        kind,
        content_hash,
        preview,
        size_bytes,
        payload,
        pinned: false,
        created_at_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hlc_monotonicity_and_ordering() {
        let mut clock_a = HybridClock::now("dev-a");
        let initial_phys = clock_a.physical_ms;
        clock_a.tick(None);
        assert!(clock_a.physical_ms >= initial_phys);

        let clock_b = HybridClock {
            physical_ms: clock_a.physical_ms + 1000,
            counter: 5,
            device_id: "dev-b".into(),
        };

        clock_a.tick(Some(&clock_b));
        assert!(clock_a >= clock_b);
        assert_eq!(clock_a.physical_ms, clock_b.physical_ms);
        assert!(clock_a.counter > clock_b.counter);
    }

    #[test]
    fn compute_hash_is_deterministic_and_unique() {
        let text1 = ClipboardPayload::Text("hello world".into());
        let text2 = ClipboardPayload::Text("hello world".into());
        let text3 = ClipboardPayload::Text("hello world!".into());

        assert_eq!(compute_hash(&text1), compute_hash(&text2));
        assert_ne!(compute_hash(&text1), compute_hash(&text3));
    }

    #[test]
    fn preview_generation() {
        let link = ClipboardPayload::Link("https://example.com/item".into());
        let (kind, preview, size) = make_preview(&link);
        assert_eq!(kind, ClipboardKind::Link);
        assert_eq!(preview, "https://example.com/item");
        assert_eq!(size, 24);
    }

    #[test]
    fn unicode_multilingual_emoji_and_boundary_safety() {
        // 1. Multilingual text under 120 chars
        let multilingual =
            "こんにちは世界！ नमस्ते दुनिया! 你好世界! مرحبا بالعالم! Привет, мир! 🚀🦀🔥";
        let payload = ClipboardPayload::Text(multilingual.into());
        let (kind, preview, _) = make_preview(&payload);
        assert_eq!(kind, ClipboardKind::Text);
        assert_eq!(preview, multilingual);

        // 2. Exact boundary emoji split safety:
        // 119 ASCII chars + 4-byte emoji. Truncating at 120 chars must not panic on byte 120!
        let base = "a".repeat(119);
        let with_emoji = format!("{}🦀extra", base);
        let payload2 = ClipboardPayload::Text(with_emoji.clone());
        let (_, preview2, _) = make_preview(&payload2);
        assert_eq!(preview2, format!("{}🦀...", base));

        // 3. Very long multilingual text (100,000 characters)
        let long_japanese = "こんにちは世界".repeat(15000);
        let payload3 = ClipboardPayload::Text(long_japanese);
        let (_, preview3, _) = make_preview(&payload3);
        assert!(preview3.ends_with("..."));
        assert_eq!(preview3.chars().count(), 123); // 120 chars + 3 dots

        // 4. Emojis and complex multi-codepoint sequences
        let emoji_storm = "👩‍👩‍👦‍👦".repeat(200);
        let payload4 = ClipboardPayload::Text(emoji_storm);
        let (_, preview4, _) = make_preview(&payload4);
        assert!(preview4.ends_with("..."));
    }
}
