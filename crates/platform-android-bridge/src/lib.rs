//! Shared native facade. The JSON boundary contains public UI state, never key material.
use std::{fmt, path::Path, sync::Arc};
uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
pub enum BridgeError {
    Failure { detail: String },
}
impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failure { detail } => f.write_str(detail),
        }
    }
}
impl std::error::Error for BridgeError {}
impl From<String> for BridgeError {
    fn from(detail: String) -> Self {
        Self::Failure { detail }
    }
}

#[derive(uniffi::Record)]
pub struct BridgeFileEntry {
    pub name: String,
    pub size: u64,
    pub path: Option<String>,
}

#[derive(uniffi::Record)]
pub struct BridgeClipboardItem {
    pub id: String,
    pub kind: String,
    pub text: Option<String>,
    pub html: Option<String>,
    pub plain_text: Option<String>,
    pub link: Option<String>,
    pub image_data: Option<Vec<u8>>,
    pub image_mime: Option<String>,
    pub files: Option<Vec<BridgeFileEntry>>,
}

fn item_to_bridge(item: clipboard::ClipboardItem) -> BridgeClipboardItem {
    let mut text = None;
    let mut html = None;
    let mut plain_text = None;
    let mut link = None;
    let mut image_data = None;
    let mut image_mime = None;
    let mut files = None;

    let kind = match item.payload {
        clipboard::ClipboardPayload::Text(t) => {
            text = Some(t);
            "text".to_string()
        }
        clipboard::ClipboardPayload::Html {
            html: h,
            plain_text: pt,
        } => {
            html = Some(h);
            plain_text = pt;
            "html".to_string()
        }
        clipboard::ClipboardPayload::Link(l) => {
            link = Some(l);
            "link".to_string()
        }
        clipboard::ClipboardPayload::Image {
            mime_type, data, ..
        } => {
            image_mime = Some(mime_type);
            image_data = Some(data);
            "image".to_string()
        }
        clipboard::ClipboardPayload::Files { files: fs, .. } => {
            files = Some(
                fs.into_iter()
                    .map(|f| BridgeFileEntry {
                        name: f.name,
                        size: f.size,
                        path: f.path,
                    })
                    .collect(),
            );
            "files".to_string()
        }
    };

    BridgeClipboardItem {
        id: item.id,
        kind,
        text,
        html,
        plain_text,
        link,
        image_data,
        image_mime,
        files,
    }
}

#[derive(uniffi::Object)]
pub struct Client {
    engine: Arc<session::Engine>,
    runtime: tokio::runtime::Runtime,
}

#[uniffi::export]
impl Client {
    #[uniffi::constructor]
    pub fn new(
        data_dir: String,
        device_name: String,
        platform: String,
        master_key: Vec<u8>,
    ) -> Result<Arc<Self>, BridgeError> {
        let key: [u8; 32] = master_key.try_into().map_err(|_| BridgeError::Failure {
            detail: "Storage key must have 32 bytes".into(),
        })?;
        let runtime =
            tokio::runtime::Runtime::new().map_err(|e| BridgeError::from(e.to_string()))?;
        let engine = runtime.block_on(session::Engine::start(
            Path::new(&data_dir),
            device_name,
            platform,
            key,
            45455,
        ))?;
        Ok(Arc::new(Self { engine, runtime }))
    }
    pub fn snapshot(&self) -> String {
        self.engine.snapshot()
    }
    pub fn command(&self, json: String) -> Result<(), BridgeError> {
        let _entered = self.runtime.enter();
        self.engine.command(&json).map_err(Into::into)
    }
    pub fn network_changed(&self) {
        self.engine.network_changed();
    }
    pub fn network_available(&self) {
        self.engine.network_available();
    }
    pub fn resumed(&self) {
        let _entered = self.runtime.enter();
        self.engine.resumed();
    }
    pub fn shutdown(&self) {
        self.engine.shutdown();
    }
    pub fn clipboard_send_text(&self, text: String) -> Result<(), BridgeError> {
        let _entered = self.runtime.enter();
        let payload = clipboard::ClipboardPayload::Text(text);
        self.runtime
            .block_on(self.engine.broadcast_clipboard(payload))
            .map(|_| ())
            .map_err(|e| BridgeError::Failure { detail: e })
    }
    pub fn clipboard_send_html(
        &self,
        html: String,
        plain_text: Option<String>,
    ) -> Result<(), BridgeError> {
        let _entered = self.runtime.enter();
        let payload = clipboard::ClipboardPayload::Html { html, plain_text };
        self.runtime
            .block_on(self.engine.broadcast_clipboard(payload))
            .map(|_| ())
            .map_err(|e| BridgeError::Failure { detail: e })
    }
    pub fn clipboard_send_image(
        &self,
        mime_type: String,
        data: Vec<u8>,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Result<(), BridgeError> {
        let _entered = self.runtime.enter();
        let payload = clipboard::ClipboardPayload::Image {
            mime_type,
            data,
            width,
            height,
            thumbnail: None,
        };
        self.runtime
            .block_on(self.engine.broadcast_clipboard(payload))
            .map(|_| ())
            .map_err(|e| BridgeError::Failure { detail: e })
    }
    pub fn clipboard_history(
        &self,
        query: String,
        kind_str: Option<String>,
        pinned_only: bool,
        limit: u32,
    ) -> Result<String, BridgeError> {
        let kind_filter = kind_str.and_then(|k| match k.as_str() {
            "text" => Some(clipboard::ClipboardKind::Text),
            "html" => Some(clipboard::ClipboardKind::Html),
            "link" => Some(clipboard::ClipboardKind::Link),
            "image" => Some(clipboard::ClipboardKind::Image),
            "files" => Some(clipboard::ClipboardKind::Files),
            _ => None,
        });
        let summaries = self
            .engine
            .clipboard_store
            .search(&query, kind_filter, pinned_only, limit as usize)
            .map_err(|e| BridgeError::Failure { detail: e })?;
        serde_json::to_string(&summaries).map_err(|e| BridgeError::Failure {
            detail: e.to_string(),
        })
    }
    pub fn clipboard_get(&self, id: String) -> Result<String, BridgeError> {
        let item = self
            .engine
            .clipboard_store
            .get_item(&id)
            .map_err(|e| BridgeError::Failure { detail: e })?
            .ok_or_else(|| BridgeError::Failure {
                detail: "clipboard item not found".into(),
            })?;
        serde_json::to_string(&item).map_err(|e| BridgeError::Failure {
            detail: e.to_string(),
        })
    }
    pub fn clipboard_poll_latest(&self) -> Option<String> {
        let item = self.engine.poll_latest_remote_clipboard()?;
        serde_json::to_string(&item).ok()
    }
    pub fn clipboard_wait_latest(&self, timeout_ms: u32) -> Option<BridgeClipboardItem> {
        let item = self.engine.wait_latest_remote_clipboard(timeout_ms)?;
        Some(item_to_bridge(item))
    }
}

impl Client {
    pub fn known_peer_addresses(&self) -> Vec<std::net::SocketAddr> {
        self.engine.known_peer_addresses()
    }
    pub fn broadcast_clipboard(
        &self,
        payload: clipboard::ClipboardPayload,
    ) -> Result<clipboard::ClipboardItem, String> {
        let _entered = self.runtime.enter();
        self.runtime
            .block_on(self.engine.broadcast_clipboard(payload))
    }
    pub fn clipboard_store(&self) -> Arc<clipboard::ClipboardStore> {
        self.engine.clipboard_store()
    }
    pub fn echo_detector(&self) -> Arc<std::sync::Mutex<clipboard::EchoDetector>> {
        self.engine.echo_detector()
    }
    pub fn on_clipboard(&self, callback: Arc<dyn Fn(clipboard::ClipboardItem) + Send + Sync>) {
        self.engine.on_clipboard(callback);
    }
}
