use super::{Candidate, valid_name};
use serde::{Deserialize, Serialize};
use std::{
    io::ErrorKind,
    net::{IpAddr, SocketAddr, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const PORT: u16 = 45456;
const MAX_PACKET: usize = 512;
const MAX_CANDIDATES: usize = 128;

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum Packet {
    Query { id: String, name: String, port: u16 },
    Reply { id: String, name: String, port: u16 },
}

pub struct SubnetDiscovery {
    socket: UdpSocket,
    packet: Vec<u8>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    candidates: Arc<Mutex<Vec<Candidate>>>,
}

impl SubnetDiscovery {
    pub fn start(id: &str, name: &str, port: u16) -> Result<Self, String> {
        if !valid_id(id) || !valid_name(name) || !valid_service_port(port) {
            return Err("invalid subnet discovery identity or service port".into());
        }
        let socket =
            UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], PORT))).map_err(|e| e.to_string())?;
        socket.set_broadcast(true).map_err(|e| e.to_string())?;
        socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .map_err(|e| e.to_string())?;
        let packet = encode(&Packet::Query {
            id: id.into(),
            name: name.into(),
            port,
        })?;
        query(&socket, &broadcast_targets(), &packet);

        let worker_socket = socket.try_clone().map_err(|e| e.to_string())?;
        let worker_query = packet.clone();
        let own_id = id.to_owned();
        let own_name = name.to_owned();
        let own_port = port;
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let candidates = Arc::new(Mutex::new(Vec::new()));
        let worker_candidates = candidates.clone();
        let worker = thread::Builder::new()
            .name("crossdeck-subnet-discovery".into())
            .spawn(move || {
                let mut buffer = [0_u8; MAX_PACKET + 1];
                let mut last_query = Instant::now();
                while !worker_stop.load(Ordering::Relaxed) {
                    match worker_socket.recv_from(&mut buffer) {
                        Ok((length, source)) if length <= MAX_PACKET => {
                            let Ok(message) = serde_json::from_slice::<Packet>(&buffer[..length])
                            else {
                                continue;
                            };
                            match message {
                                Packet::Query { id, name, port }
                                    if valid_remote(&id, &name, port)
                                        && id != own_id
                                        && local_source(source.ip()) =>
                                {
                                    if let Ok(reply) = encode(&Packet::Reply {
                                        id: own_id.clone(),
                                        name: own_name.clone(),
                                        port: own_port,
                                    }) {
                                        let _ = worker_socket.send_to(&reply, source);
                                    }
                                }
                                Packet::Reply { id, name, port }
                                    if valid_remote(&id, &name, port)
                                        && id != own_id
                                        && local_source(source.ip()) =>
                                {
                                    if let Ok(mut queue) = worker_candidates.lock() {
                                        let address = SocketAddr::new(source.ip(), port);
                                        if let Some(existing) =
                                            queue.iter_mut().find(|candidate: &&mut Candidate| {
                                                candidate.id == id && candidate.address == address
                                            })
                                        {
                                            existing.name = name;
                                        } else if queue.len() < MAX_CANDIDATES {
                                            queue.push(Candidate { id, name, address });
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        Ok(_) => {}
                        Err(error)
                            if error.kind() == ErrorKind::WouldBlock
                                || error.kind() == ErrorKind::TimedOut => {}
                        Err(_) => break,
                    }
                    if last_query.elapsed() >= Duration::from_secs(5) {
                        query(&worker_socket, &broadcast_targets(), &worker_query);
                        last_query = Instant::now();
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            socket,
            packet,
            stop,
            worker: Some(worker),
            candidates,
        })
    }

    pub fn drain(&self) -> Vec<Candidate> {
        self.candidates
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default()
    }

    pub fn network_changed(&self) {
        query(&self.socket, &broadcast_targets(), &self.packet);
    }
}

impl Drop for SubnetDiscovery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn encode(packet: &Packet) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec(packet).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_PACKET {
        return Err("subnet discovery packet exceeds 512 bytes".into());
    }
    Ok(bytes)
}

fn query(socket: &UdpSocket, targets: &[SocketAddr], packet: &[u8]) {
    for target in targets {
        let _ = socket.send_to(packet, target);
    }
}

fn broadcast_targets() -> Vec<SocketAddr> {
    let mut targets = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| {
            if let if_addrs::IfAddr::V4(addr) = interface.addr {
                addr.broadcast
                    .filter(|ip| !ip.is_unspecified() && !ip.is_loopback())
                    .map(|ip| SocketAddr::new(IpAddr::V4(ip), PORT))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    targets.sort_unstable();
    targets.dedup();
    targets
}

fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
fn valid_service_port(port: u16) -> bool {
    port != 0 && port != PORT
}
fn valid_remote(id: &str, name: &str, port: u16) -> bool {
    valid_id(id) && valid_name(name) && valid_service_port(port)
}
fn local_source(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.is_private() || ip.is_link_local())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn packet_validation_is_bounded_and_rejects_bad_fields() {
        assert!(valid_remote(&"a".repeat(64), "Phone", 45100));
        assert!(!valid_remote(&"A".repeat(64), "Phone", 45100));
        assert!(!valid_remote(&"a".repeat(64), "bad\nname", 45100));
        assert!(!valid_remote(&"a".repeat(64), "Phone", PORT));
        assert!(
            encode(&Packet::Query {
                id: "a".repeat(64),
                name: "x".repeat(64),
                port: 45100
            })
            .is_ok()
        );
        assert!(serde_json::from_slice::<Packet>(&vec![b'x'; MAX_PACKET + 1]).is_err());
        assert!(
            serde_json::from_slice::<Packet>(
                br#"{"kind":"Query","id":"x","name":"x","port":1,"extra":"x"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn accepts_only_local_lan_sources() {
        assert!(local_source("192.168.1.2".parse().unwrap()));
        assert!(local_source("169.254.2.3".parse().unwrap()));
        assert!(!local_source(Ipv4Addr::new(8, 8, 8, 8).into()));
        assert!(!local_source("127.0.0.1".parse().unwrap()));
    }
}
