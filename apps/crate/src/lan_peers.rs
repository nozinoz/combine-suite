//! LAN peer discovery and summary responder for Combine Crate (`239.255.42.99:47420`).
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::{Mutex, OnceLock};

pub const MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);
pub const MULTICAST_PORT: u16 = 47420;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanPeer {
    pub name: String,
    pub addr: String,
    pub tracks: u64,
    pub online: bool,
}

static PEERS: OnceLock<Mutex<Vec<LanPeer>>> = OnceLock::new();

pub fn discovered_peers() -> Vec<LanPeer> {
    PEERS.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap().clone()
}

pub fn format_beacon(name: &str, tracks: u64) -> String {
    format!("{{\"app\":\"crate\",\"name\":\"{}\",\"tracks\":{tracks}}}", name.replace('"', ""))
}

pub fn parse_beacon(raw: &str, addr: &str) -> Option<LanPeer> {
    if !raw.contains("\"app\":\"crate\"") {
        return None;
    }
    let name = raw.split("\"name\":\"").nth(1)?.split('"').next()?.to_string();
    let tracks = raw.split("\"tracks\":").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok()?;
    Some(LanPeer { name, addr: addr.to_string(), tracks, online: true })
}

pub fn start_discovery(device_name: String, tracks: u64) {
    if cfg!(test) || crate::board_sample::on() {
        return;
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        std::thread::spawn(move || {
            let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MULTICAST_PORT);
            if let Ok(sock) = UdpSocket::bind(bind_addr) {
                let _ = sock.join_multicast_v4(&MULTICAST_ADDR, &Ipv4Addr::UNSPECIFIED);
                let _ = sock.set_nonblocking(true);
                let msg = format_beacon(&device_name, tracks);
                let target = SocketAddrV4::new(MULTICAST_ADDR, MULTICAST_PORT);
                let _ = sock.send_to(msg.as_bytes(), target);
                let mut buf = [0u8; 1024];
                for _ in 0..4 {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    if let Ok((n, from)) = sock.recv_from(&mut buf) {
                        if let Ok(txt) = std::str::from_utf8(&buf[..n]) {
                            if let Some(peer) = parse_beacon(txt, &from.ip().to_string()) {
                                if peer.name != device_name {
                                    let mut guard = PEERS.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap();
                                    if !guard.iter().any(|p| p.name == peer.name) {
                                        guard.push(peer);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beacon_roundtrip() {
        let b = format_beacon("Yoga-Laptop", 3311);
        let p = parse_beacon(&b, "192.168.0.218").unwrap();
        assert_eq!(p.name, "Yoga-Laptop");
        assert_eq!(p.tracks, 3311);
        assert!(p.online);
    }
}
