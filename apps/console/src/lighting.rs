//! Non-RT Lighting & Show Sync fan-out (`OSC`, `MIDI Clock`, `Art-Net DMX`).
//! Switchable and OFF by default (zero sockets created when disabled).
//! Strictly read-only consumer of `TelemetrySnapshot` (`Scope::Observe`).

use crate::telemetry::TelemetrySnapshot;
use std::net::UdpSocket;

/// Standard MIDI Real-Time Clock bytes.
pub const MIDI_CLOCK_TICK: u8 = 0xF8;
pub const MIDI_CLOCK_START: u8 = 0xFA;
pub const MIDI_CLOCK_STOP: u8 = 0xFC;

/// Art-Net DMX OpCode (`OpOutput` / `OpDmx` = 0x5000 little-endian).
const ARTNET_HEADER: &[u8; 8] = b"Art-Net\0";
const ARTNET_OP_DMX: u16 = 0x5000;
const ARTNET_PROTO_VER: u16 = 14;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LightingConfig {
    pub enabled: bool,
    pub osc_enabled: bool,
    pub osc_target: String,
    pub midi_clock_enabled: bool,
    pub artnet_enabled: bool,
    pub artnet_target: String,
    pub artnet_universe: u16,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            osc_enabled: false,
            osc_target: "127.0.0.1:9000".to_string(),
            midi_clock_enabled: false,
            artnet_enabled: false,
            artnet_target: "127.0.0.1:6454".to_string(),
            artnet_universe: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightingStats {
    pub osc_packets_sent: u64,
    pub artnet_packets_sent: u64,
    pub midi_ticks_emitted: u64,
    pub last_midi_bytes: Vec<u8>,
    pub last_error: Option<String>,
}

/// Encodes an OSC 1.0 string padded to a 4-byte boundary with at least one NUL byte.
fn push_osc_string(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

/// Encodes a single-float OSC message (`/address ,f <f32 BE>`).
pub fn encode_osc_f32(address: &str, value: f32) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 16);
    push_osc_string(&mut buf, address);
    push_osc_string(&mut buf, ",f");
    buf.extend_from_slice(&value.to_be_bytes());
    buf
}

/// Encodes a single-int32 OSC message (`/address ,i <i32 BE>`).
pub fn encode_osc_i32(address: &str, value: i32) -> Vec<u8> {
    let mut buf = Vec::with_capacity(address.len() + 16);
    push_osc_string(&mut buf, address);
    push_osc_string(&mut buf, ",i");
    buf.extend_from_slice(&value.to_be_bytes());
    buf
}

/// Encodes an Art-Net `ArtDmx` packet (18-byte header + 512 DMX channels = 530 bytes).
pub fn encode_artnet_dmx(sequence: u8, universe: u16, channels: &[u8; 512]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(18 + 512);
    pkt.extend_from_slice(ARTNET_HEADER);
    pkt.extend_from_slice(&ARTNET_OP_DMX.to_le_bytes());
    pkt.extend_from_slice(&ARTNET_PROTO_VER.to_be_bytes());
    pkt.push(sequence);
    pkt.push(0); // physical port
    pkt.extend_from_slice(&universe.to_le_bytes());
    pkt.extend_from_slice(&(512u16).to_be_bytes());
    pkt.extend_from_slice(channels);
    pkt
}

/// Derives a 512-channel DMX universe frame from the current telemetry snapshot:
/// - Ch 1: Master level (0..255)
/// - Ch 2: Busy ratio (0..255)
/// - Ch 3: Overload strobe flag (255 if overloaded, 0 otherwise)
/// - Ch 4: Gig mode flag (255 if active, 0 otherwise)
/// - Ch 10+: Per-deck `[playing (0/255), peak (0..255), fader (0..255), stems (0/255)]`
pub fn snapshot_to_dmx(snap: &TelemetrySnapshot) -> [u8; 512] {
    let mut dmx = [0u8; 512];
    dmx[0] = (snap.master_level.clamp(0.0, 1.0) * 255.0).round() as u8;
    dmx[1] = (snap.overload.busy_ratio.clamp(0.0, 1.0) * 255.0).round() as u8;
    dmx[2] = if snap.overload.overloaded { 255 } else { 0 };
    dmx[3] = if snap.gig_mode { 255 } else { 0 };

    for (idx, deck) in snap.decks.iter().take(8).enumerate() {
        let base = 9 + idx * 4;
        if base + 3 < 512 {
            dmx[base] = if deck.playing { 255 } else { 0 };
            dmx[base + 1] = (deck.level_peak.clamp(0.0, 1.0) * 255.0).round() as u8;
            dmx[base + 2] = (deck.fader.clamp(0.0, 1.0) * 255.0).round() as u8;
            dmx[base + 3] = if deck.stems_on { 255 } else { 0 };
        }
    }
    dmx
}

/// Computes MIDI clock real-time bytes for a time delta (`dt_ms`) at `bpm`.
/// MIDI clock runs at 24 PPQN (`ticks_per_sec = bpm / 60.0 * 24.0`).
pub fn advance_midi_clock(
    bpm: f32,
    any_playing: bool,
    was_playing: &mut bool,
    phase_acc: &mut f64,
    dt_ms: u64,
) -> Vec<u8> {
    let mut out = Vec::new();
    if any_playing && !*was_playing {
        out.push(MIDI_CLOCK_START);
        *phase_acc = 0.0;
    } else if !any_playing && *was_playing {
        out.push(MIDI_CLOCK_STOP);
        *phase_acc = 0.0;
    }
    *was_playing = any_playing;

    if any_playing && bpm > 20.0 && bpm < 300.0 && dt_ms > 0 {
        let ticks_per_ms = (bpm as f64 / 60_000.0) * 24.0;
        *phase_acc += ticks_per_ms * (dt_ms as f64);
        let emit = (*phase_acc).floor() as usize;
        *phase_acc -= emit as f64;
        for _ in 0..emit.min(48) {
            out.push(MIDI_CLOCK_TICK);
        }
    }
    out
}

pub struct LightingEngine {
    pub config: LightingConfig,
    pub stats: LightingStats,
    socket: Option<UdpSocket>,
    artnet_seq: u8,
    was_playing: bool,
    midi_phase_acc: f64,
    last_emit_ms: u64,
}

impl Default for LightingEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LightingEngine {
    pub fn new() -> Self {
        Self {
            config: LightingConfig::default(),
            stats: LightingStats::default(),
            socket: None,
            artnet_seq: 1,
            was_playing: false,
            midi_phase_acc: 0.0,
            last_emit_ms: 0,
        }
    }

    /// Emits non-RT OSC, MIDI Clock, and Art-Net DMX packets if enabled.
    /// Zero sockets are opened when `config.enabled` is false.
    pub fn process_snapshot(&mut self, snap: &TelemetrySnapshot, now_ms: u64) {
        if !self.config.enabled {
            self.socket = None;
            self.was_playing = false;
            self.midi_phase_acc = 0.0;
            self.last_emit_ms = now_ms;
            return;
        }

        let dt_ms = if self.last_emit_ms == 0 {
            0
        } else {
            now_ms.saturating_sub(self.last_emit_ms).min(1000)
        };
        self.last_emit_ms = now_ms;

        if self.config.midi_clock_enabled {
            let any_playing = snap.decks.iter().any(|d| d.playing);
            let bytes = advance_midi_clock(
                snap.master_bpm,
                any_playing,
                &mut self.was_playing,
                &mut self.midi_phase_acc,
                dt_ms,
            );
            if !bytes.is_empty() {
                self.stats.midi_ticks_emitted +=
                    bytes.iter().filter(|&&b| b == MIDI_CLOCK_TICK).count() as u64;
                self.stats.last_midi_bytes = bytes;
            }
        }

        let need_udp = self.config.osc_enabled || self.config.artnet_enabled;
        if !need_udp {
            self.socket = None;
            return;
        }

        if self.socket.is_none() {
            match UdpSocket::bind("0.0.0.0:0") {
                Ok(sock) => {
                    let _ = sock.set_nonblocking(true);
                    self.socket = Some(sock);
                    self.stats.last_error = None;
                }
                Err(e) => {
                    self.stats.last_error = Some(format!("UDP bind failed: {e}"));
                    return;
                }
            }
        }

        let Some(sock) = self.socket.as_ref() else {
            return;
        };

        if self.config.osc_enabled {
            let pkt_bpm = encode_osc_f32("/combine/clock/bpm", snap.master_bpm);
            let pkt_lvl = encode_osc_f32("/combine/master/level", snap.master_level);
            let pkt_ovl =
                encode_osc_i32("/combine/health/overloaded", i32::from(snap.overload.overloaded));
            for pkt in [&pkt_bpm, &pkt_lvl, &pkt_ovl] {
                match sock.send_to(pkt, &self.config.osc_target) {
                    Ok(_) => {
                        self.stats.osc_packets_sent += 1;
                    }
                    Err(e) => {
                        self.stats.last_error = Some(format!("OSC send failed: {e}"));
                    }
                }
            }
        }

        if self.config.artnet_enabled {
            let channels = snapshot_to_dmx(snap);
            let pkt = encode_artnet_dmx(self.artnet_seq, self.config.artnet_universe, &channels);
            self.artnet_seq = self.artnet_seq.wrapping_add(1).max(1);
            match sock.send_to(&pkt, &self.config.artnet_target) {
                Ok(_) => {
                    self.stats.artnet_packets_sent += 1;
                }
                Err(e) => {
                    self.stats.last_error = Some(format!("Art-Net send failed: {e}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::demo_snapshot;

    #[test]
    fn disabled_lighting_engine_opens_no_sockets_and_sends_zero_packets() {
        let mut engine = LightingEngine::new();
        let snap = demo_snapshot(1_000_000);
        engine.process_snapshot(&snap, 1_000_000);
        assert!(engine.socket.is_none());
        assert_eq!(engine.stats.osc_packets_sent, 0);
        assert_eq!(engine.stats.artnet_packets_sent, 0);
        assert_eq!(engine.stats.midi_ticks_emitted, 0);
    }

    #[test]
    fn osc_packet_is_4_byte_aligned_with_big_endian_payload() {
        let pkt = encode_osc_f32("/combine/clock/bpm", 126.0);
        assert_eq!(pkt.len() % 4, 0);
        assert!(pkt.starts_with(b"/combine/clock/bpm\0"));
        let tag_pos = pkt.windows(4).position(|w| w == b",f\0\0").unwrap();
        let val = f32::from_be_bytes(pkt[tag_pos + 4..tag_pos + 8].try_into().unwrap());
        assert!((val - 126.0).abs() < 1e-6);
    }

    #[test]
    fn artnet_packet_has_valid_header_universe_and_dmx_channels() {
        let snap = demo_snapshot(5_000);
        let dmx = snapshot_to_dmx(&snap);
        assert_eq!(dmx[0], (0.78_f32 * 255.0).round() as u8);
        assert_eq!(dmx[3], 255); // gig_mode = true
        assert_eq!(dmx[9], 255); // Deck A playing

        let pkt = encode_artnet_dmx(7, 2, &dmx);
        assert_eq!(pkt.len(), 530);
        assert_eq!(&pkt[0..8], b"Art-Net\0");
        assert_eq!(u16::from_le_bytes([pkt[8], pkt[9]]), 0x5000);
        assert_eq!(u16::from_be_bytes([pkt[10], pkt[11]]), 14);
        assert_eq!(pkt[12], 7);
        assert_eq!(u16::from_le_bytes([pkt[14], pkt[15]]), 2);
        assert_eq!(u16::from_be_bytes([pkt[16], pkt[17]]), 512);
    }

    #[test]
    fn midi_clock_emits_start_24ppqn_ticks_and_stop() {
        let mut was_playing = false;
        let mut acc = 0.0;
        // 120 BPM => 2 beats/sec => 48 ticks/sec => 24 ticks in 500 ms
        let b1 = advance_midi_clock(120.0, true, &mut was_playing, &mut acc, 500);
        assert_eq!(b1[0], MIDI_CLOCK_START);
        let ticks = b1.iter().filter(|&&b| b == MIDI_CLOCK_TICK).count();
        assert_eq!(ticks, 24);

        let b2 = advance_midi_clock(120.0, false, &mut was_playing, &mut acc, 50);
        assert_eq!(b2, vec![MIDI_CLOCK_STOP]);
    }

    #[test]
    fn udp_loopback_sends_real_osc_and_artnet_packets() {
        use std::time::Duration;

        let osc_rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let art_rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        osc_rx
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        art_rx
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();

        let mut engine = LightingEngine::new();
        engine.config = LightingConfig {
            enabled: true,
            osc_enabled: true,
            osc_target: osc_rx.local_addr().unwrap().to_string(),
            midi_clock_enabled: true,
            artnet_enabled: true,
            artnet_target: art_rx.local_addr().unwrap().to_string(),
            artnet_universe: 1,
        };

        let snap = demo_snapshot(10_000);
        engine.process_snapshot(&snap, 10_000);
        assert!(engine.stats.last_error.is_none());
        assert_eq!(engine.stats.osc_packets_sent, 3);
        assert_eq!(engine.stats.artnet_packets_sent, 1);

        let mut buf = [0u8; 1024];
        let (n_osc, _) = osc_rx.recv_from(&mut buf).unwrap();
        assert!(buf[..n_osc].starts_with(b"/combine/clock/bpm\0"));

        let (n_art, _) = art_rx.recv_from(&mut buf).unwrap();
        assert_eq!(n_art, 530);
        assert_eq!(&buf[..8], b"Art-Net\0");
        assert_eq!(u16::from_le_bytes([buf[14], buf[15]]), 1);
    }
}
