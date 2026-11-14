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
}

impl Client {
    pub fn known_peer_addresses(&self) -> Vec<std::net::SocketAddr> {
        self.engine.known_peer_addresses()
    }
}
