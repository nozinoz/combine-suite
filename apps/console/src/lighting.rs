//! Non-RT Lighting & Show Sync fan-out (`OSC`, `MIDI Clock`, `Art-Net DMX`, `sACN E1.31`).
//! Switchable and OFF by default (zero sockets or MIDI ports opened when disabled).
//! Strictly read-only consumer of `TelemetrySnapshot` + `ShowControlEngine` state (`Scope::Observe`).

use crate::telemetry::TelemetrySnapshot;
use combine_engine::timecode::Timecode;
use std::net::UdpSocket;

#[cfg(windows)]
mod winmm_midi {
    pub type HMidiOut = isize;
    pub const MMSYSERR_NOERROR: u32 = 0;

    #[repr(C)]
    pub struct MidiOutCapsW {
        pub w_mid: u16,
        pub w_pid: u16,
        pub v_driver_version: u32,
        pub sz_pname: [u16; 32],
        pub w_technology: u16,
        pub w_voices: u16,
        pub w_notes: u16,
        pub w_channel_mask: u16,
        pub dw_support: u32,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        pub fn midiOutGetNumDevs() -> u32;
        pub fn midiOutGetDevCapsW(
            u_device_id: usize,
            pmoc: *mut MidiOutCapsW,
            cbmoc: u32,
        ) -> u32;
        pub fn midiOutOpen(
            phmo: *mut HMidiOut,
            u_device_id: u32,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        pub fn midiOutClose(hmo: HMidiOut) -> u32;
        pub fn midiOutShortMsg(hmo: HMidiOut, dw_msg: u32) -> u32;
    }

    pub fn list_ports() -> Vec<(u32, String)> {
        let count = unsafe { midiOutGetNumDevs() };
        let mut out = Vec::new();
        for idx in 0..count {
            let mut caps = MidiOutCapsW {
                w_mid: 0,
                w_pid: 0,
                v_driver_version: 0,
                sz_pname: [0u16; 32],
                w_technology: 0,
                w_voices: 0,
                w_notes: 0,
                w_channel_mask: 0,
                dw_support: 0,
            };
            let rc = unsafe {
                midiOutGetDevCapsW(
                    idx as usize,
                    &mut caps,
                    std::mem::size_of::<MidiOutCapsW>() as u32,
                )
            };
            let name = if rc == MMSYSERR_NOERROR {
                let end = caps
                    .sz_pname
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(caps.sz_pname.len());
                String::from_utf16_lossy(&caps.sz_pname[..end]).trim().to_string()
            } else {
                format!("MIDI Output #{idx}")
            };
            out.push((idx, name));
        }
        out
    }

    pub fn open_port(device_id: u32) -> Result<HMidiOut, u32> {
        let mut handle: HMidiOut = 0;
        let rc = unsafe { midiOutOpen(&mut handle, device_id, 0, 0, 0) };
        if rc == MMSYSERR_NOERROR && handle != 0 {
            Ok(handle)
        } else {
            Err(rc)
        }
    }

    pub fn send_short_byte(handle: HMidiOut, status_byte: u8) -> Result<(), u32> {
        let rc = unsafe { midiOutShortMsg(handle, status_byte as u32) };
        if rc == MMSYSERR_NOERROR {
            Ok(())
        } else {
            Err(rc)
        }
    }

    pub fn close_port(handle: HMidiOut) {
        if handle != 0 {
            unsafe {
                let _ = midiOutClose(handle);
            }
        }
    }
}

/// Standard MIDI Real-Time Clock bytes.
pub const MIDI_CLOCK_TICK: u8 = 0xF8;
pub const MIDI_CLOCK_START: u8 = 0xFA;
pub const MIDI_CLOCK_STOP: u8 = 0xFC;

/// Art-Net DMX OpCode (`OpOutput` / `OpDmx` = 0x5000 little-endian).
const ARTNET_HEADER: &[u8; 8] = b"Art-Net\0";
const ARTNET_OP_DMX: u16 = 0x5000;
const ARTNET_PROTO_VER: u16 = 14;

/// ANSI E1.31 (sACN) ACN packet identifier (`ASC-E1.17\0\0\0`).
const SACN_ACN_ID: &[u8; 12] = b"ASC-E1.17\0\0\0";
const SACN_VECTOR_ROOT_DATA: u32 = 0x0000_0004;
const SACN_VECTOR_E131_DATA: u32 = 0x0000_0002;
const SACN_VECTOR_DMP_SET_PROP: u8 = 0x02;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LightingConfig {
    pub enabled: bool,
    pub osc_enabled: bool,
    pub osc_target: String,
    pub midi_clock_enabled: bool,
    pub midi_port_index: Option<u32>,
    pub artnet_enabled: bool,
    pub artnet_target: String,
    pub artnet_universe: u16,
    pub sacn_enabled: bool,
    pub sacn_target: String,
    pub sacn_universe: u16,
    pub sacn_priority: u8,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            osc_enabled: false,
            osc_target: "127.0.0.1:9000".to_string(),
            midi_clock_enabled: false,
            midi_port_index: None,
            artnet_enabled: false,
            artnet_target: "127.0.0.1:6454".to_string(),
            artnet_universe: 0,
            sacn_enabled: false,
            sacn_target: "127.0.0.1:5568".to_string(),
            sacn_universe: 1,
            sacn_priority: 100,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightingStats {
    pub osc_packets_sent: u64,
    pub artnet_packets_sent: u64,
    pub sacn_packets_sent: u64,
    pub midi_ticks_emitted: u64,
    pub midi_port_open: bool,
    pub midi_port_name: Option<String>,
    pub midi_available_ports: Vec<(u32, String)>,
    pub last_midi_bytes: Vec<u8>,
    pub last_dmx_preview: [u8; 16],
    pub last_error: Option<String>,
}

impl Default for LightingStats {
    fn default() -> Self {
        Self {
            osc_packets_sent: 0,
            artnet_packets_sent: 0,
            sacn_packets_sent: 0,
            midi_ticks_emitted: 0,
            midi_port_open: false,
            midi_port_name: None,
            midi_available_ports: Vec::new(),
            last_midi_bytes: Vec::new(),
            last_dmx_preview: [0u8; 16],
            last_error: None,
        }
    }
}

/// Live Show Control + beat/stem energy inputs driving DMX lighting channels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShowLightingDrive {
    pub beat_phase: f32,
    pub stem_energy: f32,
    pub active_scene: Option<u16>,
    pub timecode: Option<Timecode>,
}

impl Default for ShowLightingDrive {
    fn default() -> Self {
        Self {
            beat_phase: 0.0,
            stem_energy: 0.0,
            active_scene: None,
            timecode: None,
        }
    }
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

/// Encodes an ANSI E1.31 (sACN) DMX Data Packet (126-byte header + 512 DMX slots = 638 bytes).
pub fn encode_sacn_dmx(
    sequence: u8,
    universe: u16,
    priority: u8,
    source_name: &str,
    cid: [u8; 16],
    channels: &[u8; 512],
) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(126 + 512);
    // Root Layer (38 bytes)
    pkt.extend_from_slice(&0x0010u16.to_be_bytes()); // Preamble Size
    pkt.extend_from_slice(&0x0000u16.to_be_bytes()); // Post-amble Size
    pkt.extend_from_slice(SACN_ACN_ID); // ACN Packet Identifier (12)
    let root_len: u16 = 0x7000 | ((638 - 16) as u16);
    pkt.extend_from_slice(&root_len.to_be_bytes());
    pkt.extend_from_slice(&SACN_VECTOR_ROOT_DATA.to_be_bytes());
    pkt.extend_from_slice(&cid);

    // Framing Layer (77 bytes)
    let framing_len: u16 = 0x7000 | ((638 - 38) as u16);
    pkt.extend_from_slice(&framing_len.to_be_bytes());
    pkt.extend_from_slice(&SACN_VECTOR_E131_DATA.to_be_bytes());
    let mut name_buf = [0u8; 64];
    let src_bytes = source_name.as_bytes();
    let copy_len = src_bytes.len().min(63);
    name_buf[..copy_len].copy_from_slice(&src_bytes[..copy_len]);
    pkt.extend_from_slice(&name_buf);
    pkt.push(priority.min(200));
    pkt.extend_from_slice(&0u16.to_be_bytes()); // Synchronization Address
    pkt.push(sequence);
    pkt.push(0); // Options
    pkt.extend_from_slice(&universe.max(1).to_be_bytes());

    // DMP Layer (11 bytes + 512 DMX channels)
    let dmp_len: u16 = 0x7000 | ((638 - 115) as u16);
    pkt.extend_from_slice(&dmp_len.to_be_bytes());
    pkt.push(SACN_VECTOR_DMP_SET_PROP);
    pkt.push(0xA1); // Address & Data Type
    pkt.extend_from_slice(&0x0000u16.to_be_bytes()); // First Property Address
    pkt.extend_from_slice(&0x0001u16.to_be_bytes()); // Address Increment
    pkt.extend_from_slice(&513u16.to_be_bytes()); // Property Value Count (start code + 512 slots)
    pkt.push(0x00); // DMX Start Code
    pkt.extend_from_slice(channels);
    pkt
}

/// Computes beat phase (`0.0..1.0`) and aggregated stem energy (`0.0..1.0`) from telemetry.
pub fn derive_show_drive(
    snap: &TelemetrySnapshot,
    active_scene: Option<u16>,
    timecode: Option<Timecode>,
    now_ms: u64,
) -> ShowLightingDrive {
    let any_playing = snap.decks.iter().any(|d| d.playing);
    let beat_phase = if any_playing && snap.master_bpm > 20.0 {
        let beats = (now_ms as f64 / 60_000.0) * (snap.master_bpm as f64);
        beats.fract() as f32
    } else {
        0.0
    };
    let mut stem_sum = 0.0f32;
    let mut stem_cnt = 0u32;
    for d in snap.decks.iter().take(8) {
        if d.playing {
            let energy = d.level_peak * d.fader * if d.stems_on { 1.15 } else { 0.75 };
            stem_sum += energy;
            stem_cnt += 1;
        }
    }
    let stem_energy = if stem_cnt > 0 {
        (stem_sum / stem_cnt as f32).clamp(0.0, 1.0)
    } else {
        snap.master_level.clamp(0.0, 1.0) * 0.5
    };
    ShowLightingDrive {
        beat_phase,
        stem_energy,
        active_scene,
        timecode,
    }
}

/// Derives a 512-channel DMX universe frame from telemetry + Show Control drive:
/// - Ch 1: Master level (0..255)
/// - Ch 2: Busy ratio (0..255)
/// - Ch 3: Overload strobe flag (255 if overloaded, 0 otherwise)
/// - Ch 4: Gig mode flag (255 if active, 0 otherwise)
/// - Ch 5: Beat phase pulse (0..255)
/// - Ch 6: Stem/Deck energy (0..255)
/// - Ch 7: Active Show Control Scene low byte (0..255)
/// - Ch 8: Timecode seconds (0..59)
/// - Ch 9: Timecode frames (0..59)
/// - Ch 10+: Per-deck `[playing (0/255), peak (0..255), fader (0..255), stems (0/255)]`
pub fn snapshot_to_dmx_with_show(snap: &TelemetrySnapshot, drive: &ShowLightingDrive) -> [u8; 512] {
    let mut dmx = [0u8; 512];
    dmx[0] = (snap.master_level.clamp(0.0, 1.0) * 255.0).round() as u8;
    dmx[1] = (snap.overload.busy_ratio.clamp(0.0, 1.0) * 255.0).round() as u8;
    dmx[2] = if snap.overload.overloaded { 255 } else { 0 };
    dmx[3] = if snap.gig_mode { 255 } else { 0 };

    let beat_pulse = (1.0 - drive.beat_phase.clamp(0.0, 1.0)).powi(2);
    dmx[4] = (beat_pulse * 255.0).round() as u8;
    dmx[5] = (drive.stem_energy.clamp(0.0, 1.0) * 255.0).round() as u8;
    dmx[6] = (drive.active_scene.unwrap_or(0) & 0xFF) as u8;
    if let Some(tc) = drive.timecode {
        dmx[7] = tc.seconds;
        dmx[8] = tc.frames;
    }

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

#[allow(dead_code)]
pub fn snapshot_to_dmx(snap: &TelemetrySnapshot) -> [u8; 512] {
    snapshot_to_dmx_with_show(snap, &ShowLightingDrive::default())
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
    sacn_seq: u8,
    sacn_cid: [u8; 16],
    was_playing: bool,
    midi_phase_acc: f64,
    last_emit_ms: u64,
    #[cfg(windows)]
    midi_out_handle: Option<winmm_midi::HMidiOut>,
    #[cfg(windows)]
    midi_opened_port: Option<u32>,
}

impl Default for LightingEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for LightingEngine {
    fn drop(&mut self) {
        self.close_midi_port();
    }
}

impl LightingEngine {
    pub fn new() -> Self {
        Self {
            config: LightingConfig::default(),
            stats: LightingStats::default(),
            socket: None,
            artnet_seq: 1,
            sacn_seq: 1,
            sacn_cid: *b"COMBINECONSOLE05",
            was_playing: false,
            midi_phase_acc: 0.0,
            last_emit_ms: 0,
            #[cfg(windows)]
            midi_out_handle: None,
            #[cfg(windows)]
            midi_opened_port: None,
        }
    }

    pub fn close_midi_port(&mut self) {
        #[cfg(windows)]
        if let Some(h) = self.midi_out_handle.take() {
            winmm_midi::close_port(h);
        }
        #[cfg(windows)]
        {
            self.midi_opened_port = None;
        }
        self.stats.midi_port_open = false;
        self.stats.midi_port_name = None;
    }

    #[allow(dead_code)]
    pub fn refresh_midi_ports(&mut self) {
        #[cfg(windows)]
        {
            self.stats.midi_available_ports = winmm_midi::list_ports();
        }
        #[cfg(not(windows))]
        {
            self.stats.midi_available_ports.clear();
        }
    }

    fn ensure_midi_port(&mut self) {
        #[cfg(windows)]
        {
            let ports = winmm_midi::list_ports();
            self.stats.midi_available_ports = ports.clone();
            if ports.is_empty() {
                self.close_midi_port();
                return;
            }
            let target_idx = self
                .config
                .midi_port_index
                .and_then(|idx| ports.iter().find(|(i, _)| *i == idx).map(|(i, _)| *i))
                .or_else(|| {
                    ports
                        .iter()
                        .find(|(_, name)| !name.to_ascii_lowercase().contains("wavetable"))
                        .map(|(i, _)| *i)
                });
            let Some(port_idx) = target_idx else {
                // Only software GS Wavetable Synth exists (not a real external MIDI clock port)
                // unless explicitly selected by user via `midi_port_index`.
                self.close_midi_port();
                return;
            };
            if self.midi_out_handle.is_some() && self.midi_opened_port == Some(port_idx) {
                return;
            }
            self.close_midi_port();
            match winmm_midi::open_port(port_idx) {
                Ok(h) => {
                    self.midi_out_handle = Some(h);
                    self.midi_opened_port = Some(port_idx);
                    self.stats.midi_port_open = true;
                    self.stats.midi_port_name = ports
                        .into_iter()
                        .find(|(i, _)| *i == port_idx)
                        .map(|(_, n)| n);
                }
                Err(code) => {
                    self.stats.midi_port_open = false;
                    self.stats.midi_port_name = None;
                    self.stats.last_error = Some(format!("WinMM midiOutOpen failed (code {code})"));
                }
            }
        }
        #[cfg(not(windows))]
        {
            self.close_midi_port();
        }
    }

    fn send_midi_bytes(&mut self, bytes: &[u8]) -> Option<String> {
        #[cfg(windows)]
        {
            let Some(handle) = self.midi_out_handle else {
                return None;
            };
            for &b in bytes {
                if let Err(code) = winmm_midi::send_short_byte(handle, b) {
                    self.close_midi_port();
                    return Some(format!("WinMM midiOutShortMsg failed (code {code})"));
                }
                if b == MIDI_CLOCK_TICK {
                    self.stats.midi_ticks_emitted += 1;
                }
            }
            None
        }
        #[cfg(not(windows))]
        {
            let _ = bytes;
            None
        }
    }

    /// Emits non-RT OSC, MIDI Clock, Art-Net, and sACN E1.31 packets driven by telemetry + Show Control.
    /// Zero sockets or MIDI ports are opened when `config.enabled` is false.
    pub fn process_show_frame(
        &mut self,
        snap: &TelemetrySnapshot,
        drive: &ShowLightingDrive,
        now_ms: u64,
    ) {
        let channels = snapshot_to_dmx_with_show(snap, drive);
        self.stats.last_dmx_preview.copy_from_slice(&channels[..16]);

        if !self.config.enabled {
            self.socket = None;
            self.close_midi_port();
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

        let mut frame_error: Option<String> = None;

        if self.config.midi_clock_enabled {
            self.ensure_midi_port();
            let any_playing = snap.decks.iter().any(|d| d.playing);
            let bytes = advance_midi_clock(
                snap.master_bpm,
                any_playing,
                &mut self.was_playing,
                &mut self.midi_phase_acc,
                dt_ms,
            );
            if !bytes.is_empty() {
                if self.stats.midi_port_open {
                    if let Some(err) = self.send_midi_bytes(&bytes) {
                        frame_error = Some(err);
                    }
                }
                self.stats.last_midi_bytes = bytes;
            }
        } else {
            self.close_midi_port();
            self.was_playing = false;
            self.midi_phase_acc = 0.0;
        }

        let need_udp =
            self.config.osc_enabled || self.config.artnet_enabled || self.config.sacn_enabled;
        if !need_udp {
            self.socket = None;
            if frame_error.is_some() {
                self.stats.last_error = frame_error;
            }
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

        let mut any_udp_ok = false;

        if self.config.osc_enabled {
            let pkt_bpm = encode_osc_f32("/combine/clock/bpm", snap.master_bpm);
            let pkt_lvl = encode_osc_f32("/combine/master/level", snap.master_level);
            let pkt_ovl =
                encode_osc_i32("/combine/health/overloaded", i32::from(snap.overload.overloaded));
            for pkt in [&pkt_bpm, &pkt_lvl, &pkt_ovl] {
                match sock.send_to(pkt, &self.config.osc_target) {
                    Ok(_) => {
                        self.stats.osc_packets_sent += 1;
                        any_udp_ok = true;
                    }
                    Err(e) => {
                        frame_error = Some(format!("OSC send failed: {e}"));
                    }
                }
            }
        }

        if self.config.artnet_enabled {
            let pkt = encode_artnet_dmx(self.artnet_seq, self.config.artnet_universe, &channels);
            self.artnet_seq = self.artnet_seq.wrapping_add(1).max(1);
            match sock.send_to(&pkt, &self.config.artnet_target) {
                Ok(_) => {
                    self.stats.artnet_packets_sent += 1;
                    any_udp_ok = true;
                }
                Err(e) => {
                    frame_error = Some(format!("Art-Net send failed: {e}"));
                }
            }
        }

        if self.config.sacn_enabled {
            let pkt = encode_sacn_dmx(
                self.sacn_seq,
                self.config.sacn_universe,
                self.config.sacn_priority,
                "Combine Console v0.5",
                self.sacn_cid,
                &channels,
            );
            self.sacn_seq = self.sacn_seq.wrapping_add(1);
            match sock.send_to(&pkt, &self.config.sacn_target) {
                Ok(_) => {
                    self.stats.sacn_packets_sent += 1;
                    any_udp_ok = true;
                }
                Err(e) => {
                    frame_error = Some(format!("sACN send failed: {e}"));
                }
            }
        }

        if let Some(err) = frame_error {
            self.stats.last_error = Some(err);
        } else if any_udp_ok {
            self.stats.last_error = None;
        }
    }

    #[allow(dead_code)]
    pub fn process_snapshot(&mut self, snap: &TelemetrySnapshot, now_ms: u64) {
        self.process_show_frame(snap, &ShowLightingDrive::default(), now_ms);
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
            midi_port_index: None,
            artnet_enabled: true,
            artnet_target: art_rx.local_addr().unwrap().to_string(),
            artnet_universe: 1,
            sacn_enabled: false,
            sacn_target: "127.0.0.1:5568".to_string(),
            sacn_universe: 1,
            sacn_priority: 100,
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

    #[test]
    fn sacn_e131_and_show_driven_dmx_channels_roundtrip_over_udp() {
        use combine_engine::timecode::TimecodeRate;
        use std::time::Duration;

        let sacn_rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        sacn_rx
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();

        let snap = demo_snapshot(10_000);
        let tc = Timecode::new(1, 2, 34, 19, TimecodeRate::Fps25).unwrap();
        let drive = ShowLightingDrive {
            beat_phase: 0.0,
            stem_energy: 0.80,
            active_scene: Some(22),
            timecode: Some(tc),
        };

        let mut engine = LightingEngine::new();
        engine.config = LightingConfig {
            enabled: true,
            sacn_enabled: true,
            sacn_target: sacn_rx.local_addr().unwrap().to_string(),
            sacn_universe: 3,
            sacn_priority: 120,
            ..Default::default()
        };

        engine.process_show_frame(&snap, &drive, 10_000);
        assert_eq!(engine.stats.sacn_packets_sent, 1);
        assert_eq!(engine.stats.last_dmx_preview[4], 255); // beat pulse
        assert_eq!(engine.stats.last_dmx_preview[5], 204); // stem energy
        assert_eq!(engine.stats.last_dmx_preview[6], 22); // active scene
        assert_eq!(engine.stats.last_dmx_preview[7], 34); // TC seconds
        assert_eq!(engine.stats.last_dmx_preview[8], 19); // TC frames

        let mut buf = [0u8; 1024];
        let (n, _) = sacn_rx.recv_from(&mut buf).unwrap();
        assert_eq!(n, 638);
        assert_eq!(&buf[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(buf[108], 120); // priority
        assert_eq!(u16::from_be_bytes([buf[113], buf[114]]), 3); // universe 3
        assert_eq!(buf[125], 0); // DMX start code
        assert_eq!(buf[126 + 6], 22); // Scene channel
        assert_eq!(buf[126 + 7], 34); // TC seconds channel
    }

    #[test]
    fn udp_send_success_clears_previous_last_error() {
        use std::time::Duration;

        let osc_rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        osc_rx
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();

        let mut engine = LightingEngine::new();
        engine.config = LightingConfig {
            enabled: true,
            osc_enabled: true,
            osc_target: "invalid-address-not-a-port".to_string(),
            ..Default::default()
        };
        let snap = demo_snapshot(10_000);
        engine.process_snapshot(&snap, 10_000);
        assert!(engine.stats.last_error.is_some());

        engine.config.osc_target = osc_rx.local_addr().unwrap().to_string();
        engine.process_snapshot(&snap, 10_200);
        assert!(
            engine.stats.last_error.is_none(),
            "subsequent successful UDP send_to must clear last_error, got {:?}",
            engine.stats.last_error
        );
        assert_eq!(engine.stats.osc_packets_sent, 3);
    }
}
