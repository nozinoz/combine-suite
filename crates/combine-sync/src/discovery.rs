use crate::hash::sha256_bytes;
use crate::protocol::{
    now_ms, PeerDevice, SyncError, DEFAULT_DISCOVERY_PORT, DEFAULT_MULTICAST_ADDR,
    DEFAULT_TRANSFER_PORT, PROTOCOL_VERSION, SERVICE_TYPE,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// JSON mDNS-style discovery beacon broadcast over UDP on the LAN.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeaconPayload {
    pub service: String,
    pub device_id: String,
    pub name: String,
    pub apps: Vec<String>,
    pub sync_port: u16,
    pub protocol_version: u32,
    pub track_count: u64,
    #[serde(default)]
    pub pairing_code: Option<String>,
}

impl BeaconPayload {
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, SyncError> {
        serde_json::to_vec(self).map_err(|e| SyncError::Protocol(e.to_string()))
    }

    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, SyncError> {
        let payload: Self =
            serde_json::from_slice(bytes).map_err(|e| SyncError::Protocol(e.to_string()))?;
        if payload.service != SERVICE_TYPE {
            return Err(SyncError::Protocol(format!(
                "unexpected service type '{}'",
                payload.service
            )));
        }
        Ok(payload)
    }
}

#[derive(Default)]
struct RegistryState {
    peers: HashMap<String, PeerDevice>,
    trusted_ids: HashSet<String>,
}

/// Thread-safe registry of discovered LAN peers and trust settings.
#[derive(Clone, Default)]
pub struct PeerRegistry {
    inner: Arc<Mutex<RegistryState>>,
}

impl PeerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seeds persisted trusted device IDs at startup so both already-known peers and future
    /// discovery beacons reflect trust immediately in `/v1/peers`.
    pub fn seed_trusted(&self, device_ids: impl IntoIterator<Item = String>) {
        let mut guard = self.inner.lock().unwrap();
        for id in device_ids {
            let trimmed = id.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            guard.trusted_ids.insert(trimmed.clone());
            if let Some(peer) = guard.peers.get_mut(&trimmed) {
                peer.trusted = true;
            }
        }
    }

    /// Returns all currently trusted device IDs (sorted).
    pub fn trusted_device_ids(&self) -> Vec<String> {
        let guard = self.inner.lock().unwrap();
        let mut ids: HashSet<String> = guard.trusted_ids.clone();
        for peer in guard.peers.values() {
            if peer.trusted {
                ids.insert(peer.device_id.clone());
            }
        }
        let mut out: Vec<String> = ids.into_iter().collect();
        out.sort();
        out
    }

    /// Inserts or refreshes a peer from a received discovery beacon.
    pub fn upsert_from_beacon(&self, payload: BeaconPayload, addr: IpAddr, seen_ms: i64) -> PeerDevice {
        let mut guard = self.inner.lock().unwrap();
        let existing_trusted = guard.trusted_ids.contains(&payload.device_id)
            || guard
                .peers
                .get(&payload.device_id)
                .map(|p| p.trusted)
                .unwrap_or(false);
        let peer = PeerDevice {
            device_id: payload.device_id.clone(),
            name: payload.name,
            apps: payload.apps,
            addr: addr.to_string(),
            sync_port: payload.sync_port,
            protocol_version: payload.protocol_version,
            track_count: payload.track_count,
            last_seen_ms: seen_ms,
            online: true,
            trusted: existing_trusted,
            pairing_code: payload.pairing_code,
        };
        guard.peers.insert(payload.device_id, peer.clone());
        peer
    }

    /// Inserts or updates a peer entry directly (e.g. manual LAN entry or tests).
    pub fn upsert_manual(&self, mut peer: PeerDevice) {
        let mut guard = self.inner.lock().unwrap();
        if peer.trusted {
            guard.trusted_ids.insert(peer.device_id.clone());
        } else if guard.trusted_ids.contains(&peer.device_id) {
            peer.trusted = true;
        }
        guard.peers.insert(peer.device_id.clone(), peer);
    }

    /// Marks peers older than `stale_after_ms` as offline and returns currently online peers
    /// sorted by friendly name.
    pub fn online_peers(&self, stale_after_ms: i64, now: i64) -> Vec<PeerDevice> {
        let mut guard = self.inner.lock().unwrap();
        for peer in guard.peers.values_mut() {
            if now.saturating_sub(peer.last_seen_ms) > stale_after_ms {
                peer.online = false;
            }
        }
        let mut out: Vec<PeerDevice> = guard.peers.values().filter(|p| p.online).cloned().collect();
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.device_id.cmp(&b.device_id)));
        out
    }

    /// Returns all known peers (online and offline), sorted by friendly name.
    pub fn all_peers(&self) -> Vec<PeerDevice> {
        let guard = self.inner.lock().unwrap();
        let mut out: Vec<PeerDevice> = guard.peers.values().cloned().collect();
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.device_id.cmp(&b.device_id)));
        out
    }

    pub fn get(&self, device_id: &str) -> Option<PeerDevice> {
        self.inner.lock().unwrap().peers.get(device_id).cloned()
    }

    pub fn set_trusted(&self, device_id: &str, trusted: bool) -> bool {
        let mut guard = self.inner.lock().unwrap();
        if trusted {
            guard.trusted_ids.insert(device_id.to_string());
        } else {
            guard.trusted_ids.remove(device_id);
        }
        if let Some(peer) = guard.peers.get_mut(device_id) {
            peer.trusted = trusted;
            true
        } else {
            false
        }
    }

    pub fn is_trusted(&self, device_id: &str) -> bool {
        let guard = self.inner.lock().unwrap();
        guard.trusted_ids.contains(device_id)
            || guard
                .peers
                .get(device_id)
                .map(|p| p.trusted)
                .unwrap_or(false)
    }
}

/// Configuration for UDP LAN peer discovery.
#[derive(Clone, Debug)]
pub struct DiscoveryConfig {
    pub device_id: String,
    pub device_name: String,
    pub apps: Vec<String>,
    pub sync_port: u16,
    pub track_count: Arc<AtomicU64>,
    pub listen_addr: SocketAddr,
    pub beacon_targets: Vec<SocketAddr>,
    pub multicast_addr: Option<Ipv4Addr>,
    pub interval: Duration,
    pub pairing_code: String,
}

impl DiscoveryConfig {
    /// Standard LAN configuration listening on `0.0.0.0:47421` and broadcasting to multicast
    /// `239.255.42.99:47421` and `255.255.255.255:47421`.
    pub fn lan_default(
        device_id: impl Into<String>,
        device_name: impl Into<String>,
        apps: Vec<String>,
        sync_port: u16,
    ) -> Self {
        let mcast = Ipv4Addr::from(DEFAULT_MULTICAST_ADDR);
        Self {
            device_id: device_id.into(),
            device_name: device_name.into(),
            apps,
            sync_port,
            track_count: Arc::new(AtomicU64::new(0)),
            listen_addr: SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::UNSPECIFIED,
                DEFAULT_DISCOVERY_PORT,
            )),
            beacon_targets: vec![
                SocketAddr::V4(SocketAddrV4::new(mcast, DEFAULT_DISCOVERY_PORT)),
                SocketAddr::V4(SocketAddrV4::new(
                    Ipv4Addr::BROADCAST,
                    DEFAULT_DISCOVERY_PORT,
                )),
            ],
            multicast_addr: Some(mcast),
            interval: Duration::from_secs(2),
            pairing_code: "000000".to_string(),
        }
    }

    /// Loopback-only configuration on ephemeral port `127.0.0.1:0` for unit/integration tests.
    pub fn loopback_test(
        device_id: impl Into<String>,
        device_name: impl Into<String>,
        apps: Vec<String>,
        sync_port: u16,
    ) -> Self {
        Self {
            device_id: device_id.into(),
            device_name: device_name.into(),
            apps,
            sync_port,
            track_count: Arc::new(AtomicU64::new(0)),
            listen_addr: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)),
            beacon_targets: Vec::new(),
            multicast_addr: None,
            interval: Duration::from_millis(100),
            pairing_code: "123456".to_string(),
        }
    }
}

/// Active background discovery service; shuts down cleanly on [`DiscoveryHandle::stop`] or `Drop`.
pub struct DiscoveryHandle {
    local_addr: SocketAddr,
    stop_flag: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    targets: Arc<Mutex<Vec<SocketAddr>>>,
    device_name: Arc<Mutex<String>>,
}

impl DiscoveryHandle {
    pub fn start(config: DiscoveryConfig, registry: PeerRegistry) -> Result<Self, SyncError> {
        let sock = UdpSocket::bind(config.listen_addr)?;
        Self::start_with_socket(sock, config, registry)
    }

    /// Starts discovery on `config.listen_addr`, falling back to an ephemeral port on the same IP
    /// if the configured port is already bound on this host. Returns `(handle, used_fallback)`.
    pub fn start_with_port_fallback(
        config: DiscoveryConfig,
        registry: PeerRegistry,
    ) -> Result<(Self, bool), SyncError> {
        match UdpSocket::bind(config.listen_addr) {
            Ok(sock) => Ok((Self::start_with_socket(sock, config, registry)?, false)),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && config.listen_addr.port() != 0 => {
                let fallback = SocketAddr::new(config.listen_addr.ip(), 0);
                let sock = UdpSocket::bind(fallback)?;
                Ok((Self::start_with_socket(sock, config, registry)?, true))
            }
            Err(e) => Err(SyncError::Io(e.to_string())),
        }
    }

    fn start_with_socket(
        sock: UdpSocket,
        config: DiscoveryConfig,
        registry: PeerRegistry,
    ) -> Result<Self, SyncError> {
        let local_addr = sock.local_addr()?;
        let _ = sock.set_broadcast(true);
        if let Some(mcast) = config.multicast_addr {
            let _ = sock.join_multicast_v4(&mcast, &Ipv4Addr::UNSPECIFIED);
        }
        sock.set_read_timeout(Some(Duration::from_millis(150)))?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let targets = Arc::new(Mutex::new(config.beacon_targets.clone()));
        let device_name = Arc::new(Mutex::new(config.device_name.clone()));

        let recv_sock = sock.try_clone()?;
        let recv_stop = stop_flag.clone();
        let recv_reg = registry.clone();
        let own_id = config.device_id.clone();

        let listener = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while !recv_stop.load(Ordering::Relaxed) {
                match recv_sock.recv_from(&mut buf) {
                    Ok((n, from)) => {
                        if let Ok(payload) = BeaconPayload::from_json_bytes(&buf[..n]) {
                            if payload.device_id != own_id {
                                recv_reg.upsert_from_beacon(payload, from.ip(), now_ms());
                            }
                        }
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        let send_stop = stop_flag.clone();
        let send_targets = targets.clone();
        let send_name = device_name.clone();
        let broadcaster = std::thread::spawn(move || {
            while !send_stop.load(Ordering::Relaxed) {
                let current_name = send_name.lock().unwrap().clone();
                let payload = BeaconPayload {
                    service: SERVICE_TYPE.to_string(),
                    device_id: config.device_id.clone(),
                    name: current_name,
                    apps: config.apps.clone(),
                    sync_port: config.sync_port,
                    protocol_version: PROTOCOL_VERSION,
                    track_count: config.track_count.load(Ordering::Relaxed),
                    pairing_code: Some(config.pairing_code.clone()),
                };
                if let Ok(bytes) = payload.to_json_bytes() {
                    let tgts = send_targets.lock().unwrap().clone();
                    for addr in tgts {
                        let _ = sock.send_to(&bytes, addr);
                    }
                }
                let steps = (config.interval.as_millis() / 50).max(1);
                for _ in 0..steps {
                    if send_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        });

        Ok(Self {
            local_addr,
            stop_flag,
            threads: vec![listener, broadcaster],
            targets,
            device_name,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Updates the friendly device name broadcast in subsequent UDP discovery beacons.
    pub fn set_device_name(&self, name: impl Into<String>) {
        let name = name.into();
        if !name.trim().is_empty() {
            *self.device_name.lock().unwrap() = name;
        }
    }

    /// Adds a target socket address to receive periodic beacons (useful in loopback tests).
    pub fn add_target(&self, addr: SocketAddr) {
        let mut guard = self.targets.lock().unwrap();
        if !guard.contains(&addr) {
            guard.push(addr);
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

impl Drop for DiscoveryHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Returns the local device hostname or `"Combine-Device"` as a friendly fallback.
pub fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Combine-Device".to_string())
}

/// Derives a stable per-machine device ID from hostname + OS/port.
pub fn default_device_id(name: &str) -> String {
    let digest = sha256_bytes(format!("combine-device:{name}").as_bytes());
    format!("dev-{}", &digest[..12])
}

/// Computes a symmetric 6-digit confirmation code for first-time device pairing.
pub fn derive_pairing_code(device_a: &str, device_b: &str) -> String {
    let (lo, hi) = if device_a <= device_b {
        (device_a, device_b)
    } else {
        (device_b, device_a)
    };
    let digest = sha256_bytes(format!("{lo}|{hi}|combine-sync-v1").as_bytes());
    let num = u32::from_str_radix(&digest[..8], 16).unwrap_or(0) % 1_000_000;
    format!("{num:06}")
}

pub fn default_transfer_port() -> u16 {
    DEFAULT_TRANSFER_PORT
}
