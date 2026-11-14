//! Untrusted LAN hints. A discovered id/address is never a trust decision.
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::net::{IpAddr, SocketAddr};
mod subnet;
pub use subnet::SubnetDiscovery;
pub const SERVICE: &str = "_crossdeck3._udp.local.";

#[derive(Clone, Debug)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub address: SocketAddr,
}
pub struct Discovery {
    daemon: ServiceDaemon,
    events: mdns_sd::Receiver<ServiceEvent>,
    own_id: String,
}
impl Discovery {
    pub fn start(id: &str, name: &str, port: u16) -> Result<Self, String> {
        if id.len() != 64
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
            || !valid_name(name)
            || port == 0
        {
            return Err("invalid discovery identity".into());
        }
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        let events = daemon.browse(SERVICE).map_err(|e| e.to_string())?;
        let host = format!("cd-{}.local.", &id[..16.min(id.len())]);
        let instance = format!("cd-{}", &id[..32]);
        let mut hint = name.to_string();
        while hint.len() > 200 {
            hint.pop();
        }
        let info = ServiceInfo::new(
            SERVICE,
            &instance,
            &host,
            "",
            port,
            &[("id", id), ("name", hint.as_str()), ("version", "1")][..],
        )
        .map_err(|e| e.to_string())?
        .enable_addr_auto();
        daemon.register(info).map_err(|e| e.to_string())?;
        Ok(Self {
            daemon,
            events,
            own_id: id.into(),
        })
    }
    pub fn drain(&self) -> Vec<Candidate> {
        let mut candidates = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            if let ServiceEvent::ServiceResolved(info) = event {
                let Some(id) = info.get_property_val_str("id") else {
                    continue;
                };
                let Some(name) = info.get_property_val_str("name") else {
                    continue;
                };
                if id == self.own_id
                    || id.len() != 64
                    || !id.bytes().all(|b| b.is_ascii_hexdigit())
                    || !valid_name(name)
                    || info.get_property_val_str("version") != Some("1")
                {
                    continue;
                }
                for address in info.get_addresses_v4() {
                    if !address.is_loopback() && !address.is_unspecified() {
                        candidates.push(Candidate {
                            id: id.into(),
                            name: name.into(),
                            address: SocketAddr::new(IpAddr::V4(address), info.get_port()),
                        });
                    }
                }
            }
        }
        candidates
    }
}
impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 64 && !name.chars().any(char::is_control)
}
pub fn local_addresses(port: u16) -> Vec<String> {
    let mut addresses: Vec<_> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| {
            let ip = interface.ip();
            if !ip.is_loopback()
                && ip.is_ipv4()
                && !interface.is_link_local()
                && interface.oper_status == if_addrs::IfOperStatus::Up
            {
                Some(SocketAddr::new(ip, port).to_string())
            } else {
                None
            }
        })
        .collect();
    addresses.sort();
    addresses.dedup();
    addresses
}
#[cfg(test)]
mod tests {
    #[test]
    fn rejects_unsafe_names() {
        assert!(super::valid_name("My phone"));
        for name in ["", "  ", "bad\nname", &"x".repeat(65)] {
            assert!(!super::valid_name(name));
        }
    }
}
