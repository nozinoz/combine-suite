//! Master-clock beat/phase sync receiver (`CLNK` / `LinkClock` / `combine-link`) and
//! `AudioLink` JSON preset bank + `DECKS` E-H stem-chop macro trigger export (`Part 1 #6`).

use crate::groovebox::GrooveboxPattern;
use crate::presets::SynthPresetBank;
use combine_engine::audiolink::AudioLinkClock;
use combine_engine::link_clock::{LinkClock, LinkDiscovery};
use combine_api::audiolink::AudioLinkRole;
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};

pub const DEFAULT_STAGE_CLOCK_PORT: u16 = 20808;
pub const CLOCK_BEACON_MAGIC: [u8; 4] = *b"CLNK";
pub const CLOCK_BEACON_SIZE: usize = 72;
pub const AUDIOLINK_PRESET_BANK_SCHEMA: &str = "combine.audiolink.preset_bank.v1";

/// Target `DECKS` hybrid deck slot (`E`, `F`, `G`, `H` -> `EngineGraph` indices `4..=7`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum EhDeckTarget {
    #[default]
    E = 0,
    F = 1,
    G = 2,
    H = 3,
}

impl EhDeckTarget {
    pub const ALL: [Self; 4] = [Self::E, Self::F, Self::G, Self::H];

    #[inline]
    pub const fn eh_slot(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn deck_index(self) -> usize {
        4 + (self as usize)
    }

    #[inline]
    pub const fn letter(self) -> char {
        match self {
            Self::E => 'E',
            Self::F => 'F',
            Self::G => 'G',
            Self::H => 'H',
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::E => "Deck E",
            Self::F => "Deck F",
            Self::G => "Deck G",
            Self::H => "Deck H",
        }
    }
}

/// Stem lane targeted by stem-chop macro triggers on `DECKS` E-H (`StemRemix`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemChopKind {
    #[default]
    Vocals,
    Drums,
    Bass,
    Other,
}

impl StemChopKind {
    pub const ALL: [Self; 4] = [Self::Drums, Self::Bass, Self::Vocals, Self::Other];

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vocals => "vocals",
            Self::Drums => "drums",
            Self::Bass => "bass",
            Self::Other => "other",
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Vocals => "Vocals",
            Self::Drums => "Drums",
            Self::Bass => "Bass",
            Self::Other => "Other",
        }
    }
}

/// Normalized master-clock beat/phase snapshot from `DECKS` / `combine-link` / `AudioLink`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MasterClockSnapshot {
    pub bpm: f64,
    pub beat: f64,
    pub phase: f64,
    pub quantum: f32,
    pub playing: bool,
    pub sender_time_us: u64,
    pub seq: u64,
    pub source: String,
}

impl Default for MasterClockSnapshot {
    fn default() -> Self {
        Self {
            bpm: 124.0,
            beat: 0.0,
            phase: 0.0,
            quantum: 4.0,
            playing: false,
            sender_time_us: 0,
            seq: 0,
            source: "internal".into(),
        }
    }
}

/// Sample-accurate lock target computed from a `MasterClockSnapshot` at `sample_rate`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleClockLock {
    pub bpm: f64,
    pub playing: bool,
    pub bar_phase: f64,
    pub step_idx: usize,
    pub sample_in_step: u64,
    pub samples_per_step: u64,
    pub beat_tick: i64,
    pub audio_frame_anchor: u64,
    pub phase_error_ms: f64,
}

/// Decodes a 72-byte `CLNK` UDP beat-clock beacon (`combine-sync::ClockBeaconPacket`).
pub fn decode_clnk_beacon(buf: &[u8]) -> Option<MasterClockSnapshot> {
    if buf.len() < CLOCK_BEACON_SIZE || buf[0..4] != CLOCK_BEACON_MAGIC || buf[4] != 1 {
        return None;
    }
    let playing = (buf[6] & 1) != 0;
    let seq = u64::from_le_bytes(buf[24..32].try_into().ok()?);
    let sender_time_us = u64::from_le_bytes(buf[32..40].try_into().ok()?);
    let bpm = f64::from_le_bytes(buf[40..48].try_into().ok()?);
    let beat = f64::from_le_bytes(buf[48..56].try_into().ok()?);
    let phase = f64::from_le_bytes(buf[56..64].try_into().ok()?);
    let quantum = f32::from_le_bytes(buf[64..68].try_into().ok()?);
    if !bpm.is_finite() || !beat.is_finite() || !phase.is_finite() || !quantum.is_finite() || bpm <= 0.0 {
        return None;
    }
    Some(MasterClockSnapshot {
        bpm: bpm.clamp(40.0, 240.0),
        beat: beat.max(0.0),
        phase: phase.rem_euclid(quantum.max(1.0) as f64),
        quantum: quantum.max(1.0),
        playing,
        sender_time_us,
        seq,
        source: "clnk-udp".into(),
    })
}

/// Encodes a 72-byte `CLNK` UDP beat-clock beacon packet (compatible with `combine-sync`).
pub fn encode_clnk_beacon(snap: &MasterClockSnapshot) -> [u8; CLOCK_BEACON_SIZE] {
    let mut out = [0u8; CLOCK_BEACON_SIZE];
    out[0..4].copy_from_slice(&CLOCK_BEACON_MAGIC);
    out[4] = 1;
    out[5] = 0; // Master
    out[6] = if snap.playing { 1 } else { 0 };
    out[24..32].copy_from_slice(&snap.seq.to_le_bytes());
    out[32..40].copy_from_slice(&snap.sender_time_us.to_le_bytes());
    out[40..48].copy_from_slice(&snap.bpm.to_le_bytes());
    out[48..56].copy_from_slice(&snap.beat.to_le_bytes());
    out[56..64].copy_from_slice(&snap.phase.to_le_bytes());
    out[64..68].copy_from_slice(&snap.quantum.to_le_bytes());
    out
}

/// Resolves the local `combine-link-status.json` path (`COMBINE_LINK_STATUS_PATH` or `%LOCALAPPDATA%\Combine\combine-link-status.json`).
pub fn default_combine_link_status_path() -> PathBuf {
    if let Some(p) = std::env::var_os("COMBINE_LINK_STATUS_PATH") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("combine-link-status.json")
}

/// Master-clock beat/phase sync receiver supporting `CLNK` beacons, `LinkDiscovery`, and `combine-link-status.json`.
///
/// Opens zero sockets when disabled (`udp_enabled == false`).
pub struct MasterClockReceiver {
    pub enabled: bool,
    pub target_deck: EhDeckTarget,
    pub link_clock: LinkClock,
    pub audiolink_clock: AudioLinkClock,
    pub link_discovery: LinkDiscovery,
    pub last_snapshot: MasterClockSnapshot,
    pub packets_received: u64,
    pub udp_bound: bool,
    pub status_file_path: Option<PathBuf>,
    pub link_note: Option<String>,
    udp_socket: Option<UdpSocket>,
    last_status_seq: u64,
}

impl Default for MasterClockReceiver {
    fn default() -> Self {
        Self::new(124.0)
    }
}

impl MasterClockReceiver {
    pub fn new(bpm: f64) -> Self {
        Self {
            enabled: false,
            target_deck: EhDeckTarget::E,
            link_clock: LinkClock::new(bpm),
            audiolink_clock: AudioLinkClock::new(1, AudioLinkRole::Dj, bpm as f32),
            link_discovery: LinkDiscovery::new(),
            last_snapshot: MasterClockSnapshot {
                bpm,
                ..Default::default()
            },
            packets_received: 0,
            udp_bound: false,
            status_file_path: None,
            link_note: None,
            udp_socket: None,
            last_status_seq: 0,
        }
    }

    /// Enables or disables non-blocking UDP master-clock reception (zero sockets when `false`).
    /// Uses `SO_REUSEADDR` and gracefully falls back to `combine-link-status.json` polling
    /// when `bind_addr` is already held exclusively by `combine-link.exe`.
    pub fn set_udp_enabled(&mut self, enabled: bool, bind_addr: &str) -> std::io::Result<()> {
        self.enabled = enabled;
        self.link_clock.set_enabled(enabled);
        if enabled {
            self.status_file_path = Some(default_combine_link_status_path());
            let sa: SocketAddr = bind_addr.parse().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("{e}"))
            })?;
            let sock = Socket::new(Domain::for_address(sa), Type::DGRAM, Some(Protocol::UDP))?;
            let _ = sock.set_reuse_address(true);
            sock.set_nonblocking(true)?;
            match sock.bind(&sa.into()) {
                Ok(()) => {
                    self.udp_socket = Some(sock.into());
                    self.udp_bound = true;
                    self.link_note = None;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                    ) =>
                {
                    self.udp_socket = None;
                    self.udp_bound = false;
                    self.link_note = Some(format!(
                        "UDP {bind_addr} in use/restricted ({e}); using combine-link-status.json"
                    ));
                }
                Err(e) => return Err(e),
            }
        } else {
            self.udp_socket = None;
            self.udp_bound = false;
            self.status_file_path = None;
            self.link_note = None;
        }
        Ok(())
    }

    pub fn set_status_file_path(&mut self, path: Option<PathBuf>) {
        self.status_file_path = path;
    }

    /// Polls UDP beacons first, falling back to `combine-link-status.json` when present.
    pub fn poll_sync(&mut self) -> Option<MasterClockSnapshot> {
        if let Some(snap) = self.poll_udp() {
            return Some(snap);
        }
        let path = self.status_file_path.clone()?;
        if !path.is_file() {
            return None;
        }
        let snap = self.poll_status_file(&path).ok()?;
        if snap.seq != self.last_status_seq {
            self.last_status_seq = snap.seq;
            Some(snap)
        } else {
            Some(snap)
        }
    }

    pub fn status_tooltip(&self) -> String {
        if !self.enabled {
            return "LINK: Off (click to sync with Stage Clock / combine-link)".into();
        }
        if self.packets_received > 0 {
            format!(
                "LINK: Synced @ {:.2} BPM [{}] ({})",
                self.last_snapshot.bpm,
                self.last_snapshot.source,
                if self.last_snapshot.playing { "Playing" } else { "Stopped" }
            )
        } else if let Some(ref note) = self.link_note {
            format!("LINK: {note}")
        } else if self.udp_bound {
            "LINK: Listening on UDP 20808 + combine-link-status.json".into()
        } else {
            "LINK: Polling combine-link-status.json".into()
        }
    }

    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.udp_socket
            .as_ref()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotConnected, "disabled"))?
            .local_addr()
    }

    pub fn ingest_snapshot(&mut self, snap: MasterClockSnapshot) {
        self.link_clock.enabled = true;
        self.link_clock.peers = self.link_clock.peers.max(1);
        self.link_clock.bpm = snap.bpm.clamp(40.0, 240.0);
        self.link_clock.phase = snap.phase.rem_euclid(snap.quantum.max(1.0) as f64);
        self.audiolink_clock
            .set_target_bpm(self.link_clock.bpm as f32, 0.0);
        self.audiolink_clock.step(0.0);
        self.last_snapshot = snap;
        self.packets_received += 1;
        self.enabled = true;
    }

    /// Polls any queued `CLNK` (72-byte) or `LinkDiscovery` (8-byte phase) UDP packets without blocking.
    pub fn poll_udp(&mut self) -> Option<MasterClockSnapshot> {
        let sock = self.udp_socket.as_ref()?;
        let mut latest = None;
        let mut buf = [0u8; 256];
        while let Ok((len, _)) = sock.recv_from(&mut buf) {
            if let Some(snap) = decode_clnk_beacon(&buf[..len]) {
                latest = Some(snap);
            } else if len == 8 {
                let phase = f64::from_le_bytes(buf[..8].try_into().ok()?);
                if phase.is_finite() {
                    let mut snap = self.last_snapshot.clone();
                    snap.phase = phase.rem_euclid(snap.quantum.max(1.0) as f64);
                    snap.beat = snap.phase;
                    snap.playing = true;
                    snap.source = "link-phase-udp".into();
                    latest = Some(snap);
                }
            }
        }
        if let Some(ref s) = latest {
            self.ingest_snapshot(s.clone());
        }
        latest
    }

    /// Parses a `combine-link-status.json` snapshot payload from `combine-link` / `AudioLink`.
    pub fn ingest_combine_link_json(&mut self, raw: &str) -> Result<MasterClockSnapshot, String> {
        let val: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| format!("Invalid combine-link JSON: {e}"))?;
        let bpm = val
            .get("bpm")
            .and_then(|v| v.as_f64())
            .or_else(|| val.get("master_bpm").and_then(|v| v.as_f64()))
            .unwrap_or(self.last_snapshot.bpm)
            .clamp(40.0, 240.0);
        let quantum = val
            .get("quantum")
            .and_then(|v| v.as_f64())
            .unwrap_or(4.0)
            .max(1.0) as f32;
        let beat = val
            .get("beat")
            .and_then(|v| v.as_f64())
            .or_else(|| val.get("phase").and_then(|v| v.as_f64()))
            .unwrap_or(0.0)
            .max(0.0);
        let phase = val
            .get("phase")
            .and_then(|v| v.as_f64())
            .unwrap_or_else(|| beat.rem_euclid(quantum as f64));
        let playing = val
            .get("playing")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let seq = val.get("seq").and_then(|v| v.as_u64()).unwrap_or(self.packets_received + 1);

        let snap = MasterClockSnapshot {
            bpm,
            beat,
            phase: phase.rem_euclid(quantum as f64),
            quantum,
            playing,
            sender_time_us: 0,
            seq,
            source: "combine-link-json".into(),
        };
        self.ingest_snapshot(snap.clone());
        Ok(snap)
    }

    pub fn poll_status_file(&mut self, path: &Path) -> Result<MasterClockSnapshot, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed reading combine-link status {}: {e}", path.display()))?;
        self.ingest_combine_link_json(&raw)
    }

    /// Computes sample-accurate 16-step alignment and frame anchor at `sample_rate`.
    pub fn sample_lock(&self, sample_rate: f64, num_steps: usize) -> SampleClockLock {
        let sr = sample_rate.max(8_000.0);
        let bpm = self.last_snapshot.bpm.clamp(40.0, 240.0);
        let quantum = (self.last_snapshot.quantum as f64).max(1.0);
        let bar_phase = self.last_snapshot.phase.rem_euclid(quantum);
        let samples_per_beat = (sr * 60.0) / bpm;
        let samples_per_step = (samples_per_beat / 4.0).round().max(1.0) as u64;
        let steps = num_steps.max(1);
        let total_sixteenths = bar_phase * 4.0;
        let step_idx = (total_sixteenths.floor() as usize) % steps;
        let step_frac = total_sixteenths.fract().clamp(0.0, 0.999_999);
        let sample_in_step = (step_frac * (samples_per_step as f64)).round() as u64;
        let beat_tick = (self.last_snapshot.beat * 960.0).round() as i64;
        let audio_frame_anchor = (self.last_snapshot.beat * samples_per_beat).round().max(0.0) as u64;
        let reconstructed_phase = ((step_idx as f64) + (sample_in_step as f64 / samples_per_step as f64)) / 4.0;
        let phase_err_beats = (bar_phase - reconstructed_phase).abs();
        let phase_error_ms = (phase_err_beats / (bpm / 60.0)) * 1000.0;

        SampleClockLock {
            bpm,
            playing: self.last_snapshot.playing,
            bar_phase,
            step_idx,
            sample_in_step: sample_in_step.min(samples_per_step.saturating_sub(1)),
            samples_per_step,
            beat_tick,
            audio_frame_anchor,
            phase_error_ms,
        }
    }
}

/// Stem-chop macro trigger profile attached to a `DECKS` E-H binding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StemChopMacroSpec {
    pub stem: StemChopKind,
    pub division_16ths: u8,
    pub gate: f32,
    pub chop_steps: Vec<usize>,
    pub trigger_prefix: String,
}

/// Binding linking a Synth/Groovebox preset + `.cscript` stem-chop macro to one `DECKS` E-H deck.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EhDeckPresetBinding {
    pub deck: EhDeckTarget,
    pub eh_slot: usize,
    pub deck_index: usize,
    pub deck_kind: String,
    pub preset_id: String,
    pub stem_chop: StemChopMacroSpec,
    pub cscript_triggers: Vec<String>,
    pub audio_frame_anchors: Vec<u64>,
}

/// Portable `AudioLink` / `combine-link` JSON preset bank (`combine.audiolink.preset_bank.v1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioLinkPresetBank {
    pub schema: String,
    pub link_protocol: String,
    pub bank_name: String,
    pub bpm: f64,
    pub quantum: f32,
    pub sample_rate: u32,
    pub target_deck: EhDeckTarget,
    pub bindings: Vec<EhDeckPresetBinding>,
    pub synth_bank: SynthPresetBank,
    pub groovebox_pattern: GrooveboxPattern,
    pub cscript_macro: String,
}

impl AudioLinkPresetBank {
    pub fn build(
        bank_name: impl Into<String>,
        target_deck: EhDeckTarget,
        stem: StemChopKind,
        sample_rate: u32,
        synth_bank: SynthPresetBank,
        groovebox_pattern: GrooveboxPattern,
    ) -> Self {
        let sr = sample_rate.max(8_000);
        let bpm = (groovebox_pattern.bpm as f64).clamp(40.0, 240.0);
        let active_steps: Vec<usize> = (0..16)
            .filter(|&step| {
                groovebox_pattern.synth_lane[step].active
                    || groovebox_pattern.pad_steps.iter().any(|lane| lane[step].active)
            })
            .collect();
        let chop_steps = if active_steps.is_empty() {
            vec![0, 4, 8, 12]
        } else {
            active_steps
        };

        let samples_per_step = ((sr as f64 * 60.0) / bpm) / 4.0;
        let audio_frame_anchors: Vec<u64> = chop_steps
            .iter()
            .map(|&s| ((s as f64) * samples_per_step).round() as u64)
            .collect();

        let prefix = format!("stem_chop_{}", stem.as_str());
        let cscript_triggers: Vec<String> = chop_steps
            .iter()
            .map(|&s| format!("{prefix}_{:02}", s + 1))
            .collect();

        let cscript_macro = groovebox_pattern.to_eh_stem_chop_cscript(target_deck, stem);

        let primary_preset = synth_bank
            .presets
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "acid-fm-bass".into());

        let binding = EhDeckPresetBinding {
            deck: target_deck,
            eh_slot: target_deck.eh_slot(),
            deck_index: target_deck.deck_index(),
            deck_kind: "StemRemix+Synth".into(),
            preset_id: primary_preset,
            stem_chop: StemChopMacroSpec {
                stem,
                division_16ths: 1,
                gate: 0.75,
                chop_steps,
                trigger_prefix: prefix,
            },
            cscript_triggers,
            audio_frame_anchors,
        };

        Self {
            schema: AUDIOLINK_PRESET_BANK_SCHEMA.into(),
            link_protocol: "combine-link/clnk-v1".into(),
            bank_name: bank_name.into(),
            bpm,
            quantum: 4.0,
            sample_rate: sr,
            target_deck,
            bindings: vec![binding],
            synth_bank,
            groovebox_pattern,
            cscript_macro,
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|e| format!("Serialize AudioLink preset bank failed: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let bank: Self = serde_json::from_str(raw)
            .map_err(|e| format!("Parse AudioLink preset bank failed: {e}"))?;
        if bank.schema != AUDIOLINK_PRESET_BANK_SCHEMA {
            return Err(format!("Unsupported AudioLink preset bank schema: {}", bank.schema));
        }
        Ok(bank)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Create AudioLink bank parent failed: {e}"))?;
            }
        }
        std::fs::write(path, self.to_json_pretty()?)
            .map_err(|e| format!("Write AudioLink bank failed: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Read AudioLink bank failed: {e}"))?;
        Self::from_json(&raw)
    }
}

/// Exports a portable `AudioLinkPresetBank` JSON + companion `.cscript` deck macro for `DECKS` E-H.
pub fn export_forage_audiolink_bundle(
    out_dir: &Path,
    bpm: f32,
    target_deck: EhDeckTarget,
    stem: StemChopKind,
    sample_rate: u32,
) -> Result<(PathBuf, PathBuf), String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Create export directory failed: {e}"))?;
    let mut pattern = GrooveboxPattern::warehouse_techno();
    pattern.bpm = bpm.clamp(40.0, 240.0);
    let bank = AudioLinkPresetBank::build(
        "Combine:Forage Stage E-H Bank",
        target_deck,
        stem,
        sample_rate,
        SynthPresetBank::default_bank(),
        pattern,
    );
    let json_path = out_dir.join("combine-forage-audiolink-bank.json");
    let cscript_path = out_dir.join(format!("combine-forage-deck-{}.cscript", target_deck.letter()));
    bank.save_json(&json_path)?;
    std::fs::write(&cscript_path, &bank.cscript_macro)
        .map_err(|e| format!("Write .cscript failed: {e}"))?;
    Ok((json_path, cscript_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_clock_clnk_udp_loopback_and_sample_lock_stay_within_half_ms() {
        let mut rx = MasterClockReceiver::new(120.0);
        assert!(!rx.enabled);
        assert!(rx.local_addr().is_err());

        rx.set_udp_enabled(true, "127.0.0.1:0").unwrap();
        let addr = rx.local_addr().unwrap();

        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let beacon = MasterClockSnapshot {
            bpm: 128.0,
            beat: 8.5,
            phase: 0.5,
            quantum: 4.0,
            playing: true,
            sender_time_us: 42_000,
            seq: 9,
            source: "decks-master".into(),
        };
        tx.send_to(&encode_clnk_beacon(&beacon), addr).unwrap();

        let got = rx.poll_udp().expect("should decode CLNK UDP beacon");
        assert_eq!(got.bpm, 128.0);
        assert!(got.playing);
        assert!((got.phase - 0.5).abs() < 1e-6);

        let lock = rx.sample_lock(48_000.0, 16);
        assert_eq!(lock.step_idx, 2); // 0.5 beat * 4 sixteenths = step 2
        assert_eq!(lock.sample_in_step, 0);
        assert!(lock.phase_error_ms < 0.5, "phase_error_ms={}", lock.phase_error_ms);
    }

    #[test]
    fn combine_link_json_and_audiolink_preset_bank_roundtrip() {
        let mut rx = MasterClockReceiver::new(124.0);
        let snap = rx
            .ingest_combine_link_json(
                r#"{"bpm": 132.0, "beat": 12.25, "phase": 0.25, "quantum": 4.0, "playing": true}"#,
            )
            .unwrap();
        assert_eq!(snap.bpm, 132.0);
        let lock = rx.sample_lock(48_000.0, 16);
        assert_eq!(lock.step_idx, 1);

        let bank = AudioLinkPresetBank::build(
            "Stage E-H Bank",
            EhDeckTarget::F,
            StemChopKind::Vocals,
            48_000,
            SynthPresetBank::default_bank(),
            GrooveboxPattern::warehouse_techno(),
        );
        assert_eq!(bank.schema, AUDIOLINK_PRESET_BANK_SCHEMA);
        assert_eq!(bank.bindings[0].eh_slot, 1);
        assert_eq!(bank.bindings[0].deck_index, 5);
        assert!(bank.cscript_macro.contains("eh_slot 1 on"));
        assert!(bank.cscript_macro.contains("stem_chop_vocals_01"));

        let json = bank.to_json_pretty().unwrap();
        let parsed = AudioLinkPresetBank::from_json(&json).unwrap();
        assert_eq!(parsed, bank);
    }

    #[test]
    fn link_sync_falls_back_gracefully_on_addr_in_use_and_exports_audiolink_bundle() {
        // Hold a UDP port without SO_REUSEADDR so bind returns AddrInUse or shares cleanly.
        let holder = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = holder.local_addr().unwrap().port();
        let mut rx = MasterClockReceiver::new(120.0);
        rx.set_udp_enabled(true, &format!("127.0.0.1:{port}"))
            .expect("set_udp_enabled must fall back cleanly instead of failing on contention");

        let tmp = std::env::temp_dir().join("combine-forage-sync-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let status_file = tmp.join("combine-link-status.json");
        std::fs::write(
            &status_file,
            r#"{"bpm": 134.5, "beat": 4.5, "phase": 0.5, "quantum": 4.0, "playing": true, "seq": 7}"#,
        )
        .unwrap();
        rx.set_status_file_path(Some(status_file));

        let snap = rx.poll_sync().expect("poll_sync should fall back to status file");
        assert!((snap.bpm - 134.5).abs() < 1e-4);
        assert!(snap.playing);
        assert!(rx.status_tooltip().contains("134.50 BPM"));

        let (json_path, cscript_path) = export_forage_audiolink_bundle(
            &tmp,
            134.5,
            EhDeckTarget::F,
            StemChopKind::Drums,
            48_000,
        )
        .unwrap();
        assert!(json_path.is_file());
        assert!(cscript_path.is_file());
        let loaded = AudioLinkPresetBank::load_json(&json_path).unwrap();
        assert_eq!(loaded.target_deck, EhDeckTarget::F);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
