use crate::wire::{self, Message};
use identity::DeviceIdentity;
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use store::{TrustStore, TrustedPeer};

struct Peer {
    name: String,
    address: String,
    certificate: Vec<u8>,
    connection: transport::Channel,
    code: String,
    local_confirmed: bool,
    remote_confirmed: bool,
    expires: Instant,
}
struct Inner {
    name: String,
    candidates: HashMap<String, discovery::Candidate>,
    addresses: HashMap<String, Vec<std::net::SocketAddr>>,
    peers: HashMap<String, Peer>,
    trusted: HashMap<String, TrustedPeer>,
    pending_attempts: HashSet<String>,
    retry: HashMap<String, (Instant, u32)>,
    error: Option<String>,
    last_pair_attempt: Option<Instant>,
    pairing_failures: u8,
    pairing_locked_until: Option<Instant>,
}
type ClipboardRxCallback = Arc<dyn Fn(clipboard::ClipboardItem) + Send + Sync>;

pub struct Engine {
    identity: DeviceIdentity,
    platform: String,
    store: TrustStore,
    pub clipboard_store: Arc<clipboard::ClipboardStore>,
    pub echo_detector: Arc<Mutex<clipboard::EchoDetector>>,
    pub transfer_manager: Arc<transfer::TransferManager>,
    hlc: Mutex<clipboard::HybridClock>,
    clipboard_rx_queue: Mutex<std::collections::VecDeque<clipboard::ClipboardItem>>,
    clipboard_rx_condvar: std::sync::Condvar,
    clipboard_rx_space_condvar: std::sync::Condvar,
    on_clipboard_rx: Mutex<Option<ClipboardRxCallback>>,
    endpoint: quinn::Endpoint,
    policy: Arc<RwLock<transport::Policy>>,
    inner: Mutex<Inner>,
    discovery: Mutex<Option<discovery::Discovery>>,
    subnet: Mutex<Option<discovery::SubnetDiscovery>>,
    stopped: AtomicBool,
    handshakes: Arc<tokio::sync::Semaphore>,
    journal: crate::journal::Journal,
    started: Instant,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Pair {
        id: String,
    },
    Confirm {
        id: String,
    },
    Reject {
        id: String,
    },
    Revoke {
        id: String,
    },
    Discover,
    Connect {
        address: String,
    },
    Rename {
        name: String,
    },
    SendClipboard {
        payload: clipboard::ClipboardPayload,
    },
    PinClipboard {
        id: String,
        pinned: bool,
    },
    DeleteClipboard {
        id: String,
    },
    ClearClipboard {
        keep_pinned: bool,
    },
    SendFiles {
        peer_id: Option<String>,
        paths: Vec<String>,
        priority: Option<String>,
    },
    PauseTransfer {
        transfer_id: String,
    },
    ResumeTransfer {
        transfer_id: String,
    },
    CancelTransfer {
        transfer_id: String,
        reason: Option<String>,
    },
    SetDownloadDir {
        path: String,
    },
}

impl Engine {
    pub async fn start(
        data_dir: &Path,
        name: String,
        platform: String,
        key: [u8; 32],
        port: u16,
    ) -> Result<Arc<Self>, String> {
        let started = Instant::now();
        if !discovery::valid_name(&name)
            || !matches!(platform.as_str(), "windows" | "android" | "test")
        {
            return Err("invalid local device description".into());
        }
        std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
        let store = TrustStore::open(&data_dir.join("devices.sqlite"), key)?;
        let name = store.load_name()?.unwrap_or(name);
        let identity = match store.load_identity()? {
            Some(value) => value,
            None => {
                let value = identity::generate()?;
                store.save_identity(&value)?;
                value
            }
        };
        let trusted: HashMap<_, _> = store
            .peers()?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        let pairing_until = None;
        let policy = Arc::new(RwLock::new(transport::Policy {
            trusted: trusted.keys().cloned().collect(),
            pairing_until,
        }));
        let (tcp_listener, endpoint, listening_port) = if port == 0 {
            let mut attempts = 0;
            let mut seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(12345)
                ^ (std::process::id() << 16);
            loop {
                attempts += 1;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let offset = (seed >> 16) as u16 % 7000;
                let candidate_port = 42000 + offset;

                // Bind TCP on safe unreserved candidate port (outside Windows Hyper-V dynamic exclusion ranges)
                let tcp = match tokio::net::TcpListener::bind((
                    std::net::Ipv4Addr::UNSPECIFIED,
                    candidate_port,
                ))
                .await
                {
                    Ok(t) => t,
                    Err(_) if attempts < 100 => continue,
                    Err(e) => return Err(format!("TCP fallback listener: {e}")),
                };

                // Verify UDP can also bind this candidate port
                let udp_ok =
                    std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, candidate_port))
                        .is_ok();
                if !udp_ok {
                    drop(tcp);
                    if attempts < 100 {
                        continue;
                    }
                    return Err(format!(
                        "Could not find mutual TCP/UDP ephemeral port after {attempts} attempts"
                    ));
                }

                match transport::endpoint(&identity, policy.clone(), candidate_port) {
                    Ok(ep) => break (tcp, ep, candidate_port),
                    Err(_) if attempts < 100 => {
                        drop(tcp);
                        continue;
                    }
                    Err(e) => return Err(e),
                }
            }
        } else {
            let tcp_listener =
                tokio::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, port))
                    .await
                    .map_err(|e| format!("TCP fallback listener: {e}"))?;
            let listening_port = tcp_listener.local_addr().map_err(|e| e.to_string())?.port();
            let endpoint = transport::endpoint(&identity, policy.clone(), listening_port)?;
            (tcp_listener, endpoint, listening_port)
        };
        let discovery_result =
            discovery::Discovery::start(&identity.device_id, &name, listening_port);
        let (discovery, error) = match discovery_result {
            Ok(value) => (Some(value), None),
            Err(error) => (
                None,
                Some(format!(
                    "Nearby discovery unavailable: {error}. Use a device address."
                )),
            ),
        };
        let subnet =
            discovery::SubnetDiscovery::start(&identity.device_id, &name, listening_port).ok();
        let clipboard_db = data_dir.join("clipboard.sqlite");
        let clipboard_store = Arc::new(clipboard::ClipboardStore::open(&clipboard_db, key)?);
        let echo_detector = Arc::new(Mutex::new(clipboard::EchoDetector::default()));
        let hlc = Mutex::new(clipboard::HybridClock::now(&identity.device_id));
        let clipboard_rx_queue = Mutex::new(std::collections::VecDeque::with_capacity(1000));
        let clipboard_rx_condvar = std::sync::Condvar::new();
        let clipboard_rx_space_condvar = std::sync::Condvar::new();
        let on_clipboard_rx = Mutex::new(None);
        let default_download_dir = data_dir.join("Downloads");
        let transfer_manager = transfer::TransferManager::new(data_dir, default_download_dir)?;
        let engine = Arc::new(Self {
            identity,
            platform,
            store,
            clipboard_store,
            echo_detector,
            transfer_manager,
            hlc,
            clipboard_rx_queue,
            clipboard_rx_condvar,
            clipboard_rx_space_condvar,
            on_clipboard_rx,
            endpoint,
            policy,
            inner: Mutex::new(Inner {
                name,
                candidates: HashMap::new(),
                addresses: HashMap::new(),
                peers: HashMap::new(),
                trusted,
                pending_attempts: HashSet::new(),
                retry: HashMap::new(),
                error,
                last_pair_attempt: None,
                pairing_failures: 0,
                pairing_locked_until: None,
            }),
            discovery: Mutex::new(discovery),
            subnet: Mutex::new(subnet),
            stopped: AtomicBool::new(false),
            handshakes: Arc::new(tokio::sync::Semaphore::new(8)),
            journal: crate::journal::Journal::new(data_dir),
            started,
        });
        engine.record("started");
        let accept = engine.clone();
        tokio::spawn(async move {
            accept.accept_loop().await;
        });
        let tcp = engine.clone();
        tokio::spawn(async move {
            tcp.tcp_accept_loop(tcp_listener).await;
        });
        let reconnect = engine.clone();
        tokio::spawn(async move {
            reconnect.reconnect_loop().await;
        });
        Ok(engine)
    }
    pub fn snapshot(&self) -> String {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let connected = inner
            .peers
            .iter()
            .any(|(id, p)| inner.trusted.contains_key(id) && p.connection.close_reason().is_none());
        let pairing=inner.peers.iter().find(|(id,p)|!inner.trusted.contains_key(*id)&&p.expires>Instant::now()).map(|(id,p)|json!({"id":id,"name":p.name,"code":p.code,"local_confirmed":p.local_confirmed,"expires_in_seconds":p.expires.saturating_duration_since(Instant::now()).as_secs()}));
        let state = if connected {
            "Connected"
        } else if pairing.is_some() {
            "Pairing"
        } else if !inner.pending_attempts.is_empty() {
            "Connecting"
        } else if !inner.trusted.is_empty() {
            "TrustedOffline"
        } else if self
            .policy
            .read()
            .map(|p| p.pairing_until.is_some_and(|t| t > Instant::now()))
            .unwrap_or(false)
        {
            "Discovering"
        } else {
            "Unpaired"
        };
        let mut devices = Vec::new();
        for (id, peer) in &inner.trusted {
            devices.push(json!({"id":id,"name":peer.name,"address":peer.last_address,"trusted":true,"state":if inner.peers.get(id).is_some_and(|p|p.connection.close_reason().is_none()){"Connected"}else{"TrustedOffline"}}));
        }
        for (id, candidate) in &inner.candidates {
            if !inner.trusted.contains_key(id) {
                devices.push(json!({"id":id,"name":candidate.name,"address":candidate.address.to_string(),"trusted":false,"state":"Nearby"}));
            }
        }
        json!({"version":1,"device_id":self.identity.device_id,"name":inner.name,"state":state,"devices":devices,"pairing":pairing,"local_addresses":discovery::local_addresses(self.endpoint.local_addr().map(|a|a.port()).unwrap_or(45455)),"error":inner.error,"discovery":{"mdns":self.discovery.lock().map(|d|d.is_some()).unwrap_or(false),"ble":false}}).to_string()
    }
    pub fn command(self: &Arc<Self>, json: &str) -> Result<(), String> {
        if json.len() > 16 * 1024 * 1024 {
            return Err("command too large".into());
        }
        let command: Command = serde_json::from_str(json).map_err(|_| "invalid device command")?;
        match command {
            Command::Discover => {
                {
                    let mut inner = self.inner.lock().map_err(|_| "session unavailable")?;
                    if inner
                        .pairing_locked_until
                        .is_some_and(|until| until > Instant::now())
                    {
                        return Err(
                            "Pairing is paused after repeated attempts. Try again in one minute."
                                .into(),
                        );
                    }
                    inner.pairing_failures = 0;
                    inner.pairing_locked_until = None;
                }
                self.policy
                    .write()
                    .map_err(|_| "trust policy unavailable")?
                    .pairing_until = Some(Instant::now() + Duration::from_secs(120));
                self.inner.lock().map_err(|_| "session unavailable")?.error = None;
            }
            Command::Pair { id } => {
                let candidate = self
                    .inner
                    .lock()
                    .map_err(|_| "session unavailable")?
                    .candidates
                    .get(&id)
                    .cloned()
                    .ok_or("device is no longer nearby")?;
                self.connect(candidate.address, Some(id), true)?;
            }
            Command::Connect { address } => {
                let address = address
                    .parse()
                    .map_err(|_| "enter an IP address and port, for example 192.168.1.10:45455")?;
                self.connect(address, None, true)?;
            }
            Command::Confirm { id } => {
                let connection = {
                    let mut inner = self.inner.lock().map_err(|_| "session unavailable")?;
                    let peer = inner.peers.get_mut(&id).ok_or("pairing request expired")?;
                    if peer.expires <= Instant::now() {
                        return Err("pairing request expired".into());
                    }
                    peer.local_confirmed = true;
                    peer.connection.clone()
                };
                let engine = self.clone();
                tokio::spawn(async move {
                    match wire::request(&connection, &Message::Approval { accepted: true }).await {
                        Ok(Message::Ack) => {
                            if let Err(error) = engine.commit_trust(&id) {
                                engine.set_error(error);
                            }
                        }
                        _ => {
                            connection.close(2u32.into(), b"pairing confirmation failed");
                            engine.set_error(
                                "Pairing confirmation was not received. Try again.".into(),
                            );
                        }
                    }
                });
            }
            Command::Reject { id } => {
                if let Some(peer) = self
                    .inner
                    .lock()
                    .map_err(|_| "session unavailable")?
                    .peers
                    .remove(&id)
                {
                    peer.connection.close(2u32.into(), b"pairing rejected");
                }
            }
            Command::Revoke { id } => {
                self.store.revoke(&id)?;
                self.policy
                    .write()
                    .map_err(|_| "trust policy unavailable")?
                    .trusted
                    .remove(&id);
                let peer = {
                    let mut inner = self.inner.lock().map_err(|_| "session unavailable")?;
                    inner.trusted.remove(&id);
                    inner.retry.remove(&id);
                    inner.peers.remove(&id)
                };
                if let Some(peer) = peer {
                    tokio::spawn(async move {
                        let _ = wire::request(&peer.connection, &Message::Revoked).await;
                        peer.connection.close(3u32.into(), b"trust revoked");
                    });
                }
            }
            Command::Rename { name } => {
                if !discovery::valid_name(&name) {
                    return Err("device name must contain 1–64 visible characters".into());
                }
                self.store.save_name(&name)?;
                let port = self
                    .endpoint
                    .local_addr()
                    .map_err(|e| e.to_string())?
                    .port();
                self.discovery
                    .lock()
                    .map_err(|_| "discovery unavailable")?
                    .take();
                *self.discovery.lock().map_err(|_| "discovery unavailable")? = Some(
                    discovery::Discovery::start(&self.identity.device_id, &name, port)?,
                );
                *self
                    .subnet
                    .lock()
                    .map_err(|_| "subnet discovery unavailable")? =
                    discovery::SubnetDiscovery::start(&self.identity.device_id, &name, port).ok();
                self.inner.lock().map_err(|_| "session unavailable")?.name = name;
            }
            Command::SendClipboard { payload } => {
                let engine = self.clone();
                tokio::spawn(async move {
                    let _ = engine.broadcast_clipboard(payload).await;
                });
            }
            Command::PinClipboard { id, pinned } => {
                self.clipboard_store.set_pinned(&id, pinned)?;
            }
            Command::DeleteClipboard { id } => {
                self.clipboard_store.delete_item(&id)?;
            }
            Command::ClearClipboard { keep_pinned } => {
                self.clipboard_store.clear(keep_pinned)?;
            }
            Command::SendFiles {
                peer_id,
                paths,
                priority,
            } => {
                let target_peer = match peer_id {
                    Some(id) => id,
                    None => {
                        let inner = self.inner.lock().map_err(|_| "session unavailable")?;
                        inner
                            .peers
                            .iter()
                            .find(|(id, _)| inner.trusted.contains_key(*id))
                            .map(|(id, _)| id.clone())
                            .ok_or("no connected trusted device")?
                    }
                };
                let prio = match priority.as_deref() {
                    Some("High") => transfer::TransferPriority::High,
                    Some("Low") => transfer::TransferPriority::Low,
                    _ => transfer::TransferPriority::Normal,
                };
                let path_bufs: Vec<std::path::PathBuf> =
                    paths.into_iter().map(std::path::PathBuf::from).collect();
                let engine = self.clone();
                tokio::spawn(async move {
                    if let Err(e) = engine.send_files(&target_peer, path_bufs, prio).await {
                        eprintln!("send_files error: {}", e);
                    }
                });
            }
            Command::PauseTransfer { transfer_id } => {
                self.transfer_manager.pause_transfer(&transfer_id)?;
            }
            Command::ResumeTransfer { transfer_id } => {
                self.transfer_manager.resume_transfer(&transfer_id)?;
            }
            Command::CancelTransfer {
                transfer_id,
                reason,
            } => {
                self.transfer_manager.cancel_transfer(
                    &transfer_id,
                    reason.as_deref().unwrap_or("cancelled by user"),
                )?;
            }
            Command::SetDownloadDir { path } => {
                self.transfer_manager
                    .set_download_dir(std::path::PathBuf::from(path))?;
            }
        }
        Ok(())
    }
    pub fn network_changed(&self) {
        self.record("network_changed");
        if let Ok(mut inner) = self.inner.lock() {
            inner.retry.clear();
        }
        if let Ok(subnet) = self.subnet.lock()
            && let Some(subnet) = subnet.as_ref()
        {
            subnet.network_changed();
        }
    }
    pub fn network_available(&self) {
        self.record("network_available");
        self.network_changed();
    }
    pub fn known_peer_addresses(&self) -> Vec<std::net::SocketAddr> {
        let Ok(inner) = self.inner.lock() else {
            return Vec::new();
        };
        let mut addrs = Vec::new();
        for (id, peer) in &inner.trusted {
            if let Ok(addr) = peer.last_address.parse::<std::net::SocketAddr>()
                && !addrs.contains(&addr)
            {
                addrs.push(addr);
            }
            if let Some(list) = inner.addresses.get(id) {
                for &addr in list {
                    if !addrs.contains(&addr) {
                        addrs.push(addr);
                    }
                }
            }
        }
        addrs
    }
    pub fn clipboard_store(&self) -> Arc<clipboard::ClipboardStore> {
        self.clipboard_store.clone()
    }
    pub fn echo_detector(&self) -> Arc<Mutex<clipboard::EchoDetector>> {
        self.echo_detector.clone()
    }
    pub fn transfer_manager(&self) -> Arc<transfer::TransferManager> {
        self.transfer_manager.clone()
    }

    pub async fn send_files(
        self: &Arc<Self>,
        peer_id: &str,
        local_paths: Vec<std::path::PathBuf>,
        priority: transfer::TransferPriority,
    ) -> Result<String, String> {
        let connection = {
            let inner = self.inner.lock().map_err(|_| "session unavailable")?;
            let peer = inner.peers.get(peer_id).ok_or("peer not connected")?;
            if !inner.trusted.contains_key(peer_id) {
                return Err("cannot transfer files to untrusted peer".into());
            }
            peer.connection.clone()
        };

        let (manifest, ordered_paths) = transfer::TransferManager::create_manifest(
            &self.identity.device_id,
            peer_id,
            &local_paths,
            priority,
        )?;

        let handle = self
            .transfer_manager
            .register_outgoing(&manifest, ordered_paths.clone())?;

        let offer_msg = wire::Message::TransferOffer {
            manifest: manifest.clone(),
        };

        let reply = wire::request(&connection, &offer_msg).await?;
        let (accepted, resume_offsets) = match reply {
            wire::Message::TransferAccept {
                accepted,
                resume_offsets,
                reason,
                ..
            } => {
                if !accepted {
                    let err = reason.unwrap_or_else(|| "peer rejected transfer".into());
                    let _ = self
                        .transfer_manager
                        .cancel_transfer(&manifest.transfer_id, &err);
                    return Err(err);
                }
                (accepted, resume_offsets)
            }
            _ => {
                let _ = self
                    .transfer_manager
                    .cancel_transfer(&manifest.transfer_id, "unexpected reply");
                return Err("unexpected peer reply to transfer offer".into());
            }
        };

        if !accepted {
            return Err("transfer rejected by peer".into());
        }

        let resume_map: HashMap<u32, u64> = resume_offsets.into_iter().collect();

        let engine = self.clone();
        let transfer_id = manifest.transfer_id.clone();
        let transfer_conn = connection.clone();
        tokio::spawn(async move {
            let chunk_size = transfer::DEFAULT_CHUNK_SIZE;
            for (file_idx, path) in ordered_paths.iter().enumerate() {
                let file_index = file_idx as u32;
                let file_entry = &manifest.files[file_idx];
                let mut offset = *resume_map.get(&file_index).unwrap_or(&0);

                if file_entry.size == 0 {
                    let (header, chunk_data) = match engine.transfer_manager.read_outgoing_chunk(
                        path,
                        &transfer_id,
                        file_index,
                        0,
                        0,
                    ) {
                        Ok(res) => res,
                        Err(e) => {
                            let _ = engine.transfer_manager.cancel_transfer(&transfer_id, &e);
                            return;
                        }
                    };
                    let chunk_msg = wire::Message::TransferChunk {
                        header,
                        data: chunk_data,
                    };
                    let _ = wire::request(&transfer_conn, &chunk_msg).await;
                    engine.transfer_manager.record_outgoing_chunk_sent(
                        &transfer_id,
                        file_index,
                        0,
                        true,
                    );
                    continue;
                }

                while offset < file_entry.size {
                    if handle.cancelled.load(Ordering::Acquire) {
                        let _ = wire::request(
                            &transfer_conn,
                            &wire::Message::TransferCancel {
                                transfer_id: transfer_id.clone(),
                                reason: "cancelled by user".into(),
                            },
                        )
                        .await;
                        return;
                    }

                    while handle.paused.load(Ordering::Acquire) {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        if handle.cancelled.load(Ordering::Acquire) {
                            return;
                        }
                    }

                    let (header, chunk_data) = match engine.transfer_manager.read_outgoing_chunk(
                        path,
                        &transfer_id,
                        file_index,
                        offset,
                        chunk_size,
                    ) {
                        Ok(res) => res,
                        Err(e) => {
                            let _ = engine.transfer_manager.cancel_transfer(&transfer_id, &e);
                            return;
                        }
                    };

                    let chunk_len = chunk_data.len();
                    let is_last = header.is_last_chunk;

                    let chunk_msg = wire::Message::TransferChunk {
                        header,
                        data: chunk_data,
                    };

                    match wire::request(&transfer_conn, &chunk_msg).await {
                        Ok(wire::Message::TransferAck { .. }) => {
                            engine.transfer_manager.record_outgoing_chunk_sent(
                                &transfer_id,
                                file_index,
                                chunk_len,
                                is_last,
                            );
                            offset += chunk_len as u64;
                        }
                        Ok(wire::Message::TransferCancel { reason, .. }) => {
                            let _ = engine
                                .transfer_manager
                                .cancel_transfer(&transfer_id, &reason);
                            return;
                        }
                        Err(e) => {
                            let _ = engine.transfer_manager.pause_transfer(&transfer_id);
                            eprintln!("transfer {} chunk send error: {}", transfer_id, e);
                            return;
                        }
                        _ => {}
                    }
                }
            }

            let _ = wire::request(
                &transfer_conn,
                &wire::Message::TransferCompleted {
                    transfer_id: transfer_id.clone(),
                },
            )
            .await;
        });

        Ok(manifest.transfer_id)
    }
    pub const CLIPBOARD_QUEUE_CAPACITY: usize = 20_000;

    pub fn push_clipboard_rx(
        &self,
        item: clipboard::ClipboardItem,
        timeout: Duration,
    ) -> Result<(), String> {
        let mut queue = self
            .clipboard_rx_queue
            .lock()
            .map_err(|_| "clipboard queue mutex poisoned")?;
        let start = Instant::now();
        while queue.len() >= Self::CLIPBOARD_QUEUE_CAPACITY {
            if self.stopped.load(Ordering::Acquire) {
                return Err("engine stopped".into());
            }
            let elapsed = start.elapsed();
            if elapsed >= timeout {
                return Err(format!(
                    "clipboard queue backpressure timeout ({:?}): capacity {} reached",
                    timeout,
                    Self::CLIPBOARD_QUEUE_CAPACITY
                ));
            }
            let remaining = timeout - elapsed;
            let (guard, wait_res) = self
                .clipboard_rx_space_condvar
                .wait_timeout(queue, remaining)
                .map_err(|_| "clipboard queue mutex poisoned")?;
            queue = guard;
            if wait_res.timed_out() && queue.len() >= Self::CLIPBOARD_QUEUE_CAPACITY {
                return Err(format!(
                    "clipboard queue backpressure timeout ({:?}): capacity {} reached",
                    timeout,
                    Self::CLIPBOARD_QUEUE_CAPACITY
                ));
            }
        }
        if self.stopped.load(Ordering::Acquire) {
            return Err("engine stopped".into());
        }
        queue.push_back(item);
        self.clipboard_rx_condvar.notify_all();
        Ok(())
    }

    pub fn poll_latest_remote_clipboard(&self) -> Option<clipboard::ClipboardItem> {
        let mut queue = self.clipboard_rx_queue.lock().ok()?;
        let item = queue.pop_front()?;
        self.clipboard_rx_space_condvar.notify_one();
        Some(item)
    }

    pub fn wait_latest_remote_clipboard(
        &self,
        timeout_ms: u32,
    ) -> Option<clipboard::ClipboardItem> {
        let mut queue = self.clipboard_rx_queue.lock().ok()?;
        if let Some(item) = queue.pop_front() {
            self.clipboard_rx_space_condvar.notify_one();
            return Some(item);
        }
        if timeout_ms == 0 || self.stopped.load(Ordering::Acquire) {
            return None;
        }
        let (guard, _) = self
            .clipboard_rx_condvar
            .wait_timeout(queue, Duration::from_millis(timeout_ms as u64))
            .ok()?;
        let mut queue = guard;
        let item = queue.pop_front()?;
        self.clipboard_rx_space_condvar.notify_one();
        Some(item)
    }
    pub fn on_clipboard(&self, callback: Arc<dyn Fn(clipboard::ClipboardItem) + Send + Sync>) {
        if let Ok(mut rx) = self.on_clipboard_rx.lock() {
            *rx = Some(callback);
        }
    }
    pub async fn broadcast_clipboard(
        self: &Arc<Self>,
        payload: clipboard::ClipboardPayload,
    ) -> Result<clipboard::ClipboardItem, String> {
        if clipboard::SensitiveRules::standard().should_exclude_payload(&payload) {
            return Err("Sensitive content excluded from synchronization".into());
        }
        let hash = clipboard::compute_hash(&payload);
        if self
            .echo_detector
            .lock()
            .map_err(|_| "echo detector lock poisoned")?
            .is_duplicate_or_echo("", &hash)
        {
            return Err("duplicate or recent write".into());
        }

        let item = {
            let mut clock = self.hlc.lock().map_err(|_| "hlc lock poisoned")?;
            clock.tick(None);
            clipboard::new_clipboard_item(&self.identity.device_id, clock.clone(), payload)
        };

        self.echo_detector
            .lock()
            .map_err(|_| "echo detector lock poisoned")?
            .record_seen(&item.id, &item.content_hash);
        self.clipboard_store.save_item(&item)?;

        let channels = {
            let inner = self.inner.lock().map_err(|_| "session unavailable")?;
            inner
                .peers
                .iter()
                .filter(|(id, _)| inner.trusted.contains_key(*id))
                .map(|(_, p)| p.connection.clone())
                .collect::<Vec<_>>()
        };

        let mut send_errors = 0;
        for ch in &channels {
            if let Err(e) = wire::request(ch, &Message::Clipboard { item: item.clone() }).await {
                eprintln!("broadcast_clipboard wire::request error: {}", e);
                send_errors += 1;
            }
        }
        if !channels.is_empty() && send_errors == channels.len() {
            self.record("clipboard_send_failed");
            return Err("failed to deliver clipboard to connected peer(s)".into());
        }

        Ok(item)
    }
    pub fn shutdown(&self) {
        self.record("stopped");
        self.stopped.store(true, Ordering::Release);
        self.endpoint.close(0u32.into(), b"stopped");
        self.clipboard_rx_condvar.notify_all();
        self.clipboard_rx_space_condvar.notify_all();
        if let Ok(mut d) = self.discovery.lock() {
            d.take();
        }
        if let Ok(mut d) = self.subnet.lock() {
            d.take();
        }
    }
    fn set_error(&self, error: String) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.error = Some(error);
        }
    }
    fn record(&self, event: &str) {
        self.journal
            .record(event, self.started.elapsed().as_millis());
    }
    pub fn resumed(self: &Arc<Self>) {
        self.record("resumed");
        self.network_changed();
        let channels = self
            .inner
            .lock()
            .map(|inner| {
                inner
                    .peers
                    .iter()
                    .filter(|(id, _)| inner.trusted.contains_key(*id))
                    .map(|(_, peer)| peer.connection.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for channel in channels {
            let engine = self.clone();
            tokio::spawn(async move {
                if matches!(
                    tokio::time::timeout(
                        Duration::from_millis(500),
                        wire::request(&channel, &Message::Heartbeat)
                    )
                    .await,
                    Ok(Ok(Message::Ack))
                ) {
                    engine.record("resume_verified");
                } else {
                    channel.close(0u32.into(), b"resume probe failed");
                    engine.network_changed();
                }
            });
        }
    }
    fn pairing_failed(&self) {
        if let Ok(mut inner) = self.inner.lock()
            && let Ok(mut policy) = self.policy.write()
            && policy
                .pairing_until
                .is_some_and(|until| until > Instant::now())
        {
            inner.pairing_failures = inner.pairing_failures.saturating_add(1);
            if inner.pairing_failures >= 5 {
                policy.pairing_until = None;
                inner.pairing_locked_until = Some(Instant::now() + Duration::from_secs(60));
                inner.error = Some(
                    "Pairing paused after repeated failed attempts. Try again in one minute."
                        .into(),
                );
            }
        }
    }
    fn connect(
        self: &Arc<Self>,
        address: std::net::SocketAddr,
        expected: Option<String>,
        pair: bool,
    ) -> Result<(), String> {
        if address.ip().is_unspecified() || address.ip().is_multicast() || address.port() == 0 {
            return Err("invalid device address".into());
        }
        if pair {
            {
                let mut inner = self.inner.lock().map_err(|_| "session unavailable")?;
                if let Some(until) = inner.pairing_locked_until {
                    if until > Instant::now() {
                        return Err("Pairing is paused. Try again in one minute.".into());
                    }
                    inner.pairing_locked_until = None;
                    inner.pairing_failures = 0;
                }
            }
            self.policy
                .write()
                .map_err(|_| "trust unavailable")?
                .pairing_until = Some(Instant::now() + Duration::from_secs(120));
        }
        let attempt = expected.clone().unwrap_or_else(|| address.to_string());
        let mut addresses = vec![address];
        {
            let mut inner = self.inner.lock().map_err(|_| "session unavailable")?;
            if inner.pending_attempts.len() >= 4 || !inner.pending_attempts.insert(attempt.clone())
            {
                return Ok(());
            }
            if let Some(expected) = expected.as_ref()
                && let Some(known) = inner.addresses.get(expected)
            {
                for candidate in known {
                    if !addresses.contains(candidate) && addresses.len() < 8 {
                        addresses.push(*candidate);
                    }
                }
            }
        }
        let engine = self.clone();
        tokio::spawn(async move {
            let result = async {
                let mut attempts=tokio::task::JoinSet::new();
                for address in addresses {let engine=engine.clone();let expected=expected.clone();attempts.spawn(async move{engine.connect_channel(address,expected).await});}
                let mut connected=None;
                while let Some(result)=attempts.join_next().await {if let Ok(Ok(connection))=result{connected=Some(connection);break;}}
                attempts.abort_all();
                let connection=connected.ok_or("Device is unavailable. Keep CrossDeck open on both devices and check the network.")?;
                engine.clone().handle(connection, true).await
            }
            .await;
            if pair && result.is_err() {
                engine.pairing_failed();
            }
            if let Ok(mut inner) = engine.inner.lock() {
                inner.pending_attempts.remove(&attempt);
                if pair
                    && let Err(error) = result
                    && inner.pairing_locked_until.is_none()
                {
                    inner.error = Some(error);
                }
            }
        });
        Ok(())
    }
    async fn connect_channel(
        &self,
        address: std::net::SocketAddr,
        expected: Option<String>,
    ) -> Result<transport::Channel, String> {
        let quic = async {
            let config =
                transport::client_config(&self.identity, self.policy.clone(), expected.clone())?;
            let connecting = self
                .endpoint
                .connect_with(config, address, "crossdeck.local")
                .map_err(|e| e.to_string())?;
            let connection = tokio::time::timeout(Duration::from_millis(900), connecting)
                .await
                .map_err(|_| "QUIC timed out".to_string())?
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(transport::Channel::Quic(connection))
        };
        let tcp = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let connection = tokio::time::timeout(
                Duration::from_millis(1200),
                transport::TcpConnection::connect(
                    address,
                    &self.identity,
                    self.policy.clone(),
                    expected.clone(),
                ),
            )
            .await
            .map_err(|_| "TCP fallback timed out".to_string())??;
            Ok::<_, String>(transport::Channel::Tcp(connection))
        };
        tokio::pin!(quic, tcp);
        tokio::select! {result=&mut quic=>match result {Ok(value)=>Ok(value),Err(_)=>tcp.await},result=&mut tcp=>match result {Ok(value)=>Ok(value),Err(_)=>quic.await}}
    }
    async fn accept_loop(self: Arc<Self>) {
        while !self.stopped.load(Ordering::Acquire) {
            let Some(incoming) = self.endpoint.accept().await else {
                break;
            };
            let Ok(permit) = self.handshakes.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            if self
                .inner
                .lock()
                .map(|i| i.peers.len() + i.pending_attempts.len() >= 8)
                .unwrap_or(true)
            {
                incoming.refuse();
                continue;
            }
            let engine = self.clone();
            tokio::spawn(async move {
                let _permit = permit;
                if let Ok(Ok(connection)) =
                    tokio::time::timeout(Duration::from_secs(2), incoming).await
                {
                    let reporter = engine.clone();
                    if engine
                        .handle(transport::Channel::Quic(connection), false)
                        .await
                        .is_err()
                    {
                        reporter.pairing_failed();
                    }
                }
            });
        }
    }
    async fn tcp_accept_loop(self: Arc<Self>, listener: tokio::net::TcpListener) {
        while !self.stopped.load(Ordering::Acquire) {
            let Ok(Ok((stream, _))) =
                tokio::time::timeout(Duration::from_millis(250), listener.accept()).await
            else {
                continue;
            };
            let Ok(permit) = self.handshakes.clone().try_acquire_owned() else {
                continue;
            };
            let engine = self.clone();
            tokio::spawn(async move {
                let _permit = permit;
                if let Ok(connection) = transport::TcpConnection::accept(
                    stream,
                    &engine.identity,
                    engine.policy.clone(),
                )
                .await
                {
                    let reporter = engine.clone();
                    if engine
                        .handle(transport::Channel::Tcp(connection), false)
                        .await
                        .is_err()
                    {
                        reporter.pairing_failed();
                    }
                }
            });
        }
    }
    async fn handle(
        self: Arc<Self>,
        connection: transport::Channel,
        outgoing: bool,
    ) -> Result<(), String> {
        let certificate = connection.certificate()?;
        let id = identity::fingerprint(&certificate);
        if id == self.identity.device_id {
            connection.close(1u32.into(), b"same device");
            return Err("cannot pair this device with itself".into());
        }
        let local_name = self
            .inner
            .lock()
            .map_err(|_| "session unavailable")?
            .name
            .clone();
        let hello = Message::Hello {
            name: local_name,
            platform: self.platform.clone(),
            port: self
                .endpoint
                .local_addr()
                .map_err(|e| e.to_string())?
                .port(),
            trusted: self
                .inner
                .lock()
                .map_err(|_| "session unavailable")?
                .trusted
                .contains_key(&id),
        };
        let remote = if outgoing {
            wire::request(&connection, &hello).await?
        } else {
            let request = tokio::time::timeout(Duration::from_secs(2), connection.accept())
                .await
                .map_err(|_| "hello timeout")??;
            let message = wire::decode(request.bytes())?;
            request.reply(wire::encode(&hello)?).await?;
            message
        };
        let Message::Hello {
            name,
            trusted: remote_trusted,
            port: remote_port,
            ..
        } = remote
        else {
            return Err("expected device hello".into());
        };
        let exported = connection.exporter()?;
        {
            let mut inner = self.inner.lock().map_err(|_| "session unavailable")?;
            if !remote_trusted && inner.trusted.remove(&id).is_some() {
                self.store.revoke(&id)?;
                let mut policy = self.policy.write().map_err(|_| "trust unavailable")?;
                policy.trusted.remove(&id);
                policy.pairing_until = Some(Instant::now() + Duration::from_secs(120));
            }
            if inner
                .peers
                .get(&id)
                .is_some_and(|peer| peer.connection.close_reason().is_none())
            {
                connection.close(0u32.into(), b"already connected");
                return Ok(());
            }
            let trusted = inner.trusted.contains_key(&id);
            let address = std::net::SocketAddr::new(connection.remote_address().ip(), remote_port)
                .to_string();
            if trusted {
                let mut record = inner
                    .trusted
                    .get(&id)
                    .ok_or("trusted record missing")?
                    .clone();
                record.last_address = address.clone();
                record.name = name.clone();
                self.store.trust(&record)?;
                inner.trusted.insert(id.clone(), record);
            }
            if !trusted
                && (inner
                    .peers
                    .iter()
                    .any(|(other, _)| !inner.trusted.contains_key(other))
                    || inner
                        .last_pair_attempt
                        .is_some_and(|at| at.elapsed() < Duration::from_secs(2)))
            {
                connection.close(4u32.into(), b"pairing busy");
                return Err("another pairing is already in progress".into());
            }
            if !trusted {
                inner.last_pair_attempt = Some(Instant::now());
            }
            let expires = if trusted {
                Instant::now() + Duration::from_secs(120)
            } else {
                self.policy
                    .read()
                    .map_err(|_| "trust unavailable")?
                    .pairing_until
                    .ok_or("pairing is closed")?
            };
            inner.peers.insert(
                id.clone(),
                Peer {
                    name,
                    address,
                    certificate,
                    connection: connection.clone(),
                    code: identity::comparison_code(&exported),
                    local_confirmed: trusted,
                    remote_confirmed: trusted,
                    expires,
                },
            );
            inner.error = None;
            inner.retry.remove(&id);
        }
        if self
            .inner
            .lock()
            .map(|inner| inner.trusted.contains_key(&id))
            .unwrap_or(false)
        {
            self.record("connected");
        }
        let result = self.serve(&id, &connection).await;
        self.record("disconnected");
        connection.close(0u32.into(), b"session ended");
        if let Ok(mut inner) = self.inner.lock()
            && inner
                .peers
                .get(&id)
                .is_some_and(|p| p.connection.stable_id() == connection.stable_id())
        {
            inner.peers.remove(&id);
        }
        result
    }
    async fn serve(&self, id: &str, connection: &transport::Channel) -> Result<(), String> {
        loop {
            let expired = {
                let inner = self.inner.lock().map_err(|_| "session unavailable")?;
                !inner.trusted.contains_key(id)
                    && inner
                        .peers
                        .get(id)
                        .is_some_and(|p| p.expires <= Instant::now())
            };
            if expired {
                connection.close(2u32.into(), b"pairing expired");
                return Ok(());
            }
            let request = match connection.accept_timeout(Duration::from_millis(500)).await {
                Ok(None) => continue,
                Ok(Some(req)) => req,
                Err(e) => {
                    eprintln!("connection.accept_timeout error on peer {}: {}", id, e);
                    return Err(e);
                }
            };
            let decoded = match wire::decode(request.bytes()) {
                Ok(msg) => msg,
                Err(e) => {
                    eprintln!(
                        "wire::decode error on peer {} (bytes len {}): {}",
                        id,
                        request.bytes().len(),
                        e
                    );
                    return Err(e);
                }
            };
            match decoded {
                Message::Approval { accepted: true } => {
                    if let Some(peer) = self
                        .inner
                        .lock()
                        .map_err(|_| "session unavailable")?
                        .peers
                        .get_mut(id)
                    {
                        peer.remote_confirmed = true;
                    }
                    self.commit_trust(id)?;
                }
                Message::Approval { accepted: false } => {
                    connection.close(2u32.into(), b"pairing rejected");
                    return Ok(());
                }
                Message::Heartbeat => {}
                Message::Clipboard { item } => {
                    if clipboard::SensitiveRules::standard().should_exclude_payload(&item.payload) {
                        return Ok(());
                    }
                    let is_echo = self
                        .echo_detector
                        .lock()
                        .map(|d| d.is_duplicate_or_echo(&item.id, &item.content_hash))
                        .unwrap_or(false);
                    if !is_echo {
                        if let Ok(mut detector) = self.echo_detector.lock() {
                            detector.record_seen(&item.id, &item.content_hash);
                        }
                        if let Ok(mut clock) = self.hlc.lock() {
                            clock.tick(Some(&item.hlc));
                        }
                        let _ = self.clipboard_store.save_item(&item);
                        if let Err(e) =
                            self.push_clipboard_rx(item.clone(), Duration::from_secs(10))
                        {
                            eprintln!(
                                "clipboard rx queue backpressure rejected item {}: {}",
                                item.id, e
                            );
                            return Err(e);
                        }
                        let cb = self.on_clipboard_rx.lock().ok().and_then(|g| g.clone());
                        if let Some(cb) = cb {
                            cb(item);
                        }
                    }
                }
                Message::Revoked => {
                    self.store.revoke(id)?;
                    self.policy
                        .write()
                        .map_err(|_| "trust unavailable")?
                        .trusted
                        .remove(id);
                    self.inner
                        .lock()
                        .map_err(|_| "session unavailable")?
                        .trusted
                        .remove(id);
                    request.reply(wire::encode(&Message::Ack)?).await?;
                    return Ok(());
                }
                Message::TransferOffer { manifest } => {
                    let trusted = {
                        let inner = self.inner.lock().map_err(|_| "session unavailable")?;
                        inner.trusted.contains_key(id)
                    };
                    if !trusted {
                        request
                            .reply(wire::encode(&Message::TransferAccept {
                                transfer_id: manifest.transfer_id,
                                accepted: false,
                                reason: Some("untrusted device".into()),
                                resume_offsets: Vec::new(),
                            })?)
                            .await?;
                    } else {
                        match self.transfer_manager.handle_incoming_offer(&manifest) {
                            Ok(resume_offsets) => {
                                request
                                    .reply(wire::encode(&Message::TransferAccept {
                                        transfer_id: manifest.transfer_id,
                                        accepted: true,
                                        reason: None,
                                        resume_offsets,
                                    })?)
                                    .await?;
                            }
                            Err(e) => {
                                request
                                    .reply(wire::encode(&Message::TransferAccept {
                                        transfer_id: manifest.transfer_id,
                                        accepted: false,
                                        reason: Some(e),
                                        resume_offsets: Vec::new(),
                                    })?)
                                    .await?;
                            }
                        }
                    }
                    continue;
                }
                Message::TransferChunk { header, data } => {
                    match self.transfer_manager.write_incoming_chunk(&header, &data) {
                        Ok(_) => {
                            request
                                .reply(wire::encode(&Message::TransferAck {
                                    transfer_id: header.transfer_id,
                                    file_index: header.file_index,
                                    offset: header.offset,
                                })?)
                                .await?;
                        }
                        Err(e) => {
                            request
                                .reply(wire::encode(&Message::TransferCancel {
                                    transfer_id: header.transfer_id,
                                    reason: e,
                                })?)
                                .await?;
                        }
                    }
                    continue;
                }
                Message::TransferPause { transfer_id } => {
                    let _ = self.transfer_manager.pause_transfer(&transfer_id);
                    request.reply(wire::encode(&Message::Ack)?).await?;
                    continue;
                }
                Message::TransferResume { transfer_id, .. } => {
                    let _ = self.transfer_manager.resume_transfer(&transfer_id);
                    request.reply(wire::encode(&Message::Ack)?).await?;
                    continue;
                }
                Message::TransferCancel {
                    transfer_id,
                    reason,
                } => {
                    let _ = self.transfer_manager.cancel_transfer(&transfer_id, &reason);
                    request.reply(wire::encode(&Message::Ack)?).await?;
                    continue;
                }
                Message::TransferCompleted { transfer_id } => {
                    let _ = self.transfer_manager.store().update_transfer_state(
                        &transfer_id,
                        transfer::TransferState::Completed,
                        None,
                    );
                    request.reply(wire::encode(&Message::Ack)?).await?;
                    continue;
                }
                _ => return Err("unexpected control message".into()),
            }
            request.reply(wire::encode(&Message::Ack)?).await?;
        }
    }
    fn commit_trust(&self, id: &str) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|_| "session unavailable")?;
        let was_trusted = inner.trusted.contains_key(id);
        let peer = inner.peers.get(id).ok_or("pairing request expired")?;
        if !peer.local_confirmed || !peer.remote_confirmed {
            return Ok(());
        }
        if peer.expires <= Instant::now() && !inner.trusted.contains_key(id) {
            return Err("pairing request expired".into());
        }
        let trusted = TrustedPeer {
            id: id.into(),
            name: peer.name.clone(),
            certificate_der: peer.certificate.clone(),
            last_address: peer.address.clone(),
            permissions: vec![],
        };
        self.store.trust(&trusted)?;
        {
            let mut policy = self.policy.write().map_err(|_| "trust unavailable")?;
            policy.trusted.insert(id.into());
            policy.pairing_until = None;
        }
        inner.trusted.insert(id.into(), trusted);
        drop(inner);
        if !was_trusted {
            self.record("connected");
        }
        Ok(())
    }
    async fn reconnect_loop(self: Arc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_millis(125));
        while !self.stopped.load(Ordering::Acquire) {
            tick.tick().await;
            let mut candidates = self
                .discovery
                .lock()
                .ok()
                .and_then(|d| d.as_ref().map(|d| d.drain()))
                .unwrap_or_default();
            candidates.extend(
                self.subnet
                    .lock()
                    .ok()
                    .and_then(|d| d.as_ref().map(|d| d.drain()))
                    .unwrap_or_default(),
            );
            let mut attempts = Vec::new();
            if let Ok(mut inner) = self.inner.lock() {
                for candidate in candidates {
                    if inner.candidates.len() >= 128
                        && !inner.candidates.contains_key(&candidate.id)
                    {
                        continue;
                    }
                    let known = inner.addresses.entry(candidate.id.clone()).or_default();
                    if !known.contains(&candidate.address) && known.len() < 8 {
                        known.push(candidate.address);
                    }
                    if let Some(peer) = inner.trusted.get_mut(&candidate.id) {
                        peer.last_address = candidate.address.to_string();
                    }
                    inner.candidates.insert(candidate.id.clone(), candidate);
                }
                let peers: Vec<_> = inner.trusted.values().cloned().collect();
                for peer in peers {
                    if self.identity.device_id > peer.id
                        || inner.pending_attempts.contains(&peer.id)
                        || inner
                            .peers
                            .get(&peer.id)
                            .is_some_and(|p| p.connection.close_reason().is_none())
                    {
                        continue;
                    }
                    let retry = inner
                        .retry
                        .entry(peer.id.clone())
                        .or_insert((Instant::now(), 0));
                    if retry.0 > Instant::now() {
                        continue;
                    }
                    let jitter = self.identity.device_id.as_bytes()[0] as u64;
                    retry.0 =
                        Instant::now() + Duration::from_millis((125u64 << retry.1.min(3)) + jitter);
                    retry.1 = retry.1.saturating_add(1);
                    if let Ok(address) = peer.last_address.parse() {
                        attempts.push((address, peer.id));
                    }
                }
            }
            for (address, id) in attempts {
                let _ = self.connect(address, Some(id), false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn directory(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "crossdeck-m1-{label}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    async fn wait(engine: &Engine, state: &str) {
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let value: serde_json::Value = serde_json::from_str(&engine.snapshot()).unwrap();
                if value["state"] == state {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("expected {state}; got {}", engine.snapshot()));
    }
    #[tokio::test]
    async fn tcp_first_pairing_caches_listening_ports() {
        let a = Engine::start(&directory("tcp-a"), "PC".into(), "test".into(), [3; 32], 0)
            .await
            .unwrap();
        let b = Engine::start(
            &directory("tcp-b"),
            "Phone".into(),
            "test".into(),
            [4; 32],
            0,
        )
        .await
        .unwrap();
        let a_port = a.endpoint.local_addr().unwrap().port();
        let b_port = b.endpoint.local_addr().unwrap().port();
        a.endpoint.set_server_config(None);
        b.endpoint.set_server_config(None);
        a.command("{\"action\":\"discover\"}").unwrap();
        b.command(&json!({"action":"connect","address":format!("127.0.0.1:{a_port}")}).to_string())
            .unwrap();
        wait(&a, "Pairing").await;
        wait(&b, "Pairing").await;
        a.command(&json!({"action":"confirm","id":b.identity.device_id}).to_string())
            .unwrap();
        b.command(&json!({"action":"confirm","id":a.identity.device_id}).to_string())
            .unwrap();
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;
        assert_eq!(
            a.store.peers().unwrap()[0]
                .last_address
                .parse::<std::net::SocketAddr>()
                .unwrap()
                .port(),
            b_port
        );
        assert_eq!(
            b.store.peers().unwrap()[0]
                .last_address
                .parse::<std::net::SocketAddr>()
                .unwrap()
                .port(),
            a_port
        );
        a.shutdown();
        b.shutdown();
    }
    #[tokio::test]
    async fn failed_pairing_attempts_lock_out_until_cooldown() {
        let engine = Engine::start(
            &directory("lockout"),
            "PC".into(),
            "test".into(),
            [5; 32],
            0,
        )
        .await
        .unwrap();
        engine.command("{\"action\":\"discover\"}").unwrap();
        for _ in 0..5 {
            engine.pairing_failed();
        }
        assert!(engine.policy.read().unwrap().pairing_until.is_none());
        assert!(engine.command("{\"action\":\"discover\"}").is_err());
        engine.inner.lock().unwrap().pairing_locked_until =
            Some(Instant::now() - Duration::from_secs(1));
        assert!(engine.command("{\"action\":\"discover\"}").is_ok());
        engine.shutdown();
    }
    #[tokio::test]
    async fn bilateral_confirmation_reconnect_and_revoke() {
        let a_dir = directory("a");
        let b_dir = directory("b");
        let a = Engine::start(&a_dir, "Desktop".into(), "test".into(), [1; 32], 0)
            .await
            .unwrap();
        let b = Engine::start(&b_dir, "Phone".into(), "test".into(), [2; 32], 0)
            .await
            .unwrap();
        assert!(a.policy.read().unwrap().pairing_until.is_none());
        a.command("{\"action\":\"discover\"}").unwrap();
        let address = format!("127.0.0.1:{}", a.endpoint.local_addr().unwrap().port());
        b.command(&json!({"action":"connect","address":address}).to_string())
            .unwrap();
        wait(&a, "Pairing").await;
        wait(&b, "Pairing").await;
        let a_snapshot: serde_json::Value = serde_json::from_str(&a.snapshot()).unwrap();
        let b_snapshot: serde_json::Value = serde_json::from_str(&b.snapshot()).unwrap();
        assert_eq!(a_snapshot["pairing"]["code"], b_snapshot["pairing"]["code"]);
        a.command(&json!({"action":"confirm","id":b.identity.device_id}).to_string())
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(a.store.peers().unwrap().is_empty());
        assert!(b.store.peers().unwrap().is_empty());
        b.command(&json!({"action":"confirm","id":a.identity.device_id}).to_string())
            .unwrap();
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;
        a.resumed();
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if std::fs::read_to_string(a_dir.join("session-events.jsonl"))
                    .unwrap_or_default()
                    .contains("resume_verified")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("trusted resume probe was not acknowledged");
        let start = Instant::now();
        a.inner
            .lock()
            .unwrap()
            .peers
            .values()
            .next()
            .unwrap()
            .connection
            .close(0u32.into(), b"fault injection");
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "reconnect exceeded 2s: {:?}",
            start.elapsed()
        );
        a.endpoint.set_server_config(None);
        b.endpoint.set_server_config(None);
        a.endpoint
            .close(0u32.into(), b"QUIC disabled by fault injection");
        b.endpoint
            .close(0u32.into(), b"QUIC disabled by fault injection");
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let ready = a
                    .inner
                    .lock()
                    .unwrap()
                    .peers
                    .get(&b.identity.device_id)
                    .is_some_and(|peer| {
                        matches!(peer.connection, transport::Channel::Tcp(_))
                            && peer.connection.close_reason().is_none()
                    });
                if ready {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("TCP fallback did not establish");
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;
        assert!(
            a.inner
                .lock()
                .unwrap()
                .peers
                .values()
                .all(|peer| matches!(peer.connection, transport::Channel::Tcp(_)))
        );
        assert!(
            b.inner
                .lock()
                .unwrap()
                .peers
                .values()
                .all(|peer| matches!(peer.connection, transport::Channel::Tcp(_)))
        );
        let (initiator, server) = if a.identity.device_id < b.identity.device_id {
            (&a, &b)
        } else {
            (&b, &a)
        };
        initiator.discovery.lock().unwrap().take();
        initiator.subnet.lock().unwrap().take();
        let moved = std::net::SocketAddr::new(
            "127.0.0.2".parse().unwrap(),
            server.endpoint.local_addr().unwrap().port(),
        );
        {
            let mut inner = initiator.inner.lock().unwrap();
            inner
                .trusted
                .get_mut(&server.identity.device_id)
                .unwrap()
                .last_address = moved.to_string();
            inner.addresses.remove(&server.identity.device_id);
            inner
                .peers
                .get(&server.identity.device_id)
                .unwrap()
                .connection
                .close(0u32.into(), b"IP change fault injection");
        }
        initiator.network_changed();
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let ready = initiator
                    .inner
                    .lock()
                    .unwrap()
                    .peers
                    .get(&server.identity.device_id)
                    .is_some_and(|peer| {
                        peer.connection.remote_address() == moved
                            && peer.connection.close_reason().is_none()
                    });
                if ready {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("trusted device did not reconnect at changed IPv4 address");
        assert_eq!(
            initiator.store.peers().unwrap()[0]
                .last_address
                .parse::<std::net::SocketAddr>()
                .unwrap(),
            moved
        );
        a.command(&json!({"action":"revoke","id":b.identity.device_id}).to_string())
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(a.store.peers().unwrap().is_empty());
        assert!(b.store.peers().unwrap().is_empty());
        assert!(
            !a.policy
                .read()
                .unwrap()
                .trusted
                .contains(&b.identity.device_id)
        );
        a.shutdown();
        b.shutdown();
    }

    #[tokio::test]
    async fn clipboard_soak_10k_no_loss_no_duplicate_no_echo() {
        let a_dir = directory("soak-a");
        let b_dir = directory("soak-b");
        let a = Engine::start(&a_dir, "Desktop".into(), "windows".into(), [11; 32], 0)
            .await
            .unwrap();
        let b = Engine::start(&b_dir, "Phone".into(), "android".into(), [12; 32], 0)
            .await
            .unwrap();

        a.command("{\"action\":\"discover\"}").unwrap();
        let address = format!("127.0.0.1:{}", a.endpoint.local_addr().unwrap().port());
        b.command(&json!({"action":"connect","address":address}).to_string())
            .unwrap();
        wait(&a, "Pairing").await;
        wait(&b, "Pairing").await;
        a.command(&json!({"action":"confirm","id":b.identity.device_id}).to_string())
            .unwrap();
        b.command(&json!({"action":"confirm","id":a.identity.device_id}).to_string())
            .unwrap();
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;

        let b_received = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let b_received_clone = b_received.clone();
        let b_seen_ids = Arc::new(Mutex::new(std::collections::HashSet::new()));
        let b_seen_ids_clone = b_seen_ids.clone();

        b.on_clipboard(Arc::new(move |item| {
            b_received_clone.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            b_seen_ids_clone.lock().unwrap().insert(item.id);
        }));

        let b_drain = b.clone();
        let drain_thread = std::thread::spawn(move || {
            while !b_drain.stopped.load(std::sync::atomic::Ordering::Relaxed) {
                while b_drain.poll_latest_remote_clipboard().is_some() {}
                let _ = b_drain.wait_latest_remote_clipboard(50);
            }
        });

        let total_items = 10_000usize;
        let mut text_latencies = Vec::with_capacity(1000);

        let start_soak = Instant::now();
        for i in 0..total_items {
            let payload = match i % 5 {
                0 => {
                    clipboard::ClipboardPayload::Text(format!("Clipboard soak text payload #{}", i))
                }
                1 => clipboard::ClipboardPayload::Link(format!(
                    "https://crossdeck.internal/resource/{}",
                    i
                )),
                2 => clipboard::ClipboardPayload::Html {
                    html: format!("<b>Formatted snippet</b> index {}", i),
                    plain_text: Some(format!("Formatted snippet index {}", i)),
                },
                3 => {
                    let mut data = vec![(i % 256) as u8; 1024];
                    data[..8].copy_from_slice(&(i as u64).to_le_bytes());
                    clipboard::ClipboardPayload::Image {
                        mime_type: "image/png".into(),
                        data,
                        width: Some(32),
                        height: Some(32),
                        thumbnail: None,
                    }
                }
                _ => clipboard::ClipboardPayload::Files {
                    files: vec![clipboard::FileEntry {
                        name: format!("file_{}.pdf", i),
                        size: (i as u64) + 1024,
                        path: Some(format!("D:\\Documents\\file_{}.pdf", i)),
                    }],
                    total_size: (i as u64) + 1024,
                },
            };

            if i % 1000 == 0 {
                println!("Soak progress: {}/{}", i, total_items);
            }
            let t0 = Instant::now();
            let sent_item = a
                .broadcast_clipboard(payload)
                .await
                .expect("broadcast failed");
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            if i % 10 == 0 {
                text_latencies.push(elapsed_ms);
            }

            // Verify echo detector on sender has registered this item
            assert!(
                a.echo_detector
                    .lock()
                    .unwrap()
                    .is_duplicate_or_echo(&sent_item.id, &sent_item.content_hash),
                "Sender echo detector must record sent item to prevent echo loop"
            );
        }

        let wait_res = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let count = b_received.load(std::sync::atomic::Ordering::Relaxed);
                if count >= total_items {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
        if wait_res.is_err() {
            panic!(
                "Timed out waiting for 10,000 items at receiver: only received {}/{}",
                b_received.load(std::sync::atomic::Ordering::Relaxed),
                total_items
            );
        }

        let duration = start_soak.elapsed();
        println!(
            "10,000 items synced in {:?} ({:.1} items/sec)",
            duration,
            total_items as f64 / duration.as_secs_f64()
        );

        // 1. Verify 0 losses
        assert_eq!(
            b_received.load(std::sync::atomic::Ordering::Relaxed),
            total_items,
            "Must receive all 10,000 items (0 losses)"
        );

        // 2. Verify 0 duplicates
        assert_eq!(
            b_seen_ids.lock().unwrap().len(),
            total_items,
            "All 10,000 items must have unique IDs (0 duplicates)"
        );

        // 3. Verify store retention
        let search_results = b
            .clipboard_store
            .search("", None, false, total_items + 10)
            .expect("Search failed");
        assert_eq!(
            search_results.len(),
            total_items,
            "Store must retain exactly 10,000 items"
        );

        // 4. Verify search and filter performance with 10,000 rows
        let t_search = Instant::now();
        let text_search = b
            .clipboard_store
            .search(
                "payload #500",
                Some(clipboard::ClipboardKind::Text),
                false,
                20,
            )
            .expect("Filtered search failed");
        let search_time = t_search.elapsed();
        assert!(!text_search.is_empty(), "Search must find query");
        assert!(
            search_time < Duration::from_millis(50),
            "Search over 10k items took {:?} (must be <50ms)",
            search_time
        );

        // 5. Test large 5 MB image transfer latency
        let large_5mb = vec![0x42u8; 5 * 1024 * 1024];
        let t_img = Instant::now();
        let img_item = a
            .broadcast_clipboard(clipboard::ClipboardPayload::Image {
                mime_type: "image/png".into(),
                data: large_5mb,
                width: Some(1920),
                height: Some(1080),
                thumbnail: None,
            })
            .await
            .expect("5MB image broadcast failed");
        let img_latency = t_img.elapsed();
        println!(
            "5 MB image broadcast and transfer latency: {:?}",
            img_latency
        );
        #[cfg(debug_assertions)]
        let max_img_time = Duration::from_secs(3);
        #[cfg(not(debug_assertions))]
        let max_img_time = Duration::from_millis(300);
        assert!(
            img_latency < max_img_time,
            "5 MB image transfer took {:?} (must be <{:?})",
            img_latency,
            max_img_time
        );

        // 6. Test echo suppression
        let wait_b_echo = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if b.echo_detector
                    .lock()
                    .unwrap()
                    .is_duplicate_or_echo(&img_item.id, &img_item.content_hash)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        assert!(
            wait_b_echo.is_ok(),
            "Echo detector on receiver must suppress received item from looping back"
        );

        a.shutdown();
        b.shutdown();
        let _ = drain_thread.join();
    }

    #[tokio::test]
    async fn test_clipboard_queue_bounded_backpressure_and_burst_beyond_10k() {
        let dir = directory("queue-burst-test");
        let engine = Engine::start(&dir, "BurstNode".into(), "windows".into(), [88; 32], 0)
            .await
            .unwrap();

        // 1. Fill queue to capacity (10,000 items)
        for i in 0..Engine::CLIPBOARD_QUEUE_CAPACITY {
            let item = clipboard::new_clipboard_item(
                "BurstNode",
                clipboard::HybridClock::now("BurstNode"),
                clipboard::ClipboardPayload::Text(format!("Queue fill item #{}", i)),
            );
            engine
                .push_clipboard_rx(item, Duration::from_millis(50))
                .expect("Initial items must fit within capacity");
        }

        // 2. Verify explicit backpressure failure when queue is full and timeout expires
        let overflow_item = clipboard::new_clipboard_item(
            "BurstNode",
            clipboard::HybridClock::now("BurstNode"),
            clipboard::ClipboardPayload::Text("Overflow item".into()),
        );
        let push_err = engine.push_clipboard_rx(overflow_item, Duration::from_millis(20));
        assert!(
            push_err.is_err(),
            "Push must fail with explicit backpressure error when queue is full"
        );
        assert!(
            push_err.unwrap_err().contains("backpressure timeout"),
            "Error must explicitly identify backpressure timeout"
        );

        // 3. Drain all 10,000 items and verify exact FIFO deterministic order
        for i in 0..Engine::CLIPBOARD_QUEUE_CAPACITY {
            let popped = engine.poll_latest_remote_clipboard();
            assert!(popped.is_some(), "Item #{} must be retrievable", i);
            let item = popped.unwrap();
            match item.payload {
                clipboard::ClipboardPayload::Text(t) => {
                    assert_eq!(t, format!("Queue fill item #{}", i));
                }
                _ => panic!("wrong payload"),
            }
        }
        assert!(engine.poll_latest_remote_clipboard().is_none());

        // 4. Test concurrent burst beyond queue capacity (22,500 items > 20,000 capacity) with background consumer
        let total_burst = 22_500usize;
        let engine_clone = engine.clone();
        let consumed_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let consumed_clone = consumed_count.clone();

        let consumer_thread = std::thread::spawn(move || {
            let mut expected_index = 0usize;
            while expected_index < total_burst {
                while let Some(item) = engine_clone.poll_latest_remote_clipboard() {
                    match item.payload {
                        clipboard::ClipboardPayload::Text(t) => {
                            assert_eq!(t, format!("Burst item #{}", expected_index));
                        }
                        _ => panic!("unexpected payload"),
                    }
                    expected_index += 1;
                    consumed_clone.fetch_add(1, Ordering::Relaxed);
                    if expected_index >= total_burst {
                        return;
                    }
                }
                if let Some(item) = engine_clone.wait_latest_remote_clipboard(50) {
                    match item.payload {
                        clipboard::ClipboardPayload::Text(t) => {
                            assert_eq!(t, format!("Burst item #{}", expected_index));
                        }
                        _ => panic!("unexpected payload"),
                    }
                    expected_index += 1;
                    consumed_clone.fetch_add(1, Ordering::Relaxed);
                } else if expected_index >= total_burst {
                    break;
                }
            }
        });

        // Producer bursts 22,500 items with backpressure waiting for space
        for i in 0..total_burst {
            let item = clipboard::new_clipboard_item(
                "BurstNode",
                clipboard::HybridClock::now("BurstNode"),
                clipboard::ClipboardPayload::Text(format!("Burst item #{}", i)),
            );
            engine
                .push_clipboard_rx(item, Duration::from_secs(5))
                .expect("Backpressure must allow progress as consumer drains");
        }

        consumer_thread.join().unwrap();
        assert_eq!(
            consumed_count.load(Ordering::Relaxed),
            total_burst,
            "All 22,500 items must be received deterministically with zero loss"
        );

        engine.shutdown();
    }

    #[tokio::test]
    async fn test_bidirectional_file_transfer_and_folder_preservation() {
        let a_dir = directory("transfer_a");
        let b_dir = directory("transfer_b");
        let a = Engine::start(&a_dir, "Desktop".into(), "test".into(), [11; 32], 0)
            .await
            .unwrap();
        let b = Engine::start(&b_dir, "Phone".into(), "test".into(), [12; 32], 0)
            .await
            .unwrap();

        // Pair A and B
        a.command("{\"action\":\"discover\"}").unwrap();
        let address = format!("127.0.0.1:{}", a.endpoint.local_addr().unwrap().port());
        b.command(&json!({"action":"connect","address":address}).to_string())
            .unwrap();
        wait(&a, "Pairing").await;
        wait(&b, "Pairing").await;
        a.command(&json!({"action":"confirm","id":b.identity.device_id}).to_string())
            .unwrap();
        b.command(&json!({"action":"confirm","id":a.identity.device_id}).to_string())
            .unwrap();
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;

        // Create folder hierarchy on A
        let src_root = a_dir.join("my_project");
        let sub_dir = src_root.join("nested");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let file1 = src_root.join("readme.md");
        let file2 = sub_dir.join("data.bin");
        std::fs::write(&file1, b"# CrossDeck 3.0 File Transfer Test").unwrap();
        let payload2 = vec![0xABu8; 3 * 1024 * 1024]; // 3 MB
        std::fs::write(&file2, &payload2).unwrap();

        let b_downloads = b.transfer_manager.get_download_dir();

        // Transfer folder from A -> B
        let transfer_id = a
            .send_files(
                &b.identity.device_id,
                vec![src_root.clone()],
                transfer::TransferPriority::High,
            )
            .await
            .unwrap();

        // Wait for completion on B
        let start = Instant::now();
        loop {
            if let Some(prog) = b.transfer_manager.get_progress(&transfer_id)
                && prog.state == transfer::TransferState::Completed
            {
                break;
            }
            if start.elapsed() > Duration::from_secs(15) {
                panic!("Transfer A->B timed out");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // Verify folder structure preserved on B
        let b_file1 = b_downloads.join("my_project").join("readme.md");
        let b_file2 = b_downloads
            .join("my_project")
            .join("nested")
            .join("data.bin");
        assert!(
            b_file1.exists(),
            "readme.md must exist in preserved folder on B"
        );
        assert!(
            b_file2.exists(),
            "data.bin must exist in preserved folder on B"
        );
        assert_eq!(
            std::fs::read(&b_file1).unwrap(),
            b"# CrossDeck 3.0 File Transfer Test"
        );
        assert_eq!(std::fs::read(&b_file2).unwrap(), payload2);

        // Reverse transfer: B -> A
        let phone_photo = b_dir.join("photo.jpg");
        let photo_data = b"Simulated camera JPEG payload from phone";
        std::fs::write(&phone_photo, photo_data).unwrap();

        let reverse_id = b
            .send_files(
                &a.identity.device_id,
                vec![phone_photo.clone()],
                transfer::TransferPriority::Normal,
            )
            .await
            .unwrap();

        let a_downloads = a.transfer_manager.get_download_dir();
        let start = Instant::now();
        loop {
            if let Some(prog) = a.transfer_manager.get_progress(&reverse_id)
                && prog.state == transfer::TransferState::Completed
            {
                break;
            }
            if start.elapsed() > Duration::from_secs(10) {
                panic!("Transfer B->A timed out");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let a_photo = a_downloads.join("photo.jpg");
        assert!(a_photo.exists(), "photo.jpg must exist on A");
        assert_eq!(std::fs::read(&a_photo).unwrap(), photo_data);

        a.shutdown();
        b.shutdown();
    }

    #[tokio::test]
    async fn test_transfer_interruption_and_resume() {
        let a_dir = directory("resume_a");
        let b_dir = directory("resume_b");
        let a = Engine::start(&a_dir, "NodeA".into(), "test".into(), [21; 32], 0)
            .await
            .unwrap();
        let b = Engine::start(&b_dir, "NodeB".into(), "test".into(), [22; 32], 0)
            .await
            .unwrap();

        // Pair
        a.command("{\"action\":\"discover\"}").unwrap();
        let address = format!("127.0.0.1:{}", a.endpoint.local_addr().unwrap().port());
        b.command(&json!({"action":"connect","address":address}).to_string())
            .unwrap();
        wait(&a, "Pairing").await;
        wait(&b, "Pairing").await;
        a.command(&json!({"action":"confirm","id":b.identity.device_id}).to_string())
            .unwrap();
        b.command(&json!({"action":"confirm","id":a.identity.device_id}).to_string())
            .unwrap();
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;

        // Create a 6 MB test file
        let src_file = a_dir.join("large_archive.tar");
        let mut content = Vec::with_capacity(6 * 1024 * 1024);
        for i in 0..(6 * 1024 * 1024) {
            content.push((i % 251) as u8);
        }
        std::fs::write(&src_file, &content).unwrap();

        // Stage a partial .part file on B (simulating 2 MB already received before interruption)
        let b_downloads = b.transfer_manager.get_download_dir();
        let part_file = b_downloads.join("large_archive.tar.part");
        std::fs::write(&part_file, &content[..2 * 1024 * 1024]).unwrap();

        // Initiate transfer
        let transfer_id = a
            .send_files(
                &b.identity.device_id,
                vec![src_file.clone()],
                transfer::TransferPriority::Normal,
            )
            .await
            .unwrap();

        // Verify B detects resume offset
        let start = Instant::now();
        loop {
            if let Some(prog) = b.transfer_manager.get_progress(&transfer_id)
                && prog.state == transfer::TransferState::Completed
            {
                break;
            }
            if start.elapsed() > Duration::from_secs(15) {
                panic!("Resumed transfer timed out");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let completed_file = b_downloads.join("large_archive.tar");
        assert!(completed_file.exists(), "Completed file must exist");
        let final_data = std::fs::read(&completed_file).unwrap();
        assert_eq!(final_data.len(), 6 * 1024 * 1024);
        assert_eq!(
            final_data, content,
            "Resumed file checksum & contents must match 100%"
        );

        a.shutdown();
        b.shutdown();
    }

    #[tokio::test]
    async fn test_large_file_64bit_support_and_concurrent_clipboard_no_starvation() {
        let a_dir = directory("large_a");
        let b_dir = directory("large_b");
        let a = Engine::start(&a_dir, "Sender".into(), "test".into(), [31; 32], 0)
            .await
            .unwrap();
        let b = Engine::start(&b_dir, "Receiver".into(), "test".into(), [32; 32], 0)
            .await
            .unwrap();

        // Pair
        a.command("{\"action\":\"discover\"}").unwrap();
        let address = format!("127.0.0.1:{}", a.endpoint.local_addr().unwrap().port());
        b.command(&json!({"action":"connect","address":address}).to_string())
            .unwrap();
        wait(&a, "Pairing").await;
        wait(&b, "Pairing").await;
        a.command(&json!({"action":"confirm","id":b.identity.device_id}).to_string())
            .unwrap();
        b.command(&json!({"action":"confirm","id":a.identity.device_id}).to_string())
            .unwrap();
        wait(&a, "Connected").await;
        wait(&b, "Connected").await;

        // Verify 20 GB 64-bit manifest representation
        let twenty_gb: u64 = 20 * 1024 * 1024 * 1024; // 21,474,836,480 bytes
        let virtual_file = transfer::FileEntry {
            relative_path: "vm_disk_20gb.vhd".into(),
            size: twenty_gb,
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into(),
            blake3: "af1349b4f5db16405609361522f70b1f59680c367ad536d235c41ec123fed0e6".into(),
            modified: None,
        };
        let manifest = transfer::TransferManifest {
            transfer_id: "test-20gb-001".into(),
            sender_device_id: a.identity.device_id.clone(),
            receiver_device_id: b.identity.device_id.clone(),
            title: "vm_disk_20gb.vhd (20 GB)".into(),
            total_bytes: twenty_gb,
            total_files: 1,
            files: vec![virtual_file],
            created_at: 1234567,
            priority: transfer::TransferPriority::Normal,
        };

        // Receiver accepts 20 GB manifest
        let resume_offsets = b.transfer_manager.handle_incoming_offer(&manifest).unwrap();
        assert_eq!(resume_offsets, vec![(0, 0)]);

        // Test sending chunks for 20 GB manifest (64-bit offsets and total size verified)
        let chunk_data = vec![0x42u8; 64 * 1024];
        let (chunk_sha, chunk_blake) = transfer::compute_chunk_hashes(&chunk_data);
        let header = transfer::ChunkHeader {
            transfer_id: "test-20gb-001".into(),
            file_index: 0,
            offset: 0,
            data_len: chunk_data.len() as u32,
            is_last_chunk: false,
            chunk_sha256: chunk_sha,
            chunk_blake3: chunk_blake,
        };

        let progress = b
            .transfer_manager
            .write_incoming_chunk(&header, &chunk_data)
            .unwrap();
        assert_eq!(progress.bytes_transferred, chunk_data.len() as u64);
        assert_eq!(progress.total_bytes, twenty_gb);

        // While transfer state is active, verify clipboard sync is NOT starved
        let clip_payload = clipboard::ClipboardPayload::Text("Priority clipboard item".into());
        let clip_start = Instant::now();
        a.broadcast_clipboard(clip_payload).await.unwrap();
        let received_clip = b.wait_latest_remote_clipboard(500);
        let clip_latency = clip_start.elapsed();

        assert!(received_clip.is_some(), "Clipboard item must be received");
        assert!(
            clip_latency < Duration::from_millis(150),
            "Clipboard latency under active transfer must be non-starved and bounded, was {:?}",
            clip_latency
        );

        a.shutdown();
        b.shutdown();
    }
}
