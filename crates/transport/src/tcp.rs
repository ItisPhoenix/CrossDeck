use crate::tls::{Policy, client_tls, server_tls};
use identity::DeviceIdentity;
use rustls::pki_types::ServerName;
use std::{
    collections::HashMap,
    io::{self, ErrorKind},
    net::SocketAddr,
    sync::{
        Arc, Mutex as StdMutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    sync::{Mutex, Semaphore, mpsc, oneshot, watch},
    time::{interval, timeout, timeout_at},
};
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

pub const PORT: u16 = 45455;
const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const MAX_FRAME: usize = MAX_PAYLOAD + 9;
const MAX_PENDING: usize = 8;
const HEARTBEAT: Duration = Duration::from_millis(250);
const IDLE_TIMEOUT: Duration = Duration::from_millis(1200);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);

const REQUEST: u8 = 1;
const RESPONSE: u8 = 2;
const PING: u8 = 3;
const PONG: u8 = 4;

type Pending = Arc<StdMutex<HashMap<u64, oneshot::Sender<Result<Vec<u8>, String>>>>>;

struct Frame {
    kind: u8,
    id: u64,
    bytes: Vec<u8>,
}
struct Outbound {
    frame: Frame,
    written: Option<oneshot::Sender<Result<(), String>>>,
}

#[derive(Clone)]
pub struct TcpConnection {
    inner: Arc<Inner>,
}

struct Inner {
    remote: SocketAddr,
    certificate: Vec<u8>,
    exporter: [u8; 32],
    commands: mpsc::Sender<Outbound>,
    requests: Mutex<mpsc::Receiver<TcpRequest>>,
    pending: Pending,
    slots: Arc<Semaphore>,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
    shutdown: watch::Sender<bool>,
}

pub struct TcpRequest {
    id: u64,
    pub bytes: Vec<u8>,
    commands: mpsc::Sender<Outbound>,
}

struct PendingGuard {
    id: u64,
    pending: Pending,
}

struct Runtime {
    pending: Pending,
    shutdown: watch::Receiver<bool>,
    closed: Arc<AtomicBool>,
}
impl Drop for PendingGuard {
    fn drop(&mut self) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(&self.id);
        }
    }
}

impl TcpConnection {
    pub async fn connect(
        address: SocketAddr,
        identity: &DeviceIdentity,
        policy: Arc<RwLock<Policy>>,
        expected: Option<String>,
    ) -> Result<Self, String> {
        let stream = timeout(HANDSHAKE_TIMEOUT, TcpStream::connect(address))
            .await
            .map_err(|_| "TCP connect timed out".to_string())?
            .map_err(|e| e.to_string())?;
        let remote = stream.peer_addr().map_err(|e| e.to_string())?;
        let config = client_tls(identity, policy, expected)?;
        let server_name = ServerName::IpAddress(address.ip().into());
        let stream = timeout(
            HANDSHAKE_TIMEOUT,
            TlsConnector::from(Arc::new(config)).connect(server_name, stream),
        )
        .await
        .map_err(|_| "TLS handshake timed out".to_string())?
        .map_err(|e| e.to_string())?;
        Self::from_stream(TlsStream::Client(stream), remote)
    }

    pub async fn accept(
        stream: TcpStream,
        identity: &DeviceIdentity,
        policy: Arc<RwLock<Policy>>,
    ) -> Result<Self, String> {
        let remote = stream.peer_addr().map_err(|e| e.to_string())?;
        let config = server_tls(identity, policy)?;
        let stream = timeout(
            HANDSHAKE_TIMEOUT,
            TlsAcceptor::from(Arc::new(config)).accept(stream),
        )
        .await
        .map_err(|_| "TLS handshake timed out".to_string())?
        .map_err(|e| e.to_string())?;
        Self::from_stream(TlsStream::Server(stream), remote)
    }

    fn from_stream(stream: TlsStream<TcpStream>, remote: SocketAddr) -> Result<Self, String> {
        let state = stream.get_ref().1;
        if state.alpn_protocol() != Some(b"crossdeck/1") {
            return Err("TCP TLS protocol negotiation failed".into());
        }
        let certificate = state
            .peer_certificates()
            .and_then(|certificates| certificates.first())
            .ok_or_else(|| "TLS peer certificate missing".to_string())?
            .as_ref()
            .to_vec();
        if certificate.is_empty() || certificate.len() > 8192 {
            return Err("invalid TLS peer certificate size".into());
        }
        let exporter = match &stream {
            TlsStream::Client(stream) => {
                let mut bytes = [0_u8; 32];
                stream
                    .get_ref()
                    .1
                    .export_keying_material(&mut bytes, b"EXPORTER-CrossDeck-pair-v1", Some(b""))
                    .map_err(|e| e.to_string())?;
                bytes
            }
            TlsStream::Server(stream) => {
                let mut bytes = [0_u8; 32];
                stream
                    .get_ref()
                    .1
                    .export_keying_material(&mut bytes, b"EXPORTER-CrossDeck-pair-v1", Some(b""))
                    .map_err(|e| e.to_string())?;
                bytes
            }
        };
        let (reader, writer) = tokio::io::split(stream);
        let (commands, command_rx) = mpsc::channel::<Outbound>(MAX_PENDING * 2);
        let (request_tx, request_rx) = mpsc::channel(MAX_PENDING);
        let (shutdown, shutdown_rx) = watch::channel(false);
        let pending = Arc::new(StdMutex::new(HashMap::new()));
        let actor_pending = pending.clone();
        let actor_commands = commands.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let actor_closed = closed.clone();
        tokio::spawn(run(
            reader,
            writer,
            command_rx,
            actor_commands,
            request_tx,
            Runtime {
                pending: actor_pending,
                shutdown: shutdown_rx,
                closed: actor_closed,
            },
        ));
        Ok(Self {
            inner: Arc::new(Inner {
                remote,
                certificate,
                exporter,
                commands,
                requests: Mutex::new(request_rx),
                pending,
                slots: Arc::new(Semaphore::new(MAX_PENDING)),
                next_id: AtomicU64::new(1),
                closed,
                shutdown,
            }),
        })
    }

    pub fn remote_address(&self) -> SocketAddr {
        self.inner.remote
    }
    pub fn stable_id(&self) -> usize {
        Arc::as_ptr(&self.inner) as usize
    }
    pub fn certificate(&self) -> Vec<u8> {
        self.inner.certificate.clone()
    }
    pub fn exporter(&self) -> [u8; 32] {
        self.inner.exporter
    }
    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    pub fn close(&self) {
        self.inner.closed.store(true, Ordering::Release);
        self.inner.shutdown.send_replace(true);
    }

    pub async fn request(&self, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        if bytes.len() > MAX_PAYLOAD {
            return Err("TCP request exceeds frame limit".into());
        }
        if self.is_closed() {
            return Err("TCP connection is closed".into());
        }
        let deadline = tokio::time::Instant::now() + REQUEST_TIMEOUT;
        let permit = timeout_at(deadline, self.inner.slots.clone().acquire_owned())
            .await
            .map_err(|_| "TCP request timed out waiting for capacity".to_string())?
            .map_err(|_| "TCP connection is closed".to_string())?;
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        if id == 0 {
            return Err("TCP request id exhausted".into());
        }
        let (tx, rx) = oneshot::channel();
        self.inner
            .pending
            .lock()
            .map_err(|_| "TCP pending request lock poisoned".to_string())?
            .insert(id, tx);
        let guard = PendingGuard {
            id,
            pending: self.inner.pending.clone(),
        };
        timeout_at(
            deadline,
            self.inner.commands.send(Outbound {
                frame: Frame {
                    kind: REQUEST,
                    id,
                    bytes,
                },
                written: None,
            }),
        )
        .await
        .map_err(|_| "TCP request timed out while sending".to_string())?
        .map_err(|_| "TCP connection is closed".to_string())?;
        let result = timeout_at(deadline, rx)
            .await
            .map_err(|_| "TCP request timed out".to_string())?
            .map_err(|_| "TCP connection closed before reply".to_string())?;
        drop(guard);
        drop(permit);
        result
    }

    pub async fn accept_request(&self) -> Result<TcpRequest, String> {
        self.inner
            .requests
            .lock()
            .await
            .recv()
            .await
            .ok_or_else(|| "TCP connection is closed".into())
    }
}

impl TcpRequest {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub async fn reply(self, bytes: Vec<u8>) -> Result<(), String> {
        if bytes.len() > MAX_PAYLOAD {
            return Err("TCP response exceeds 2048-byte frame limit".into());
        }
        let (written, sent) = oneshot::channel();
        self.commands
            .send(Outbound {
                frame: Frame {
                    kind: RESPONSE,
                    id: self.id,
                    bytes,
                },
                written: Some(written),
            })
            .await
            .map_err(|_| "TCP connection is closed".to_string())?;
        sent.await
            .map_err(|_| "TCP connection is closed".to_string())?
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.shutdown.send_replace(true);
    }
}

async fn run<R, W>(
    reader: R,
    mut writer: W,
    mut incoming: mpsc::Receiver<Outbound>,
    commands: mpsc::Sender<Outbound>,
    requests: mpsc::Sender<TcpRequest>,
    runtime: Runtime,
) where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let Runtime {
        pending,
        mut shutdown,
        closed,
    } = runtime;
    let (read_tx, mut read_rx) = mpsc::channel(8);
    let reader_task = tokio::spawn(async move {
        let mut reader = reader;
        loop {
            let result = read_frame(&mut reader).await;
            let failed = result.is_err();
            if read_tx
                .send(result.map_err(|error| error.to_string()))
                .await
                .is_err()
                || failed
            {
                break;
            }
        }
    });
    let mut heartbeat = interval(HEARTBEAT);
    let mut last_received = Instant::now();
    let mut ping_id = 1_u64;
    loop {
        tokio::select! {
            changed = shutdown.changed() => { if changed.is_err() || *shutdown.borrow() { break; } }
            command = incoming.recv() => {
                let Some(command) = command else { break };
                let result = timeout(HANDSHAKE_TIMEOUT, write_frame(&mut writer, command.frame)).await
                    .map_err(|_| "TCP write timed out".to_string()).and_then(|result| result.map_err(|error| error.to_string()));
                if let Some(written) = command.written { let _ = written.send(result.clone()); }
                if result.is_err() { break; }
            }
            frame = read_rx.recv() => {
                let Some(Ok(frame)) = frame else { break };
                last_received = Instant::now();
                match frame.kind {
                    REQUEST => {
                        let request = TcpRequest { id: frame.id, bytes: frame.bytes, commands: commands.clone() };
                        if requests.try_send(request).is_err() { break; }
                    }
                    RESPONSE => {
                        if let Ok(mut pending) = pending.lock()
                            && let Some(reply) = pending.remove(&frame.id)
                        {
                            let _ = reply.send(Ok(frame.bytes));
                        }
                    }
                    PING if frame.bytes.is_empty() => {
                        if !matches!(timeout(HANDSHAKE_TIMEOUT, write_frame(&mut writer, Frame { kind: PONG, id: frame.id, bytes: Vec::new() })).await, Ok(Ok(()))) { break; }
                    }
                    PONG if frame.bytes.is_empty() => {}
                    _ => break,
                }
            }
            _ = heartbeat.tick() => {
                if last_received.elapsed() > IDLE_TIMEOUT { break; }
                let id = ping_id;
                ping_id = ping_id.wrapping_add(1).max(1);
                if !matches!(timeout(HANDSHAKE_TIMEOUT, write_frame(&mut writer, Frame { kind: PING, id, bytes: Vec::new() })).await, Ok(Ok(()))) { break; }
            }
        }
    }
    reader_task.abort();
    closed.store(true, Ordering::Release);
    let _ = writer.shutdown().await;
    if let Ok(mut pending) = pending.lock() {
        for (_, reply) in pending.drain() {
            let _ = reply.send(Err("TCP connection is closed".into()));
        }
    }
}

async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Frame> {
    let length = reader.read_u32().await? as usize;
    if !(9..=MAX_FRAME).contains(&length) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid TCP frame length",
        ));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await?;
    let kind = body[0];
    if !matches!(kind, REQUEST | RESPONSE | PING | PONG) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid TCP frame type",
        ));
    }
    let id = u64::from_be_bytes(body[1..9].try_into().unwrap());
    if id == 0 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid TCP frame id",
        ));
    }
    if matches!(kind, PING | PONG) && length != 9 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid heartbeat frame",
        ));
    }
    Ok(Frame {
        kind,
        id,
        bytes: body[9..].to_vec(),
    })
}

async fn write_frame<W: AsyncWrite + Unpin>(writer: &mut W, frame: Frame) -> io::Result<()> {
    let length = 9 + frame.bytes.len();
    if length > MAX_FRAME {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "TCP frame too large",
        ));
    }
    writer.write_u32(length as u32).await?;
    writer.write_u8(frame.kind).await?;
    writer.write_u64(frame.id).await?;
    writer.write_all(&frame.bytes).await?;
    writer.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[tokio::test]
    async fn frame_parser_rejects_bad_lengths_and_types() {
        for length in [0_u32, 8, (MAX_FRAME + 1) as u32] {
            let (mut writer, mut reader) = duplex(32);
            writer.write_u32(length).await.unwrap();
            assert!(read_frame(&mut reader).await.is_err());
        }
        let (mut writer, mut reader) = duplex(32);
        writer.write_u32(9).await.unwrap();
        writer.write_u8(99).await.unwrap();
        writer.write_u64(1).await.unwrap();
        assert!(read_frame(&mut reader).await.is_err());
    }

    #[tokio::test]
    async fn mutually_authenticated_tcp_uses_same_exporter_and_request_reply() {
        let client_identity = identity::generate().unwrap();
        let server_identity = identity::generate().unwrap();
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server_policy = Arc::new(RwLock::new(Policy {
            trusted: [client_identity.device_id.clone()].into_iter().collect(),
            pairing_until: None,
        }));
        let client_identity_for_server = client_identity.clone();
        let server_identity_for_task = server_identity.clone();
        let server_policy_for_task = server_policy.clone();
        let server_task = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            TcpConnection::accept(stream, &server_identity_for_task, server_policy_for_task)
                .await
                .unwrap()
        });
        let client = TcpConnection::connect(
            address,
            &client_identity_for_server,
            Arc::new(RwLock::new(Policy::default())),
            Some(server_identity.device_id.clone()),
        )
        .await
        .unwrap();
        let server = server_task.await.unwrap();
        assert_eq!(client.exporter(), server.exporter());
        assert_eq!(client.certificate(), server_identity.cert_der);

        let response_task = tokio::spawn(async move {
            let request = server.accept_request().await.unwrap();
            assert_eq!(request.bytes(), b"hello");
            request.reply(b"world".to_vec()).await.unwrap();
            server
        });
        assert_eq!(client.request(b"hello".to_vec()).await.unwrap(), b"world");
        let server = response_task.await.unwrap();
        server.close();
        client.close();
    }
}
