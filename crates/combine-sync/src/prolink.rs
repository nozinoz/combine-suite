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
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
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
        if !(1..=6).contains(&player_number) {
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
            .find(|p| p.is_master && p.bpm > 0.0 && (1..=4).contains(&p.player_number))
            .or_else(|| {
                self.entries
                    .values()
                    .map(|r| &r.peer)
                    .find(|p| p.is_master && p.bpm > 0.0)
            })
            .or_else(|| {
                self.entries
                    .values()
                    .map(|r| &r.peer)
                    .find(|p| p.is_playing && p.bpm > 0.0)
            })
            .or_else(|| self.entries.values().map(|r| &r.peer).find(|p| p.bpm > 0.0))
    }

    pub fn active_external_master(&self, own_player: u8) -> Option<&ProlinkPeer> {
        self.entries
            .values()
            .map(|r| &r.peer)
            .find(|p| p.player_number != own_player && p.is_master && p.bpm > 0.0)
    }
}

/// Operating role for Combine Link's bidirectional Pro DJ Link state machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProlinkRole {
    /// Passive follower: tracks external CDJ Master tempo and beat phase (`1..=4`).
    #[default]
    Follower,
    /// Active leader: broadcasts Keepalive (`50000`), Beat (`50001`), and Master Status (`50002`).
    Leader,
    /// Automatic arbitration: follows any active external CDJ Master; promotes self to Leader
    /// when local transport is playing and no external Master is present, yielding cleanly on preemption.
    Auto,
}

/// Local transport state used when Combine Link operates as a Pro DJ Link Leader or Auto peer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProlinkTransport {
    pub bpm: f64,
    pub pitch: f64,
    pub playing: bool,
    pub beat_count: u32,
    pub beat_within_bar: u8,
    pub phase: f64,
    pub on_air: bool,
}

impl Default for ProlinkTransport {
    fn default() -> Self {
        Self {
            bpm: 124.0,
            pitch: 0.0,
            playing: false,
            beat_count: 0,
            beat_within_bar: 1,
            phase: 0.0,
            on_air: false,
        }
    }
}

impl ProlinkTransport {
    pub fn effective_bpm(&self) -> f64 {
        if self.bpm <= 0.0 {
            0.0
        } else {
            self.bpm * (1.0 + self.pitch / 100.0)
        }
    }
}

/// Output produced by [`ProlinkSyncMachine::advance`] on each scheduler tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProlinkTickOutput {
    pub beat_packet: Option<ProlinkBeatPacket>,
    pub status_packet: Option<ProlinkStatusPacket>,
    pub acting_master: bool,
}

/// Deterministic bidirectional Pro DJ Link beat-phase leader/follower state machine.
#[derive(Clone, Debug)]
pub struct ProlinkSyncMachine {
    pub role: ProlinkRole,
    pub device_name: String,
    pub player_number: u8,
    pub transport: ProlinkTransport,
    pub is_acting_master: bool,
    beat_progress: f64,
    packet_counter: u32,
    force_status_emit: bool,
}

impl ProlinkSyncMachine {
    pub fn new(device_name: impl Into<String>, player_number: u8, role: ProlinkRole) -> Self {
        let is_acting_master = role == ProlinkRole::Leader;
        Self {
            role,
            device_name: device_name.into(),
            player_number,
            transport: ProlinkTransport::default(),
            is_acting_master,
            beat_progress: 0.0,
            packet_counter: 0,
            force_status_emit: true,
        }
    }

    pub fn set_role(&mut self, role: ProlinkRole) {
        if self.role != role {
            self.role = role;
            self.force_status_emit = true;
            if role == ProlinkRole::Follower {
                self.is_acting_master = false;
            } else if role == ProlinkRole::Leader {
                self.is_acting_master = true;
            }
        }
    }

    pub fn set_transport(
        &mut self,
        bpm: f64,
        playing: bool,
        pitch: f64,
        beat_within_bar: Option<u8>,
    ) {
        if bpm.is_finite() && bpm > 0.0 {
            self.transport.bpm = bpm.clamp(20.0, 300.0);
        }
        if pitch.is_finite() {
            self.transport.pitch = pitch.clamp(-100.0, 100.0);
        }
        if let Some(bwb) = beat_within_bar {
            let clamped = bwb.clamp(1, 4);
            self.transport.beat_within_bar = clamped;
            self.transport.phase = (clamped - 1) as f64;
            self.beat_progress = 0.0;
        }
        if self.transport.playing != playing {
            self.transport.playing = playing;
            self.force_status_emit = true;
        }
    }

    /// Explicitly requests Master authority (switches `Follower`/`Auto` into `Leader`).
    pub fn claim_master(&mut self) {
        self.role = ProlinkRole::Leader;
        self.is_acting_master = true;
        self.force_status_emit = true;
    }

    /// Explicitly yields Master authority back to `Auto` / external CDJs.
    pub fn yield_master(&mut self) {
        if self.role == ProlinkRole::Leader {
            self.role = ProlinkRole::Auto;
        }
        self.is_acting_master = false;
        self.force_status_emit = true;
    }

    /// Evaluates mastership arbitration against active peers in `table`.
    pub fn evaluate_arbitration(&mut self, table: &ProlinkPeerTable) -> bool {
        let prev = self.is_acting_master;
        let ext_master = table.active_external_master(self.player_number);
        self.is_acting_master = match self.role {
            ProlinkRole::Follower => false,
            ProlinkRole::Leader => true,
            ProlinkRole::Auto => {
                if let Some(m) = ext_master {
                    // Yield to any playing external Master; take over if external Master stopped
                    // while local transport is actively playing.
                    !m.is_playing && self.transport.playing
                } else {
                    self.transport.playing
                }
            }
        };
        if prev != self.is_acting_master {
            self.force_status_emit = true;
        }
        self.is_acting_master
    }

    /// Advances the local leader phase by `dt_secs`, emitting a `Beat` packet on integer beat
    /// crossings and a `Status` packet when state changed or `emit_status` is true.
    pub fn advance(
        &mut self,
        dt_secs: f64,
        table: &ProlinkPeerTable,
        emit_status: bool,
    ) -> ProlinkTickOutput {
        let acting_master = self.evaluate_arbitration(table);
        let mut out = ProlinkTickOutput {
            beat_packet: None,
            status_packet: None,
            acting_master,
        };

        let dt = if dt_secs.is_finite() && dt_secs > 0.0 {
            dt_secs.min(1.0)
        } else {
            0.0
        };

        if acting_master && self.transport.playing && self.transport.effective_bpm() > 0.0 {
            let eff_bpm = self.transport.effective_bpm();
            let d_beats = dt * (eff_bpm / 60.0);
            self.beat_progress += d_beats;
            self.transport.phase = (self.transport.phase + d_beats).rem_euclid(4.0);

            if self.beat_progress >= 1.0 {
                let crossed = self.beat_progress.floor() as u32;
                self.beat_progress -= crossed as f64;
                self.transport.beat_count = self.transport.beat_count.saturating_add(crossed);
                let bwb = ((self.transport.beat_count.saturating_sub(1)) % 4) as u8 + 1;
                self.transport.beat_within_bar = bwb;

                let beat_ms = (60_000.0 / eff_bpm.max(1.0)).round() as u32;
                let beats_to_bar = (5 - bwb) as u32;
                out.beat_packet = Some(ProlinkBeatPacket {
                    device_name: self.device_name.clone(),
                    player_number: self.player_number,
                    next_beat_ms: beat_ms,
                    second_beat_ms: beat_ms * 2,
                    next_bar_ms: beat_ms * beats_to_bar,
                    fourth_beat_ms: beat_ms * 4,
                    second_bar_ms: beat_ms * (beats_to_bar + 4),
                    eighth_bar_ms: beat_ms * (beats_to_bar + 28),
                    pitch: self.transport.pitch,
                    bpm: self.transport.bpm,
                    beat_within_bar: bwb,
                });
                self.force_status_emit = true;
            }
        } else if !acting_master {
            if let Some(master) = table.master_peer() {
                if master.bpm > 0.0 {
                    self.transport.bpm = master.bpm;
                    self.transport.pitch = master.pitch;
                }
                self.transport.playing = master.is_playing;
            }
        }

        if (emit_status || self.force_status_emit) && self.role != ProlinkRole::Follower {
            self.force_status_emit = false;
            self.packet_counter = self.packet_counter.wrapping_add(1);
            out.status_packet = Some(ProlinkStatusPacket {
                device_name: self.device_name.clone(),
                player_number: self.player_number,
                is_playing: self.transport.playing,
                is_master: acting_master,
                is_synced: !acting_master && self.transport.playing,
                on_air: self.transport.on_air,
                pitch: self.transport.pitch,
                bpm: self.transport.bpm,
                beat_count: self.transport.beat_count,
                beat_within_bar: self.transport.beat_within_bar,
                packet_counter: self.packet_counter,
            });
        }

        out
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
    pub role: ProlinkRole,
    pub initial_bpm: f64,
    pub announce_interval: Duration,
    pub peer_timeout: Duration,
    pub keepalive_targets: Vec<SocketAddr>,
    pub beat_targets: Vec<SocketAddr>,
    pub status_targets: Vec<SocketAddr>,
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
            role: ProlinkRole::Follower,
            initial_bpm: 124.0,
            announce_interval: Duration::from_millis(1500),
            peer_timeout: Duration::from_secs(5),
            keepalive_targets: Vec::new(),
            beat_targets: Vec::new(),
            status_targets: Vec::new(),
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
            role: ProlinkRole::Follower,
            initial_bpm: 124.0,
            announce_interval: Duration::from_millis(500),
            peer_timeout: Duration::from_secs(5),
            keepalive_targets: Vec::new(),
            beat_targets: Vec::new(),
            status_targets: Vec::new(),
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
    pub role: ProlinkRole,
    pub is_acting_master: bool,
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
    pub keepalive_tx: u64,
    pub beat_tx: u64,
    pub status_tx: u64,
    pub peers: Vec<ProlinkPeer>,
}

struct ProlinkInner {
    status: ProlinkStatus,
    table: ProlinkPeerTable,
    machine: ProlinkSyncMachine,
    estimator: ClockDriftEstimator,
    start_instant: Instant,
    last_beat_instant: Instant,
    last_remote_us: u64,
    peer_timeout: Duration,
    keepalive_targets: Vec<SocketAddr>,
    beat_targets: Vec<SocketAddr>,
    status_targets: Vec<SocketAddr>,
}

impl ProlinkInner {
    fn refresh(&mut self) {
        self.table.prune_stale(self.peer_timeout);
        self.status.peers = self.table.peers();
        let acting_master = self.machine.evaluate_arbitration(&self.table);
        self.status.role = self.machine.role;
        self.status.is_acting_master = acting_master;

        if acting_master {
            self.status.locked = self.machine.transport.effective_bpm() > 0.0;
            self.status.master_player = Some(self.machine.player_number);
            self.status.master_device_name = Some(self.machine.device_name.clone());
            self.status.locked_bpm = self.machine.transport.effective_bpm();
            self.status.beat_count = self.machine.transport.beat_count;
            self.status.beat_within_bar = self.machine.transport.beat_within_bar;
            self.status.phase = self.machine.transport.phase;
            self.status.phase_err_ms = 0.0;
            self.status.drift_ppm = 0.0;
        } else if let Some(master) = self.table.master_peer().cloned() {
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

    fn is_own_packet(&self, player_number: u8, device_name: &str) -> bool {
        player_number == self.machine.player_number
            && (device_name.is_empty() || device_name == self.machine.device_name)
    }

    fn ingest(&mut self, buf: &[u8], from: SocketAddr) {
        let now = Instant::now();
        let Ok(pkt) = decode_prolink_packet(buf) else {
            return;
        };
        match pkt {
            ProlinkPacket::Keepalive(ka) => {
                if self.is_own_packet(ka.player_number, &ka.device_name) {
                    return;
                }
                if self.table.apply_keepalive(&ka, from, now) {
                    self.status.keepalive_rx += 1;
                }
            }
            ProlinkPacket::Beat(beat) => {
                if self.is_own_packet(beat.player_number, &beat.device_name) {
                    return;
                }
                if self.table.apply_beat(&beat, from, now) {
                    self.status.beat_rx += 1;
                    let acting_master = self.machine.evaluate_arbitration(&self.table);
                    let is_active_master = !acting_master
                        && self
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
                if self.is_own_packet(st.player_number, &st.device_name) {
                    return;
                }
                if self.table.apply_status(&st, from, now) {
                    self.status.status_rx += 1;
                }
            }
            ProlinkPacket::Other { .. } => {}
        }
        self.refresh();
    }

    fn interpolated_phase(&self, now: Instant) -> f64 {
        if self.status.is_acting_master {
            return self.machine.transport.phase;
        }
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

/// Active Pro DJ Link UDP listener & bidirectional beat-phase leader/follower service.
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
        let mut machine = ProlinkSyncMachine::new(
            config.device_name.clone(),
            config.player_number,
            config.role,
        );
        machine.set_transport(config.initial_bpm, false, 0.0, None);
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
                    role: config.role,
                    ..Default::default()
                },
                table: ProlinkPeerTable::new(),
                machine,
                estimator: ClockDriftEstimator::new(),
                start_instant: now,
                last_beat_instant: now,
                last_remote_us: 0,
                peer_timeout: config.peer_timeout,
                keepalive_targets: config.keepalive_targets.clone(),
                beat_targets: config.beat_targets.clone(),
                status_targets: config.status_targets.clone(),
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
        let mut machine = ProlinkSyncMachine::new(
            config.device_name.clone(),
            config.player_number,
            config.role,
        );
        machine.set_transport(config.initial_bpm, false, 0.0, None);

        let mut keepalive_targets = config.keepalive_targets.clone();
        let mut beat_targets = config.beat_targets.clone();
        let mut status_targets = config.status_targets.clone();
        if !config.bind_ip.is_loopback() {
            let ka_bcast = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), keepalive_addr.port());
            let beat_bcast = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), beat_addr.port());
            let st_bcast = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), status_addr.port());
            if !keepalive_targets.contains(&ka_bcast) {
                keepalive_targets.push(ka_bcast);
            }
            if !beat_targets.contains(&beat_bcast) {
                beat_targets.push(beat_bcast);
            }
            if !status_targets.contains(&st_bcast) {
                status_targets.push(st_bcast);
            }
        }

        let inner = Arc::new(Mutex::new(ProlinkInner {
            status: ProlinkStatus {
                enabled: true,
                running: true,
                keepalive_addr: Some(keepalive_addr.to_string()),
                beat_addr: Some(beat_addr.to_string()),
                status_addr: Some(status_addr.to_string()),
                port_fallback,
                role: config.role,
                is_acting_master: machine.is_acting_master,
                ..Default::default()
            },
            table: ProlinkPeerTable::new(),
            machine,
            estimator: ClockDriftEstimator::new(),
            start_instant: now,
            last_beat_instant: now,
            last_remote_us: 0,
            peer_timeout: config.peer_timeout,
            keepalive_targets,
            beat_targets,
            status_targets,
        }));

        let stop_flag = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::with_capacity(4);

        let ka_tx_sock = ka_sock.try_clone()?;
        let beat_tx_sock = beat_sock.try_clone()?;
        let st_tx_sock = st_sock.try_clone()?;

        for sock in [ka_sock, beat_sock, st_sock] {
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

        // Bidirectional TX loop: virtual keepalive + leader/auto Beat & Status emitter.
        let tx_stop = Arc::clone(&stop_flag);
        let tx_inner = Arc::clone(&inner);
        let device_name = config.device_name.clone();
        let player_number = config.player_number;
        let interval = config.announce_interval.max(Duration::from_millis(100));
        let local_ip = match config.bind_ip {
            IpAddr::V4(v4) => v4,
            IpAddr::V6(_) => Ipv4Addr::LOCALHOST,
        };
        threads.push(std::thread::spawn(move || {
            let mut last_ka_tx = Instant::now() - interval;
            let mut last_status_tx = Instant::now() - Duration::from_millis(200);
            let mut last_tick = Instant::now();
            while !tx_stop.load(Ordering::Relaxed) {
                let now = Instant::now();
                let dt = now.saturating_duration_since(last_tick).as_secs_f64();
                last_tick = now;

                let send_ka = last_ka_tx.elapsed() >= interval;
                if send_ka {
                    last_ka_tx = now;
                }
                let emit_status = last_status_tx.elapsed() >= Duration::from_millis(200);
                if emit_status {
                    last_status_tx = now;
                }

                let (ka_pkt_opt, ka_targets, tick_out, b_targets, s_targets) = {
                    let mut g = tx_inner.lock().unwrap();
                    let timeout = g.peer_timeout;
                    g.table.prune_stale(timeout);
                    let ProlinkInner {
                        table,
                        machine,
                        keepalive_targets,
                        beat_targets,
                        status_targets,
                        ..
                    } = &mut *g;
                    let tick_out = machine.advance(dt, table, emit_status);
                    let ka_pkt = if send_ka && !keepalive_targets.is_empty() {
                        Some(ProlinkKeepalivePacket {
                            device_name: device_name.clone(),
                            device_kind: 0x03,
                            player_number,
                            mac_addr: [0x02, 0x43, 0x4d, 0x42, 0x4c, player_number],
                            ip_addr: local_ip,
                            peer_count: (table.peers().len() + 1).min(255) as u8,
                        })
                    } else {
                        None
                    };
                    let ka_t = if ka_pkt.is_some() {
                        keepalive_targets.clone()
                    } else {
                        Vec::new()
                    };
                    let b_t = if tick_out.beat_packet.is_some() {
                        beat_targets.clone()
                    } else {
                        Vec::new()
                    };
                    let s_t = if tick_out.status_packet.is_some() {
                        status_targets.clone()
                    } else {
                        Vec::new()
                    };
                    g.refresh();
                    (ka_pkt, ka_t, tick_out, b_t, s_t)
                };

                let mut ka_sent = 0u64;
                if let Some(ka) = ka_pkt_opt {
                    let bytes = ka.encode_bytes();
                    for addr in ka_targets {
                        if ka_tx_sock.send_to(&bytes, addr).is_ok() {
                            ka_sent += 1;
                        }
                    }
                }
                let mut beat_sent = 0u64;
                if let Some(beat) = tick_out.beat_packet {
                    let bytes = beat.encode_bytes();
                    for addr in b_targets {
                        if beat_tx_sock.send_to(&bytes, addr).is_ok() {
                            beat_sent += 1;
                        }
                    }
                }
                let mut status_sent = 0u64;
                if let Some(st) = tick_out.status_packet {
                    let bytes = st.encode_bytes();
                    for addr in s_targets {
                        if st_tx_sock.send_to(&bytes, addr).is_ok() {
                            status_sent += 1;
                        }
                    }
                }

                if ka_sent > 0 || beat_sent > 0 || status_sent > 0 {
                    let mut g = tx_inner.lock().unwrap();
                    g.status.keepalive_tx += ka_sent;
                    g.status.beat_tx += beat_sent;
                    g.status.status_tx += status_sent;
                }

                std::thread::sleep(Duration::from_millis(10));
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

    pub fn set_role(&self, role: ProlinkRole) {
        let mut g = self.inner.lock().unwrap();
        g.machine.set_role(role);
        g.refresh();
    }

    pub fn set_leader_transport(
        &self,
        bpm: f64,
        playing: bool,
        pitch: f64,
        beat_within_bar: Option<u8>,
    ) {
        let mut g = self.inner.lock().unwrap();
        g.machine.set_transport(bpm, playing, pitch, beat_within_bar);
        g.refresh();
    }

    pub fn claim_master(&self) {
        let mut g = self.inner.lock().unwrap();
        g.machine.claim_master();
        g.refresh();
    }

    pub fn yield_master(&self) {
        let mut g = self.inner.lock().unwrap();
        g.machine.yield_master();
        g.refresh();
    }

    pub fn add_peer_targets(
        &self,
        keepalive: SocketAddr,
        beat: SocketAddr,
        status: SocketAddr,
    ) {
        let mut g = self.inner.lock().unwrap();
        if !g.keepalive_targets.contains(&keepalive) {
            g.keepalive_targets.push(keepalive);
        }
        if !g.beat_targets.contains(&beat) {
            g.beat_targets.push(beat);
        }
        if !g.status_targets.contains(&status) {
            g.status_targets.push(status);
        }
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

// ---------------------------------------------------------------------------
// Clean-room CDJ dbserver Port Query & Metadata/Track Query Packet Codec
// ---------------------------------------------------------------------------

/// Standard TCP port used to discover the dynamic CDJ `dbserver` RPC port (`"RemoteDBServer"`).
pub const DEFAULT_DBSERVER_DISCOVERY_PORT: u16 = 12_523;
/// Clean-room Pro DJ Link `dbserver` message framing magic (`UInt32(0x872349ae)`).
pub const DBSERVER_MAGIC: u32 = 0x8723_49AE;
pub const DBSERVER_MAX_ARGS: usize = 12;
pub const DBSERVER_MAX_STRING_UNITS: usize = 4096;
pub const DBSERVER_MAX_BINARY_BYTES: usize = 2 * 1024 * 1024;

pub const DBSERVER_TAG_UINT8: u8 = 0x0f;
pub const DBSERVER_TAG_UINT16: u8 = 0x10;
pub const DBSERVER_TAG_UINT32: u8 = 0x11;
pub const DBSERVER_TAG_BINARY: u8 = 0x14;
pub const DBSERVER_TAG_STRING: u8 = 0x26;

pub const DBSERVER_MSG_SETUP: u16 = 0x0000;
pub const DBSERVER_MSG_TEARDOWN: u16 = 0x0100;
pub const DBSERVER_MSG_METADATA_QUERY: u16 = 0x2002;
pub const DBSERVER_MSG_ARTWORK_QUERY: u16 = 0x2003;
pub const DBSERVER_MSG_WAVEFORM_PREVIEW_QUERY: u16 = 0x2004;
pub const DBSERVER_MSG_BEATGRID_QUERY: u16 = 0x2204;
pub const DBSERVER_MSG_MENU_PREPARE_SUCCESS: u16 = 0x4000;
pub const DBSERVER_MSG_MENU_HEADER: u16 = 0x4001;
pub const DBSERVER_MSG_ARTWORK_RESPONSE: u16 = 0x4002;
pub const DBSERVER_MSG_ERROR: u16 = 0x4003;
pub const DBSERVER_MSG_MENU_ITEM: u16 = 0x4101;
pub const DBSERVER_MSG_MENU_FOOTER: u16 = 0x4201;

/// Media slot identifier on a CDJ/XDJ player (`dbserver` request argument).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DbMediaSlot {
    #[default]
    Unknown = 0,
    Cd = 1,
    Sd = 2,
    Usb = 3,
    Rekordbox = 4,
}

impl DbMediaSlot {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Cd,
            2 => Self::Sd,
            3 => Self::Usb,
            4 => Self::Rekordbox,
            _ => Self::Unknown,
        }
    }
}

/// Typed argument field inside a Pro DJ Link `dbserver` RPC message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbServerField {
    UInt8(u8),
    UInt16(u16),
    UInt32(u32),
    Binary(Vec<u8>),
    String(String),
}

impl DbServerField {
    pub fn tag(&self) -> u8 {
        match self {
            Self::UInt8(_) => DBSERVER_TAG_UINT8,
            Self::UInt16(_) => DBSERVER_TAG_UINT16,
            Self::UInt32(_) => DBSERVER_TAG_UINT32,
            Self::Binary(_) => DBSERVER_TAG_BINARY,
            Self::String(_) => DBSERVER_TAG_STRING,
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        match *self {
            Self::UInt8(v) => Some(v as u32),
            Self::UInt16(v) => Some(v as u32),
            Self::UInt32(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), SyncError> {
        out.push(self.tag());
        match self {
            Self::UInt8(v) => out.push(*v),
            Self::UInt16(v) => out.extend_from_slice(&v.to_be_bytes()),
            Self::UInt32(v) => out.extend_from_slice(&v.to_be_bytes()),
            Self::Binary(bytes) => {
                if bytes.len() > DBSERVER_MAX_BINARY_BYTES {
                    return Err(SyncError::Protocol(format!(
                        "dbserver binary field too large: {} bytes",
                        bytes.len()
                    )));
                }
                out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                out.extend_from_slice(bytes);
            }
            Self::String(s) => {
                let mut units: Vec<u16> = s.encode_utf16().collect();
                units.push(0); // NUL-terminated UTF-16BE clean-room string convention
                if units.len() > DBSERVER_MAX_STRING_UNITS {
                    return Err(SyncError::Protocol(format!(
                        "dbserver string field too long: {} units",
                        units.len()
                    )));
                }
                out.extend_from_slice(&(units.len() as u32).to_be_bytes());
                for u in units {
                    out.extend_from_slice(&u.to_be_bytes());
                }
            }
        }
        Ok(())
    }

    fn decode_at(buf: &[u8], expected_tag: Option<u8>) -> Result<(Self, usize), SyncError> {
        if buf.is_empty() {
            return Err(SyncError::Protocol("unexpected EOF decoding dbserver field".into()));
        }
        let tag = buf[0];
        if let Some(exp) = expected_tag {
            if tag != exp {
                return Err(SyncError::Protocol(format!(
                    "dbserver field tag mismatch: expected 0x{exp:02x}, got 0x{tag:02x}"
                )));
            }
        }
        match tag {
            DBSERVER_TAG_UINT8 => {
                if buf.len() < 2 {
                    return Err(SyncError::Protocol("truncated dbserver UInt8 field".into()));
                }
                Ok((Self::UInt8(buf[1]), 2))
            }
            DBSERVER_TAG_UINT16 => {
                if buf.len() < 3 {
                    return Err(SyncError::Protocol("truncated dbserver UInt16 field".into()));
                }
                Ok((Self::UInt16(u16::from_be_bytes([buf[1], buf[2]])), 3))
            }
            DBSERVER_TAG_UINT32 => {
                if buf.len() < 5 {
                    return Err(SyncError::Protocol("truncated dbserver UInt32 field".into()));
                }
                Ok((
                    Self::UInt32(u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]])),
                    5,
                ))
            }
            DBSERVER_TAG_BINARY => {
                if buf.len() < 5 {
                    return Err(SyncError::Protocol("truncated dbserver Binary header".into()));
                }
                let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
                if len > DBSERVER_MAX_BINARY_BYTES {
                    return Err(SyncError::Protocol(format!(
                        "dbserver Binary length {len} exceeds maximum"
                    )));
                }
                let end = 5usize
                    .checked_add(len)
                    .ok_or_else(|| SyncError::Protocol("dbserver Binary length overflow".into()))?;
                if buf.len() < end {
                    return Err(SyncError::Protocol("truncated dbserver Binary payload".into()));
                }
                Ok((Self::Binary(buf[5..end].to_vec()), end))
            }
            DBSERVER_TAG_STRING => {
                if buf.len() < 5 {
                    return Err(SyncError::Protocol("truncated dbserver String header".into()));
                }
                let units_len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
                if units_len > DBSERVER_MAX_STRING_UNITS {
                    return Err(SyncError::Protocol(format!(
                        "dbserver String units {units_len} exceeds maximum"
                    )));
                }
                let byte_len = units_len
                    .checked_mul(2)
                    .ok_or_else(|| SyncError::Protocol("dbserver String length overflow".into()))?;
                let end = 5usize
                    .checked_add(byte_len)
                    .ok_or_else(|| SyncError::Protocol("dbserver String offset overflow".into()))?;
                if buf.len() < end {
                    return Err(SyncError::Protocol("truncated dbserver String payload".into()));
                }
                let mut units = Vec::with_capacity(units_len);
                for pair in buf[5..end].chunks_exact(2) {
                    units.push(u16::from_be_bytes([pair[0], pair[1]]));
                }
                while units.last() == Some(&0) {
                    units.pop();
                }
                let text = String::from_utf16(&units)
                    .map_err(|e| SyncError::Protocol(format!("invalid dbserver UTF-16BE: {e}")))?;
                Ok((Self::String(text), end))
            }
            other => Err(SyncError::Protocol(format!(
                "unsupported dbserver field tag 0x{other:02x}"
            ))),
        }
    }
}

/// Clean-room Pioneer `dbserver` RPC message envelope.
///
/// Wire layout:
/// - `magic`: `UInt32(0x872349ae)` (5 bytes: `0x11 87 23 49 ae`)
/// - `tx_id`: `UInt32(tx_id)` (5 bytes)
/// - `msg_type`: `UInt16(msg_type)` (3 bytes)
/// - `arg_count`: `UInt8(argc)` (2 bytes)
/// - `arg_tags`: `Binary([u8; 12])` (5 + 12 = 17 bytes)
/// - `args`: `argc` typed [`DbServerField`] items
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbServerMessage {
    pub tx_id: u32,
    pub msg_type: u16,
    pub args: Vec<DbServerField>,
}

impl DbServerMessage {
    pub fn new(tx_id: u32, msg_type: u16, args: Vec<DbServerField>) -> Self {
        Self {
            tx_id,
            msg_type,
            args,
        }
    }

    pub fn setup_request(tx_id: u32, player_number: u8) -> Self {
        Self::new(
            tx_id,
            DBSERVER_MSG_SETUP,
            vec![DbServerField::UInt32(player_number as u32)],
        )
    }

    pub fn teardown_request(tx_id: u32) -> Self {
        Self::new(tx_id, DBSERVER_MSG_TEARDOWN, Vec::new())
    }

    pub fn metadata_query(
        tx_id: u32,
        target_player: u8,
        slot: DbMediaSlot,
        track_id: u32,
    ) -> Self {
        let context = ((target_player as u32) << 24) | ((slot as u32) << 16) | 0x0101;
        Self::new(
            tx_id,
            DBSERVER_MSG_METADATA_QUERY,
            vec![
                DbServerField::UInt32(context),
                DbServerField::UInt32(track_id),
            ],
        )
    }

    pub fn artwork_query(
        tx_id: u32,
        target_player: u8,
        slot: DbMediaSlot,
        artwork_id: u32,
    ) -> Self {
        let context = ((target_player as u32) << 24) | ((slot as u32) << 16) | 0x0400;
        Self::new(
            tx_id,
            DBSERVER_MSG_ARTWORK_QUERY,
            vec![
                DbServerField::UInt32(context),
                DbServerField::UInt32(artwork_id),
            ],
        )
    }

    pub fn beatgrid_query(
        tx_id: u32,
        target_player: u8,
        slot: DbMediaSlot,
        track_id: u32,
    ) -> Self {
        let context = ((target_player as u32) << 24) | ((slot as u32) << 16) | 0x0101;
        Self::new(
            tx_id,
            DBSERVER_MSG_BEATGRID_QUERY,
            vec![
                DbServerField::UInt32(context),
                DbServerField::UInt32(track_id),
            ],
        )
    }

    pub fn menu_prepare_success(tx_id: u32, item_count: u32) -> Self {
        Self::new(
            tx_id,
            DBSERVER_MSG_MENU_PREPARE_SUCCESS,
            vec![
                DbServerField::UInt32(DBSERVER_MSG_METADATA_QUERY as u32),
                DbServerField::UInt32(item_count),
            ],
        )
    }

    pub fn menu_header(tx_id: u32, item_count: u32) -> Self {
        Self::new(
            tx_id,
            DBSERVER_MSG_MENU_HEADER,
            vec![
                DbServerField::UInt32(0),
                DbServerField::UInt32(item_count),
            ],
        )
    }

    pub fn menu_footer(tx_id: u32) -> Self {
        Self::new(tx_id, DBSERVER_MSG_MENU_FOOTER, Vec::new())
    }

    pub fn metadata_item(tx_id: u32, meta: &CdjTrackMetadata) -> Self {
        let bpm_x100 = meta
            .bpm
            .filter(|b| b.is_finite() && *b > 0.0)
            .map(|b| (b * 100.0).round() as u32)
            .unwrap_or(0);
        Self::new(
            tx_id,
            DBSERVER_MSG_MENU_ITEM,
            vec![
                DbServerField::UInt32(meta.track_id),
                DbServerField::UInt8(meta.slot as u8),
                DbServerField::String(meta.title.clone()),
                DbServerField::String(meta.artist.clone()),
                DbServerField::String(meta.album.clone()),
                DbServerField::String(meta.genre.clone()),
                DbServerField::String(meta.key.clone()),
                DbServerField::String(meta.comment.clone()),
                DbServerField::UInt32(bpm_x100),
                DbServerField::UInt32(meta.duration_s.unwrap_or(0)),
                DbServerField::UInt32(meta.artwork_id),
            ],
        )
    }

    pub fn decode_metadata_item(&self) -> Result<CdjTrackMetadata, SyncError> {
        if self.msg_type != DBSERVER_MSG_MENU_ITEM {
            return Err(SyncError::Protocol(format!(
                "expected menu item 0x{DBSERVER_MSG_MENU_ITEM:04x}, got 0x{:04x}",
                self.msg_type
            )));
        }
        if self.args.len() < 11 {
            return Err(SyncError::Protocol(format!(
                "metadata menu item expected 11 fields, got {}",
                self.args.len()
            )));
        }
        let track_id = self.args[0]
            .as_u32()
            .ok_or_else(|| SyncError::Protocol("metadata item missing track_id".into()))?;
        let slot = self.args[1]
            .as_u32()
            .map(|v| DbMediaSlot::from_u8(v as u8))
            .unwrap_or(DbMediaSlot::Unknown);
        let title = self.args[2].as_str().unwrap_or("").to_string();
        let artist = self.args[3].as_str().unwrap_or("").to_string();
        let album = self.args[4].as_str().unwrap_or("").to_string();
        let genre = self.args[5].as_str().unwrap_or("").to_string();
        let key = self.args[6].as_str().unwrap_or("").to_string();
        let comment = self.args[7].as_str().unwrap_or("").to_string();
        let bpm_raw = self.args[8].as_u32().unwrap_or(0);
        let duration_raw = self.args[9].as_u32().unwrap_or(0);
        let artwork_id = self.args[10].as_u32().unwrap_or(0);
        Ok(CdjTrackMetadata {
            track_id,
            slot,
            title,
            artist,
            album,
            genre,
            key,
            comment,
            bpm: (bpm_raw > 0).then(|| bpm_raw as f64 / 100.0),
            duration_s: (duration_raw > 0).then_some(duration_raw),
            artwork_id,
        })
    }

    pub fn encode_bytes(&self) -> Result<Vec<u8>, SyncError> {
        if self.args.len() > DBSERVER_MAX_ARGS {
            return Err(SyncError::Protocol(format!(
                "dbserver message has {} args (max {DBSERVER_MAX_ARGS})",
                self.args.len()
            )));
        }
        let mut out = Vec::with_capacity(64);
        DbServerField::UInt32(DBSERVER_MAGIC).encode_into(&mut out)?;
        DbServerField::UInt32(self.tx_id).encode_into(&mut out)?;
        DbServerField::UInt16(self.msg_type).encode_into(&mut out)?;
        DbServerField::UInt8(self.args.len() as u8).encode_into(&mut out)?;

        let mut tags = [0u8; DBSERVER_MAX_ARGS];
        for (i, arg) in self.args.iter().enumerate() {
            tags[i] = arg.tag();
        }
        DbServerField::Binary(tags.to_vec()).encode_into(&mut out)?;

        for arg in &self.args {
            arg.encode_into(&mut out)?;
        }
        Ok(out)
    }

    pub fn decode_bytes(buf: &[u8]) -> Result<(Self, usize), SyncError> {
        let mut pos = 0usize;
        let (magic_f, n) = DbServerField::decode_at(&buf[pos..], Some(DBSERVER_TAG_UINT32))?;
        pos += n;
        if magic_f.as_u32() != Some(DBSERVER_MAGIC) {
            return Err(SyncError::Protocol(format!(
                "invalid dbserver magic: {:?}",
                magic_f.as_u32()
            )));
        }

        let (tx_f, n) = DbServerField::decode_at(&buf[pos..], Some(DBSERVER_TAG_UINT32))?;
        pos += n;
        let tx_id = tx_f.as_u32().unwrap_or(0);

        let (type_f, n) = DbServerField::decode_at(&buf[pos..], Some(DBSERVER_TAG_UINT16))?;
        pos += n;
        let msg_type = match type_f {
            DbServerField::UInt16(t) => t,
            _ => unreachable!(),
        };

        let (argc_f, n) = DbServerField::decode_at(&buf[pos..], Some(DBSERVER_TAG_UINT8))?;
        pos += n;
        let argc = match argc_f {
            DbServerField::UInt8(c) => c as usize,
            _ => unreachable!(),
        };
        if argc > DBSERVER_MAX_ARGS {
            return Err(SyncError::Protocol(format!(
                "dbserver arg count {argc} exceeds {DBSERVER_MAX_ARGS}"
            )));
        }

        let (tags_f, n) = DbServerField::decode_at(&buf[pos..], Some(DBSERVER_TAG_BINARY))?;
        pos += n;
        let tags = match tags_f {
            DbServerField::Binary(b) => b,
            _ => unreachable!(),
        };
        if tags.len() < argc {
            return Err(SyncError::Protocol(
                "dbserver arg tags shorter than arg count".into(),
            ));
        }

        let mut args = Vec::with_capacity(argc);
        for &tag in tags.iter().take(argc) {
            let (field, consumed) = DbServerField::decode_at(&buf[pos..], Some(tag))?;
            pos += consumed;
            args.push(field);
        }

        Ok((
            Self {
                tx_id,
                msg_type,
                args,
            },
            pos,
        ))
    }
}

/// Decoded CDJ track metadata returned from a Pro DJ Link `dbserver` metadata query.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CdjTrackMetadata {
    pub track_id: u32,
    pub slot: DbMediaSlot,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub key: String,
    pub comment: String,
    pub bpm: Option<f64>,
    pub duration_s: Option<u32>,
    pub artwork_id: u32,
}

/// Port-mapper request sent to CDJ TCP port `12523` (`"RemoteDBServer"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbServerPortQuery {
    pub service_name: String,
}

impl Default for DbServerPortQuery {
    fn default() -> Self {
        Self {
            service_name: "RemoteDBServer".to_string(),
        }
    }
}

impl DbServerPortQuery {
    pub fn encode_bytes(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::with_capacity(32);
        let name_bytes = self.service_name.as_bytes();
        if name_bytes.len() > 256 {
            return Err(SyncError::Protocol("dbserver service name too long".into()));
        }
        out.extend_from_slice(&(name_bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(name_bytes);
        Ok(out)
    }

    pub fn decode_bytes(buf: &[u8]) -> Result<Self, SyncError> {
        if buf.len() < 4 {
            return Err(SyncError::Protocol("truncated dbserver port query".into()));
        }
        let len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        if len > 256 || buf.len() < 4 + len {
            return Err(SyncError::Protocol("invalid dbserver port query length".into()));
        }
        let service_name = String::from_utf8(buf[4..4 + len].to_vec())
            .map_err(|e| SyncError::Protocol(format!("invalid service name utf-8: {e}")))?;
        Ok(Self { service_name })
    }
}

/// Writes a framed [`DbServerMessage`] to a TCP stream.
pub fn write_dbserver_message<W: Write>(
    writer: &mut W,
    msg: &DbServerMessage,
) -> Result<(), SyncError> {
    let bytes = msg.encode_bytes()?;
    writer.write_all(&bytes)?;
    writer.flush()?;
    Ok(())
}

/// Reads a single framed [`DbServerMessage`] from a TCP stream without buffering past frame end.
pub fn read_dbserver_message<R: Read>(reader: &mut R) -> Result<DbServerMessage, SyncError> {
    fn read_field_raw<R: Read>(reader: &mut R) -> Result<(DbServerField, Vec<u8>), SyncError> {
        let mut tag_buf = [0u8; 1];
        reader.read_exact(&mut tag_buf)?;
        let tag = tag_buf[0];
        let mut raw = vec![tag];
        match tag {
            DBSERVER_TAG_UINT8 => {
                let mut b = [0u8; 1];
                reader.read_exact(&mut b)?;
                raw.extend_from_slice(&b);
                Ok((DbServerField::UInt8(b[0]), raw))
            }
            DBSERVER_TAG_UINT16 => {
                let mut b = [0u8; 2];
                reader.read_exact(&mut b)?;
                raw.extend_from_slice(&b);
                Ok((DbServerField::UInt16(u16::from_be_bytes(b)), raw))
            }
            DBSERVER_TAG_UINT32 => {
                let mut b = [0u8; 4];
                reader.read_exact(&mut b)?;
                raw.extend_from_slice(&b);
                Ok((DbServerField::UInt32(u32::from_be_bytes(b)), raw))
            }
            DBSERVER_TAG_BINARY => {
                let mut len_b = [0u8; 4];
                reader.read_exact(&mut len_b)?;
                let len = u32::from_be_bytes(len_b) as usize;
                if len > DBSERVER_MAX_BINARY_BYTES {
                    return Err(SyncError::Protocol("dbserver Binary exceeds max size".into()));
                }
                let mut data = vec![0u8; len];
                reader.read_exact(&mut data)?;
                raw.extend_from_slice(&len_b);
                raw.extend_from_slice(&data);
                Ok((DbServerField::Binary(data), raw))
            }
            DBSERVER_TAG_STRING => {
                let mut len_b = [0u8; 4];
                reader.read_exact(&mut len_b)?;
                let units_len = u32::from_be_bytes(len_b) as usize;
                if units_len > DBSERVER_MAX_STRING_UNITS {
                    return Err(SyncError::Protocol("dbserver String exceeds max units".into()));
                }
                let mut data = vec![0u8; units_len * 2];
                reader.read_exact(&mut data)?;
                raw.extend_from_slice(&len_b);
                raw.extend_from_slice(&data);
                let (f, _) = DbServerField::decode_at(&raw, Some(DBSERVER_TAG_STRING))?;
                Ok((f, raw))
            }
            other => Err(SyncError::Protocol(format!(
                "unsupported dbserver field tag 0x{other:02x}"
            ))),
        }
    }

    let (magic_f, _) = read_field_raw(reader)?;
    if magic_f.as_u32() != Some(DBSERVER_MAGIC) {
        return Err(SyncError::Protocol("invalid dbserver stream magic".into()));
    }
    let (tx_f, _) = read_field_raw(reader)?;
    let tx_id = tx_f
        .as_u32()
        .ok_or_else(|| SyncError::Protocol("expected UInt32 tx_id".into()))?;
    let (type_f, _) = read_field_raw(reader)?;
    let msg_type = match type_f {
        DbServerField::UInt16(t) => t,
        _ => return Err(SyncError::Protocol("expected UInt16 msg_type".into())),
    };
    let (argc_f, _) = read_field_raw(reader)?;
    let argc = match argc_f {
        DbServerField::UInt8(c) => c as usize,
        _ => return Err(SyncError::Protocol("expected UInt8 arg_count".into())),
    };
    if argc > DBSERVER_MAX_ARGS {
        return Err(SyncError::Protocol(format!(
            "dbserver arg count {argc} exceeds {DBSERVER_MAX_ARGS}"
        )));
    }
    let (tags_f, _) = read_field_raw(reader)?;
    let tags = match tags_f {
        DbServerField::Binary(b) => b,
        _ => return Err(SyncError::Protocol("expected Binary arg_tags".into())),
    };
    if tags.len() < argc {
        return Err(SyncError::Protocol(
            "dbserver arg_tags shorter than arg_count".into(),
        ));
    }
    let mut args = Vec::with_capacity(argc);
    for &expected_tag in tags.iter().take(argc) {
        let (field, _) = read_field_raw(reader)?;
        if field.tag() != expected_tag {
            return Err(SyncError::Protocol(format!(
                "dbserver stream tag mismatch: expected 0x{expected_tag:02x}, got 0x{:02x}",
                field.tag()
            )));
        }
        args.push(field);
    }
    Ok(DbServerMessage {
        tx_id,
        msg_type,
        args,
    })
}

/// Queries a CDJ `dbserver` over TCP for a single track's metadata (`Setup` -> `MetadataQuery` -> `Teardown`).
pub fn query_dbserver_track_metadata(
    dbserver_addr: SocketAddr,
    local_player: u8,
    target_player: u8,
    slot: DbMediaSlot,
    track_id: u32,
    timeout: Duration,
) -> Result<CdjTrackMetadata, SyncError> {
    let mut stream = TcpStream::connect_timeout(&dbserver_addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    write_dbserver_message(&mut stream, &DbServerMessage::setup_request(1, local_player))?;
    let setup_reply = read_dbserver_message(&mut stream)?;
    if setup_reply.msg_type == DBSERVER_MSG_ERROR {
        return Err(SyncError::Protocol("dbserver setup rejected".into()));
    }

    write_dbserver_message(
        &mut stream,
        &DbServerMessage::metadata_query(2, target_player, slot, track_id),
    )?;
    let mut found: Option<CdjTrackMetadata> = None;
    for _ in 0..32 {
        let msg = read_dbserver_message(&mut stream)?;
        match msg.msg_type {
            DBSERVER_MSG_MENU_PREPARE_SUCCESS | DBSERVER_MSG_MENU_HEADER => {}
            DBSERVER_MSG_MENU_ITEM => {
                found = Some(msg.decode_metadata_item()?);
            }
            DBSERVER_MSG_MENU_FOOTER => break,
            DBSERVER_MSG_ERROR => {
                return Err(SyncError::Protocol(format!(
                    "dbserver metadata query error for track {track_id}"
                )));
            }
            _ => {}
        }
    }

    let _ = write_dbserver_message(&mut stream, &DbServerMessage::teardown_request(3));
    found.ok_or_else(|| {
        SyncError::Protocol(format!(
            "dbserver returned no metadata item for track {track_id}"
        ))
    })
}

/// Lightweight clean-room CDJ `dbserver` loopback mock responder for testing.
pub struct DbServerMockResponder {
    addr: SocketAddr,
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl DbServerMockResponder {
    pub fn start(tracks: BTreeMap<u32, CdjTrackMetadata>) -> Result<Self, SyncError> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stop_flag);
        let thread = std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                        while let Ok(req) = read_dbserver_message(&mut stream) {
                            match req.msg_type {
                                DBSERVER_MSG_SETUP => {
                                    let _ = write_dbserver_message(
                                        &mut stream,
                                        &DbServerMessage::menu_prepare_success(req.tx_id, 0),
                                    );
                                }
                                DBSERVER_MSG_METADATA_QUERY => {
                                    let track_id =
                                        req.args.get(1).and_then(|f| f.as_u32()).unwrap_or(0);
                                    if let Some(meta) = tracks.get(&track_id) {
                                        let _ = write_dbserver_message(
                                            &mut stream,
                                            &DbServerMessage::menu_header(req.tx_id, 1),
                                        );
                                        let _ = write_dbserver_message(
                                            &mut stream,
                                            &DbServerMessage::metadata_item(req.tx_id, meta),
                                        );
                                        let _ = write_dbserver_message(
                                            &mut stream,
                                            &DbServerMessage::menu_footer(req.tx_id),
                                        );
                                    } else {
                                        let _ = write_dbserver_message(
                                            &mut stream,
                                            &DbServerMessage::new(
                                                req.tx_id,
                                                DBSERVER_MSG_ERROR,
                                                vec![DbServerField::UInt32(track_id)],
                                            ),
                                        );
                                    }
                                }
                                DBSERVER_MSG_TEARDOWN => break,
                                _ => {
                                    let _ = write_dbserver_message(
                                        &mut stream,
                                        &DbServerMessage::new(
                                            req.tx_id,
                                            DBSERVER_MSG_ERROR,
                                            Vec::new(),
                                        ),
                                    );
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(25)),
                }
            }
        });
        Ok(Self {
            addr,
            stop_flag,
            thread: Some(thread),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(40));
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for DbServerMockResponder {
    fn drop(&mut self) {
        self.stop();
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

    #[test]
    fn prolink_sync_machine_bidirectional_leader_follower_arbitration_and_beat_edges() {
        let mut machine = ProlinkSyncMachine::new("Combine-Booth", 5, ProlinkRole::Auto);
        let mut table = ProlinkPeerTable::new();

        // 1. Auto role with local transport playing and no external master -> promotes to Leader.
        machine.set_transport(125.0, true, 0.0, Some(1));
        let t0 = machine.advance(0.0, &table, true);
        assert!(t0.acting_master);
        assert!(t0.status_packet.as_ref().unwrap().is_master);
        assert_eq!(t0.status_packet.as_ref().unwrap().player_number, 5);

        // Advance 0.5s at 125 BPM -> crosses 1.0416 beats -> emits Beat packet #1 (beat 1/4)
        let t1 = machine.advance(0.5, &table, false);
        let beat1 = t1.beat_packet.expect("should emit Beat packet at beat crossing");
        assert_eq!(beat1.player_number, 5);
        assert_eq!(beat1.beat_within_bar, 1);
        assert!((beat1.bpm - 125.0).abs() < 1e-6);

        // Advance another 0.5s -> beat 2/4
        let t2 = machine.advance(0.5, &table, false);
        let beat2 = t2.beat_packet.expect("should emit second Beat packet");
        assert_eq!(beat2.beat_within_bar, 2);

        // 2. External playing CDJ Master on slot 1 preempts Auto mode -> yields cleanly.
        let cdj_addr: SocketAddr = "192.168.10.51:50002".parse().unwrap();
        table.apply_status(
            &ProlinkStatusPacket {
                device_name: "CDJ-3000-1".to_string(),
                player_number: 1,
                is_playing: true,
                is_master: true,
                is_synced: false,
                on_air: true,
                pitch: 0.0,
                bpm: 132.0,
                beat_count: 10,
                beat_within_bar: 3,
                packet_counter: 1,
            },
            cdj_addr,
            Instant::now(),
        );
        let t3 = machine.advance(0.1, &table, true);
        assert!(!t3.acting_master, "Auto must yield when playing CDJ claims Master");
        assert!(t3.beat_packet.is_none());
        let st3 = t3.status_packet.unwrap();
        assert!(!st3.is_master);
        assert!(st3.is_synced);
        assert!((machine.transport.bpm - 132.0).abs() < 1e-6);

        // 3. Explicit claim_master() promotes to Leader regardless of external CDJ.
        machine.claim_master();
        let t4 = machine.advance(0.05, &table, true);
        assert!(t4.acting_master);
        assert_eq!(machine.role, ProlinkRole::Leader);
        assert!(t4.status_packet.unwrap().is_master);

        // 4. yield_master() drops back to Auto and yields to active CDJ again.
        machine.yield_master();
        let t5 = machine.advance(0.05, &table, true);
        assert!(!t5.acting_master);
        assert_eq!(machine.role, ProlinkRole::Auto);
    }

    #[test]
    fn prolink_bidirectional_udp_loopback_leader_to_follower_and_cdj_preemption() {
        let mut leader_cfg = ProlinkConfig::loopback_test("Combine-Leader");
        leader_cfg.role = ProlinkRole::Auto;
        leader_cfg.player_number = 5;
        leader_cfg.initial_bpm = 130.0;
        let mut leader = ProlinkHandle::start(leader_cfg).unwrap();

        let mut follower_cfg = ProlinkConfig::loopback_test("Combine-Follower");
        follower_cfg.role = ProlinkRole::Follower;
        follower_cfg.player_number = 6;
        let mut follower = ProlinkHandle::start(follower_cfg).unwrap();

        leader.add_peer_targets(
            follower.keepalive_addr().unwrap(),
            follower.beat_addr().unwrap(),
            follower.status_addr().unwrap(),
        );
        leader.set_leader_transport(130.0, true, 0.0, Some(1));

        let mut locked = None;
        for _ in 0..50 {
            let st = follower.status();
            if st.locked && st.master_player == Some(5) && st.beat_count >= 1 {
                locked = Some(st);
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let f_st = locked.expect("follower ProlinkHandle should lock to virtual Leader over UDP");
        assert!((f_st.locked_bpm - 130.0).abs() < 0.1);
        assert!(f_st.beat_rx >= 1);
        assert!(f_st.status_rx >= 1);
        assert!(leader.status().is_acting_master);
        assert!(leader.status().beat_tx >= 1);

        // Now an external CDJ player 1 enters as playing Master at 122.0 BPM -> Auto leader yields.
        let mut cdj1 = ProlinkEmulatorPlayer::new(
            1,
            "CDJ-3000-Live",
            122.0,
            leader.keepalive_addr().unwrap(),
            leader.beat_addr().unwrap(),
            leader.status_addr().unwrap(),
        )
        .unwrap();
        cdj1.is_master = true;
        cdj1.is_playing = true;
        cdj1.step_and_send_beat().unwrap();

        let mut yielded = None;
        for _ in 0..40 {
            let lst = leader.status();
            if !lst.is_acting_master && lst.master_player == Some(1) {
                yielded = Some(lst);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let y_st = yielded.expect("Auto leader should yield to active external CDJ Master");
        assert!((y_st.locked_bpm - 122.0).abs() < 0.1);

        leader.stop();
        follower.stop();
    }

    #[test]
    fn cdj_dbserver_packet_codec_roundtrip_and_tcp_metadata_query() {
        // 1. Port query codec
        let pq = DbServerPortQuery::default();
        let pq_bytes = pq.encode_bytes().unwrap();
        assert_eq!(DbServerPortQuery::decode_bytes(&pq_bytes).unwrap(), pq);

        // 2. Setup / MetadataQuery / ArtworkQuery / BeatGridQuery / MenuItem roundtrips
        let setup = DbServerMessage::setup_request(1, 5);
        let (setup_dec, n1) = DbServerMessage::decode_bytes(&setup.encode_bytes().unwrap()).unwrap();
        assert_eq!(setup_dec, setup);
        assert_eq!(n1, setup.encode_bytes().unwrap().len());

        let query = DbServerMessage::metadata_query(42, 1, DbMediaSlot::Usb, 1337);
        let q_bytes = query.encode_bytes().unwrap();
        let (q_dec, _) = DbServerMessage::decode_bytes(&q_bytes).unwrap();
        assert_eq!(q_dec, query);

        let art_q = DbServerMessage::artwork_query(43, 1, DbMediaSlot::Sd, 99);
        assert_eq!(
            DbServerMessage::decode_bytes(&art_q.encode_bytes().unwrap())
                .unwrap()
                .0,
            art_q
        );

        let grid_q = DbServerMessage::beatgrid_query(44, 2, DbMediaSlot::Rekordbox, 777);
        assert_eq!(
            DbServerMessage::decode_bytes(&grid_q.encode_bytes().unwrap())
                .unwrap()
                .0,
            grid_q
        );

        // 3. CdjTrackMetadata MenuItem roundtrip (including non-ASCII UTF-16BE characters)
        let meta = CdjTrackMetadata {
            track_id: 1337,
            slot: DbMediaSlot::Usb,
            title: "Club Anthem (Café Mix)".to_string(),
            artist: "DJ Combine".to_string(),
            album: "Night Sessions".to_string(),
            genre: "Melodic Techno".to_string(),
            key: "8A".to_string(),
            comment: "Peak drop cue @ 01:04".to_string(),
            bpm: Some(128.5),
            duration_s: Some(372),
            artwork_id: 501,
        };
        let item_msg = DbServerMessage::metadata_item(42, &meta);
        let (item_dec, _) =
            DbServerMessage::decode_bytes(&item_msg.encode_bytes().unwrap()).unwrap();
        let decoded_meta = item_dec.decode_metadata_item().unwrap();
        assert_eq!(decoded_meta, meta);

        // 4. Reject invalid magic or truncated packets cleanly
        let mut corrupt = q_bytes.clone();
        corrupt[1] ^= 0xFF;
        assert!(DbServerMessage::decode_bytes(&corrupt).is_err());
        assert!(DbServerMessage::decode_bytes(&q_bytes[..8]).is_err());

        // 5. Full TCP loopback dbserver query against DbServerMockResponder
        let mut tracks = BTreeMap::new();
        tracks.insert(1337, meta.clone());
        let mut server = DbServerMockResponder::start(tracks).unwrap();
        let fetched = query_dbserver_track_metadata(
            server.local_addr(),
            5,
            1,
            DbMediaSlot::Usb,
            1337,
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(fetched, meta);
        assert!(query_dbserver_track_metadata(
            server.local_addr(),
            5,
            1,
            DbMediaSlot::Usb,
            9999,
            Duration::from_secs(2),
        )
        .is_err());
        server.stop();
    }
}
