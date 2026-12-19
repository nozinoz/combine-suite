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

/// Standard RFC 6762 mDNS multicast IPv4 address (`224.0.0.251`) and UDP port (`5353`).
pub const DEFAULT_MDNS_ADDR: [u8; 4] = [224, 0, 0, 251];
pub const DEFAULT_MDNS_PORT: u16 = 5353;

const DNS_TYPE_A: u16 = 1;
const DNS_TYPE_PTR: u16 = 12;
const DNS_TYPE_TXT: u16 = 16;
const DNS_TYPE_SRV: u16 = 33;
const DNS_CLASS_IN: u16 = 1;

fn encode_dns_name(name: &str, out: &mut Vec<u8>) -> Result<(), SyncError> {
    let trimmed = name.trim_end_matches('.');
    if trimmed.is_empty() {
        out.push(0);
        return Ok(());
    }
    for label in trimmed.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err(SyncError::Protocol(format!(
                "invalid DNS label length in '{name}'"
            )));
        }
        out.push(bytes.len() as u8);
        out.extend_from_slice(bytes);
    }
    out.push(0);
    Ok(())
}

fn decode_dns_name(packet: &[u8], start: usize) -> Result<(String, usize), SyncError> {
    let mut labels = Vec::new();
    let mut pos = start;
    let mut next_offset = None;
    let mut hops = 0usize;

    loop {
        if pos >= packet.len() {
            return Err(SyncError::Protocol("truncated DNS name".into()));
        }
        let len = packet[pos];
        if (len & 0xC0) == 0xC0 {
            if pos + 1 >= packet.len() {
                return Err(SyncError::Protocol("truncated DNS name pointer".into()));
            }
            let ptr = (((len & 0x3F) as usize) << 8) | (packet[pos + 1] as usize);
            if next_offset.is_none() {
                next_offset = Some(pos + 2);
            }
            pos = ptr;
            hops += 1;
            if hops > 32 {
                return Err(SyncError::Protocol("DNS compression pointer loop".into()));
            }
            continue;
        }
        if len == 0 {
            if next_offset.is_none() {
                next_offset = Some(pos + 1);
            }
            break;
        }
        if (len & 0xC0) != 0 {
            return Err(SyncError::Protocol("invalid DNS label prefix".into()));
        }
        let l = len as usize;
        let end = pos + 1 + l;
        if end > packet.len() {
            return Err(SyncError::Protocol("truncated DNS label".into()));
        }
        labels.push(String::from_utf8_lossy(&packet[pos + 1..end]).to_string());
        pos = end;
    }

    let full = if labels.is_empty() {
        ".".to_string()
    } else {
        format!("{}.", labels.join("."))
    };
    Ok((full, next_offset.unwrap_or(pos + 1)))
}

fn sanitize_dns_instance_label(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    let base = if trimmed.is_empty() { "combine-peer" } else { trimmed };
    base.chars().take(48).collect()
}

/// Builds an RFC 6762 / 6763 mDNS PTR query packet for `_combine-sync._tcp.local.`.
pub fn encode_mdns_service_query() -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&0u16.to_be_bytes()); // ID = 0 per RFC 6762
    out.extend_from_slice(&0x0000u16.to_be_bytes()); // standard query
    out.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT = 1
    out.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT
    out.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT
    out.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT
    let _ = encode_dns_name(SERVICE_TYPE, &mut out);
    out.extend_from_slice(&DNS_TYPE_PTR.to_be_bytes());
    out.extend_from_slice(&DNS_CLASS_IN.to_be_bytes());
    out
}

/// Builds an RFC 6762 / 6763 mDNS announcement packet (`PTR`, `SRV`, `TXT`, and optional `A` record)
/// for `_combine-sync._tcp.local.` carrying [`BeaconPayload`] metadata.
pub fn encode_mdns_service_announcement(
    payload: &BeaconPayload,
    host_ipv4: Option<Ipv4Addr>,
) -> Result<Vec<u8>, SyncError> {
    let instance_label = sanitize_dns_instance_label(&payload.device_id);
    let instance_fqdn = format!("{instance_label}.{SERVICE_TYPE}");
    let host_fqdn = format!("{instance_label}.local.");

    let mut out = Vec::with_capacity(256);
    out.extend_from_slice(&0u16.to_be_bytes()); // ID = 0
    out.extend_from_slice(&0x8400u16.to_be_bytes()); // Response + Authoritative Answer
    out.extend_from_slice(&0u16.to_be_bytes()); // QDCOUNT = 0
    let arcount: u16 = if host_ipv4.is_some() { 3 } else { 2 };
    out.extend_from_slice(&1u16.to_be_bytes()); // ANCOUNT = 1 (PTR)
    out.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT = 0
    out.extend_from_slice(&arcount.to_be_bytes()); // ARCOUNT = SRV + TXT (+ A)

    // Answer 1: PTR _combine-sync._tcp.local. -> <instance>._combine-sync._tcp.local.
    encode_dns_name(SERVICE_TYPE, &mut out)?;
    out.extend_from_slice(&DNS_TYPE_PTR.to_be_bytes());
    out.extend_from_slice(&DNS_CLASS_IN.to_be_bytes());
    out.extend_from_slice(&120u32.to_be_bytes()); // TTL 120s
    let mut ptr_rdata = Vec::new();
    encode_dns_name(&instance_fqdn, &mut ptr_rdata)?;
    out.extend_from_slice(&(ptr_rdata.len() as u16).to_be_bytes());
    out.extend_from_slice(&ptr_rdata);

    // Additional 1: SRV
    encode_dns_name(&instance_fqdn, &mut out)?;
    out.extend_from_slice(&DNS_TYPE_SRV.to_be_bytes());
    out.extend_from_slice(&(0x8000 | DNS_CLASS_IN).to_be_bytes()); // cache-flush
    out.extend_from_slice(&120u32.to_be_bytes());
    let mut srv_rdata = Vec::new();
    srv_rdata.extend_from_slice(&0u16.to_be_bytes()); // priority
    srv_rdata.extend_from_slice(&0u16.to_be_bytes()); // weight
    srv_rdata.extend_from_slice(&payload.sync_port.to_be_bytes());
    encode_dns_name(&host_fqdn, &mut srv_rdata)?;
    out.extend_from_slice(&(srv_rdata.len() as u16).to_be_bytes());
    out.extend_from_slice(&srv_rdata);

    // Additional 2: TXT
    encode_dns_name(&instance_fqdn, &mut out)?;
    out.extend_from_slice(&DNS_TYPE_TXT.to_be_bytes());
    out.extend_from_slice(&(0x8000 | DNS_CLASS_IN).to_be_bytes());
    out.extend_from_slice(&120u32.to_be_bytes());
    let apps_csv = payload.apps.join(",");
    let txt_entries = [
        format!("device_id={}", payload.device_id),
        format!("name={}", payload.name),
        format!("apps={apps_csv}"),
        format!("ver={}", payload.protocol_version),
        format!("tracks={}", payload.track_count),
    ];
    let mut txt_rdata = Vec::new();
    for kv in txt_entries {
        let bytes = kv.as_bytes();
        let len = bytes.len().min(255);
        txt_rdata.push(len as u8);
        txt_rdata.extend_from_slice(&bytes[..len]);
    }
    out.extend_from_slice(&(txt_rdata.len() as u16).to_be_bytes());
    out.extend_from_slice(&txt_rdata);

    // Additional 3 (optional): A
    if let Some(ip) = host_ipv4 {
        encode_dns_name(&host_fqdn, &mut out)?;
        out.extend_from_slice(&DNS_TYPE_A.to_be_bytes());
        out.extend_from_slice(&(0x8000 | DNS_CLASS_IN).to_be_bytes());
        out.extend_from_slice(&120u32.to_be_bytes());
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&ip.octets());
    }

    Ok(out)
}

/// Decoded mDNS `_combine-sync._tcp.local.` packet result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdnsDecodedPacket {
    ServiceQuery,
    ServiceAnnouncement {
        payload: BeaconPayload,
        advertised_ip: Option<Ipv4Addr>,
    },
    Other,
}

/// Decodes a clean-room RFC 6762 / 6763 mDNS packet for `_combine-sync._tcp.local.`.
pub fn decode_mdns_service_packet(buf: &[u8]) -> Result<MdnsDecodedPacket, SyncError> {
    if buf.len() < 12 {
        return Err(SyncError::Protocol("mDNS packet shorter than 12-byte DNS header".into()));
    }
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    let qdcount = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    let ancount = u16::from_be_bytes([buf[6], buf[7]]) as usize;
    let nscount = u16::from_be_bytes([buf[8], buf[9]]) as usize;
    let arcount = u16::from_be_bytes([buf[10], buf[11]]) as usize;

    let is_response = (flags & 0x8000) != 0;
    let mut pos = 12usize;
    let mut has_combine_query = false;

    for _ in 0..qdcount {
        let (qname, next) = decode_dns_name(buf, pos)?;
        pos = next;
        if pos + 4 > buf.len() {
            return Err(SyncError::Protocol("truncated mDNS question".into()));
        }
        let qtype = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        pos += 4;
        if qname.eq_ignore_ascii_case(SERVICE_TYPE) && (qtype == DNS_TYPE_PTR || qtype == 255) {
            has_combine_query = true;
        }
    }

    if !is_response && has_combine_query {
        return Ok(MdnsDecodedPacket::ServiceQuery);
    }

    let mut ptr_instance: Option<String> = None;
    let mut srv_port: Option<u16> = None;
    let mut srv_target: Option<String> = None;
    let mut txt_map: HashMap<String, String> = HashMap::new();
    let mut a_records: HashMap<String, Ipv4Addr> = HashMap::new();

    let total_rr = ancount.saturating_add(nscount).saturating_add(arcount);
    for _ in 0..total_rr {
        if pos >= buf.len() {
            break;
        }
        let (rr_name, next) = decode_dns_name(buf, pos)?;
        pos = next;
        if pos + 10 > buf.len() {
            return Err(SyncError::Protocol("truncated mDNS resource record".into()));
        }
        let rr_type = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        let rdlength = u16::from_be_bytes([buf[pos + 8], buf[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlength > buf.len() {
            return Err(SyncError::Protocol("truncated mDNS rdata".into()));
        }
        let rdata_start = pos;
        let rdata = &buf[rdata_start..rdata_start + rdlength];
        pos += rdlength;

        match rr_type {
            DNS_TYPE_PTR => {
                if rr_name.eq_ignore_ascii_case(SERVICE_TYPE) {
                    if let Ok((inst, _)) = decode_dns_name(buf, rdata_start) {
                        ptr_instance = Some(inst);
                    }
                }
            }
            DNS_TYPE_SRV => {
                if rdata.len() >= 6 {
                    let port = u16::from_be_bytes([rdata[4], rdata[5]]);
                    if let Ok((target, _)) = decode_dns_name(buf, rdata_start + 6) {
                        srv_port = Some(port);
                        srv_target = Some(target.to_ascii_lowercase());
                    }
                }
            }
            DNS_TYPE_TXT => {
                let mut tpos = 0usize;
                while tpos < rdata.len() {
                    let l = rdata[tpos] as usize;
                    tpos += 1;
                    if tpos + l > rdata.len() {
                        break;
                    }
                    let kv = String::from_utf8_lossy(&rdata[tpos..tpos + l]);
                    if let Some((k, v)) = kv.split_once('=') {
                        txt_map.insert(k.to_ascii_lowercase(), v.to_string());
                    }
                    tpos += l;
                }
            }
            DNS_TYPE_A => {
                if rdata.len() == 4 {
                    a_records.insert(
                        rr_name.to_ascii_lowercase(),
                        Ipv4Addr::new(rdata[0], rdata[1], rdata[2], rdata[3]),
                    );
                }
            }
            _ => {}
        }
    }

    let instance_match = ptr_instance
        .as_deref()
        .map(|inst| inst.to_ascii_lowercase().ends_with(&SERVICE_TYPE.to_ascii_lowercase()))
        .unwrap_or(false);
    if !instance_match {
        return Ok(MdnsDecodedPacket::Other);
    }

    let Some(device_id) = txt_map.get("device_id").cloned().filter(|s| !s.is_empty()) else {
        return Ok(MdnsDecodedPacket::Other);
    };
    let Some(sync_port) = srv_port else {
        return Ok(MdnsDecodedPacket::Other);
    };

    let name = txt_map
        .get("name")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| device_id.clone());
    let apps = txt_map
        .get("apps")
        .map(|csv| {
            csv.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let protocol_version = txt_map
        .get("ver")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(PROTOCOL_VERSION);
    let track_count = txt_map
        .get("tracks")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let advertised_ip = srv_target.and_then(|t| a_records.get(&t).copied());

    Ok(MdnsDecodedPacket::ServiceAnnouncement {
        payload: BeaconPayload {
            service: SERVICE_TYPE.to_string(),
            device_id,
            name,
            apps,
            sync_port,
            protocol_version,
            track_count,
            pairing_code: None,
        },
        advertised_ip,
    })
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
    pub mdns_enabled: bool,
    pub mdns_listen_addr: SocketAddr,
    pub mdns_targets: Vec<SocketAddr>,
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
        let mdns_mcast = Ipv4Addr::from(DEFAULT_MDNS_ADDR);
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
            mdns_enabled: true,
            mdns_listen_addr: SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::UNSPECIFIED,
                DEFAULT_MDNS_PORT,
            )),
            mdns_targets: vec![SocketAddr::V4(SocketAddrV4::new(
                mdns_mcast,
                DEFAULT_MDNS_PORT,
            ))],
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
            mdns_enabled: true,
            mdns_listen_addr: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)),
            mdns_targets: Vec::new(),
            interval: Duration::from_millis(100),
            pairing_code: "123456".to_string(),
        }
    }
}

/// Active background discovery service; shuts down cleanly on [`DiscoveryHandle::stop`] or `Drop`.
pub struct DiscoveryHandle {
    local_addr: SocketAddr,
    mdns_local_addr: Option<SocketAddr>,
    stop_flag: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    targets: Arc<Mutex<Vec<SocketAddr>>>,
    mdns_targets: Arc<Mutex<Vec<SocketAddr>>>,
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
        let mdns_targets = Arc::new(Mutex::new(config.mdns_targets.clone()));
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
                        } else if let Ok(MdnsDecodedPacket::ServiceAnnouncement {
                            payload,
                            advertised_ip,
                        }) = decode_mdns_service_packet(&buf[..n])
                        {
                            if payload.device_id != own_id {
                                let ip = advertised_ip.map(IpAddr::V4).unwrap_or_else(|| from.ip());
                                recv_reg.upsert_from_beacon(payload, ip, now_ms());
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

        let mut threads = vec![listener];

        // Optional RFC 6762/6763 `_combine-sync._tcp.local.` mDNS socket (non-fatal if 5353 held).
        let mut mdns_local_addr = None;
        let mut mdns_send_sock: Option<UdpSocket> = None;
        if config.mdns_enabled {
            let bind_res = UdpSocket::bind(config.mdns_listen_addr).or_else(|_| {
                if config.mdns_listen_addr.port() != 0 {
                    UdpSocket::bind(SocketAddr::new(config.mdns_listen_addr.ip(), 0))
                } else {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::AddrInUse,
                        "mdns bind failed",
                    ))
                }
            });
            if let Ok(msock) = bind_res {
                let _ = msock.set_broadcast(true);
                if !config.mdns_listen_addr.ip().is_loopback() {
                    let _ = msock.join_multicast_v4(
                        &Ipv4Addr::from(DEFAULT_MDNS_ADDR),
                        &Ipv4Addr::UNSPECIFIED,
                    );
                }
                let _ = msock.set_read_timeout(Some(Duration::from_millis(150)));
                mdns_local_addr = msock.local_addr().ok();
                if let Ok(m_recv_sock) = msock.try_clone() {
                    mdns_send_sock = Some(msock);
                    let m_stop = stop_flag.clone();
                    let m_reg = registry.clone();
                    let m_own_id = config.device_id.clone();
                    let m_dev_name = device_name.clone();
                    let m_apps = config.apps.clone();
                    let m_sync_port = config.sync_port;
                    let m_track_count = config.track_count.clone();
                    let m_targets = mdns_targets.clone();
                    let m_tx_clone = mdns_send_sock.as_ref().and_then(|s| s.try_clone().ok());

                    threads.push(std::thread::spawn(move || {
                        let mut buf = [0u8; 4096];
                        while !m_stop.load(Ordering::Relaxed) {
                            match m_recv_sock.recv_from(&mut buf) {
                                Ok((n, from)) => match decode_mdns_service_packet(&buf[..n]) {
                                    Ok(MdnsDecodedPacket::ServiceAnnouncement {
                                        payload,
                                        advertised_ip,
                                    }) => {
                                        if payload.device_id != m_own_id {
                                            let ip = advertised_ip
                                                .map(IpAddr::V4)
                                                .unwrap_or_else(|| from.ip());
                                            m_reg.upsert_from_beacon(payload, ip, now_ms());
                                        }
                                    }
                                    Ok(MdnsDecodedPacket::ServiceQuery) => {
                                        if let Some(ref tx_s) = m_tx_clone {
                                            let current_name = m_dev_name.lock().unwrap().clone();
                                            let p = BeaconPayload {
                                                service: SERVICE_TYPE.to_string(),
                                                device_id: m_own_id.clone(),
                                                name: current_name,
                                                apps: m_apps.clone(),
                                                sync_port: m_sync_port,
                                                protocol_version: PROTOCOL_VERSION,
                                                track_count: m_track_count.load(Ordering::Relaxed),
                                                pairing_code: None,
                                            };
                                            if let Ok(resp) = encode_mdns_service_announcement(&p, None) {
                                                let _ = tx_s.send_to(&resp, from);
                                                for t in m_targets.lock().unwrap().iter() {
                                                    let _ = tx_s.send_to(&resp, *t);
                                                }
                                            }
                                        }
                                    }
                                    _ => {}
                                },
                                Err(e)
                                    if e.kind() == std::io::ErrorKind::WouldBlock
                                        || e.kind() == std::io::ErrorKind::TimedOut => {}
                                Err(_) => std::thread::sleep(Duration::from_millis(50)),
                            }
                        }
                    }));
                }
            }
        }

        let send_stop = stop_flag.clone();
        let send_targets = targets.clone();
        let send_mdns_targets = mdns_targets.clone();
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
                if let Some(ref msock) = mdns_send_sock {
                    let mtgts = send_mdns_targets.lock().unwrap().clone();
                    if !mtgts.is_empty() {
                        let mdns_payload = BeaconPayload {
                            pairing_code: None,
                            ..payload
                        };
                        if let Ok(mdns_bytes) =
                            encode_mdns_service_announcement(&mdns_payload, None)
                        {
                            for addr in mtgts {
                                let _ = msock.send_to(&mdns_bytes, addr);
                            }
                        }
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
        threads.push(broadcaster);

        Ok(Self {
            local_addr,
            mdns_local_addr,
            stop_flag,
            threads,
            targets,
            mdns_targets,
            device_name,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn mdns_local_addr(&self) -> Option<SocketAddr> {
        self.mdns_local_addr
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

    /// Adds an mDNS target socket address to receive `_combine-sync._tcp.local.` announcements.
    pub fn add_mdns_target(&self, addr: SocketAddr) {
        let mut guard = self.mdns_targets.lock().unwrap();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdns_service_announcement_and_query_roundtrip_and_loopback_discovery() {
        let payload = BeaconPayload {
            service: SERVICE_TYPE.to_string(),
            device_id: "dev-mini-01".to_string(),
            name: "Studio Mini PC".to_string(),
            apps: vec!["Crate".to_string(), "DECKS".to_string()],
            sync_port: 47422,
            protocol_version: PROTOCOL_VERSION,
            track_count: 1942,
            pairing_code: None,
        };
        let pkt = encode_mdns_service_announcement(&payload, Some(Ipv4Addr::new(192, 168, 1, 50)))
            .unwrap();
        match decode_mdns_service_packet(&pkt).unwrap() {
            MdnsDecodedPacket::ServiceAnnouncement {
                payload: dec,
                advertised_ip,
            } => {
                assert_eq!(dec, payload);
                assert_eq!(advertised_ip, Some(Ipv4Addr::new(192, 168, 1, 50)));
            }
            other => panic!("expected ServiceAnnouncement, got {other:?}"),
        }

        let query = encode_mdns_service_query();
        assert_eq!(
            decode_mdns_service_packet(&query).unwrap(),
            MdnsDecodedPacket::ServiceQuery
        );

        // Live UDP loopback mDNS discovery between two DiscoveryHandle instances
        let reg_a = PeerRegistry::new();
        let reg_b = PeerRegistry::new();
        let cfg_a = DiscoveryConfig::loopback_test("dev-a", "Mini-PC", vec!["Crate".into()], 47422);
        let cfg_b = DiscoveryConfig::loopback_test("dev-b", "YOGA", vec!["DECKS".into()], 47423);
        let mut handle_a = DiscoveryHandle::start(cfg_a, reg_a).unwrap();
        let mut handle_b = DiscoveryHandle::start(cfg_b, reg_b.clone()).unwrap();

        let mdns_b = handle_b.mdns_local_addr().unwrap();
        handle_a.add_mdns_target(mdns_b);

        let mut found = None;
        for _ in 0..40 {
            if let Some(p) = reg_b
                .online_peers(5_000, now_ms())
                .into_iter()
                .find(|p| p.device_id == "dev-a")
            {
                found = Some(p);
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let peer = found.expect("mDNS _combine-sync._tcp.local. announcement should register peer");
        assert_eq!(peer.name, "Mini-PC");
        assert_eq!(peer.sync_port, 47422);

        handle_a.stop();
        handle_b.stop();
    }
}
