//! Clean-room Pioneer / Pro DJ Link UDP keepalive (`50000`) & beat/status (`50001`/`50002`)
//! codec, peer table, and tempo/beat-phase follower (`V2-069` / `V2-098`).
//!
//! Implemented strictly from public clean-room wire-format documentation:
//! - Standard 10-byte header magic `Qspt1WmJOL`
//! - Port `50000`: device keepalive / announcement (`0x06`, 54 bytes)
//! - Port `50001`: beat timing packet (`0x28`, 96 bytes)
//! - Port `50002`: CDJ status packet (`0x0a`, 212 bytes)

use crate::protocol::{now_ms, SyncError};
use crate::stage_link::ClockDriftEstimator;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Standard 10-byte Pro DJ Link UDP header magic (`Qspt1WmJOL`).
pub const PROLINK_MAGIC: [u8; 10] = *b"Qspt1WmJOL";

/// Standard UDP port for Pro DJ Link device announcement / keepalive.
pub const DEFAULT_PROLINK_KEEPALIVE_PORT: u16 = 50_000;
/// Standard UDP port for Pro DJ Link beat packets.
pub const DEFAULT_PROLINK_BEAT_PORT: u16 = 50_001;
/// Standard UDP port for Pro DJ Link CDJ/mixer status packets.
pub const DEFAULT_PROLINK_STATUS_PORT: u16 = 50_002;

pub const PROLINK_PKT_KEEPALIVE: u8 = 0x06;
pub const PROLINK_PKT_STATUS: u8 = 0x0a;
pub const PROLINK_PKT_BEAT: u8 = 0x28;

pub const PROLINK_KEEPALIVE_SIZE: usize = 54;
pub const PROLINK_BEAT_SIZE: usize = 96;
pub const PROLINK_STATUS_MIN_SIZE: usize = 204;
pub const PROLINK_STATUS_SIZE: usize = 212;

/// Neutral pitch value (`1.0x` / `0.00%`) in Pro DJ Link fixed-point format (`0x0010_0000`).
pub const PROLINK_NEUTRAL_PITCH_RAW: u32 = 0x0010_0000;

const STATUS_FLAG_ON_AIR: u8 = 0x08;
const STATUS_FLAG_SYNC: u8 = 0x10;
const STATUS_FLAG_MASTER: u8 = 0x20;
const STATUS_FLAG_PLAY: u8 = 0x40;

fn encode_device_name(name: &str) -> [u8; 20] {
    let mut out = [0u8; 20];
    let bytes = name.as_bytes();
    let len = bytes.len().min(20);
    out[..len].copy_from_slice(&bytes[..len]);
    out
}

fn decode_device_name(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).trim().to_string()
}

/// Converts pitch percentage (e.g. `+2.5` for +2.5%, `-4.0` for -4.0%) to Pro DJ Link `u32` pitch.
pub fn pitch_percent_to_raw(pitch_percent: f64) -> u32 {
    if !pitch_percent.is_finite() {
        return PROLINK_NEUTRAL_PITCH_RAW;
    }
    let ratio = (1.0 + pitch_percent / 100.0).clamp(0.0, 4.0);
    (ratio * PROLINK_NEUTRAL_PITCH_RAW as f64).round() as u32
}

/// Converts Pro DJ Link `u32` pitch (`0x0010_0000` = 0%) to pitch percentage.
pub fn raw_to_pitch_percent(raw: u32) -> f64 {
    if raw == 0 {
        return 0.0;
    }
    ((raw as f64 / PROLINK_NEUTRAL_PITCH_RAW as f64) - 1.0) * 100.0
}

fn bpm_to_u16(bpm: f64) -> u16 {
    if !bpm.is_finite() || bpm <= 0.0 {
        0xFFFF
    } else {
        (bpm * 100.0).round().clamp(1.0, 65_534.0) as u16
    }
}

fn u16_to_bpm(raw: u16) -> f64 {
    if raw == 0xFFFF || raw == 0 {
        0.0
    } else {
        raw as f64 / 100.0
    }
}

fn validate_header(buf: &[u8], min_len: usize) -> Result<u8, SyncError> {
    if buf.len() < min_len {
        return Err(SyncError::Protocol(format!(
            "prolink packet too short: {} bytes (need at least {min_len})",
            buf.len()
        )));
    }
    if buf[0..10] != PROLINK_MAGIC {
        return Err(SyncError::Protocol("invalid prolink header magic".into()));
    }
    Ok(buf[10])
}

/// Pro DJ Link keepalive / device announcement packet (`50000`, type `0x06`, 54 bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProlinkKeepalivePacket {
    pub device_name: String,
    pub device_kind: u8,
    pub player_number: u8,
    pub mac_addr: [u8; 6],
    pub ip_addr: Ipv4Addr,
    pub peer_count: u8,
}

impl ProlinkKeepalivePacket {
    pub fn encode_bytes(&self) -> [u8; PROLINK_KEEPALIVE_SIZE] {
        let mut out = [0u8; PROLINK_KEEPALIVE_SIZE];
        out[0..10].copy_from_slice(&PROLINK_MAGIC);
        out[10] = PROLINK_PKT_KEEPALIVE;
        out[11] = 0x00;
        out[12..32].copy_from_slice(&encode_device_name(&self.device_name));
        out[32] = 0x01;
        out[33] = 0x02;
        out[34] = 0x00;
        out[35] = PROLINK_KEEPALIVE_SIZE as u8;
        out[36] = self.player_number;
        out[37] = 0x00;
        out[38..44].copy_from_slice(&self.mac_addr);
        out[44..48].copy_from_slice(&self.ip_addr.octets());
        out[48] = self.peer_count.max(1);
        out[52] = if self.device_kind == 0 {
            0x01
        } else {
            self.device_kind
        };
        out
    }

    pub fn decode_bytes(buf: &[u8]) -> Result<Self, SyncError> {
        let pkt_type = validate_header(buf, PROLINK_KEEPALIVE_SIZE)?;
        if pkt_type != PROLINK_PKT_KEEPALIVE {
            return Err(SyncError::Protocol(format!(
                "expected keepalive packet 0x{PROLINK_PKT_KEEPALIVE:02x}, got 0x{pkt_type:02x}"
            )));
        }
        let mut mac_addr = [0u8; 6];
        mac_addr.copy_from_slice(&buf[38..44]);
        let ip_addr = Ipv4Addr::new(buf[44], buf[45], buf[46], buf[47]);
        Ok(Self {
            device_name: decode_device_name(&buf[12..32]),
            device_kind: buf[52],
            player_number: buf[36],
            mac_addr,
            ip_addr,
            peer_count: buf[48],
        })
    }
}

/// Pro DJ Link beat timing packet (`50001`, type `0x28`, 96 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct ProlinkBeatPacket {
    pub device_name: String,
    pub player_number: u8,
    pub next_beat_ms: u32,
    pub second_beat_ms: u32,
    pub next_bar_ms: u32,
    pub fourth_beat_ms: u32,
    pub second_bar_ms: u32,
    pub eighth_bar_ms: u32,
    /// Pitch percentage offset (`0.0` = neutral, `+2.0` = +2%).
    pub pitch: f64,
    /// Base track BPM (`128.00`).
    pub bpm: f64,
    /// Beat position within a 4/4 bar (`1..=4`, or `0` if unknown).
    pub beat_within_bar: u8,
}

impl ProlinkBeatPacket {
    pub fn effective_bpm(&self) -> f64 {
        if self.bpm <= 0.0 {
            0.0
        } else {
            self.bpm * (1.0 + self.pitch / 100.0)
        }
    }

    pub fn encode_bytes(&self) -> [u8; PROLINK_BEAT_SIZE] {
        let mut out = [0u8; PROLINK_BEAT_SIZE];
        out[0..10].copy_from_slice(&PROLINK_MAGIC);
        out[10] = PROLINK_PKT_BEAT;
        out[11..31].copy_from_slice(&encode_device_name(&self.device_name));
        out[31] = 0x01;
        out[32] = 0x00;
        out[33] = self.player_number;
        out[34..36].copy_from_slice(&60u16.to_be_bytes());
        out[36..40].copy_from_slice(&self.next_beat_ms.to_be_bytes());
        out[40..44].copy_from_slice(&self.second_beat_ms.to_be_bytes());
        out[44..48].copy_from_slice(&self.next_bar_ms.to_be_bytes());
        out[48..52].copy_from_slice(&self.fourth_beat_ms.to_be_bytes());
        out[52..56].copy_from_slice(&self.second_bar_ms.to_be_bytes());
        out[56..60].copy_from_slice(&self.eighth_bar_ms.to_be_bytes());
        out[84..88].copy_from_slice(&pitch_percent_to_raw(self.pitch).to_be_bytes());
        out[90..92].copy_from_slice(&bpm_to_u16(self.bpm).to_be_bytes());
        out[92] = self.beat_within_bar;
        out[95] = self.player_number;
        out
    }

    pub fn decode_bytes(buf: &[u8]) -> Result<Self, SyncError> {
        let pkt_type = validate_header(buf, PROLINK_BEAT_SIZE)?;
        if pkt_type != PROLINK_PKT_BEAT {
            return Err(SyncError::Protocol(format!(
                "expected beat packet 0x{PROLINK_PKT_BEAT:02x}, got 0x{pkt_type:02x}"
            )));
        }
        let pitch_raw = u32::from_be_bytes(buf[84..88].try_into().unwrap());
        let bpm_raw = u16::from_be_bytes(buf[90..92].try_into().unwrap());
        Ok(Self {
            device_name: decode_device_name(&buf[11..31]),
            player_number: buf[33],
            next_beat_ms: u32::from_be_bytes(buf[36..40].try_into().unwrap()),
            second_beat_ms: u32::from_be_bytes(buf[40..44].try_into().unwrap()),
            next_bar_ms: u32::from_be_bytes(buf[44..48].try_into().unwrap()),
            fourth_beat_ms: u32::from_be_bytes(buf[48..52].try_into().unwrap()),
            second_bar_ms: u32::from_be_bytes(buf[52..56].try_into().unwrap()),
            eighth_bar_ms: u32::from_be_bytes(buf[56..60].try_into().unwrap()),
            pitch: raw_to_pitch_percent(pitch_raw),
            bpm: u16_to_bpm(bpm_raw),
            beat_within_bar: buf[92],
        })
    }
}

/// Pro DJ Link CDJ status packet (`50002`, type `0x0a`, 212 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct ProlinkStatusPacket {
    pub device_name: String,
    pub player_number: u8,
    pub is_playing: bool,
    pub is_master: bool,
    pub is_synced: bool,
    pub on_air: bool,
    /// Pitch percentage offset (`0.0` = neutral).
    pub pitch: f64,
    /// Base track BPM.
    pub bpm: f64,
    pub beat_count: u32,
    pub beat_within_bar: u8,
    pub packet_counter: u32,
}

impl ProlinkStatusPacket {
    pub fn effective_bpm(&self) -> f64 {
        if self.bpm <= 0.0 {
            0.0
        } else {
            self.bpm * (1.0 + self.pitch / 100.0)
        }
    }

    pub fn encode_bytes(&self) -> [u8; PROLINK_STATUS_SIZE] {
        let mut out = [0u8; PROLINK_STATUS_SIZE];
        out[0..10].copy_from_slice(&PROLINK_MAGIC);
        out[10] = PROLINK_PKT_STATUS;
        out[11..31].copy_from_slice(&encode_device_name(&self.device_name));
        out[31] = 0x01;
        out[32] = 0x03;
        out[33] = self.player_number;
        out[34..36].copy_from_slice(&((PROLINK_STATUS_SIZE - 36) as u16).to_be_bytes());
        out[36] = self.player_number;

        let mut flags = 0u8;
        if self.on_air {
            flags |= STATUS_FLAG_ON_AIR;
        }
        if self.is_synced {
            flags |= STATUS_FLAG_SYNC;
        }
        if self.is_master {
            flags |= STATUS_FLAG_MASTER;
        }
        if self.is_playing {
            flags |= STATUS_FLAG_PLAY;
        }
        out[137] = flags;
        out[140..144].copy_from_slice(&pitch_percent_to_raw(self.pitch).to_be_bytes());
        out[146..148].copy_from_slice(&bpm_to_u16(self.bpm).to_be_bytes());
        out[160..164].copy_from_slice(&self.beat_count.to_be_bytes());
        out[166] = self.beat_within_bar;
        out[200..204].copy_from_slice(&self.packet_counter.to_be_bytes());
        out
    }

    pub fn decode_bytes(buf: &[u8]) -> Result<Self, SyncError> {
        let pkt_type = validate_header(buf, PROLINK_STATUS_MIN_SIZE)?;
        if pkt_type != PROLINK_PKT_STATUS {
            return Err(SyncError::Protocol(format!(
                "expected status packet 0x{PROLINK_PKT_STATUS:02x}, got 0x{pkt_type:02x}"
            )));
        }
        let flags = buf[137];
        let pitch_raw = u32::from_be_bytes(buf[140..144].try_into().unwrap());
        let bpm_raw = u16::from_be_bytes(buf[146..148].try_into().unwrap());
        let beat_count = u32::from_be_bytes(buf[160..164].try_into().unwrap());
        let packet_counter = u32::from_be_bytes(buf[200..204].try_into().unwrap());
        Ok(Self {
            device_name: decode_device_name(&buf[11..31]),
            player_number: buf[33],
            is_playing: (flags & STATUS_FLAG_PLAY) != 0,
            is_master: (flags & STATUS_FLAG_MASTER) != 0,
            is_synced: (flags & STATUS_FLAG_SYNC) != 0,
            on_air: (flags & STATUS_FLAG_ON_AIR) != 0,
            pitch: raw_to_pitch_percent(pitch_raw),
            bpm: u16_to_bpm(bpm_raw),
            beat_count,
            beat_within_bar: buf[166],
            packet_counter,
        })
    }
}

/// Decoded Pro DJ Link packet across UDP ports `50000`, `50001`, and `50002`.
#[derive(Clone, Debug, PartialEq)]
pub enum ProlinkPacket {
    Keepalive(ProlinkKeepalivePacket),
    Beat(ProlinkBeatPacket),
    Status(ProlinkStatusPacket),
    Other { packet_type: u8 },
}

pub fn decode_prolink_packet(buf: &[u8]) -> Result<ProlinkPacket, SyncError> {
    let pkt_type = validate_header(buf, 11)?;
    match pkt_type {
        PROLINK_PKT_KEEPALIVE => Ok(ProlinkPacket::Keepalive(
            ProlinkKeepalivePacket::decode_bytes(buf)?,
        )),
        PROLINK_PKT_BEAT => Ok(ProlinkPacket::Beat(ProlinkBeatPacket::decode_bytes(buf)?)),
        PROLINK_PKT_STATUS => Ok(ProlinkPacket::Status(ProlinkStatusPacket::decode_bytes(
            buf,
        )?)),
        other => Ok(ProlinkPacket::Other { packet_type: other }),
    }
}

/// Live peer entry in the Pro DJ Link player table (player numbers `1..=4`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProlinkPeer {
    pub player_number: u8,
    pub device_name: String,
    pub bpm: f64,
    pub pitch: f64,
    pub beat_count: u32,
    pub beat_within_bar: u8,
    pub is_master: bool,
    pub on_air: bool,
    pub is_playing: bool,
    pub addr: String,
    pub last_seen_ms: i64,
}

impl ProlinkPeer {
    pub fn effective_bpm(&self) -> f64 {
        if self.bpm <= 0.0 {
            0.0
        } else {
            self.bpm * (1.0 + self.pitch / 100.0)
        }
    }
}

struct PeerRecord {
    peer: ProlinkPeer,
    last_seen: Instant,
}

/// Peer table tracking active Pro DJ Link players `1..=4`.
#[derive(Default)]
pub struct ProlinkPeerTable {
    entries: BTreeMap<u8, PeerRecord>,
}

impl ProlinkPeerTable {
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_player(&mut self, player_number: u8, now: Instant) -> Option<&mut PeerRecord> {
        if !(1..=4).contains(&player_number) {
            return None;
        }
        Some(
            self.entries
                .entry(player_number)
                .or_insert_with(|| PeerRecord {
                    peer: ProlinkPeer {
                        player_number,
                        beat_within_bar: 1,
                        ..Default::default()
                    },
                    last_seen: now,
                }),
        )
    }

    pub fn apply_keepalive(
        &mut self,
        pkt: &ProlinkKeepalivePacket,
        from: SocketAddr,
        now: Instant,
    ) -> bool {
        let Some(rec) = self.ensure_player(pkt.player_number, now) else {
            return false;
        };
        rec.last_seen = now;
        if !pkt.device_name.is_empty() {
            rec.peer.device_name = pkt.device_name.clone();
        }
        rec.peer.addr = from.ip().to_string();
        rec.peer.last_seen_ms = now_ms();
        true
    }

    pub fn apply_beat(&mut self, pkt: &ProlinkBeatPacket, from: SocketAddr, now: Instant) -> bool {
        let Some(rec) = self.ensure_player(pkt.player_number, now) else {
            return false;
        };
        rec.last_seen = now;
        if !pkt.device_name.is_empty() {
            rec.peer.device_name = pkt.device_name.clone();
        }
        if pkt.bpm > 0.0 {
            rec.peer.bpm = pkt.bpm;
        }
        rec.peer.pitch = pkt.pitch;
        if (1..=4).contains(&pkt.beat_within_bar) {
            rec.peer.beat_within_bar = pkt.beat_within_bar;
        }
        rec.peer.beat_count = rec.peer.beat_count.saturating_add(1);
        rec.peer.is_playing = true;
        rec.peer.addr = from.ip().to_string();
        rec.peer.last_seen_ms = now_ms();
        true
    }

    pub fn apply_status(
        &mut self,
        pkt: &ProlinkStatusPacket,
        from: SocketAddr,
        now: Instant,
    ) -> bool {
        let Some(rec) = self.ensure_player(pkt.player_number, now) else {
            return false;
        };
        rec.last_seen = now;
        if !pkt.device_name.is_empty() {
            rec.peer.device_name = pkt.device_name.clone();
        }
        if pkt.bpm > 0.0 {
            rec.peer.bpm = pkt.bpm;
        }
        rec.peer.pitch = pkt.pitch;
        if pkt.beat_count > 0 {
            rec.peer.beat_count = pkt.beat_count;
        }
        if (1..=4).contains(&pkt.beat_within_bar) {
            rec.peer.beat_within_bar = pkt.beat_within_bar;
        }
        rec.peer.is_master = pkt.is_master;
        rec.peer.on_air = pkt.on_air;
        rec.peer.is_playing = pkt.is_playing;
        rec.peer.addr = from.ip().to_string();
        rec.peer.last_seen_ms = now_ms();
        true
    }

    pub fn prune_stale(&mut self, timeout: Duration) {
        self.entries.retain(|_, r| r.last_seen.elapsed() <= timeout);
    }

    pub fn peers(&self) -> Vec<ProlinkPeer> {
        self.entries.values().map(|r| r.peer.clone()).collect()
    }

    pub fn master_peer(&self) -> Option<&ProlinkPeer> {
        self.entries
            .values()
            .map(|r| &r.peer)
            .find(|p| p.is_master && p.bpm > 0.0)
            .or_else(|| {
                self.entries
                    .values()
                    .map(|r| &r.peer)
                    .find(|p| p.is_playing && p.bpm > 0.0)
            })
            .or_else(|| self.entries.values().map(|r| &r.peer).find(|p| p.bpm > 0.0))
    }
}

/// Configuration for [`ProlinkHandle`].
#[derive(Clone, Debug)]
pub struct ProlinkConfig {
    pub enabled: bool,
    pub bind_ip: IpAddr,
    pub keepalive_port: u16,
    pub beat_port: u16,
    pub status_port: u16,
    pub device_name: String,
    /// Virtual player number advertised by Combine Link (`5` by default so CDJ slots `1..=4` remain dedicated to players).
    pub player_number: u8,
    pub announce_interval: Duration,
    pub peer_timeout: Duration,
}

impl Default for ProlinkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_ip: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            keepalive_port: DEFAULT_PROLINK_KEEPALIVE_PORT,
            beat_port: DEFAULT_PROLINK_BEAT_PORT,
            status_port: DEFAULT_PROLINK_STATUS_PORT,
            device_name: "Combine-Link".to_string(),
            player_number: 5,
            announce_interval: Duration::from_millis(1500),
            peer_timeout: Duration::from_secs(5),
        }
    }
}

impl ProlinkConfig {
    pub fn loopback_test(device_name: &str) -> Self {
        Self {
            enabled: true,
            bind_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
            keepalive_port: 0,
            beat_port: 0,
            status_port: 0,
            device_name: device_name.to_string(),
            player_number: 5,
            announce_interval: Duration::from_millis(500),
            peer_timeout: Duration::from_secs(5),
        }
    }
}

/// Live Pro DJ Link status snapshot exposed for Combine Link UI & IPC status.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProlinkStatus {
    pub enabled: bool,
    pub running: bool,
    pub keepalive_addr: Option<String>,
    pub beat_addr: Option<String>,
    pub status_addr: Option<String>,
    pub port_fallback: bool,
    pub locked: bool,
    pub master_player: Option<u8>,
    pub master_device_name: Option<String>,
    pub locked_bpm: f64,
    pub beat_count: u32,
    pub beat_within_bar: u8,
    pub phase: f64,
    pub phase_err_ms: f64,
    pub drift_ppm: f64,
    pub keepalive_rx: u64,
    pub beat_rx: u64,
    pub status_rx: u64,
    pub peers: Vec<ProlinkPeer>,
}

struct ProlinkInner {
    status: ProlinkStatus,
    table: ProlinkPeerTable,
    estimator: ClockDriftEstimator,
    start_instant: Instant,
    last_beat_instant: Instant,
    last_remote_us: u64,
    peer_timeout: Duration,
}

impl ProlinkInner {
    fn refresh(&mut self) {
        self.table.prune_stale(self.peer_timeout);
        self.status.peers = self.table.peers();
        if let Some(master) = self.table.master_peer().cloned() {
            let eff_bpm = master.effective_bpm();
            self.status.locked = eff_bpm > 0.0;
            self.status.master_player = Some(master.player_number);
            self.status.master_device_name = Some(master.device_name.clone());
            self.status.locked_bpm = eff_bpm;
            if master.beat_count > 0 {
                self.status.beat_count = master.beat_count;
            }
            if (1..=4).contains(&master.beat_within_bar) {
                self.status.beat_within_bar = master.beat_within_bar;
            }
        } else {
            self.status.locked = false;
            self.status.master_player = None;
            self.status.master_device_name = None;
            self.status.locked_bpm = 0.0;
        }
    }

    fn ingest(&mut self, buf: &[u8], from: SocketAddr) {
        let now = Instant::now();
        let Ok(pkt) = decode_prolink_packet(buf) else {
            return;
        };
        match pkt {
            ProlinkPacket::Keepalive(ka) => {
                if self.table.apply_keepalive(&ka, from, now) {
                    self.status.keepalive_rx += 1;
                }
            }
            ProlinkPacket::Beat(beat) => {
                if self.table.apply_beat(&beat, from, now) {
                    self.status.beat_rx += 1;
                    let is_active_master = self
                        .table
                        .master_peer()
                        .map(|m| m.player_number == beat.player_number)
                        .unwrap_or(true);
                    if is_active_master {
                        let local_us = self.start_instant.elapsed().as_micros() as u64;
                        let target_phase = if (1..=4).contains(&beat.beat_within_bar) {
                            (beat.beat_within_bar - 1) as f64
                        } else {
                            0.0
                        };
                        let current_phase = self.interpolated_phase(now);
                        let eff_bpm = beat.effective_bpm();
                        let elapsed_s = now
                            .saturating_duration_since(self.last_beat_instant)
                            .as_secs_f64();
                        if self.estimator.sample_count > 0 && eff_bpm > 0.0 {
                            let expected_delta_us = (elapsed_s * 1_000_000.0).round() as u64;
                            self.last_remote_us =
                                self.last_remote_us.saturating_add(expected_delta_us);
                            self.estimator.observe_timing(self.last_remote_us, local_us);
                        } else {
                            self.last_remote_us = local_us;
                            self.estimator.observe_timing(local_us, local_us);
                        }
                        let blend = if self.estimator.sample_count <= 1 {
                            1.0
                        } else {
                            0.85
                        };
                        let aligned = self.estimator.align_phase(
                            current_phase,
                            target_phase,
                            eff_bpm,
                            4.0,
                            blend,
                        );
                        self.status.phase = aligned;
                        self.status.phase_err_ms = self.estimator.phase_err_ms;
                        self.status.drift_ppm = self.estimator.drift_ppm;
                        self.last_beat_instant = now;
                    }
                }
            }
            ProlinkPacket::Status(st) => {
                if self.table.apply_status(&st, from, now) {
                    self.status.status_rx += 1;
                }
            }
            ProlinkPacket::Other { .. } => {}
        }
        self.refresh();
    }

    fn interpolated_phase(&self, now: Instant) -> f64 {
        if !self.status.locked || self.status.locked_bpm <= 0.0 {
            return self.status.phase;
        }
        let master_playing = self
            .status
            .master_player
            .and_then(|pn| self.status.peers.iter().find(|p| p.player_number == pn))
            .map(|p| p.is_playing)
            .unwrap_or(false);
        if !master_playing {
            return self.status.phase;
        }
        let dt = now.saturating_duration_since(self.last_beat_instant).as_secs_f64();
        let d_beats = dt * (self.status.locked_bpm / 60.0);
        (self.status.phase + d_beats).rem_euclid(4.0)
    }
}

fn bind_udp_with_fallback(ip: IpAddr, port: u16) -> Result<(UdpSocket, bool), SyncError> {
    match UdpSocket::bind(SocketAddr::new(ip, port)) {
        Ok(s) => Ok((s, false)),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && port != 0 => {
            let s = UdpSocket::bind(SocketAddr::new(ip, 0))?;
            Ok((s, true))
        }
        Err(e) => Err(SyncError::Io(e.to_string())),
    }
}

/// Active Pro DJ Link UDP listener & tempo/phase follower service.
/// When disabled (`enabled = false`), binds zero sockets.
pub struct ProlinkHandle {
    keepalive_addr: Option<SocketAddr>,
    beat_addr: Option<SocketAddr>,
    status_addr: Option<SocketAddr>,
    stop_flag: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    inner: Arc<Mutex<ProlinkInner>>,
}

impl ProlinkHandle {
    pub fn disabled(config: &ProlinkConfig) -> Self {
        let now = Instant::now();
        Self {
            keepalive_addr: None,
            beat_addr: None,
            status_addr: None,
            stop_flag: Arc::new(AtomicBool::new(true)),
            threads: Vec::new(),
            inner: Arc::new(Mutex::new(ProlinkInner {
                status: ProlinkStatus {
                    enabled: false,
                    running: false,
                    ..Default::default()
                },
                table: ProlinkPeerTable::new(),
                estimator: ClockDriftEstimator::new(),
                start_instant: now,
                last_beat_instant: now,
                last_remote_us: 0,
                peer_timeout: config.peer_timeout,
            })),
        }
    }

    pub fn start(config: ProlinkConfig) -> Result<Self, SyncError> {
        if !config.enabled {
            return Ok(Self::disabled(&config));
        }

        let (ka_sock, ka_fb) = bind_udp_with_fallback(config.bind_ip, config.keepalive_port)?;
        let (beat_sock, beat_fb) = bind_udp_with_fallback(config.bind_ip, config.beat_port)?;
        let (st_sock, st_fb) = bind_udp_with_fallback(config.bind_ip, config.status_port)?;

        for sock in [&ka_sock, &beat_sock, &st_sock] {
            let _ = sock.set_broadcast(true);
            sock.set_read_timeout(Some(Duration::from_millis(25)))?;
        }

        let keepalive_addr = ka_sock.local_addr()?;
        let beat_addr = beat_sock.local_addr()?;
        let status_addr = st_sock.local_addr()?;
        let port_fallback = ka_fb || beat_fb || st_fb;

        let now = Instant::now();
        let inner = Arc::new(Mutex::new(ProlinkInner {
            status: ProlinkStatus {
                enabled: true,
                running: true,
                keepalive_addr: Some(keepalive_addr.to_string()),
                beat_addr: Some(beat_addr.to_string()),
                status_addr: Some(status_addr.to_string()),
                port_fallback,
                ..Default::default()
            },
            table: ProlinkPeerTable::new(),
            estimator: ClockDriftEstimator::new(),
            start_instant: now,
            last_beat_instant: now,
            last_remote_us: 0,
            peer_timeout: config.peer_timeout,
        }));

        let stop_flag = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::with_capacity(4);

        for sock in [ka_sock.try_clone()?, beat_sock, st_sock] {
            let stop = Arc::clone(&stop_flag);
            let shared = Arc::clone(&inner);
            threads.push(std::thread::spawn(move || {
                let mut buf = [0u8; 512];
                while !stop.load(Ordering::Relaxed) {
                    match sock.recv_from(&mut buf) {
                        Ok((n, from)) => {
                            let mut g = shared.lock().unwrap();
                            g.ingest(&buf[..n], from);
                        }
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut => {}
                        Err(_) => std::thread::sleep(Duration::from_millis(15)),
                    }
                }
            }));
        }

        // Virtual follower keepalive announcer (advertises Combine Link as virtual player).
        let tx_stop = Arc::clone(&stop_flag);
        let tx_inner = Arc::clone(&inner);
        let device_name = config.device_name.clone();
        let player_number = config.player_number;
        let interval = config.announce_interval.max(Duration::from_millis(100));
        let bcast_target = SocketAddr::new(
            if config.bind_ip.is_loopback() {
                IpAddr::V4(Ipv4Addr::LOCALHOST)
            } else {
                IpAddr::V4(Ipv4Addr::BROADCAST)
            },
            keepalive_addr.port(),
        );
        let local_ip = match config.bind_ip {
            IpAddr::V4(v4) => v4,
            IpAddr::V6(_) => Ipv4Addr::LOCALHOST,
        };
        threads.push(std::thread::spawn(move || {
            let mut last_tx = Instant::now() - interval;
            while !tx_stop.load(Ordering::Relaxed) {
                if last_tx.elapsed() >= interval {
                    last_tx = Instant::now();
                    let peer_count = {
                        let mut g = tx_inner.lock().unwrap();
                        g.refresh();
                        (g.status.peers.len() + 1).min(255) as u8
                    };
                    let ka = ProlinkKeepalivePacket {
                        device_name: device_name.clone(),
                        device_kind: 0x03,
                        player_number,
                        mac_addr: [0x02, 0x43, 0x4d, 0x42, 0x4c, player_number],
                        ip_addr: local_ip,
                        peer_count,
                    };
                    if !bcast_target.ip().is_loopback() {
                        let _ = ka_sock.send_to(&ka.encode_bytes(), bcast_target);
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }));

        Ok(Self {
            keepalive_addr: Some(keepalive_addr),
            beat_addr: Some(beat_addr),
            status_addr: Some(status_addr),
            stop_flag,
            threads,
            inner,
        })
    }

    pub fn keepalive_addr(&self) -> Option<SocketAddr> {
        self.keepalive_addr
    }

    pub fn beat_addr(&self) -> Option<SocketAddr> {
        self.beat_addr
    }

    pub fn status_addr(&self) -> Option<SocketAddr> {
        self.status_addr
    }

    /// Feeds a raw UDP packet directly into the follower state (also used in tests).
    pub fn ingest_packet(&self, buf: &[u8], from: SocketAddr) {
        let mut g = self.inner.lock().unwrap();
        g.ingest(buf, from);
    }

    pub fn status(&self) -> ProlinkStatus {
        let mut g = self.inner.lock().unwrap();
        g.refresh();
        let mut st = g.status.clone();
        st.phase = g.interpolated_phase(Instant::now());
        st
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        {
            let mut g = self.inner.lock().unwrap();
            g.status.running = false;
        }
        for h in self.threads.drain(..) {
            let _ = h.join();
        }
    }
}

impl Drop for ProlinkHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Clean-room Pro DJ Link virtual CDJ player emulator for UDP loopback testing.
pub struct ProlinkEmulatorPlayer {
    sock: UdpSocket,
    pub player_number: u8,
    pub device_name: String,
    pub bpm: f64,
    pub pitch: f64,
    pub beat_count: u32,
    pub beat_within_bar: u8,
    pub is_master: bool,
    pub on_air: bool,
    pub is_playing: bool,
    packet_counter: u32,
    keepalive_target: SocketAddr,
    beat_target: SocketAddr,
    status_target: SocketAddr,
}

impl ProlinkEmulatorPlayer {
    pub fn new(
        player_number: u8,
        device_name: impl Into<String>,
        bpm: f64,
        keepalive_target: SocketAddr,
        beat_target: SocketAddr,
        status_target: SocketAddr,
    ) -> Result<Self, SyncError> {
        let sock = UdpSocket::bind("127.0.0.1:0")?;
        Ok(Self {
            sock,
            player_number,
            device_name: device_name.into(),
            bpm,
            pitch: 0.0,
            beat_count: 0,
            beat_within_bar: 1,
            is_master: false,
            on_air: false,
            is_playing: true,
            packet_counter: 0,
            keepalive_target,
            beat_target,
            status_target,
        })
    }

    pub fn send_keepalive(&self) -> Result<(), SyncError> {
        let pkt = ProlinkKeepalivePacket {
            device_name: self.device_name.clone(),
            device_kind: 0x01,
            player_number: self.player_number,
            mac_addr: [0x02, 0x50, 0x44, 0x4a, 0x00, self.player_number],
            ip_addr: Ipv4Addr::LOCALHOST,
            peer_count: 2,
        };
        self.sock.send_to(&pkt.encode_bytes(), self.keepalive_target)?;
        Ok(())
    }

    pub fn send_status(&mut self) -> Result<(), SyncError> {
        self.packet_counter = self.packet_counter.wrapping_add(1);
        let pkt = ProlinkStatusPacket {
            device_name: self.device_name.clone(),
            player_number: self.player_number,
            is_playing: self.is_playing,
            is_master: self.is_master,
            is_synced: !self.is_master,
            on_air: self.on_air,
            pitch: self.pitch,
            bpm: self.bpm,
            beat_count: self.beat_count,
            beat_within_bar: self.beat_within_bar,
            packet_counter: self.packet_counter,
        };
        self.sock.send_to(&pkt.encode_bytes(), self.status_target)?;
        Ok(())
    }

    /// Advances one beat (`beat_count += 1`, wraps `beat_within_bar` `1..=4`) and transmits
    /// both the `50001` Beat packet and updated `50002` Status packet.
    pub fn step_and_send_beat(&mut self) -> Result<(), SyncError> {
        self.beat_count = self.beat_count.saturating_add(1);
        self.beat_within_bar = ((self.beat_count - 1) % 4) as u8 + 1;
        let eff = (self.bpm * (1.0 + self.pitch / 100.0)).max(1.0);
        let beat_ms = (60_000.0 / eff).round() as u32;
        let beats_to_bar = (5 - self.beat_within_bar) as u32;
        let beat_pkt = ProlinkBeatPacket {
            device_name: self.device_name.clone(),
            player_number: self.player_number,
            next_beat_ms: beat_ms,
            second_beat_ms: beat_ms * 2,
            next_bar_ms: beat_ms * beats_to_bar,
            fourth_beat_ms: beat_ms * 4,
            second_bar_ms: beat_ms * (beats_to_bar + 4),
            eighth_bar_ms: beat_ms * (beats_to_bar + 28),
            pitch: self.pitch,
            bpm: self.bpm,
            beat_within_bar: self.beat_within_bar,
        };
        self.sock.send_to(&beat_pkt.encode_bytes(), self.beat_target)?;
        self.send_status()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prolink_keepalive_beat_status_codec_roundtrip() {
        let ka = ProlinkKeepalivePacket {
            device_name: "CDJ-3000".to_string(),
            device_kind: 0x01,
            player_number: 2,
            mac_addr: [0x00, 0x11, 0x22, 0x33, 0x44, 0x55],
            ip_addr: Ipv4Addr::new(192, 168, 10, 52),
            peer_count: 3,
        };
        let ka_bytes = ka.encode_bytes();
        assert_eq!(&ka_bytes[0..10], b"Qspt1WmJOL");
        assert_eq!(ka_bytes[10], PROLINK_PKT_KEEPALIVE);
        assert_eq!(ProlinkKeepalivePacket::decode_bytes(&ka_bytes).unwrap(), ka);

        let beat = ProlinkBeatPacket {
            device_name: "CDJ-3000".to_string(),
            player_number: 1,
            next_beat_ms: 468,
            second_beat_ms: 937,
            next_bar_ms: 1406,
            fourth_beat_ms: 1875,
            second_bar_ms: 3281,
            eighth_bar_ms: 14531,
            pitch: 2.5,
            bpm: 128.0,
            beat_within_bar: 3,
        };
        let beat_bytes = beat.encode_bytes();
        assert_eq!(&beat_bytes[0..10], b"Qspt1WmJOL");
        assert_eq!(beat_bytes[10], PROLINK_PKT_BEAT);
        let decoded_beat = ProlinkBeatPacket::decode_bytes(&beat_bytes).unwrap();
        assert_eq!(decoded_beat.player_number, 1);
        assert_eq!(decoded_beat.device_name, "CDJ-3000");
        assert!((decoded_beat.bpm - 128.0).abs() < 1e-6);
        assert!((decoded_beat.pitch - 2.5).abs() < 0.001);
        assert_eq!(decoded_beat.beat_within_bar, 3);
        assert!((decoded_beat.effective_bpm() - 131.2).abs() < 0.01);

        let status = ProlinkStatusPacket {
            device_name: "CDJ-2000NXS2".to_string(),
            player_number: 4,
            is_playing: true,
            is_master: true,
            is_synced: false,
            on_air: true,
            pitch: -1.5,
            bpm: 124.0,
            beat_count: 64,
            beat_within_bar: 4,
            packet_counter: 99,
        };
        let status_bytes = status.encode_bytes();
        assert_eq!(&status_bytes[0..10], b"Qspt1WmJOL");
        assert_eq!(status_bytes[10], PROLINK_PKT_STATUS);
        let decoded_status = ProlinkStatusPacket::decode_bytes(&status_bytes).unwrap();
        assert_eq!(decoded_status.player_number, 4);
        assert_eq!(decoded_status.device_name, "CDJ-2000NXS2");
        assert!(decoded_status.is_playing);
        assert!(decoded_status.is_master);
        assert!(decoded_status.on_air);
        assert!((decoded_status.bpm - 124.0).abs() < 1e-6);
        assert!((decoded_status.pitch - (-1.5)).abs() < 0.001);
        assert_eq!(decoded_status.beat_count, 64);
        assert_eq!(decoded_status.beat_within_bar, 4);
        assert_eq!(decoded_status.packet_counter, 99);
    }

    #[test]
    fn prolink_disabled_opens_zero_sockets() {
        let cfg = ProlinkConfig::default();
        assert!(!cfg.enabled);
        let handle = ProlinkHandle::start(cfg).unwrap();
        assert!(handle.keepalive_addr().is_none());
        assert!(handle.beat_addr().is_none());
        assert!(handle.status_addr().is_none());
        let st = handle.status();
        assert!(!st.enabled);
        assert!(!st.running);
        assert!(st.peers.is_empty());
    }

    #[test]
    fn prolink_loopback_two_emulated_players_and_follower_lock_tempo_and_beat_phase() {
        let mut follower =
            ProlinkHandle::start(ProlinkConfig::loopback_test("Combine-Link-Follower")).unwrap();
        let ka_addr = follower.keepalive_addr().unwrap();
        let beat_addr = follower.beat_addr().unwrap();
        let st_addr = follower.status_addr().unwrap();

        let mut p1 =
            ProlinkEmulatorPlayer::new(1, "CDJ-3000-A", 128.0, ka_addr, beat_addr, st_addr)
                .unwrap();
        p1.is_master = true;
        p1.on_air = true;
        p1.pitch = 2.0; // effective BPM = 130.56

        let mut p2 =
            ProlinkEmulatorPlayer::new(2, "CDJ-3000-B", 128.0, ka_addr, beat_addr, st_addr)
                .unwrap();
        p2.is_master = false;
        p2.on_air = false;
        p2.pitch = 2.0;

        p1.send_keepalive().unwrap();
        p2.send_keepalive().unwrap();
        p1.send_status().unwrap();
        p2.send_status().unwrap();

        // Advance 4 beats on Player 1 (Master) and Player 2 (Synced peer)
        for _ in 0..4 {
            p1.step_and_send_beat().unwrap();
            p2.step_and_send_beat().unwrap();
            std::thread::sleep(Duration::from_millis(25));
        }

        let mut locked_status = None;
        for _ in 0..40 {
            let st = follower.status();
            if st.locked && st.peers.len() == 2 && st.beat_count >= 4 {
                locked_status = Some(st);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let st = locked_status.expect("follower should lock to two emulated Pro DJ Link players");
        assert_eq!(st.peers.len(), 2);
        assert_eq!(st.master_player, Some(1));
        assert_eq!(st.master_device_name.as_deref(), Some("CDJ-3000-A"));
        assert!((st.locked_bpm - 130.56).abs() < 0.05);
        assert_eq!(st.beat_count, 4);
        assert_eq!(st.beat_within_bar, 4);
        // Phase on beat 4 (beat_within_bar == 4) should be near 3.0..4.0
        assert!(
            (st.phase - 3.0).abs() < 0.6 || st.phase >= 2.8,
            "unexpected follower phase {} on beat 4",
            st.phase
        );
        assert!(st.keepalive_rx >= 2);
        assert!(st.beat_rx >= 8);
        assert!(st.status_rx >= 8);

        let peer1 = st.peers.iter().find(|p| p.player_number == 1).unwrap();
        assert!(peer1.is_master);
        assert!(peer1.on_air);
        assert_eq!(peer1.device_name, "CDJ-3000-A");
        assert_eq!(peer1.beat_within_bar, 4);

        let peer2 = st.peers.iter().find(|p| p.player_number == 2).unwrap();
        assert!(!peer2.is_master);
        assert!(!peer2.on_air);
        assert_eq!(peer2.device_name, "CDJ-3000-B");

        // Now hand Master over to Player 2 at 124.0 BPM (-1.0% pitch -> 122.76 BPM) and beat 1 of bar
        p1.is_master = false;
        p1.on_air = false;
        p2.is_master = true;
        p2.on_air = true;
        p2.bpm = 124.0;
        p2.pitch = -1.0;
        p1.send_status().unwrap();
        p2.step_and_send_beat().unwrap();

        let mut handoff = None;
        for _ in 0..40 {
            let s = follower.status();
            if s.master_player == Some(2) && (s.locked_bpm - 122.76).abs() < 0.1 {
                handoff = Some(s);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let s2 = handoff.expect("follower should track master handoff to player 2");
        assert_eq!(s2.master_device_name.as_deref(), Some("CDJ-3000-B"));
        assert_eq!(s2.beat_within_bar, 1);

        follower.stop();
    }
}
