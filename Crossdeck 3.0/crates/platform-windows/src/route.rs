use std::net::{SocketAddr, SocketAddrV4};

#[cfg(windows)]
pub fn has_ready_peer_route(addresses: &[SocketAddr]) -> bool {
    use windows::Win32::{
        Foundation::NO_ERROR,
        NetworkManagement::{
            IpHelper::{GetBestRoute2, GetIfEntry2, MIB_IF_ROW2, MIB_IPFORWARD_ROW2},
            Ndis::{IfOperStatusUp, MediaConnectStateConnected},
        },
        Networking::WinSock::{AF_INET, IN_ADDR, IN_ADDR_0, SOCKADDR_IN, SOCKADDR_INET},
    };

    addresses.iter().any(|address| {
        let SocketAddr::V4(address) = address else {
            return false;
        };
        if !valid_destination(address) {
            return false;
        }

        let destination = SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_port: 0,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(address.ip().octets()),
                    },
                },
                sin_zero: [0; 8],
            },
        };
        let mut route = MIB_IPFORWARD_ROW2::default();
        let mut source = SOCKADDR_INET::default();

        // SAFETY: destination and both output structs remain valid for each synchronous call.
        if unsafe { GetBestRoute2(None, 0, None, &destination, 0, &mut route, &mut source) }
            != NO_ERROR
        {
            return false;
        }

        let mut interface = MIB_IF_ROW2 {
            InterfaceIndex: route.InterfaceIndex,
            ..Default::default()
        };
        // SAFETY: the interface index comes from the successful route lookup; `interface` is writable.
        (unsafe { GetIfEntry2(&mut interface) == NO_ERROR })
            && interface.OperStatus == IfOperStatusUp
            && interface.MediaConnectState == MediaConnectStateConnected
    })
}

#[cfg(not(windows))]
pub fn has_ready_peer_route(_addresses: &[SocketAddr]) -> bool {
    false
}

fn valid_destination(address: &SocketAddrV4) -> bool {
    !address.ip().is_unspecified() && !address.ip().is_multicast()
}

#[cfg(test)]
mod tests {
    use super::has_ready_peer_route;
    use std::net::{SocketAddr, SocketAddrV4};

    #[test]
    fn empty_and_unsupported_or_invalid_destinations_are_not_ready() {
        let invalid = [
            SocketAddr::V4(SocketAddrV4::new("0.0.0.0".parse().unwrap(), 1)),
            SocketAddr::V4(SocketAddrV4::new("239.1.2.3".parse().unwrap(), 1)),
            "[::1]:1".parse().unwrap(),
        ];

        assert!(!has_ready_peer_route(&[]));
        assert!(!has_ready_peer_route(&invalid));
    }

    #[test]
    fn loopback_destination_route_is_ready_on_windows() {
        let loopback = ["127.0.0.1:45455".parse().unwrap()];
        assert!(has_ready_peer_route(&loopback));
    }
}
