//! The same bounded control channel over QUIC or mutually authenticated TCP/TLS.
use crate::TcpConnection;
#[derive(Clone)]
pub enum Channel {
    Quic(quinn::Connection),
    Tcp(TcpConnection),
}
pub enum Request {
    Quic {
        bytes: Vec<u8>,
        send: quinn::SendStream,
    },
    Tcp(crate::TcpRequest),
}
impl Request {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Quic { bytes, .. } => bytes,
            Self::Tcp(request) => request.bytes(),
        }
    }
    pub async fn reply(self, bytes: Vec<u8>) -> Result<(), String> {
        match self {
            Self::Quic { mut send, .. } => {
                send.write_all(&bytes).await.map_err(|e| e.to_string())?;
                send.finish().map_err(|e| e.to_string())
            }
            Self::Tcp(request) => request.reply(bytes).await,
        }
    }
}
impl Channel {
    pub fn remote_address(&self) -> std::net::SocketAddr {
        match self {
            Self::Quic(c) => c.remote_address(),
            Self::Tcp(c) => c.remote_address(),
        }
    }
    pub fn certificate(&self) -> Result<Vec<u8>, String> {
        match self {
            Self::Quic(c) => crate::peer_certificate(c),
            Self::Tcp(c) => Ok(c.certificate()),
        }
    }
    pub fn exporter(&self) -> Result<[u8; 32], String> {
        match self {
            Self::Quic(c) => {
                let mut bytes = [0; 32];
                c.export_keying_material(&mut bytes, b"EXPORTER-CrossDeck-pair-v1", b"")
                    .map_err(|_| "pairing exporter unavailable")?;
                Ok(bytes)
            }
            Self::Tcp(c) => Ok(c.exporter()),
        }
    }
    pub fn stable_id(&self) -> (u8, usize) {
        match self {
            Self::Quic(c) => (0, c.stable_id()),
            Self::Tcp(c) => (1, c.stable_id()),
        }
    }
    pub fn close_reason(&self) -> Option<String> {
        match self {
            Self::Quic(c) => c.close_reason().map(|e| e.to_string()),
            Self::Tcp(c) => {
                if c.is_closed() {
                    Some("TLS channel closed".into())
                } else {
                    None
                }
            }
        }
    }
    pub fn close(&self, code: quinn::VarInt, reason: &[u8]) {
        match self {
            Self::Quic(c) => c.close(code, reason),
            Self::Tcp(c) => c.close(),
        }
    }
    pub async fn request(&self, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        match self {
            Self::Quic(c) => {
                let (mut send, mut recv) = c.open_bi().await.map_err(|e| e.to_string())?;
                send.write_all(&bytes).await.map_err(|e| e.to_string())?;
                send.finish().map_err(|e| e.to_string())?;
                recv.read_to_end(16 * 1024 * 1024)
                    .await
                    .map_err(|e| e.to_string())
            }
            Self::Tcp(c) => c.request(bytes).await,
        }
    }
    pub async fn accept(&self) -> Result<Request, String> {
        match self
            .accept_timeout(std::time::Duration::from_secs(3600))
            .await?
        {
            Some(req) => Ok(req),
            None => Err("accept timed out".into()),
        }
    }
    pub async fn accept_timeout(
        &self,
        timeout: std::time::Duration,
    ) -> Result<Option<Request>, String> {
        match self {
            Self::Quic(c) => {
                let (send, mut recv) = match tokio::time::timeout(timeout, c.accept_bi()).await {
                    Ok(Ok(bi)) => bi,
                    Ok(Err(e)) => return Err(e.to_string()),
                    Err(_) => return Ok(None),
                };
                let bytes = match tokio::time::timeout(
                    std::time::Duration::from_secs(30),
                    recv.read_to_end(16 * 1024 * 1024),
                )
                .await
                {
                    Ok(Ok(b)) => b,
                    Ok(Err(e)) => return Err(e.to_string()),
                    Err(_) => return Err("frame read timed out".into()),
                };
                Ok(Some(Request::Quic { bytes, send }))
            }
            Self::Tcp(c) => match tokio::time::timeout(timeout, c.accept_request()).await {
                Ok(Ok(req)) => Ok(Some(Request::Tcp(req))),
                Ok(Err(e)) => Err(e),
                Err(_) => Ok(None),
            },
        }
    }
}
