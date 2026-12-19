//! Master-clock beat/phase sync receiver (`CLNK` / `LinkClock` / `combine-link`) and
//! `AudioLink` JSON preset bank + `DECKS` E-H `.cscript` / stem-chop macro trigger export for Trellis.

use crate::sequence::{ElementKind, TrellisLaneDoc, TrellisProject};
use combine_api::audiolink::AudioLinkRole;
use combine_api::trellis::BeatTick;
use combine_engine::audiolink::AudioLinkClock;
use combine_engine::link_clock::LinkClock;
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::path::Path;

pub const DEFAULT_STAGE_CLOCK_PORT: u16 = 20808;
pub const CLOCK_BEACON_MAGIC: [u8; 4] = *b"CLNK";
pub const CLOCK_BEACON_SIZE: usize = 72;
pub const AUDIOLINK_PRESET_BANK_SCHEMA: &str = "combine.audiolink.preset_bank.v1";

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
}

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
    pub const ALL: [Self; 4] = [Self::Vocals, Self::Drums, Self::Bass, Self::Other];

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleAutomationLock {
    pub bpm: f64,
    pub playing: bool,
    pub beat: f64,
    pub phase: f64,
    pub tick: BeatTick,
    pub audio_frame_anchor: u64,
    pub phase_error_ms: f64,
}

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

pub fn encode_clnk_beacon(snap: &MasterClockSnapshot) -> [u8; CLOCK_BEACON_SIZE] {
    let mut out = [0u8; CLOCK_BEACON_SIZE];
    out[0..4].copy_from_slice(&CLOCK_BEACON_MAGIC);
    out[4] = 1;
    out[5] = 0;
    out[6] = if snap.playing { 1 } else { 0 };
    out[24..32].copy_from_slice(&snap.seq.to_le_bytes());
    out[32..40].copy_from_slice(&snap.sender_time_us.to_le_bytes());
    out[40..48].copy_from_slice(&snap.bpm.to_le_bytes());
    out[48..56].copy_from_slice(&snap.beat.to_le_bytes());
    out[56..64].copy_from_slice(&snap.phase.to_le_bytes());
    out[64..68].copy_from_slice(&snap.quantum.to_le_bytes());
    out
}

/// Master-clock beat/phase sync receiver for Trellis (`CLNK`, `LinkClock`, `combine-link-status.json`).
///
/// Opens zero sockets when disabled.
pub struct MasterClockReceiver {
    pub enabled: bool,
    pub target_deck: EhDeckTarget,
    pub link_clock: LinkClock,
    pub audiolink_clock: AudioLinkClock,
    pub last_snapshot: MasterClockSnapshot,
    pub packets_received: u64,
    udp_socket: Option<UdpSocket>,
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
            last_snapshot: MasterClockSnapshot {
                bpm,
                ..Default::default()
            },
            packets_received: 0,
            udp_socket: None,
        }
    }

    pub fn set_udp_enabled(&mut self, enabled: bool, bind_addr: &str) -> std::io::Result<()> {
        self.enabled = enabled;
        self.link_clock.set_enabled(enabled);
        if enabled {
            let sock = UdpSocket::bind(bind_addr)?;
            sock.set_nonblocking(true)?;
            self.udp_socket = Some(sock);
        } else {
            self.udp_socket = None;
        }
        Ok(())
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
        let seq = val
            .get("seq")
            .and_then(|v| v.as_u64())
            .unwrap_or(self.packets_received + 1);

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

    /// Computes sample-accurate `BeatTick` and audio frame anchor for Trellis lanes.
    pub fn sample_lock(&self, sample_rate: f64, loop_bars: u32) -> SampleAutomationLock {
        let sr = sample_rate.max(8_000.0);
        let bpm = self.last_snapshot.bpm.clamp(40.0, 240.0);
        let loop_beats = (loop_bars.max(1) as f64) * 4.0;
        let wrapped_beat = self.last_snapshot.beat.rem_euclid(loop_beats);
        let tick_i64 = (wrapped_beat * BeatTick::TICKS_PER_BEAT as f64).round() as i64;
        let samples_per_beat = (sr * 60.0) / bpm;
        let audio_frame_anchor = (wrapped_beat * samples_per_beat).round().max(0.0) as u64;
        let reconstructed_beat = tick_i64 as f64 / BeatTick::TICKS_PER_BEAT as f64;
        let phase_error_ms = ((wrapped_beat - reconstructed_beat).abs() / (bpm / 60.0)) * 1000.0;

        SampleAutomationLock {
            bpm,
            playing: self.last_snapshot.playing,
            beat: wrapped_beat,
            phase: self.last_snapshot.phase,
            tick: BeatTick(tick_i64),
            audio_frame_anchor,
            phase_error_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrellisEhBinding {
    pub deck: EhDeckTarget,
    pub eh_slot: usize,
    pub deck_index: usize,
    pub stem_chop: StemChopKind,
    pub lane_ids: Vec<usize>,
    pub cscript_triggers: Vec<String>,
    pub audio_frame_anchors: Vec<u64>,
}

/// Portable `AudioLink` / `combine-link` JSON preset bank exported by Trellis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrellisAudioLinkPresetBank {
    pub schema: String,
    pub link_protocol: String,
    pub bank_name: String,
    pub bpm: f64,
    pub bars: u32,
    pub sample_rate: u32,
    pub target_deck: EhDeckTarget,
    pub bindings: Vec<TrellisEhBinding>,
    pub lanes: Vec<TrellisLaneDoc>,
    pub cscript_macro: String,
}

impl TrellisAudioLinkPresetBank {
    pub fn from_project(
        project: &TrellisProject,
        target_deck: EhDeckTarget,
        stem: StemChopKind,
        sample_rate: u32,
    ) -> Self {
        let sr = sample_rate.max(8_000);
        let bpm = project.bpm.clamp(40.0, 240.0);
        let samples_per_beat = (sr as f64 * 60.0) / bpm;

        let mut anchors = Vec::new();
        let mut triggers = Vec::new();
        let mut lane_ids = Vec::new();

        for lane in &project.lanes {
            lane_ids.push(lane.id);
            for (pt_idx, pt) in lane.events.iter().enumerate() {
                let beats = pt.tick.max(0) as f64 / BeatTick::TICKS_PER_BEAT as f64;
                anchors.push((beats * samples_per_beat).round() as u64);
                triggers.push(format!(
                    "trellis_lane_{}_pt_{:02}",
                    lane.id,
                    pt_idx + 1
                ));
            }
        }
        for step in 0..16 {
            if step % 2 == 0 {
                triggers.push(format!("stem_chop_{}_{:02}", stem.as_str(), step + 1));
            }
        }

        let cscript_macro = project.to_eh_stem_chop_cscript(target_deck, stem);
        let binding = TrellisEhBinding {
            deck: target_deck,
            eh_slot: target_deck.eh_slot(),
            deck_index: target_deck.deck_index(),
            stem_chop: stem,
            lane_ids,
            cscript_triggers: triggers,
            audio_frame_anchors: anchors,
        };

        Self {
            schema: AUDIOLINK_PRESET_BANK_SCHEMA.into(),
            link_protocol: "combine-link/clnk-v1".into(),
            bank_name: format!("{} (Deck {})", project.name, target_deck.letter()),
            bpm,
            bars: project.bars,
            sample_rate: sr,
            target_deck,
            bindings: vec![binding],
            lanes: project.lanes.clone(),
            cscript_macro,
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|e| format!("Serialize Trellis AudioLink bank failed: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(raw)
            .map_err(|e| format!("Parse Trellis AudioLink bank failed: {e}"))?;
        if parsed.schema != AUDIOLINK_PRESET_BANK_SCHEMA {
            return Err(format!("Unsupported AudioLink schema: {}", parsed.schema));
        }
        Ok(parsed)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Create AudioLink bank parent failed: {e}"))?;
            }
        }
        std::fs::write(path, self.to_json_pretty()?)
            .map_err(|e| format!("Write Trellis AudioLink bank failed: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Read Trellis AudioLink bank failed: {e}"))?;
        Self::from_json(&raw)
    }
}

impl TrellisProject {
    /// Locks project BPM, recomputes sample-accurate frame anchors, and evaluates active lanes at `lock.tick`.
    pub fn lock_to_master_clock(
        &mut self,
        lock: &SampleAutomationLock,
        sample_rate: f64,
    ) -> Vec<(usize, f32)> {
        self.bpm = lock.bpm.clamp(40.0, 240.0);
        let sr = sample_rate.max(8_000.0);
        let samples_per_beat = (sr * 60.0) / self.bpm;
        for lane in &mut self.lanes {
            for pt in &mut lane.events {
                let beats = pt.tick.max(0) as f64 / BeatTick::TICKS_PER_BEAT as f64;
                pt.audio_frame_anchor = (beats * samples_per_beat).round() as u64;
            }
        }
        self.lanes
            .iter()
            .filter_map(|lane| lane.evaluate_at(lock.tick).map(|v| (lane.id, v)))
            .collect()
    }

    /// Exports Trellis automation lanes + stem-chop macro triggers to `DECKS` E-H `.cscript` format.
    pub fn to_eh_stem_chop_cscript(&self, deck: EhDeckTarget, stem: StemChopKind) -> String {
        let slot = deck.eh_slot();
        let deck_idx = deck.deck_index();
        let stem_str = stem.as_str();
        let mut out = String::new();
        out.push_str("# Combine Trellis E-H Automation & Stem-Chop Macro Script (.cscript)\n");
        out.push_str(&format!("# @project {}\n", self.name));
        out.push_str(&format!("# @bpm {:.1}\n", self.bpm));
        out.push_str(&format!(
            "# @audiolink deck={} eh_slot={slot} deck_index={deck_idx} stem_chop={stem_str}\n\n",
            deck.letter()
        ));
        out.push_str("on trellis_start -> eh_bank on\n");
        out.push_str(&format!("on trellis_start -> eh_slot {slot} on\n"));
        out.push_str(&format!(
            "on trellis_start -> status Trellis Deck {} {} lock @ {:.1} BPM\n",
            deck.letter(),
            stem.label(),
            self.bpm
        ));

        for lane in &self.lanes {
            if lane.mode.eq_ignore_ascii_case("clean") {
                continue;
            }
            for (idx, pt) in lane.events.iter().enumerate() {
                let beat = pt.tick as f64 / BeatTick::TICKS_PER_BEAT as f64;
                out.push_str(&format!(
                    "# @trellis lane={} element={} beat={beat:.3} frame_anchor={} value={:.3}\n",
                    lane.id,
                    lane.element.label(),
                    pt.audio_frame_anchor,
                    pt.value
                ));
                let trig = format!("trellis_lane_{}_pt_{:02}", lane.id, idx + 1);
                match lane.element {
                    ElementKind::Filter | ElementKind::EffectAmount => {
                        out.push_str(&format!(
                            "on {trig} -> deck_volume {deck_idx} {:.2}\n",
                            pt.value.clamp(0.10, 1.0)
                        ));
                        out.push_str(&format!(
                            "on {trig} -> fill_density {:.2}\n",
                            pt.value.clamp(0.0, 1.0)
                        ));
                    }
                    ElementKind::EffectOnOff | ElementKind::StemMute(_) => {
                        let on_off = if pt.value >= 0.5 { "on" } else { "off" };
                        out.push_str(&format!("on {trig} -> eh_slot {slot} {on_off}\n"));
                    }
                }
            }
        }

        for step in 0..16 {
            let trig = format!("stem_chop_{stem_str}_{:02}", step + 1);
            let tick = BeatTick((step as i64) * (BeatTick::TICKS_PER_BEAT / 4));
            let gate_val = self
                .lanes
                .first()
                .and_then(|l| l.evaluate_at(tick))
                .unwrap_or(0.8);
            if step % 2 == 0 {
                out.push_str(&format!("on {trig} -> eh_slot {slot} on\n"));
                out.push_str(&format!(
                    "on {trig} -> deck_volume {deck_idx} {:.2}\n",
                    gate_val.clamp(0.15, 1.0)
                ));
            } else {
                out.push_str(&format!("on {trig} -> eh_slot {slot} off\n"));
            }
        }

        out.push_str(&format!("on trellis_stop -> eh_slot {slot} off\n"));
        out.push_str("on trellis_stop -> eh_bank off\n");
        out
    }

    pub fn export_eh_stem_chop_cscript(
        &self,
        path: &Path,
        deck: EhDeckTarget,
        stem: StemChopKind,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating Trellis cscript dir: {e}"))?;
            }
        }
        std::fs::write(path, self.to_eh_stem_chop_cscript(deck, stem))
            .map_err(|e| format!("Failed writing Trellis .cscript: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trellis_clnk_udp_receiver_locks_automation_lanes_sample_accurately() {
        let mut rx = MasterClockReceiver::new(124.0);
        assert!(!rx.enabled);
        assert!(rx.local_addr().is_err());

        rx.set_udp_enabled(true, "127.0.0.1:0").unwrap();
        let addr = rx.local_addr().unwrap();

        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let snap = MasterClockSnapshot {
            bpm: 120.0,
            beat: 2.0,
            phase: 2.0,
            quantum: 4.0,
            playing: true,
            sender_time_us: 1000,
            seq: 1,
            source: "decks-master".into(),
        };
        tx.send_to(&encode_clnk_beacon(&snap), addr).unwrap();

        let got = rx.poll_udp().unwrap();
        assert_eq!(got.bpm, 120.0);

        let lock = rx.sample_lock(48_000.0, 8);
        assert_eq!(lock.tick, BeatTick(BeatTick::TICKS_PER_BEAT * 2));
        // At 120 BPM & 48 kHz, beat 2 is exactly 48_000 frames.
        assert_eq!(lock.audio_frame_anchor, 48_000);
        assert!(lock.phase_error_ms < 0.05);

        let mut proj = TrellisProject::demo();
        let evaluated = proj.lock_to_master_clock(&lock, 48_000.0);
        assert_eq!(proj.bpm, 120.0);
        assert!(!evaluated.is_empty());
        // Lane 1 at beat 2 should evaluate linearly between 0.5 and 0.22 -> ~0.36
        let lane1_val = evaluated.iter().find(|(id, _)| *id == 1).unwrap().1;
        assert!((lane1_val - 0.36).abs() < 1e-4, "lane1_val={lane1_val}");
    }

    #[test]
    fn trellis_eh_cscript_and_audiolink_preset_bank_roundtrip() {
        let proj = TrellisProject::demo();
        let script = proj.to_eh_stem_chop_cscript(EhDeckTarget::H, StemChopKind::Vocals);
        assert!(script.contains("# @audiolink deck=H eh_slot=3 deck_index=7 stem_chop=vocals"));
        assert!(script.contains("on trellis_start -> eh_slot 3 on"));
        assert!(script.contains("on stem_chop_vocals_01 -> deck_volume 7"));
        for line in script.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            assert!(t.starts_with("on ") && t.contains(" -> "), "bad rule: {t}");
        }

        let bank = TrellisAudioLinkPresetBank::from_project(
            &proj,
            EhDeckTarget::H,
            StemChopKind::Vocals,
            48_000,
        );
        assert_eq!(bank.schema, AUDIOLINK_PRESET_BANK_SCHEMA);
        assert_eq!(bank.bindings[0].eh_slot, 3);
        assert_eq!(bank.bindings[0].deck_index, 7);
        let json = bank.to_json_pretty().unwrap();
        let parsed = TrellisAudioLinkPresetBank::from_json(&json).unwrap();
        assert_eq!(parsed, bank);

        let dir = std::env::temp_dir().join(format!("trellis-audiolink-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bank_path = dir.join("trellis-bank.json");
        bank.save_json(&bank_path).unwrap();
        assert_eq!(TrellisAudioLinkPresetBank::load_json(&bank_path).unwrap(), bank);
        let _ = std::fs::remove_dir_all(&dir);

        let mut json_rx = MasterClockReceiver::new(124.0);
        let snap = json_rx
            .ingest_combine_link_json(
                r#"{"bpm": 128.0, "beat": 4.0, "phase": 0.0, "quantum": 4.0, "playing": true}"#,
            )
            .unwrap();
        assert_eq!(snap.bpm, 128.0);
        json_rx.target_deck = EhDeckTarget::G;
        assert_eq!(json_rx.target_deck.eh_slot(), 2);
    }
}
