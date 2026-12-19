//! Shared dLive MIDI-over-TCP Bridge (`192.168.1.70:51325`), Windows Named Pipe IPC
//! (`\\.\pipe\combine-link-midi`), Pilot Tone Trigger (`PTT` via Goertzel), Talk Light Trigger
//! (`TLT` via dLive MIDI + mic RMS hysteresis), and Bitfocus Companion / Stream Deck HTTP State Bus.

use combine_engine::dlive_midi::{
    encode_dlive_message, format_console_event, DliveMessage, DliveMidiParser, DliveTarget,
    DLIVE_MIDI_TCP_PORT,
};
use combine_sync::{
    constant_time_eq, is_private_lan_or_loopback, sanitize_text_field, validate_http_origin,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_DLIVE_HOST: &str = "192.168.1.70";
pub const DEFAULT_DLIVE_PORT: u16 = DLIVE_MIDI_TCP_PORT;
pub const DEFAULT_MIDI_PIPE_NAME: &str = r"\\.\pipe\combine-link-midi";
pub const ENV_MIDI_PIPE_NAME: &str = "COMBINE_LINK_MIDI_PIPE";
pub const DEFAULT_COMPANION_PORT: u16 = 47440;
pub const MAX_MIDI_MONITOR_ENTRIES: usize = 200;

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn format_raw_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Configuration for the Goertzel single-bin Pilot Tone Trigger (`PTT`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PilotToneConfig {
    pub enabled: bool,
    pub target_freq_hz: f32,
    pub threshold_dbfs: f32,
    pub dropout_holdover_ms: u64,
    pub failover_scene: u16,
    pub failover_scene_label: String,
}

impl Default for PilotToneConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target_freq_hz: 19_000.0,
            threshold_dbfs: -40.0,
            dropout_holdover_ms: 250,
            failover_scene: 99,
            failover_scene_label: "Inserts Out".to_string(),
        }
    }
}

/// Runtime state of the Pilot Tone Trigger (`PTT`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum PilotToneState {
    #[default]
    Disabled,
    ArmedHealthy {
        level_dbfs: f32,
    },
    DropWarning {
        elapsed_ms: u64,
    },
    FailoverTriggered {
        level_dbfs: f32,
    },
}

impl PilotToneState {
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::ArmedHealthy { .. } => "ArmedHealthy",
            Self::DropWarning { .. } => "DropWarning",
            Self::FailoverTriggered { .. } => "FailoverTriggered",
        }
    }

    pub fn display_text(self) -> String {
        match self {
            Self::Disabled => "Disabled".to_string(),
            Self::ArmedHealthy { level_dbfs } => format!("Armed ({level_dbfs:.1} dBFS)"),
            Self::DropWarning { elapsed_ms } => format!("Drop Warning ({elapsed_ms} ms)"),
            Self::FailoverTriggered { level_dbfs } => {
                format!("FAILOVER TRIGGERED ({level_dbfs:.1} dBFS)")
            }
        }
    }
}

/// Zero-allocation Goertzel single-bin tone monitor for automated dLive failover.
#[derive(Clone, Debug)]
pub struct PilotToneDetector {
    pub config: PilotToneConfig,
    state: PilotToneState,
    dropout_accum_ms: f64,
    last_level_dbfs: f32,
    latched_failover: bool,
}

impl PilotToneDetector {
    pub fn new(config: PilotToneConfig) -> Self {
        let state = if config.enabled {
            PilotToneState::ArmedHealthy {
                level_dbfs: -120.0,
            }
        } else {
            PilotToneState::Disabled
        };
        Self {
            config,
            state,
            dropout_accum_ms: 0.0,
            last_level_dbfs: -120.0,
            latched_failover: false,
        }
    }

    pub fn state(&self) -> PilotToneState {
        self.state
    }

    pub fn last_level_dbfs(&self) -> f32 {
        self.last_level_dbfs
    }

    pub fn set_config(&mut self, config: PilotToneConfig) {
        let was_enabled = self.config.enabled;
        self.config = config;
        if !self.config.enabled {
            self.dropout_accum_ms = 0.0;
            self.latched_failover = false;
            self.state = PilotToneState::Disabled;
        } else if !was_enabled {
            self.dropout_accum_ms = 0.0;
            self.latched_failover = false;
            self.state = PilotToneState::ArmedHealthy {
                level_dbfs: self.last_level_dbfs,
            };
        }
    }

    /// Evaluates an audio block using a zero-alloc Goertzel single-bin filter.
    pub fn process_samples(&mut self, sample_rate: u32, samples: &[f32]) -> PilotToneState {
        if !self.config.enabled {
            self.dropout_accum_ms = 0.0;
            self.latched_failover = false;
            self.state = PilotToneState::Disabled;
            return self.state;
        }
        if samples.is_empty()
            || sample_rate == 0
            || self.config.target_freq_hz <= 0.0
            || self.config.target_freq_hz >= (sample_rate as f32 * 0.5)
        {
            return self.state;
        }

        let n = samples.len();
        let omega =
            2.0 * std::f64::consts::PI * (self.config.target_freq_hz as f64) / (sample_rate as f64);
        let coeff = 2.0 * omega.cos();
        let mut s_prev = 0.0_f64;
        let mut s_prev2 = 0.0_f64;
        for &x in samples {
            let s = (x as f64) + coeff * s_prev - s_prev2;
            s_prev2 = s_prev;
            s_prev = s;
        }
        let power = (s_prev2 * s_prev2 + s_prev * s_prev - coeff * s_prev * s_prev2).max(0.0);
        let rms = (2.0 * power).sqrt() / (n as f64);
        let level_dbfs = if rms > 1e-6 {
            (20.0 * rms.log10()) as f32
        } else {
            -120.0_f32
        };
        self.last_level_dbfs = level_dbfs;

        if self.latched_failover {
            self.state = PilotToneState::FailoverTriggered { level_dbfs };
            return self.state;
        }

        let block_ms = (n as f64 * 1000.0) / (sample_rate as f64);
        if level_dbfs >= self.config.threshold_dbfs {
            self.dropout_accum_ms = 0.0;
            self.state = PilotToneState::ArmedHealthy { level_dbfs };
        } else {
            self.dropout_accum_ms += block_ms;
            if self.dropout_accum_ms >= self.config.dropout_holdover_ms as f64 {
                self.latched_failover = true;
                self.state = PilotToneState::FailoverTriggered { level_dbfs };
            } else {
                self.state = PilotToneState::DropWarning {
                    elapsed_ms: self.dropout_accum_ms.floor() as u64,
                };
            }
        }
        self.state
    }

    /// Clears a latched failover and returns the detector to armed state.
    pub fn rearm(&mut self) -> PilotToneState {
        self.dropout_accum_ms = 0.0;
        self.latched_failover = false;
        self.state = if self.config.enabled {
            PilotToneState::ArmedHealthy {
                level_dbfs: self.last_level_dbfs,
            }
        } else {
            PilotToneState::Disabled
        };
        self.state
    }

    /// Forces a pilot tone dropout into `FailoverTriggered` for bench testing.
    pub fn simulate_drop(&mut self) -> PilotToneState {
        self.latched_failover = true;
        self.last_level_dbfs = -120.0;
        self.state = PilotToneState::FailoverTriggered {
            level_dbfs: -120.0,
        };
        self.state
    }
}

/// Configuration for the Talk Light Trigger (`TLT`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TalkLightConfig {
    pub enabled: bool,
    /// dLive input channel monitored for talkback unmute (`1..=128`).
    pub talkback_channel: u8,
    /// Optional dLive input channel monitored for red On-Air tally (`1..=128`).
    pub on_air_channel: Option<u8>,
    pub threshold_dbfs: f32,
    pub release_ms: u64,
}

impl Default for TalkLightConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            talkback_channel: 64,
            on_air_channel: None,
            threshold_dbfs: -38.0,
            release_ms: 500,
        }
    }
}

/// Talk Light Tally output state (`Off | TalkbackAmber | OnAirRed`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TalkLightState {
    #[default]
    Off,
    TalkbackAmber,
    OnAirRed,
}

impl TalkLightState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::TalkbackAmber => "TalkbackAmber",
            Self::OnAirRed => "OnAirRed",
        }
    }

    pub fn badge_text(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::TalkbackAmber => "TALKBACK",
            Self::OnAirRed => "ON AIR",
        }
    }
}

/// Monitors dLive MIDI talkback/on-air mutes and talkback mic RMS with release hysteresis.
#[derive(Clone, Debug)]
pub struct TalkLightMonitor {
    pub config: TalkLightConfig,
    midi_talkback_active: bool,
    midi_on_air_active: bool,
    mic_hold_remaining_ms: f64,
    last_mic_dbfs: f32,
    state: TalkLightState,
}

impl TalkLightMonitor {
    pub fn new(config: TalkLightConfig) -> Self {
        Self {
            config,
            midi_talkback_active: false,
            midi_on_air_active: false,
            mic_hold_remaining_ms: 0.0,
            last_mic_dbfs: -120.0,
            state: TalkLightState::Off,
        }
    }

    pub fn state(&self) -> TalkLightState {
        self.state
    }

    pub fn talkback_active(&self) -> bool {
        self.midi_talkback_active
    }

    pub fn on_air_active(&self) -> bool {
        self.midi_on_air_active
    }

    pub fn last_mic_dbfs(&self) -> f32 {
        self.last_mic_dbfs
    }

    pub fn set_config(&mut self, config: TalkLightConfig) {
        self.config = config;
        self.recompute();
    }

    pub fn set_midi_talkback(&mut self, active: bool) -> TalkLightState {
        self.midi_talkback_active = active;
        self.recompute()
    }

    pub fn set_on_air(&mut self, active: bool) -> TalkLightState {
        self.midi_on_air_active = active;
        self.recompute()
    }

    pub fn apply_dlive_message(&mut self, msg: &DliveMessage) -> TalkLightState {
        if let DliveMessage::Mute { target, muted } = msg {
            if *target == DliveTarget::Input(self.config.talkback_channel) {
                self.midi_talkback_active = !muted;
            }
            if let Some(oa_ch) = self.config.on_air_channel {
                if *target == DliveTarget::Input(oa_ch) {
                    self.midi_on_air_active = !muted;
                }
            }
        }
        self.recompute()
    }

    /// Evaluates talkback mic RMS and applies `release_ms` hysteresis before dropping back to `Off`.
    pub fn process_mic_samples(&mut self, sample_rate: u32, samples: &[f32]) -> TalkLightState {
        if samples.is_empty() || sample_rate == 0 {
            return self.recompute();
        }
        let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
        let rms = (sum_sq / samples.len() as f64).sqrt();
        let db = if rms > 1e-6 {
            (20.0 * rms.log10()) as f32
        } else {
            -120.0_f32
        };
        self.last_mic_dbfs = db;
        let block_ms = (samples.len() as f64 * 1000.0) / (sample_rate as f64);

        if db >= self.config.threshold_dbfs {
            self.mic_hold_remaining_ms = self.config.release_ms as f64;
        } else {
            self.mic_hold_remaining_ms = (self.mic_hold_remaining_ms - block_ms).max(0.0);
        }
        self.recompute()
    }

    fn recompute(&mut self) -> TalkLightState {
        self.state = if !self.config.enabled {
            TalkLightState::Off
        } else if self.midi_on_air_active {
            TalkLightState::OnAirRed
        } else if self.midi_talkback_active || self.mic_hold_remaining_ms > 0.0 {
            TalkLightState::TalkbackAmber
        } else {
            TalkLightState::Off
        };
        self.state
    }
}

/// Persistent configuration for Combine Link's shared MIDI Pipe, dLive TCP bridge, PTT, TLT, and Companion bus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BridgeBusConfig {
    pub dlive_enabled: bool,
    pub dlive_host: String,
    pub dlive_port: u16,
    pub dlive_base_channel: u8,
    pub pipe_enabled: bool,
    pub pipe_name: String,
    pub companion_enabled: bool,
    pub companion_port: u16,
    #[serde(default)]
    pub companion_bind_lan: bool,
    #[serde(default)]
    pub companion_token: Option<String>,
    pub pilot_tone: PilotToneConfig,
    pub talk_light: TalkLightConfig,
}

impl Default for BridgeBusConfig {
    fn default() -> Self {
        let env_pipe = std::env::var(ENV_MIDI_PIPE_NAME)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_MIDI_PIPE_NAME.to_string());
        Self {
            dlive_enabled: true,
            dlive_host: DEFAULT_DLIVE_HOST.to_string(),
            dlive_port: DEFAULT_DLIVE_PORT,
            dlive_base_channel: 0,
            pipe_enabled: true,
            pipe_name: env_pipe,
            companion_enabled: false,
            companion_port: DEFAULT_COMPANION_PORT,
            companion_bind_lan: false,
            companion_token: None,
            pilot_tone: PilotToneConfig::default(),
            talk_light: TalkLightConfig::default(),
        }
    }
}

impl BridgeBusConfig {
    pub fn dlive_endpoint(&self) -> String {
        format!("{}:{}", self.dlive_host.trim(), self.dlive_port)
    }

    /// Resolves the effective named pipe path, respecting explicit test overrides and `COMBINE_LINK_MIDI_PIPE`.
    pub fn effective_pipe_name(&self) -> String {
        let trimmed = self.pipe_name.trim();
        if !trimmed.is_empty() && trimmed != DEFAULT_MIDI_PIPE_NAME {
            return trimmed.to_string();
        }
        std::env::var(ENV_MIDI_PIPE_NAME)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_MIDI_PIPE_NAME.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MidiDirection {
    Tx,
    Rx,
    System,
}

impl MidiDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::System => "SYS",
        }
    }
}

/// Console-language MIDI monitor entry stored in the bounded ring buffer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiMonitorEntry {
    pub timestamp_ms: u64,
    pub direction: MidiDirection,
    pub summary: String,
    pub raw_hex: String,
}

/// Live runtime status of the shared dLive MIDI bridge, Pipe IPC, TLT, PTT, and Companion HTTP bus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeBusStatus {
    pub dlive_enabled: bool,
    pub dlive_connected: bool,
    pub dlive_endpoint: String,
    pub tx_count: u64,
    pub rx_count: u64,
    pub current_scene: Option<u16>,
    pub talkback_active: bool,
    pub on_air_active: bool,
    pub talk_light: TalkLightState,
    pub pilot_tone: PilotToneState,
    pub pipe_active: bool,
    pub pipe_name: String,
    pub connected_pipe_clients: usize,
    pub companion_addr: Option<String>,
    pub last_error: Option<String>,
}

/// Button feedback item exposed in `GET /api/state` for Bitfocus Companion / Stream Deck.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionButtonState {
    pub id: String,
    pub label: String,
    pub color: String,
    pub active: bool,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<u16>,
}

/// Wireless FOH fader channel exposed on the Mobile/Tablet HTML5 Companion & `GET /api/state`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FohFaderChannel {
    pub id: String,
    pub label: String,
    pub target: String,
    pub level_db: f32,
    pub muted: bool,
}

impl Default for FohFaderChannel {
    fn default() -> Self {
        Self {
            id: "main".to_string(),
            label: "Main LR".to_string(),
            target: "Main LR".to_string(),
            level_db: 0.0,
            muted: false,
        }
    }
}

/// Live track & Pro DJ Link status snapshot exposed on the Mobile/Tablet HTML5 Companion.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionTrackStatus {
    pub deck: String,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key: String,
    pub prolink_locked: bool,
    pub prolink_bpm: f64,
    pub prolink_master_player: Option<u8>,
    pub prolink_beat_within_bar: u8,
}

/// JSON state snapshot returned by Companion `GET /api/state`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompanionStateSnapshot {
    pub dlive_connected: bool,
    pub current_scene: Option<u16>,
    pub talkback_active: bool,
    #[serde(default)]
    pub on_air_active: bool,
    pub talk_light: TalkLightState,
    pub pilot_tone: PilotToneState,
    #[serde(default)]
    pub deck_a_playing: bool,
    #[serde(default)]
    pub deck_b_playing: bool,
    #[serde(default)]
    pub console_chase: bool,
    #[serde(default)]
    pub stage_clock_running: bool,
    #[serde(default)]
    pub stage_clock_bpm: f64,
    #[serde(default)]
    pub stage_clock_playing: bool,
    #[serde(default)]
    pub stage_clock_role: String,
    #[serde(default)]
    pub stage_clock_peers: usize,
    #[serde(default)]
    pub stage_clock_drift_ppm: f64,
    #[serde(default)]
    pub stage_clock_jitter_us: f64,
    #[serde(default)]
    pub stage_preflight_status: String,
    #[serde(default)]
    pub track_status: Option<CompanionTrackStatus>,
    #[serde(default)]
    pub foh_faders: Vec<FohFaderChannel>,
    pub buttons: Vec<CompanionButtonState>,
}

/// Request payload accepted by Companion `POST /api/press`.
#[derive(Clone, Debug, Deserialize)]
pub struct CompanionPressRequest {
    pub action: String,
    #[serde(default)]
    pub value: Option<u16>,
}

/// Request payload accepted by Mobile FOH Companion `POST /api/fader`.
#[derive(Clone, Debug, Deserialize)]
pub struct CompanionFaderRequest {
    pub target: String,
    pub level_db: f32,
}

/// Request payload accepted by Mobile FOH Companion `POST /api/mute`.
#[derive(Clone, Debug, Deserialize)]
pub struct CompanionMuteRequest {
    pub target: String,
    pub muted: bool,
}

/// Bidirectional state feedback payload accepted by Companion `POST /api/feedback`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CompanionFeedbackRequest {
    pub deck_a_playing: Option<bool>,
    pub deck_b_playing: Option<bool>,
    pub console_chase: Option<bool>,
    pub current_scene: Option<u16>,
    pub talkback_active: Option<bool>,
    pub on_air_active: Option<bool>,
    pub stage_clock_bpm: Option<f64>,
    pub stage_clock_playing: Option<bool>,
    pub stage_clock_role: Option<String>,
    pub stage_preflight_status: Option<String>,
    pub track_title: Option<String>,
    pub track_artist: Option<String>,
    pub track_deck: Option<String>,
    pub track_bpm: Option<f64>,
    pub track_key: Option<String>,
}

fn default_foh_faders() -> Vec<FohFaderChannel> {
    vec![
        FohFaderChannel {
            id: "main_lr".to_string(),
            label: "Main LR".to_string(),
            target: "Main LR".to_string(),
            level_db: 0.0,
            muted: false,
        },
        FohFaderChannel {
            id: "ch1".to_string(),
            label: "CH 1 DJ L".to_string(),
            target: "Input(1)".to_string(),
            level_db: -3.0,
            muted: false,
        },
        FohFaderChannel {
            id: "ch2".to_string(),
            label: "CH 2 DJ R".to_string(),
            target: "Input(2)".to_string(),
            level_db: -3.0,
            muted: false,
        },
        FohFaderChannel {
            id: "ch3".to_string(),
            label: "CH 3 Host".to_string(),
            target: "Input(3)".to_string(),
            level_db: -6.0,
            muted: false,
        },
        FohFaderChannel {
            id: "dca1".to_string(),
            label: "DCA 1 Music".to_string(),
            target: "Dca(1)".to_string(),
            level_db: 0.0,
            muted: false,
        },
        FohFaderChannel {
            id: "aux1".to_string(),
            label: "Aux 1 Booth".to_string(),
            target: "Aux(1)".to_string(),
            level_db: -4.0,
            muted: false,
        },
    ]
}

struct BridgeBusCore {
    config: BridgeBusConfig,
    dlive_connected: bool,
    dlive_endpoint: String,
    current_scene: Option<u16>,
    tx_count: u64,
    rx_count: u64,
    last_error: Option<String>,
    midi_log: VecDeque<MidiMonitorEntry>,
    ptt: PilotToneDetector,
    tlt: TalkLightMonitor,
    tx_sender: Option<Sender<Vec<u8>>>,
    pipe_clients: Vec<(u64, Sender<String>)>,
    next_pipe_client_id: u64,
    pipe_bound_name: Option<String>,
    companion_addr: Option<SocketAddr>,
    deck_a_playing: bool,
    deck_b_playing: bool,
    console_chase: bool,
    stage_clock_running: bool,
    stage_clock_bpm: f64,
    stage_clock_playing: bool,
    stage_clock_role: String,
    stage_clock_peers: usize,
    stage_clock_drift_ppm: f64,
    stage_clock_jitter_us: f64,
    stage_preflight_status: String,
    track_status: Option<CompanionTrackStatus>,
    foh_faders: Vec<FohFaderChannel>,
    pending_stage_actions: Vec<String>,
}

impl BridgeBusCore {
    fn new(config: BridgeBusConfig) -> Self {
        let dlive_endpoint = config.dlive_endpoint();
        let ptt = PilotToneDetector::new(config.pilot_tone.clone());
        let tlt = TalkLightMonitor::new(config.talk_light.clone());
        Self {
            config,
            dlive_connected: false,
            dlive_endpoint,
            current_scene: None,
            tx_count: 0,
            rx_count: 0,
            last_error: None,
            midi_log: VecDeque::with_capacity(MAX_MIDI_MONITOR_ENTRIES),
            ptt,
            tlt,
            tx_sender: None,
            pipe_clients: Vec::new(),
            next_pipe_client_id: 1,
            pipe_bound_name: None,
            companion_addr: None,
            deck_a_playing: false,
            deck_b_playing: false,
            console_chase: false,
            stage_clock_running: false,
            stage_clock_bpm: 124.0,
            stage_clock_playing: false,
            stage_clock_role: "Watch".to_string(),
            stage_clock_peers: 0,
            stage_clock_drift_ppm: 0.0,
            stage_clock_jitter_us: 0.0,
            stage_preflight_status: "Standby".to_string(),
            track_status: None,
            foh_faders: default_foh_faders(),
            pending_stage_actions: Vec::new(),
        }
    }

    fn push_log(&mut self, direction: MidiDirection, summary: impl Into<String>, raw: &[u8]) {
        if self.midi_log.len() >= MAX_MIDI_MONITOR_ENTRIES {
            self.midi_log.pop_front();
        }
        self.midi_log.push_back(MidiMonitorEntry {
            timestamp_ms: now_epoch_ms(),
            direction,
            summary: summary.into(),
            raw_hex: format_raw_hex(raw),
        });
    }

    fn broadcast_pipe_json(&mut self, line: String) {
        self.pipe_clients
            .retain(|(_, tx)| tx.send(line.clone()).is_ok());
    }

    fn apply_message_state(&mut self, msg: &DliveMessage) {
        if let DliveMessage::SceneRecall { scene_number } = msg {
            self.current_scene = Some(*scene_number);
        }
        let prev_tlt = self.tlt.state();
        let next_tlt = self.tlt.apply_dlive_message(msg);
        if prev_tlt != next_tlt {
            self.broadcast_tlt_event(next_tlt);
        }
    }

    fn broadcast_tlt_event(&mut self, state: TalkLightState) {
        let payload = serde_json::json!({
            "op": "talk_light",
            "talk_light": state,
            "talkback_active": self.tlt.talkback_active(),
            "on_air_active": self.tlt.on_air_active(),
        });
        self.broadcast_pipe_json(payload.to_string());
    }

    fn send_dlive_message(&mut self, msg: &DliveMessage) -> Result<String, String> {
        let bytes = encode_dlive_message(msg, self.config.dlive_base_channel)
            .map_err(|e| e.to_string())?;
        let summary = format_console_event(msg);
        self.apply_message_state(msg);
        self.tx_count += 1;
        self.push_log(MidiDirection::Tx, summary.clone(), &bytes);
        if let Some(tx) = &self.tx_sender {
            let _ = tx.send(bytes);
        }
        Ok(summary)
    }

    fn send_raw_bytes(&mut self, bytes: &[u8]) -> Result<String, String> {
        if bytes.is_empty() {
            return Err("Empty MIDI payload".to_string());
        }
        let mut parser = DliveMidiParser::new(self.config.dlive_base_channel);
        let decoded = parser.feed(bytes);
        let summary = if decoded.is_empty() {
            format!("Raw MIDI TX ({} bytes)", bytes.len())
        } else {
            let mut parts = Vec::with_capacity(decoded.len());
            for ev in &decoded {
                self.apply_message_state(ev);
                parts.push(format_console_event(ev));
            }
            parts.join("; ")
        };
        self.tx_count += 1;
        self.push_log(MidiDirection::Tx, summary.clone(), bytes);
        if let Some(tx) = &self.tx_sender {
            let _ = tx.send(bytes.to_vec());
        }
        Ok(summary)
    }

    fn trigger_failover(&mut self) -> Result<String, String> {
        let scene = self.config.pilot_tone.failover_scene;
        let label = self.config.pilot_tone.failover_scene_label.clone();
        let summary = self.send_dlive_message(&DliveMessage::SceneRecall {
            scene_number: scene,
        })?;
        self.push_log(
            MidiDirection::System,
            format!("PTT Failover -> Scene {scene:03} ({label})"),
            &[],
        );
        let event = serde_json::json!({
            "op": "pilot_failover",
            "scene": scene,
            "label": label,
            "pilot_tone": self.ptt.state(),
        });
        self.broadcast_pipe_json(event.to_string());
        Ok(summary)
    }

    fn toggle_talkback(&mut self) -> Result<bool, String> {
        let next = !self.tlt.talkback_active();
        let prev_tlt = self.tlt.state();
        let next_tlt = self.tlt.set_midi_talkback(next);
        let tb_ch = self.config.talk_light.talkback_channel;
        let _ = self.send_dlive_message(&DliveMessage::Mute {
            target: DliveTarget::Input(tb_ch),
            muted: !next,
        });
        if prev_tlt != next_tlt {
            self.broadcast_tlt_event(next_tlt);
        }
        Ok(next)
    }

    fn set_talkback(&mut self, active: bool) -> Result<bool, String> {
        let prev_tlt = self.tlt.state();
        let next_tlt = self.tlt.set_midi_talkback(active);
        let tb_ch = self.config.talk_light.talkback_channel;
        let _ = self.send_dlive_message(&DliveMessage::Mute {
            target: DliveTarget::Input(tb_ch),
            muted: !active,
        });
        if prev_tlt != next_tlt {
            self.broadcast_tlt_event(next_tlt);
        }
        Ok(active)
    }

    fn set_on_air(&mut self, active: bool) {
        let prev_tlt = self.tlt.state();
        let next_tlt = self.tlt.set_on_air(active);
        if let Some(oa_ch) = self.config.talk_light.on_air_channel {
            let _ = self.send_dlive_message(&DliveMessage::Mute {
                target: DliveTarget::Input(oa_ch),
                muted: !active,
            });
        }
        if prev_tlt != next_tlt {
            self.broadcast_tlt_event(next_tlt);
        }
    }

    fn status(&self) -> BridgeBusStatus {
        BridgeBusStatus {
            dlive_enabled: self.config.dlive_enabled,
            dlive_connected: self.dlive_connected,
            dlive_endpoint: self.dlive_endpoint.clone(),
            tx_count: self.tx_count,
            rx_count: self.rx_count,
            current_scene: self.current_scene,
            talkback_active: self.tlt.talkback_active(),
            on_air_active: self.tlt.on_air_active(),
            talk_light: self.tlt.state(),
            pilot_tone: self.ptt.state(),
            pipe_active: self.pipe_bound_name.is_some(),
            pipe_name: self
                .pipe_bound_name
                .clone()
                .unwrap_or_else(|| self.config.effective_pipe_name()),
            connected_pipe_clients: self.pipe_clients.len(),
            companion_addr: self.companion_addr.map(|a| a.to_string()),
            last_error: self.last_error.clone(),
        }
    }

    fn companion_snapshot(&self) -> CompanionStateSnapshot {
        let tb_active = self.tlt.talkback_active();
        let tlt = self.tlt.state();
        let ptt = self.ptt.state();
        let scene = self.current_scene;

        let tlt_color = match tlt {
            TalkLightState::Off => "#1E293B",
            TalkLightState::TalkbackAmber => "#F59E0B",
            TalkLightState::OnAirRed => "#EF4444",
        };
        let (ptt_label, ptt_color, ptt_active) = match ptt {
            PilotToneState::Disabled => ("PTT OFF".to_string(), "#334155", false),
            PilotToneState::ArmedHealthy { .. } => ("PTT ARMED".to_string(), "#2EC4B6", true),
            PilotToneState::DropWarning { elapsed_ms } => {
                (format!("PTT {elapsed_ms}ms"), "#F59E0B", true)
            }
            PilotToneState::FailoverTriggered { .. } => {
                ("FAILOVER!".to_string(), "#EF4444", true)
            }
        };

        let buttons = vec![
            CompanionButtonState {
                id: "talkback".to_string(),
                label: if tb_active {
                    "TB LIVE".to_string()
                } else {
                    "TALKBACK".to_string()
                },
                color: if tb_active { "#F59E0B" } else { "#334155" }.to_string(),
                active: tb_active,
                action: "toggle_talkback".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "talk_light".to_string(),
                label: tlt.badge_text().to_string(),
                color: tlt_color.to_string(),
                active: tlt != TalkLightState::Off,
                action: "toggle_talkback".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "pilot_tone".to_string(),
                label: ptt_label,
                color: ptt_color.to_string(),
                active: ptt_active,
                action: "rearm_ptt".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "failover".to_string(),
                label: format!("FAIL SCN {:03}", self.config.pilot_tone.failover_scene),
                color: if matches!(ptt, PilotToneState::FailoverTriggered { .. }) {
                    "#EF4444"
                } else {
                    "#475569"
                }
                .to_string(),
                active: matches!(ptt, PilotToneState::FailoverTriggered { .. }),
                action: "trigger_failover".to_string(),
                value: Some(self.config.pilot_tone.failover_scene),
            },
            CompanionButtonState {
                id: "current_scene".to_string(),
                label: scene
                    .map(|s| format!("SCN {s:03}"))
                    .unwrap_or_else(|| "SCN ---".to_string()),
                color: if self.dlive_connected {
                    "#0EA5E9"
                } else {
                    "#334155"
                }
                .to_string(),
                active: self.dlive_connected,
                action: "recall_scene".to_string(),
                value: scene.or(Some(1)),
            },
            CompanionButtonState {
                id: "decks_play_a".to_string(),
                label: if self.deck_a_playing {
                    "DECK A ▶".to_string()
                } else {
                    "DECK A ⏸".to_string()
                },
                color: if self.deck_a_playing { "#10B981" } else { "#334155" }.to_string(),
                active: self.deck_a_playing,
                action: "decks_play_pause_a".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "decks_play_b".to_string(),
                label: if self.deck_b_playing {
                    "DECK B ▶".to_string()
                } else {
                    "DECK B ⏸".to_string()
                },
                color: if self.deck_b_playing { "#10B981" } else { "#334155" }.to_string(),
                active: self.deck_b_playing,
                action: "decks_play_pause_b".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "console_chase".to_string(),
                label: if self.console_chase {
                    "CHASE ON".to_string()
                } else {
                    "CHASE OFF".to_string()
                },
                color: if self.console_chase { "#2EC4B6" } else { "#334155" }.to_string(),
                active: self.console_chase,
                action: "console_chase".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "console_conform".to_string(),
                label: "CONFORM".to_string(),
                color: "#0EA5E9".to_string(),
                active: false,
                action: "console_conform".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "console_panic".to_string(),
                label: "PANIC".to_string(),
                color: "#EF4444".to_string(),
                active: false,
                action: "console_panic".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "stage_clock_play".to_string(),
                label: if self.stage_clock_playing {
                    format!("CLK ▶ {:.1}", self.stage_clock_bpm)
                } else {
                    format!("CLK ⏸ {:.1}", self.stage_clock_bpm)
                },
                color: if self.stage_clock_playing {
                    "#2EC4B6"
                } else {
                    "#334155"
                }
                .to_string(),
                active: self.stage_clock_playing,
                action: "stage_clock_play_pause".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "stage_role".to_string(),
                label: format!("ROLE {}", self.stage_clock_role.to_ascii_uppercase()),
                color: if self.stage_clock_role == "Master" {
                    "#F59E0B"
                } else if self.stage_clock_role == "Dj" {
                    "#0EA5E9"
                } else {
                    "#334155"
                }
                .to_string(),
                active: self.stage_clock_running,
                action: "stage_role_cycle".to_string(),
                value: None,
            },
            CompanionButtonState {
                id: "stage_preflight".to_string(),
                label: format!("PREFLIGHT {}", self.stage_preflight_status),
                color: if self.stage_preflight_status.starts_with("PASS") {
                    "#10B981"
                } else if self.stage_preflight_status.starts_with("WARN") {
                    "#F59E0B"
                } else {
                    "#334155"
                }
                .to_string(),
                active: self.stage_preflight_status.starts_with("PASS"),
                action: "stage_run_preflight".to_string(),
                value: None,
            },
        ];

        CompanionStateSnapshot {
            dlive_connected: self.dlive_connected,
            current_scene: scene,
            talkback_active: tb_active,
            on_air_active: self.tlt.on_air_active(),
            talk_light: tlt,
            pilot_tone: ptt,
            deck_a_playing: self.deck_a_playing,
            deck_b_playing: self.deck_b_playing,
            console_chase: self.console_chase,
            stage_clock_running: self.stage_clock_running,
            stage_clock_bpm: self.stage_clock_bpm,
            stage_clock_playing: self.stage_clock_playing,
            stage_clock_role: self.stage_clock_role.clone(),
            stage_clock_peers: self.stage_clock_peers,
            stage_clock_drift_ppm: self.stage_clock_drift_ppm,
            stage_clock_jitter_us: self.stage_clock_jitter_us,
            stage_preflight_status: self.stage_preflight_status.clone(),
            track_status: self.track_status.clone(),
            foh_faders: self.foh_faders.clone(),
            buttons,
        }
    }

    fn set_foh_fader(&mut self, target_str: &str, level_db: f32) -> Result<FohFaderChannel, String> {
        if !level_db.is_finite() {
            return Err("level_db must be finite".to_string());
        }
        let clamped_db = level_db.clamp(-120.0, 10.0);
        let parsed = parse_dlive_target(target_str)?;
        self.send_dlive_message(&DliveMessage::Fader {
            target: parsed,
            level_db: clamped_db,
        })?;
        let mut updated = None;
        for ch in &mut self.foh_faders {
            if ch.target.eq_ignore_ascii_case(target_str.trim())
                || ch.id.eq_ignore_ascii_case(target_str.trim())
            {
                ch.level_db = clamped_db;
                updated = Some(ch.clone());
                break;
            }
        }
        let ch = updated.unwrap_or_else(|| {
            let entry = FohFaderChannel {
                id: sanitize_text_field(target_str, 32),
                label: sanitize_text_field(target_str, 32),
                target: sanitize_text_field(target_str, 32),
                level_db: clamped_db,
                muted: false,
            };
            self.foh_faders.push(entry.clone());
            entry
        });
        let ev = serde_json::json!({
            "op": "foh_fader",
            "target": ch.target,
            "level_db": ch.level_db,
        });
        self.broadcast_pipe_json(ev.to_string());
        Ok(ch)
    }

    fn set_foh_mute(&mut self, target_str: &str, muted: bool) -> Result<FohFaderChannel, String> {
        let parsed = parse_dlive_target(target_str)?;
        self.send_dlive_message(&DliveMessage::Mute {
            target: parsed,
            muted,
        })?;
        let mut updated = None;
        for ch in &mut self.foh_faders {
            if ch.target.eq_ignore_ascii_case(target_str.trim())
                || ch.id.eq_ignore_ascii_case(target_str.trim())
            {
                ch.muted = muted;
                updated = Some(ch.clone());
                break;
            }
        }
        let ch = updated.unwrap_or_else(|| {
            let entry = FohFaderChannel {
                id: sanitize_text_field(target_str, 32),
                label: sanitize_text_field(target_str, 32),
                target: sanitize_text_field(target_str, 32),
                level_db: 0.0,
                muted,
            };
            self.foh_faders.push(entry.clone());
            entry
        });
        let ev = serde_json::json!({
            "op": "foh_mute",
            "target": ch.target,
            "muted": ch.muted,
        });
        self.broadcast_pipe_json(ev.to_string());
        Ok(ch)
    }

    fn execute_companion_action(&mut self, req: &CompanionPressRequest) -> Result<(), String> {
        match req.action.trim() {
            "recall_scene" => {
                let scene = req
                    .value
                    .ok_or_else(|| "recall_scene requires numeric 'value'".to_string())?;
                self.send_dlive_message(&DliveMessage::SceneRecall {
                    scene_number: scene,
                })?;
                Ok(())
            }
            "toggle_talkback" => {
                self.toggle_talkback()?;
                Ok(())
            }
            "toggle_on_air" => {
                let next = !self.tlt.on_air_active();
                self.set_on_air(next);
                Ok(())
            }
            "trigger_failover" => {
                self.ptt.simulate_drop();
                self.trigger_failover()?;
                Ok(())
            }
            "rearm_ptt" => {
                self.ptt.rearm();
                self.push_log(MidiDirection::System, "PTT Re-Armed via Companion", &[]);
                Ok(())
            }
            "decks_play_pause_a" => {
                self.deck_a_playing = !self.deck_a_playing;
                self.push_log(
                    MidiDirection::System,
                    format!(
                        "[Companion -> DECKS] Deck A {}",
                        if self.deck_a_playing { "PLAY" } else { "PAUSE" }
                    ),
                    &[],
                );
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "decks",
                    "action": "decks_play_pause_a",
                    "deck": "A",
                    "playing": self.deck_a_playing,
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            "decks_play_pause_b" => {
                self.deck_b_playing = !self.deck_b_playing;
                self.push_log(
                    MidiDirection::System,
                    format!(
                        "[Companion -> DECKS] Deck B {}",
                        if self.deck_b_playing { "PLAY" } else { "PAUSE" }
                    ),
                    &[],
                );
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "decks",
                    "action": "decks_play_pause_b",
                    "deck": "B",
                    "playing": self.deck_b_playing,
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            "console_chase" => {
                self.console_chase = !self.console_chase;
                self.push_log(
                    MidiDirection::System,
                    format!(
                        "[Companion -> Console] Chase {}",
                        if self.console_chase { "ON" } else { "OFF" }
                    ),
                    &[],
                );
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "console",
                    "action": "console_chase",
                    "chase": self.console_chase,
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            "console_conform" => {
                self.push_log(
                    MidiDirection::System,
                    "[Companion -> Console] Conform to Playhead",
                    &[],
                );
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "console",
                    "action": "console_conform",
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            "console_panic" => {
                self.console_chase = false;
                self.push_log(MidiDirection::System, "[Companion -> Console] SHOW PANIC", &[]);
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "console",
                    "action": "console_panic",
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            "stage_clock_play_pause" => {
                self.stage_clock_playing = !self.stage_clock_playing;
                self.pending_stage_actions
                    .push("stage_clock_play_pause".to_string());
                self.push_log(
                    MidiDirection::System,
                    format!(
                        "[Companion -> Stage Link] Clock {}",
                        if self.stage_clock_playing { "PLAY" } else { "PAUSE" }
                    ),
                    &[],
                );
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "stage_link",
                    "action": "stage_clock_play_pause",
                    "playing": self.stage_clock_playing,
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            "stage_role_cycle" => {
                let next_role = match self.stage_clock_role.as_str() {
                    "Watch" => "Dj",
                    "Dj" => "Master",
                    _ => "Watch",
                };
                self.stage_clock_role = next_role.to_string();
                self.pending_stage_actions
                    .push(format!("stage_role:{next_role}"));
                self.push_log(
                    MidiDirection::System,
                    format!("[Companion -> Stage Link] Role -> {next_role}"),
                    &[],
                );
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "stage_link",
                    "action": "stage_role_cycle",
                    "role": next_role,
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            "stage_run_preflight" => {
                self.pending_stage_actions
                    .push("stage_run_preflight".to_string());
                self.push_log(
                    MidiDirection::System,
                    "[Companion -> Stage Link] Preflight Requested",
                    &[],
                );
                let ev = serde_json::json!({
                    "op": "companion_action",
                    "target": "stage_link",
                    "action": "stage_run_preflight",
                });
                self.broadcast_pipe_json(ev.to_string());
                Ok(())
            }
            other => Err(format!("Unsupported Companion action '{other}'")),
        }
    }

    fn apply_companion_feedback(&mut self, fb: &CompanionFeedbackRequest) {
        if let Some(a) = fb.deck_a_playing {
            self.deck_a_playing = a;
        }
        if let Some(b) = fb.deck_b_playing {
            self.deck_b_playing = b;
        }
        if let Some(c) = fb.console_chase {
            self.console_chase = c;
        }
        if let Some(sc) = fb.current_scene {
            self.current_scene = Some(sc);
        }
        if let Some(tb) = fb.talkback_active {
            self.tlt.set_midi_talkback(tb);
        }
        if let Some(oa) = fb.on_air_active {
            self.tlt.set_on_air(oa);
        }
        if let Some(bpm) = fb.stage_clock_bpm.filter(|b| b.is_finite() && (20.0..=300.0).contains(b)) {
            self.stage_clock_bpm = bpm;
            self.pending_stage_actions.push(format!("stage_bpm:{bpm:.2}"));
        }
        if let Some(playing) = fb.stage_clock_playing {
            self.stage_clock_playing = playing;
            self.pending_stage_actions
                .push(format!("stage_playing:{playing}"));
        }
        if let Some(ref role) = fb.stage_clock_role {
            let norm = match role.trim().to_ascii_lowercase().as_str() {
                "master" => "Master",
                "dj" => "Dj",
                _ => "Watch",
            };
            self.stage_clock_role = norm.to_string();
            self.pending_stage_actions.push(format!("stage_role:{norm}"));
        }
        if let Some(ref pf) = fb.stage_preflight_status {
            self.stage_preflight_status = sanitize_text_field(pf, 48);
        }
        if fb.track_title.is_some() || fb.track_artist.is_some() {
            let cur = self.track_status.get_or_insert_with(CompanionTrackStatus::default);
            if let Some(ref title) = fb.track_title {
                cur.title = sanitize_text_field(title, 160);
            }
            if let Some(ref artist) = fb.track_artist {
                cur.artist = sanitize_text_field(artist, 160);
            }
            if let Some(ref deck) = fb.track_deck {
                cur.deck = sanitize_text_field(deck, 16);
            }
            if let Some(bpm) = fb.track_bpm.filter(|b| b.is_finite() && *b > 0.0) {
                cur.bpm = Some(bpm);
            }
            if let Some(ref key) = fb.track_key {
                cur.key = sanitize_text_field(key, 16);
            }
        }
        let ev = serde_json::json!({
            "op": "companion_feedback",
            "deck_a_playing": self.deck_a_playing,
            "deck_b_playing": self.deck_b_playing,
            "console_chase": self.console_chase,
            "current_scene": self.current_scene,
            "talk_light": self.tlt.state(),
            "stage_clock_bpm": self.stage_clock_bpm,
            "stage_clock_playing": self.stage_clock_playing,
            "stage_clock_role": self.stage_clock_role,
        });
        self.broadcast_pipe_json(ev.to_string());
    }
}

/// Thread-safe handle managing the dLive TCP worker, Named Pipe server, PTT/TLT state, and Companion HTTP server.
pub struct BridgeBusHandle {
    core: Arc<Mutex<BridgeBusCore>>,
    stop_flag: Arc<AtomicBool>,
    dlive_thread: Option<JoinHandle<()>>,
    pipe_thread: Option<JoinHandle<()>>,
    companion_thread: Option<JoinHandle<()>>,
    pipe_wake_name: Option<String>,
    companion_wake_addr: Option<SocketAddr>,
}

impl BridgeBusHandle {
    pub fn start(config: BridgeBusConfig) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let core = Arc::new(Mutex::new(BridgeBusCore::new(config.clone())));

        let mut dlive_thread = None;
        if config.dlive_enabled {
            let (tx_sender, tx_rx) = mpsc::channel::<Vec<u8>>();
            core.lock().unwrap().tx_sender = Some(tx_sender);
            let core_ref = Arc::clone(&core);
            let stop_ref = Arc::clone(&stop_flag);
            let cfg_clone = config.clone();
            dlive_thread = std::thread::Builder::new()
                .name("combine-link-dlive-tcp".into())
                .spawn(move || run_dlive_tcp_worker(cfg_clone, tx_rx, stop_ref, core_ref))
                .ok();
        }

        let mut pipe_thread = None;
        let mut pipe_wake_name = None;
        if config.pipe_enabled {
            let pipe_name = config.effective_pipe_name();
            if !pipe_name.is_empty() {
                core.lock().unwrap().pipe_bound_name = Some(pipe_name.clone());
                pipe_wake_name = Some(pipe_name.clone());
                let core_ref = Arc::clone(&core);
                let stop_ref = Arc::clone(&stop_flag);
                pipe_thread = std::thread::Builder::new()
                    .name("combine-link-midi-pipe".into())
                    .spawn(move || run_pipe_server(&pipe_name, stop_ref, core_ref))
                    .ok();
            }
        }

        let mut companion_thread = None;
        let mut companion_wake_addr = None;
        if config.companion_enabled {
            let bind_ip = if config.companion_bind_lan {
                IpAddr::V4(Ipv4Addr::UNSPECIFIED)
            } else {
                IpAddr::V4(Ipv4Addr::LOCALHOST)
            };
            let bind_addr = SocketAddr::new(bind_ip, config.companion_port);
            match TcpListener::bind(bind_addr) {
                Ok(listener) => {
                    let local_addr = listener.local_addr().ok().map(|a| {
                        if a.ip().is_unspecified() {
                            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), a.port())
                        } else {
                            a
                        }
                    });
                    if let Some(addr) = local_addr {
                        core.lock().unwrap().companion_addr = Some(addr);
                        companion_wake_addr = Some(addr);
                    }
                    let core_ref = Arc::clone(&core);
                    let stop_ref = Arc::clone(&stop_flag);
                    companion_thread = std::thread::Builder::new()
                        .name("combine-link-companion-http".into())
                        .spawn(move || run_companion_http_server(listener, stop_ref, core_ref))
                        .ok();
                }
                Err(e) => {
                    let mut g = core.lock().unwrap();
                    g.last_error = Some(format!(
                        "Companion HTTP bind failed on {bind_addr}: {e}"
                    ));
                }
            }
        }

        Self {
            core,
            stop_flag,
            dlive_thread,
            pipe_thread,
            companion_thread,
            pipe_wake_name,
            companion_wake_addr,
        }
    }

    pub fn config(&self) -> BridgeBusConfig {
        self.core.lock().unwrap().config.clone()
    }

    pub fn status(&self) -> BridgeBusStatus {
        self.core.lock().unwrap().status()
    }

    pub fn companion_addr(&self) -> Option<SocketAddr> {
        self.core.lock().unwrap().companion_addr
    }

    pub fn companion_snapshot(&self) -> CompanionStateSnapshot {
        self.core.lock().unwrap().companion_snapshot()
    }

    pub fn press_companion_button(&self, action: &str, value: Option<u16>) -> Result<(), String> {
        let mut g = self.core.lock().unwrap();
        g.execute_companion_action(&CompanionPressRequest {
            action: action.to_string(),
            value,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_stage_link_state(
        &self,
        running: bool,
        bpm: f64,
        playing: bool,
        role: &str,
        peers: usize,
        drift_ppm: f64,
        jitter_us: f64,
        preflight_status: &str,
    ) {
        let mut g = self.core.lock().unwrap();
        g.stage_clock_running = running;
        if bpm.is_finite() && bpm > 0.0 {
            g.stage_clock_bpm = bpm;
        }
        g.stage_clock_playing = playing;
        g.stage_clock_role = role.to_string();
        g.stage_clock_peers = peers;
        g.stage_clock_drift_ppm = drift_ppm;
        g.stage_clock_jitter_us = jitter_us;
        if !preflight_status.trim().is_empty() {
            g.stage_preflight_status = preflight_status.to_string();
        }
    }

    pub fn take_pending_stage_actions(&self) -> Vec<String> {
        let mut g = self.core.lock().unwrap();
        std::mem::take(&mut g.pending_stage_actions)
    }

    pub fn update_track_status(&self, status: Option<CompanionTrackStatus>) {
        let mut g = self.core.lock().unwrap();
        g.track_status = status;
    }

    pub fn broadcast_library_import(
        &self,
        transfer_id: &str,
        sender_name: &str,
        created: usize,
        existing: usize,
        db_rev: i64,
    ) {
        let mut g = self.core.lock().unwrap();
        let ev = serde_json::json!({
            "op": "library_import",
            "transfer_id": transfer_id,
            "sender_name": sender_name,
            "created": created,
            "existing": existing,
            "db_rev": db_rev,
        });
        g.broadcast_pipe_json(ev.to_string());
    }

    pub fn midi_log(&self) -> Vec<MidiMonitorEntry> {
        self.core
            .lock()
            .unwrap()
            .midi_log
            .iter()
            .cloned()
            .collect()
    }

    pub fn clear_midi_log(&self) {
        self.core.lock().unwrap().midi_log.clear();
    }

    pub fn send_dlive_message(&self, msg: &DliveMessage) -> Result<String, String> {
        self.core.lock().unwrap().send_dlive_message(msg)
    }

    pub fn recall_scene(&self, scene_number: u16) -> Result<String, String> {
        self.send_dlive_message(&DliveMessage::SceneRecall { scene_number })
    }

    pub fn toggle_talkback(&self) -> Result<bool, String> {
        self.core.lock().unwrap().toggle_talkback()
    }

    pub fn set_on_air(&self, active: bool) {
        self.core.lock().unwrap().set_on_air(active);
    }

    /// Processes an audio block through the Goertzel Pilot Tone Trigger (`PTT`).
    /// On first transition into `FailoverTriggered`, recalls `failover_scene` over dLive MIDI.
    pub fn feed_pilot_samples(&self, sample_rate: u32, samples: &[f32]) -> PilotToneState {
        let mut g = self.core.lock().unwrap();
        let prev = g.ptt.state();
        let next = g.ptt.process_samples(sample_rate, samples);
        if !matches!(prev, PilotToneState::FailoverTriggered { .. })
            && matches!(next, PilotToneState::FailoverTriggered { .. })
        {
            if let Err(e) = g.trigger_failover() {
                g.last_error = Some(e);
            }
        }
        next
    }

    /// Processes talkback mic samples through the Talk Light Trigger (`TLT`) RMS hysteresis gate.
    pub fn feed_talkback_mic_samples(&self, sample_rate: u32, samples: &[f32]) -> TalkLightState {
        let mut g = self.core.lock().unwrap();
        let prev = g.tlt.state();
        let next = g.tlt.process_mic_samples(sample_rate, samples);
        if prev != next {
            g.broadcast_tlt_event(next);
        }
        next
    }

    pub fn simulate_pilot_drop(&self) -> PilotToneState {
        let mut g = self.core.lock().unwrap();
        let prev = g.ptt.state();
        let next = g.ptt.simulate_drop();
        if !matches!(prev, PilotToneState::FailoverTriggered { .. }) {
            if let Err(e) = g.trigger_failover() {
                g.last_error = Some(e);
            }
        }
        next
    }

    pub fn rearm_pilot(&self) -> PilotToneState {
        let mut g = self.core.lock().unwrap();
        let next = g.ptt.rearm();
        g.push_log(MidiDirection::System, "PTT Re-Armed", &[]);
        next
    }

    pub fn update_runtime_thresholds(
        &self,
        pilot_tone: PilotToneConfig,
        talk_light: TalkLightConfig,
    ) {
        let mut g = self.core.lock().unwrap();
        g.config.pilot_tone = pilot_tone.clone();
        g.config.talk_light = talk_light.clone();
        g.ptt.set_config(pilot_tone);
        g.tlt.set_config(talk_light);
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        {
            let mut g = self.core.lock().unwrap();
            g.tx_sender = None;
            g.pipe_clients.clear();
            g.pipe_bound_name = None;
            g.companion_addr = None;
        }
        if let Some(addr) = self.companion_wake_addr.take() {
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(80));
        }
        if let Some(pipe_name) = self.pipe_wake_name.take() {
            if let Some(h) = self.pipe_thread.take() {
                for _ in 0..15 {
                    if h.is_finished() {
                        break;
                    }
                    wake_pipe_accept(&pipe_name);
                    std::thread::sleep(Duration::from_millis(12));
                }
                let _ = h.join();
            }
        }
        if let Some(h) = self.dlive_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.pipe_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.companion_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for BridgeBusHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_dlive_tcp_worker(
    cfg: BridgeBusConfig,
    tx_rx: Receiver<Vec<u8>>,
    stop: Arc<AtomicBool>,
    core: Arc<Mutex<BridgeBusCore>>,
) {
    let endpoint = cfg.dlive_endpoint();
    let mut parser = DliveMidiParser::new(cfg.dlive_base_channel);

    while !stop.load(Ordering::Acquire) {
        let connect_res = match endpoint.to_socket_addrs() {
            Ok(mut addrs) => match addrs.next() {
                Some(addr) => TcpStream::connect_timeout(&addr, Duration::from_millis(350)),
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::AddrNotAvailable,
                    "No address resolved",
                )),
            },
            Err(e) => Err(e),
        };

        match connect_res {
            Ok(mut stream) => {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(20)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                let _ = stream.set_nodelay(true);
                parser.reset();

                {
                    let mut g = core.lock().unwrap();
                    g.dlive_connected = true;
                    g.last_error = None;
                    g.push_log(
                        MidiDirection::System,
                        format!("Connected to dLive MIDI TCP ({endpoint})"),
                        &[],
                    );
                }

                let mut buf = [0u8; 1024];
                while !stop.load(Ordering::Acquire) {
                    let mut write_failed = false;
                    while let Ok(bytes) = tx_rx.try_recv() {
                        if let Err(e) = stream.write_all(&bytes) {
                            let mut g = core.lock().unwrap();
                            g.dlive_connected = false;
                            g.last_error = Some(format!("dLive TCP write error: {e}"));
                            write_failed = true;
                            break;
                        }
                    }
                    if write_failed {
                        break;
                    }

                    match stream.read(&mut buf) {
                        Ok(0) => {
                            let mut g = core.lock().unwrap();
                            g.dlive_connected = false;
                            g.push_log(MidiDirection::System, "dLive closed TCP connection", &[]);
                            break;
                        }
                        Ok(n) => {
                            let slice = &buf[..n];
                            let events = parser.feed(slice);
                            if !events.is_empty() {
                                let mut g = core.lock().unwrap();
                                for ev in events {
                                    g.rx_count += 1;
                                    g.apply_message_state(&ev);
                                    let summary = format_console_event(&ev);
                                    g.push_log(MidiDirection::Rx, summary.clone(), slice);
                                    let broadcast = serde_json::json!({
                                        "op": "dlive_rx",
                                        "summary": summary,
                                        "raw_hex": format_raw_hex(slice),
                                        "current_scene": g.current_scene,
                                        "talkback_active": g.tlt.talkback_active(),
                                        "talk_light": g.tlt.state(),
                                    });
                                    g.broadcast_pipe_json(broadcast.to_string());
                                }
                            }
                        }
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut => {}
                        Err(e) => {
                            let mut g = core.lock().unwrap();
                            g.dlive_connected = false;
                            g.last_error = Some(format!("dLive TCP read error: {e}"));
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                {
                    let mut g = core.lock().unwrap();
                    g.dlive_connected = false;
                    g.last_error = Some(format!("dLive offline ({endpoint}): {e}"));
                }
                while tx_rx.try_recv().is_ok() {}
                for _ in 0..10 {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
        }
    }
}

fn parse_dlive_target(raw: &str) -> Result<DliveTarget, String> {
    let s = raw.trim();
    let parse_num = |prefix: &str, s: &str| -> Option<u8> {
        s.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|n| n.trim().parse::<u8>().ok())
    };
    if let Some(n) = parse_num("Input(", s)
        .or_else(|| s.strip_prefix("CH ").and_then(|n| n.trim().parse::<u8>().ok()))
    {
        return Ok(DliveTarget::Input(n));
    }
    if let Some(n) = parse_num("Dca(", s)
        .or_else(|| s.strip_prefix("DCA ").and_then(|n| n.trim().parse::<u8>().ok()))
    {
        return Ok(DliveTarget::Dca(n));
    }
    if let Some(n) = parse_num("Group(", s)
        .or_else(|| s.strip_prefix("Group ").and_then(|n| n.trim().parse::<u8>().ok()))
    {
        return Ok(DliveTarget::Group(n));
    }
    if let Some(n) = parse_num("Aux(", s)
        .or_else(|| s.strip_prefix("Aux ").and_then(|n| n.trim().parse::<u8>().ok()))
    {
        return Ok(DliveTarget::Aux(n));
    }
    if let Some(n) = parse_num("Matrix(", s)
        .or_else(|| s.strip_prefix("Matrix ").and_then(|n| n.trim().parse::<u8>().ok()))
    {
        return Ok(DliveTarget::Matrix(n));
    }
    if let Some(n) = parse_num("Main(", s) {
        return Ok(DliveTarget::Main(n));
    }
    if s.eq_ignore_ascii_case("Main LR") {
        return Ok(DliveTarget::Main(1));
    }
    if let Some(n) = parse_num("FxSend(", s) {
        return Ok(DliveTarget::FxSend(n));
    }
    if let Some(n) = parse_num("FxReturn(", s) {
        return Ok(DliveTarget::FxReturn(n));
    }
    Err(format!("Unknown dLive target '{s}'"))
}

fn parse_hex_bytes(raw_hex: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = raw_hex
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
        .collect();
    if cleaned.is_empty() || cleaned.len() % 2 != 0 {
        return Err("Invalid raw_hex length".to_string());
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for i in (0..cleaned.len()).step_by(2) {
        let byte = u8::from_str_radix(&cleaned[i..i + 2], 16)
            .map_err(|_| format!("Invalid hex byte '{}'", &cleaned[i..i + 2]))?;
        out.push(byte);
    }
    Ok(out)
}

fn handle_pipe_json_line(line: &str, core: &Arc<Mutex<BridgeBusCore>>) -> String {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return serde_json::json!({
            "op": "error",
            "ok": false,
            "error": "Invalid JSON line"
        })
        .to_string();
    };

    // Support legacy combine-console telemetry hook (`{"source":"combine-console","event":"..."}`).
    if val.get("op").is_none() && val.get("source").is_some() {
        let src = val
            .get("source")
            .and_then(|v| v.as_str())
            .unwrap_or("ipc");
        let ev = val
            .get("event")
            .and_then(|v| v.as_str())
            .unwrap_or("event");
        core.lock()
            .unwrap()
            .push_log(MidiDirection::System, format!("[{src}] {ev}"), &[]);
        return serde_json::json!({ "op": "ack", "ok": true }).to_string();
    }

    let op = val.get("op").and_then(|v| v.as_str()).unwrap_or("");
    let mut g = core.lock().unwrap();
    match op {
        "status" => {
            let st = g.status();
            serde_json::json!({
                "op": "status",
                "ok": true,
                "dlive_connected": st.dlive_connected,
                "dlive_endpoint": st.dlive_endpoint,
                "current_scene": st.current_scene,
                "talkback_active": st.talkback_active,
                "on_air_active": st.on_air_active,
                "talk_light": st.talk_light,
                "pilot_tone": st.pilot_tone,
                "tx_count": st.tx_count,
                "rx_count": st.rx_count,
                "pipe_name": st.pipe_name,
                "companion_addr": st.companion_addr,
            })
            .to_string()
        }
        "recall_scene" => {
            let Some(scene) = val
                .get("scene")
                .or_else(|| val.get("scene_number"))
                .and_then(|v| v.as_u64())
                .and_then(|n| u16::try_from(n).ok())
            else {
                return serde_json::json!({
                    "op": "ack",
                    "op_for": "recall_scene",
                    "ok": false,
                    "error": "Missing numeric 'scene'"
                })
                .to_string();
            };
            match g.send_dlive_message(&DliveMessage::SceneRecall {
                scene_number: scene,
            }) {
                Ok(summary) => serde_json::json!({
                    "op": "ack",
                    "op_for": "recall_scene",
                    "ok": true,
                    "summary": summary,
                    "current_scene": g.current_scene,
                })
                .to_string(),
                Err(e) => serde_json::json!({
                    "op": "ack",
                    "op_for": "recall_scene",
                    "ok": false,
                    "error": e,
                })
                .to_string(),
            }
        }
        "dlive_tx" => {
            if let Some(raw_bytes) = val.get("raw_bytes").and_then(|v| v.as_array()) {
                let bytes: Vec<u8> = raw_bytes
                    .iter()
                    .filter_map(|x| x.as_u64().and_then(|n| u8::try_from(n).ok()))
                    .collect();
                return match g.send_raw_bytes(&bytes) {
                    Ok(summary) => serde_json::json!({
                        "op": "ack",
                        "op_for": "dlive_tx",
                        "ok": true,
                        "summary": summary,
                    })
                    .to_string(),
                    Err(e) => serde_json::json!({
                        "op": "ack",
                        "op_for": "dlive_tx",
                        "ok": false,
                        "error": e,
                    })
                    .to_string(),
                };
            }
            if let Some(raw_hex) = val.get("raw_hex").and_then(|v| v.as_str()) {
                return match parse_hex_bytes(raw_hex).and_then(|b| g.send_raw_bytes(&b)) {
                    Ok(summary) => serde_json::json!({
                        "op": "ack",
                        "op_for": "dlive_tx",
                        "ok": true,
                        "summary": summary,
                    })
                    .to_string(),
                    Err(e) => serde_json::json!({
                        "op": "ack",
                        "op_for": "dlive_tx",
                        "ok": false,
                        "error": e,
                    })
                    .to_string(),
                };
            }

            match parse_dlive_tx_value(&val).and_then(|msg| g.send_dlive_message(&msg)) {
                Ok(summary) => serde_json::json!({
                    "op": "ack",
                    "op_for": "dlive_tx",
                    "ok": true,
                    "summary": summary,
                })
                .to_string(),
                Err(e) => serde_json::json!({
                    "op": "ack",
                    "op_for": "dlive_tx",
                    "ok": false,
                    "error": e,
                })
                .to_string(),
            }
        }
        "toggle_talkback" => match g.toggle_talkback() {
            Ok(active) => serde_json::json!({
                "op": "ack",
                "op_for": "toggle_talkback",
                "ok": true,
                "talkback_active": active,
                "talk_light": g.tlt.state(),
            })
            .to_string(),
            Err(e) => serde_json::json!({
                "op": "ack",
                "op_for": "toggle_talkback",
                "ok": false,
                "error": e,
            })
            .to_string(),
        },
        "set_talkback" => {
            let active = val.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
            match g.set_talkback(active) {
                Ok(active) => serde_json::json!({
                    "op": "ack",
                    "op_for": "set_talkback",
                    "ok": true,
                    "talkback_active": active,
                    "talk_light": g.tlt.state(),
                })
                .to_string(),
                Err(e) => serde_json::json!({
                    "op": "ack",
                    "op_for": "set_talkback",
                    "ok": false,
                    "error": e,
                })
                .to_string(),
            }
        }
        "set_on_air" => {
            let active = val.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
            g.set_on_air(active);
            serde_json::json!({
                "op": "ack",
                "op_for": "set_on_air",
                "ok": true,
                "talk_light": g.tlt.state(),
            })
            .to_string()
        }
        "trigger_failover" => {
            g.ptt.simulate_drop();
            match g.trigger_failover() {
                Ok(summary) => serde_json::json!({
                    "op": "ack",
                    "op_for": "trigger_failover",
                    "ok": true,
                    "summary": summary,
                    "pilot_tone": g.ptt.state(),
                })
                .to_string(),
                Err(e) => serde_json::json!({
                    "op": "ack",
                    "op_for": "trigger_failover",
                    "ok": false,
                    "error": e,
                })
                .to_string(),
            }
        }
        "rearm_ptt" => {
            let ptt = g.ptt.rearm();
            serde_json::json!({
                "op": "ack",
                "op_for": "rearm_ptt",
                "ok": true,
                "pilot_tone": ptt,
            })
            .to_string()
        }
        "decks_state" => {
            if let Some(a) = val.get("deck_a_playing").and_then(|v| v.as_bool()) {
                g.deck_a_playing = a;
            }
            if let Some(b) = val.get("deck_b_playing").and_then(|v| v.as_bool()) {
                g.deck_b_playing = b;
            }
            serde_json::json!({
                "op": "ack",
                "op_for": "decks_state",
                "ok": true,
                "deck_a_playing": g.deck_a_playing,
                "deck_b_playing": g.deck_b_playing,
            })
            .to_string()
        }
        "console_state" => {
            if let Some(c) = val.get("chase").and_then(|v| v.as_bool()) {
                g.console_chase = c;
            }
            serde_json::json!({
                "op": "ack",
                "op_for": "console_state",
                "ok": true,
                "console_chase": g.console_chase,
            })
            .to_string()
        }
        _ => serde_json::json!({
            "op": "error",
            "ok": false,
            "error": format!("Unsupported pipe op '{op}'"),
        })
        .to_string(),
    }
}

fn parse_dlive_tx_value(val: &serde_json::Value) -> Result<DliveMessage, String> {
    let kind = val
        .get("kind")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "dlive_tx requires 'kind', 'raw_hex', or 'raw_bytes'".to_string())?;
    match kind {
        "scene_recall" => {
            let scene = val
                .get("scene")
                .or_else(|| val.get("scene_number"))
                .and_then(|v| v.as_u64())
                .and_then(|n| u16::try_from(n).ok())
                .ok_or_else(|| "scene_recall requires numeric 'scene'".to_string())?;
            Ok(DliveMessage::SceneRecall {
                scene_number: scene,
            })
        }
        "fader" => {
            let target_str = val
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "fader requires 'target'".to_string())?;
            let level_db = val
                .get("level_db")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| "fader requires numeric 'level_db'".to_string())?
                as f32;
            Ok(DliveMessage::Fader {
                target: parse_dlive_target(target_str)?,
                level_db,
            })
        }
        "mute" => {
            let target_str = val
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "mute requires 'target'".to_string())?;
            let muted = val
                .get("muted")
                .and_then(|v| v.as_bool())
                .ok_or_else(|| "mute requires boolean 'muted'".to_string())?;
            Ok(DliveMessage::Mute {
                target: parse_dlive_target(target_str)?,
                muted,
            })
        }
        "hpf_enable" => {
            let target_str = val
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "hpf_enable requires 'target'".to_string())?;
            let enabled = val
                .get("enabled")
                .and_then(|v| v.as_bool())
                .ok_or_else(|| "hpf_enable requires boolean 'enabled'".to_string())?;
            Ok(DliveMessage::HpfEnable {
                target: parse_dlive_target(target_str)?,
                enabled,
            })
        }
        "hpf_freq" => {
            let target_str = val
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "hpf_freq requires 'target'".to_string())?;
            let freq_hz = val
                .get("freq_hz")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| "hpf_freq requires numeric 'freq_hz'".to_string())?
                as f32;
            Ok(DliveMessage::HpfFreq {
                target: parse_dlive_target(target_str)?,
                freq_hz,
            })
        }
        "aux_send" => {
            let src_str = val
                .get("source")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "aux_send requires 'source'".to_string())?;
            let dst_str = val
                .get("dest")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "aux_send requires 'dest'".to_string())?;
            let level_db = val
                .get("level_db")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| "aux_send requires numeric 'level_db'".to_string())?
                as f32;
            Ok(DliveMessage::AuxSend {
                source: parse_dlive_target(src_str)?,
                dest: parse_dlive_target(dst_str)?,
                level_db,
            })
        }
        other => Err(format!("Unsupported dlive_tx kind '{other}'")),
    }
}

#[cfg(windows)]
fn wake_pipe_accept(pipe_name: &str) {
    let _ = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(pipe_name);
}

#[cfg(not(windows))]
fn wake_pipe_accept(_pipe_name: &str) {}

#[cfg(windows)]
fn run_pipe_server(pipe_name: &str, stop: Arc<AtomicBool>, core: Arc<Mutex<BridgeBusCore>>) {
    win_pipe::serve_loop(pipe_name, stop, core);
}

#[cfg(not(windows))]
fn run_pipe_server(_pipe_name: &str, stop: Arc<AtomicBool>, _core: Arc<Mutex<BridgeBusCore>>) {
    while !stop.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(windows)]
mod win_pipe {
    use super::{handle_pipe_json_line, BridgeBusCore};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::Duration;

    type Handle = *mut c_void;
    const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const ERROR_PIPE_CONNECTED: u32 = 535;

    extern "system" {
        fn CreateNamedPipeW(
            lpName: *const u16,
            dwOpenMode: u32,
            dwPipeMode: u32,
            nMaxInstances: u32,
            nOutBufferSize: u32,
            nInBufferSize: u32,
            nDefaultTimeOut: u32,
            lpSecurityAttributes: *mut c_void,
        ) -> Handle;
        fn ConnectNamedPipe(hNamedPipe: Handle, lpOverlapped: *mut c_void) -> i32;
        fn PeekNamedPipe(
            hNamedPipe: Handle,
            lpBuffer: *mut u8,
            nBufferSize: u32,
            lpBytesRead: *mut u32,
            lpTotalBytesAvail: *mut u32,
            lpBytesLeftThisMessage: *mut u32,
        ) -> i32;
        fn ReadFile(
            hFile: Handle,
            lpBuffer: *mut u8,
            nNumberOfBytesToRead: u32,
            lpNumberOfBytesRead: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn WriteFile(
            hFile: Handle,
            lpBuffer: *const u8,
            nNumberOfBytesToWrite: u32,
            lpNumberOfBytesWritten: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn FlushFileBuffers(hFile: Handle) -> i32;
        fn DisconnectNamedPipe(hNamedPipe: Handle) -> i32;
        fn CloseHandle(hObject: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    struct PipeHandle(Handle);
    unsafe impl Send for PipeHandle {}
    impl Drop for PipeHandle {
        fn drop(&mut self) {
            unsafe {
                DisconnectNamedPipe(self.0);
                CloseHandle(self.0);
            }
        }
    }

    fn write_line(h: Handle, line: &str) -> bool {
        let mut payload = Vec::with_capacity(line.len() + 1);
        payload.extend_from_slice(line.as_bytes());
        if !line.ends_with('\n') {
            payload.push(b'\n');
        }
        let mut off = 0;
        while off < payload.len() {
            let mut written = 0u32;
            let ok = unsafe {
                WriteFile(
                    h,
                    payload[off..].as_ptr(),
                    (payload.len() - off) as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || written == 0 {
                return false;
            }
            off += written as usize;
        }
        unsafe {
            FlushFileBuffers(h);
        }
        true
    }

    pub fn serve_loop(pipe_name: &str, stop: Arc<AtomicBool>, core: Arc<Mutex<BridgeBusCore>>) {
        let wide: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
        while !stop.load(Ordering::Acquire) {
            let h = unsafe {
                CreateNamedPipeW(
                    wide.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    65_536,
                    65_536,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if h == INVALID_HANDLE_VALUE {
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
            let connected = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) } != 0
                || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
            if !connected || stop.load(Ordering::Acquire) {
                unsafe {
                    if connected {
                        DisconnectNamedPipe(h);
                    }
                    CloseHandle(h);
                }
                continue;
            }

            let wrapped = PipeHandle(h);
            let core_clone = Arc::clone(&core);
            let stop_clone = Arc::clone(&stop);
            std::thread::Builder::new()
                .name("combine-link-midi-pipe-client".into())
                .spawn(move || serve_client(wrapped, stop_clone, core_clone))
                .ok();
        }
    }

    struct PipeClientGuard {
        id: u64,
        core: Arc<Mutex<BridgeBusCore>>,
    }

    impl Drop for PipeClientGuard {
        fn drop(&mut self) {
            if let Ok(mut g) = self.core.lock() {
                g.pipe_clients.retain(|(cid, _)| *cid != self.id);
            }
        }
    }

    fn serve_client(
        handle: PipeHandle,
        stop: Arc<AtomicBool>,
        core: Arc<Mutex<BridgeBusCore>>,
    ) {
        let (tx, rx) = mpsc::channel::<String>();
        let client_id = {
            let mut g = core.lock().unwrap();
            let id = g.next_pipe_client_id;
            g.next_pipe_client_id += 1;
            g.pipe_clients.push((id, tx));
            id
        };
        let _guard = PipeClientGuard {
            id: client_id,
            core: Arc::clone(&core),
        };

        let mut pending_in = Vec::<u8>::new();
        let mut chunk = [0u8; 4096];

        while !stop.load(Ordering::Acquire) {
            // 1. Flush any asynchronous broadcasts (e.g., dlive_rx, talk_light, pilot_failover).
            let mut write_err = false;
            while let Ok(msg) = rx.try_recv() {
                if !write_line(handle.0, &msg) {
                    write_err = true;
                    break;
                }
            }
            if write_err {
                break;
            }

            // 2. Non-blocking peek to check for incoming client command bytes.
            let mut avail = 0u32;
            let peek_ok = unsafe {
                PeekNamedPipe(
                    handle.0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut avail,
                    std::ptr::null_mut(),
                )
            };
            if peek_ok == 0 {
                break;
            }

            if avail > 0 {
                let to_read = (avail as usize).min(chunk.len()) as u32;
                let mut read_n = 0u32;
                let ok = unsafe {
                    ReadFile(
                        handle.0,
                        chunk.as_mut_ptr(),
                        to_read,
                        &mut read_n,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 || read_n == 0 {
                    break;
                }
                pending_in.extend_from_slice(&chunk[..read_n as usize]);
                while let Some(pos) = pending_in.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = pending_in.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    let reply = handle_pipe_json_line(&line, &core);
                    if !reply.is_empty() && !write_line(handle.0, &reply) {
                        return;
                    }
                }
            } else {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
    }
}

fn run_companion_http_server(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    core: Arc<Mutex<BridgeBusCore>>,
) {
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((mut stream, peer_addr)) => {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                handle_companion_http_conn(&mut stream, peer_addr, &core);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn verify_companion_token(
    headers: &HashMap<String, String>,
    peer_ip: IpAddr,
    expected_token: Option<&str>,
) -> Result<(), &'static str> {
    let expected = expected_token.map(str::trim).filter(|s| !s.is_empty());
    if expected.is_none() && peer_ip.is_loopback() {
        return Ok(());
    }
    let Some(exp) = expected else {
        return Err("Companion control token not configured");
    };
    let provided = headers
        .get("x-companion-token")
        .or_else(|| headers.get("x-pairing-code"))
        .map(String::as_str)
        .or_else(|| {
            headers
                .get("authorization")
                .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        })
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(tok) = provided else {
        return Err("Companion control token required");
    };
    if !constant_time_eq(tok.as_bytes(), exp.as_bytes()) {
        return Err("Invalid companion control token");
    }
    Ok(())
}

fn handle_companion_http_conn(
    stream: &mut TcpStream,
    peer_addr: SocketAddr,
    core: &Arc<Mutex<BridgeBusCore>>,
) {
    if !is_private_lan_or_loopback(peer_addr.ip()) {
        let _ = write_http_response(
            stream,
            403,
            "Forbidden",
            r#"{"ok":false,"error":"Private LAN or loopback required"}"#,
        );
        return;
    }

    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 1024];
    let mut header_end = None;

    while header_end.is_none() && buf.len() < 16_384 {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                header_end = buf.windows(4).position(|w| w == b"\r\n\r\n");
            }
            Err(_) => break,
        }
    }

    let Some(hdr_idx) = header_end else {
        let _ = write_http_response(
            stream,
            400,
            "Bad Request",
            r#"{"ok":false,"error":"Malformed HTTP request"}"#,
        );
        return;
    };

    let (method, path, headers, content_length) = {
        let headers_str = String::from_utf8_lossy(&buf[..hdr_idx]);
        let mut lines = headers_str.lines();
        let request_line = lines.next().unwrap_or("");
        let mut req_parts = request_line.split_whitespace();
        let method = req_parts.next().unwrap_or("").to_string();
        let path = req_parts.next().unwrap_or("").to_string();

        let mut hdrs = HashMap::new();
        for line in lines {
            if let Some((name, val)) = line.split_once(':') {
                hdrs.insert(name.trim().to_ascii_lowercase(), val.trim().to_string());
            }
        }

        let content_length: usize = hdrs
            .get("content-length")
            .and_then(|val| val.parse::<usize>().ok())
            .unwrap_or(0)
            .min(65_536);
        (method, path, hdrs, content_length)
    };

    if let Err(msg) = validate_http_origin(&headers) {
        let resp = serde_json::json!({ "ok": false, "error": msg });
        let _ = write_http_response(stream, 403, "Forbidden", &resp.to_string());
        return;
    }

    let body_start = hdr_idx + 4;
    while buf.len() < body_start + content_length {
        match stream.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
        }
    }

    let body = &buf[body_start..(body_start + content_length).min(buf.len())];

    let raw_path = path.split('?').next().unwrap_or(path.as_str());
    match (method.as_str(), raw_path) {
        ("GET", "/") | ("GET", "/mobile") | ("GET", "/foh") => {
            let snap = core.lock().unwrap().companion_snapshot();
            let html = render_mobile_foh_companion_html(&snap);
            let _ = write_http_html_response(stream, 200, "OK", &html);
        }
        ("GET", "/api/state") => {
            let snap = core.lock().unwrap().companion_snapshot();
            let json = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
            let _ = write_http_response(stream, 200, "OK", &json);
        }
        ("POST", "/api/fader") => {
            let tok_opt = core.lock().unwrap().config.companion_token.clone();
            if let Err(msg) = verify_companion_token(&headers, peer_addr.ip(), tok_opt.as_deref()) {
                let resp = serde_json::json!({ "ok": false, "error": msg });
                let _ = write_http_response(stream, 403, "Forbidden", &resp.to_string());
                return;
            }
            let Ok(req) = serde_json::from_slice::<CompanionFaderRequest>(body) else {
                let _ = write_http_response(
                    stream,
                    400,
                    "Bad Request",
                    r#"{"ok":false,"error":"Invalid JSON fader payload"}"#,
                );
                return;
            };
            let mut g = core.lock().unwrap();
            match g.set_foh_fader(&req.target, req.level_db) {
                Ok(channel) => {
                    let snap = g.companion_snapshot();
                    let resp = serde_json::json!({
                        "ok": true,
                        "channel": channel,
                        "state": snap,
                    });
                    let _ = write_http_response(stream, 200, "OK", &resp.to_string());
                }
                Err(err) => {
                    let resp = serde_json::json!({ "ok": false, "error": err });
                    let _ = write_http_response(stream, 400, "Bad Request", &resp.to_string());
                }
            }
        }
        ("POST", "/api/mute") => {
            let tok_opt = core.lock().unwrap().config.companion_token.clone();
            if let Err(msg) = verify_companion_token(&headers, peer_addr.ip(), tok_opt.as_deref()) {
                let resp = serde_json::json!({ "ok": false, "error": msg });
                let _ = write_http_response(stream, 403, "Forbidden", &resp.to_string());
                return;
            }
            let Ok(req) = serde_json::from_slice::<CompanionMuteRequest>(body) else {
                let _ = write_http_response(
                    stream,
                    400,
                    "Bad Request",
                    r#"{"ok":false,"error":"Invalid JSON mute payload"}"#,
                );
                return;
            };
            let mut g = core.lock().unwrap();
            match g.set_foh_mute(&req.target, req.muted) {
                Ok(channel) => {
                    let snap = g.companion_snapshot();
                    let resp = serde_json::json!({
                        "ok": true,
                        "channel": channel,
                        "state": snap,
                    });
                    let _ = write_http_response(stream, 200, "OK", &resp.to_string());
                }
                Err(err) => {
                    let resp = serde_json::json!({ "ok": false, "error": err });
                    let _ = write_http_response(stream, 400, "Bad Request", &resp.to_string());
                }
            }
        }
        ("POST", "/api/press") => {
            let tok_opt = core.lock().unwrap().config.companion_token.clone();
            if let Err(msg) = verify_companion_token(&headers, peer_addr.ip(), tok_opt.as_deref()) {
                let resp = serde_json::json!({ "ok": false, "error": msg });
                let _ = write_http_response(stream, 403, "Forbidden", &resp.to_string());
                return;
            }
            let Ok(req) = serde_json::from_slice::<CompanionPressRequest>(body) else {
                let _ = write_http_response(
                    stream,
                    400,
                    "Bad Request",
                    r#"{"ok":false,"error":"Invalid JSON press payload"}"#,
                );
                return;
            };
            let mut g = core.lock().unwrap();
            match g.execute_companion_action(&req) {
                Ok(()) => {
                    let snap = g.companion_snapshot();
                    let resp = serde_json::json!({
                        "ok": true,
                        "action": req.action,
                        "state": snap,
                    });
                    let _ = write_http_response(stream, 200, "OK", &resp.to_string());
                }
                Err(err) => {
                    let resp = serde_json::json!({
                        "ok": false,
                        "error": err,
                    });
                    let _ = write_http_response(stream, 400, "Bad Request", &resp.to_string());
                }
            }
        }
        ("POST", "/api/feedback") => {
            let tok_opt = core.lock().unwrap().config.companion_token.clone();
            if let Err(msg) = verify_companion_token(&headers, peer_addr.ip(), tok_opt.as_deref()) {
                let resp = serde_json::json!({ "ok": false, "error": msg });
                let _ = write_http_response(stream, 403, "Forbidden", &resp.to_string());
                return;
            }
            let Ok(fb) = serde_json::from_slice::<CompanionFeedbackRequest>(body) else {
                let _ = write_http_response(
                    stream,
                    400,
                    "Bad Request",
                    r#"{"ok":false,"error":"Invalid JSON feedback payload"}"#,
                );
                return;
            };
            let mut g = core.lock().unwrap();
            g.apply_companion_feedback(&fb);
            let snap = g.companion_snapshot();
            let resp = serde_json::json!({
                "ok": true,
                "state": snap,
            });
            let _ = write_http_response(stream, 200, "OK", &resp.to_string());
        }
        _ => {
            let _ = write_http_response(
                stream,
                404,
                "Not Found",
                r#"{"ok":false,"error":"Unknown endpoint"}"#,
            );
        }
    }
}

fn write_http_response(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    json_body: &str,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        json_body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(json_body.as_bytes())?;
    stream.flush()
}

fn write_http_html_response(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    html_body: &str,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        html_body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(html_body.as_bytes())?;
    stream.flush()
}

fn html_escape_bus(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Renders the responsive mobile/tablet HTML5 web companion served at `/`, `/mobile`, and `/foh`.
pub fn render_mobile_foh_companion_html(snap: &CompanionStateSnapshot) -> String {
    let track_line = snap
        .track_status
        .as_ref()
        .filter(|t| !t.title.is_empty() || !t.artist.is_empty())
        .map(|t| {
            let bpm = t
                .bpm
                .map(|b| format!("{b:.1} BPM"))
                .unwrap_or_else(|| "-- BPM".to_string());
            let key = if t.key.is_empty() { "--" } else { &t.key };
            format!(
                "{} · {} — {} ({bpm}, {})",
                html_escape_bus(&t.deck),
                html_escape_bus(&t.artist),
                html_escape_bus(&t.title),
                html_escape_bus(key)
            )
        })
        .unwrap_or_else(|| "Standby — no active deck track".to_string());
    let tlt_badge = snap.talk_light.badge_text();
    let scene_txt = snap
        .current_scene
        .map(|s| format!("SCN {s:03}"))
        .unwrap_or_else(|| "SCN ---".to_string());

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no"/>
<title>Combine Link · Mobile FOH &amp; Talk Light</title>
<style>
:root{{--bg:#0f172a;--card:#1e293b;--border:#334155;--text:#f1f5f9;--muted:#94a3b8;--accent:#2ec4b6;--warn:#f59e0b;--danger:#ef4444}}
*{{box-sizing:border-box}}
body{{margin:0;background:var(--bg);color:var(--text);font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;padding:12px}}
.wrap{{max-width:1024px;margin:0 auto;display:grid;grid-template-columns:1fr;gap:12px}}
@media(min-width:720px){{.wrap{{grid-template-columns:1.1fr 1.4fr}}}}
.card{{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:14px}}
.full{{grid-column:1/-1}}
.hdr{{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:8px}}
.pill{{display:inline-flex;align-items:center;gap:6px;padding:6px 12px;border-radius:999px;font-weight:700;font-size:13px;background:#0f172a;border:1px solid var(--border)}}
.pill.amber{{background:var(--warn);color:#0f172a;border-color:var(--warn)}}
.pill.red{{background:var(--danger);color:#fff;border-color:var(--danger)}}
.pill.ok{{color:var(--accent)}}
.btn-row{{display:flex;flex-wrap:wrap;gap:8px;margin-top:10px}}
button{{min-height:44px;padding:10px 14px;border-radius:10px;border:1px solid var(--border);background:#0f172a;color:var(--text);font-weight:600;font-size:14px;cursor:pointer;touch-action:manipulation}}
button.primary{{background:var(--accent);color:#042f2e;border-color:var(--accent)}}
button.amber{{background:var(--warn);color:#0f172a;border-color:var(--warn)}}
button.danger{{background:var(--danger);color:#fff;border-color:var(--danger)}}
.faders{{display:grid;grid-template-columns:repeat(auto-fit,minmax(132px,1fr));gap:10px;margin-top:10px}}
.fader-ch{{background:#0f172a;border:1px solid var(--border);border-radius:10px;padding:10px;display:flex;flex-direction:column;gap:8px;align-items:stretch}}
.fader-lbl{{font-weight:700;font-size:13px;display:flex;justify-content:space-between;gap:4px}}
.db{{color:var(--accent);font-variant-numeric:tabular-nums;font-size:13px}}
input[type=range].foh-slider{{width:100%;height:38px;accent-color:var(--accent);touch-action:none}}
input.pin{{min-height:40px;padding:6px 10px;border-radius:8px;border:1px solid var(--border);background:#0f172a;color:var(--text);width:120px;font-size:14px}}
.muted-txt{{color:var(--muted);font-size:12px}}
</style>
</head>
<body>
<div class="wrap">
  <div class="card full">
    <div class="hdr">
      <div>
        <div style="font-size:18px;font-weight:700">Combine Link · Mobile FOH Companion</div>
        <div id="track-line" style="margin-top:4px;font-size:14px;color:var(--accent)">{track_line}</div>
        <div id="prolink-line" class="muted-txt" style="margin-top:2px">Stage Clock: {scene_txt}</div>
      </div>
      <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
        <span id="tlt-pill" class="pill">TALK LIGHT: {tlt_badge}</span>
        <input id="pin-input" class="pin" placeholder="PIN / Token" autocomplete="off"/>
      </div>
    </div>
  </div>

  <div class="card">
    <div style="font-weight:700;font-size:15px">Talk Light &amp; Stage Controls</div>
    <div id="bus-status" class="muted-txt" style="margin-top:4px">Connecting...</div>
    <div class="btn-row">
      <button id="btn-tb" onclick="press('toggle_talkback')">Toggle Talk Light</button>
      <button id="btn-oa" onclick="press('toggle_on_air')">On Air Tally</button>
      <button onclick="press('stage_clock_play_pause')">Stage Clock Play/Pause</button>
      <button class="danger" onclick="press('trigger_failover')">Failover Scene</button>
      <button onclick="press('rearm_ptt')">Re-Arm PTT</button>
    </div>
  </div>

  <div class="card">
    <div style="display:flex;justify-content:space-between;align-items:center">
      <strong style="font-size:15px">Wireless FOH Faders</strong>
      <span id="scene-badge" class="pill ok">{scene_txt}</span>
    </div>
    <div id="faders-grid" class="faders"></div>
  </div>
</div>
<script>
const qs = new URLSearchParams(location.search);
const pinEl = document.getElementById('pin-input');
const savedPin = qs.get('token') || sessionStorage.getItem('combine_comp_pin') || '';
if (savedPin) {{ pinEl.value = savedPin; sessionStorage.setItem('combine_comp_pin', savedPin); }}
pinEl.addEventListener('change', () => sessionStorage.setItem('combine_comp_pin', pinEl.value.trim()));
let draggingTarget = null;

function authHeaders() {{
  const tok = pinEl.value.trim();
  const h = {{'Content-Type':'application/json'}};
  if (tok) h['X-Companion-Token'] = tok;
  return h;
}}

async function press(action, value) {{
  const body = value !== undefined ? {{action, value}} : {{action}};
  const r = await fetch('/api/press', {{method:'POST', headers: authHeaders(), body: JSON.stringify(body)}});
  const j = await r.json();
  if (j.state) render(j.state);
}}

async function setFader(target, levelDb) {{
  const r = await fetch('/api/fader', {{method:'POST', headers: authHeaders(), body: JSON.stringify({{target, level_db: Number(levelDb)}})}});
  const j = await r.json();
  if (j.state) render(j.state);
}}

async function setMute(target, muted) {{
  const r = await fetch('/api/mute', {{method:'POST', headers: authHeaders(), body: JSON.stringify({{target, muted}})}});
  const j = await r.json();
  if (j.state) render(j.state);
}}

function render(s) {{
  const tlt = document.getElementById('tlt-pill');
  tlt.textContent = 'TALK LIGHT: ' + (s.talk_light || 'Off');
  tlt.className = 'pill' + (s.talk_light === 'OnAirRed' ? ' red' : (s.talk_light === 'TalkbackAmber' ? ' amber' : ''));
  document.getElementById('btn-tb').className = s.talkback_active ? 'amber' : '';
  document.getElementById('btn-oa').className = s.on_air_active ? 'danger' : '';
  document.getElementById('scene-badge').textContent = s.current_scene != null ? ('SCN ' + String(s.current_scene).padStart(3,'0')) : 'SCN ---';
  document.getElementById('bus-status').textContent = (s.dlive_connected ? 'dLive Connected' : 'dLive Standby') + ' · Clock ' + Number(s.stage_clock_bpm || 124).toFixed(1) + ' BPM (' + (s.stage_clock_role || 'Watch') + ')';
  const ts = s.track_status;
  if (ts && (ts.title || ts.artist)) {{
    const bpm = ts.bpm ? Number(ts.bpm).toFixed(1) + ' BPM' : '-- BPM';
    document.getElementById('track-line').textContent = (ts.deck || 'Deck') + ' · ' + ts.artist + ' — ' + ts.title + ' (' + bpm + (ts.key ? ', ' + ts.key : '') + ')';
    document.getElementById('prolink-line').textContent = ts.prolink_locked ? ('Pro DJ Link Master P' + (ts.prolink_master_player || 1) + ' · ' + Number(ts.prolink_bpm).toFixed(2) + ' BPM · Beat ' + (ts.prolink_beat_within_bar || 1) + '/4') : 'Track monitor active';
  }}
  const grid = document.getElementById('faders-grid');
  const faders = s.foh_faders || [];
  if (grid.children.length !== faders.length) {{
    grid.innerHTML = '';
    faders.forEach(ch => {{
      const box = document.createElement('div');
      box.className = 'fader-ch';
      box.dataset.target = ch.target;
      box.innerHTML = '<div class="fader-lbl"><span></span><span class="db"></span></div><input type="range" class="foh-slider" min="-60" max="10" step="0.5"/><button class="mute-btn"></button>';
      box.querySelector('.fader-lbl span').textContent = ch.label;
      const sl = box.querySelector('input');
      sl.addEventListener('pointerdown', () => draggingTarget = ch.target);
      sl.addEventListener('pointerup', () => draggingTarget = null);
      sl.addEventListener('input', () => {{
        box.querySelector('.db').textContent = Number(sl.value).toFixed(1) + ' dB';
      }});
      sl.addEventListener('change', () => {{ draggingTarget = null; setFader(ch.target, sl.value); }});
      const mb = box.querySelector('.mute-btn');
      mb.addEventListener('click', () => setMute(ch.target, mb.dataset.muted !== '1'));
      grid.appendChild(box);
    }});
  }}
  faders.forEach((ch, idx) => {{
    const box = grid.children[idx];
    if (!box) return;
    if (draggingTarget !== ch.target) {{
      box.querySelector('input').value = ch.level_db;
      box.querySelector('.db').textContent = Number(ch.level_db).toFixed(1) + ' dB';
    }}
    const mb = box.querySelector('.mute-btn');
    mb.dataset.muted = ch.muted ? '1' : '0';
    mb.textContent = ch.muted ? 'MUTED' : 'LIVE';
    mb.className = 'mute-btn' + (ch.muted ? ' danger' : ' primary');
  }});
}}

async function poll() {{
  try {{
    const r = await fetch('/api/state');
    if (r.ok) render(await r.json());
  }} catch(_) {{}}
}}
poll();
setInterval(poll, 750);
</script>
</body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    fn sine_block(sample_rate: u32, freq_hz: f32, amp: f32, num_samples: usize) -> Vec<f32> {
        (0..num_samples)
            .map(|i| {
                let t = i as f32 / sample_rate as f32;
                amp * (2.0 * std::f32::consts::PI * freq_hz * t).sin()
            })
            .collect()
    }

    #[test]
    fn goertzel_pilot_tone_presence_dropout_holdover_and_rearm() {
        let cfg = PilotToneConfig {
            enabled: true,
            target_freq_hz: 19_000.0,
            threshold_dbfs: -40.0,
            dropout_holdover_ms: 250,
            failover_scene: 99,
            failover_scene_label: "Inserts Out".to_string(),
        };
        let mut ptt = PilotToneDetector::new(cfg);

        // 19 kHz tone at ~-12 dBFS (amplitude 0.25) -> ArmedHealthy
        let tone = sine_block(48_000, 19_000.0, 0.25, 4800); // 100 ms
        let st1 = ptt.process_samples(48_000, &tone);
        assert!(
            matches!(st1, PilotToneState::ArmedHealthy { level_dbfs } if level_dbfs > -20.0),
            "expected ArmedHealthy for 19 kHz pilot tone, got {st1:?}"
        );

        // Unrelated 1 kHz tone should NOT satisfy 19 kHz bin -> DropWarning (100 ms < 250 ms)
        let wrong_tone = sine_block(48_000, 1_000.0, 0.5, 4800); // 100 ms
        let st2 = ptt.process_samples(48_000, &wrong_tone);
        assert!(
            matches!(st2, PilotToneState::DropWarning { elapsed_ms } if elapsed_ms >= 99 && elapsed_ms < 250),
            "expected DropWarning at 100ms, got {st2:?}"
        );

        // Another 200 ms of silence pushes elapsed >= 250 ms -> FailoverTriggered
        let silence = vec![0.0_f32; 9600];
        let st3 = ptt.process_samples(48_000, &silence);
        assert!(
            matches!(st3, PilotToneState::FailoverTriggered { .. }),
            "expected FailoverTriggered after 300ms total dropout, got {st3:?}"
        );

        // Latched failover stays triggered even if tone returns until rearm()
        let st4 = ptt.process_samples(48_000, &tone);
        assert!(matches!(st4, PilotToneState::FailoverTriggered { .. }));

        let st5 = ptt.rearm();
        assert!(matches!(st5, PilotToneState::ArmedHealthy { .. }));
        let st6 = ptt.process_samples(48_000, &tone);
        assert!(matches!(st6, PilotToneState::ArmedHealthy { .. }));
    }

    #[test]
    fn talk_light_trigger_handles_midi_talkback_on_air_and_mic_hysteresis() {
        let cfg = TalkLightConfig {
            enabled: true,
            talkback_channel: 64,
            on_air_channel: Some(63),
            threshold_dbfs: -35.0,
            release_ms: 200,
        };
        let mut tlt = TalkLightMonitor::new(cfg);
        assert_eq!(tlt.state(), TalkLightState::Off);

        // dLive MIDI talkback unmuted -> TalkbackAmber
        let st = tlt.apply_dlive_message(&DliveMessage::Mute {
            target: DliveTarget::Input(64),
            muted: false,
        });
        assert_eq!(st, TalkLightState::TalkbackAmber);

        // dLive MIDI talkback muted -> Off
        let st = tlt.apply_dlive_message(&DliveMessage::Mute {
            target: DliveTarget::Input(64),
            muted: true,
        });
        assert_eq!(st, TalkLightState::Off);

        // Loud talkback mic block (100 ms) -> TalkbackAmber
        let loud = sine_block(48_000, 1_000.0, 0.2, 4800);
        assert_eq!(
            tlt.process_mic_samples(48_000, &loud),
            TalkLightState::TalkbackAmber
        );

        // 100 ms silence still within 200 ms release_ms hysteresis -> remains TalkbackAmber
        let quiet_100ms = vec![0.0_f32; 4800];
        assert_eq!(
            tlt.process_mic_samples(48_000, &quiet_100ms),
            TalkLightState::TalkbackAmber
        );

        // Another 120 ms silence expires 200 ms hysteresis -> Off
        let quiet_120ms = vec![0.0_f32; 5760];
        assert_eq!(
            tlt.process_mic_samples(48_000, &quiet_120ms),
            TalkLightState::Off
        );

        // On-Air MIDI unmute -> OnAirRed (overrides TalkbackAmber)
        assert_eq!(
            tlt.apply_dlive_message(&DliveMessage::Mute {
                target: DliveTarget::Input(63),
                muted: false,
            }),
            TalkLightState::OnAirRed
        );
    }

    #[test]
    fn bridge_bus_ptt_failover_sends_dlive_scene_over_loopback_tcp() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let (rx_tx, rx_rx) = mpsc::channel::<Vec<u8>>();
        let server_handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
            let mut buf = [0u8; 256];
            for _ in 0..40 {
                if let Ok(n) = stream.read(&mut buf) {
                    if n > 0 {
                        let _ = rx_tx.send(buf[..n].to_vec());
                        break;
                    }
                }
            }
        });

        let cfg = BridgeBusConfig {
            dlive_enabled: true,
            dlive_host: "127.0.0.1".to_string(),
            dlive_port: addr.port(),
            pipe_enabled: false,
            companion_enabled: false,
            pilot_tone: PilotToneConfig {
                enabled: true,
                target_freq_hz: 1_000.0,
                threshold_dbfs: -40.0,
                dropout_holdover_ms: 100,
                failover_scene: 14,
                failover_scene_label: "Inserts Out".to_string(),
            },
            ..BridgeBusConfig::default()
        };

        let mut bus = BridgeBusHandle::start(cfg);
        for _ in 0..50 {
            if bus.status().dlive_connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(bus.status().dlive_connected);

        // Feed healthy 1 kHz pilot tone then 150 ms silence to trigger Scene 14 failover.
        let healthy = sine_block(48_000, 1_000.0, 0.25, 2400);
        assert!(matches!(
            bus.feed_pilot_samples(48_000, &healthy),
            PilotToneState::ArmedHealthy { .. }
        ));

        let silence = vec![0.0_f32; 7200]; // 150 ms > 100 ms holdover
        let st = bus.feed_pilot_samples(48_000, &silence);
        assert!(matches!(st, PilotToneState::FailoverTriggered { .. }));

        let wire = rx_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let mut parser = DliveMidiParser::new(0);
        let decoded = parser.feed(&wire);
        assert_eq!(decoded, vec![DliveMessage::SceneRecall { scene_number: 14 }]);
        assert_eq!(bus.status().current_scene, Some(14));

        bus.stop();
        let _ = server_handle.join();
    }

    #[cfg(windows)]
    #[test]
    fn shared_named_pipe_tx_and_dlive_rx_broadcast_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp_addr = listener.local_addr().unwrap();

        let (seen_tx, seen_rx) = mpsc::channel::<Vec<u8>>();
        let server_handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(30)));
            let mut buf = [0u8; 256];
            for _ in 0..80 {
                if let Ok(n) = stream.read(&mut buf) {
                    if n > 0 {
                        let _ = seen_tx.send(buf[..n].to_vec());
                        // Echo back a dLive CH 12 fader update to verify RX broadcast to pipe!
                        let rx_msg = encode_dlive_message(
                            &DliveMessage::Fader {
                                target: DliveTarget::Input(12),
                                level_db: -4.5,
                            },
                            0,
                        )
                        .unwrap();
                        let _ = stream.write_all(&rx_msg);
                        let _ = stream.flush();
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        });

        let nanos = now_epoch_ms();
        let unique_pipe = format!(r"\\.\pipe\combine-link-midi-test-{}-{nanos}", std::process::id());

        let cfg = BridgeBusConfig {
            dlive_enabled: true,
            dlive_host: "127.0.0.1".to_string(),
            dlive_port: tcp_addr.port(),
            pipe_enabled: true,
            pipe_name: unique_pipe.clone(),
            companion_enabled: false,
            ..BridgeBusConfig::default()
        };

        let mut bus = BridgeBusHandle::start(cfg);
        for _ in 0..60 {
            if bus.status().dlive_connected && bus.status().pipe_active {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(bus.status().dlive_connected);

        let pipe_file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&unique_pipe)
            .unwrap();
        let mut reader = BufReader::new(pipe_file.try_clone().unwrap());
        let mut writer = pipe_file;

        // 1. Query status
        writer.write_all(b"{\"op\":\"status\"}\n").unwrap();
        writer.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let status_json: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(status_json["op"], "status");
        assert_eq!(status_json["dlive_connected"], true);

        // 2. Send scene recall over Named Pipe -> forwarded to dLive TCP mock
        writer
            .write_all(b"{\"op\":\"recall_scene\",\"scene\":21}\n")
            .unwrap();
        writer.flush().unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        let ack_json: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(ack_json["ok"], true);
        assert_eq!(ack_json["current_scene"], 21);

        let tcp_wire = seen_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            DliveMidiParser::new(0).feed(&tcp_wire),
            vec![DliveMessage::SceneRecall { scene_number: 21 }]
        );

        // 3. Receive dlive_rx broadcast back from mock TCP -> Pipe client
        line.clear();
        reader.read_line(&mut line).unwrap();
        let rx_json: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(rx_json["op"], "dlive_rx");
        assert_eq!(rx_json["summary"], "CH 12 Fader -> -4.5 dB");

        drop(reader);
        drop(writer);
        bus.stop();
        let _ = server_handle.join();
    }

    #[test]
    fn companion_http_get_state_and_post_press_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp_addr = listener.local_addr().unwrap();

        let (rx_tx, rx_rx) = mpsc::channel::<Vec<u8>>();
        let server_handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
            let mut buf = [0u8; 256];
            for _ in 0..40 {
                if let Ok(n) = stream.read(&mut buf) {
                    if n > 0 {
                        let _ = rx_tx.send(buf[..n].to_vec());
                        break;
                    }
                }
            }
        });

        let cfg = BridgeBusConfig {
            dlive_enabled: true,
            dlive_host: "127.0.0.1".to_string(),
            dlive_port: tcp_addr.port(),
            pipe_enabled: false,
            companion_enabled: true,
            companion_port: 0,
            ..BridgeBusConfig::default()
        };

        let mut bus = BridgeBusHandle::start(cfg);
        for _ in 0..50 {
            if bus.status().dlive_connected && bus.companion_addr().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let http_addr = bus.companion_addr().unwrap();

        // GET /api/state
        let mut s1 = TcpStream::connect(http_addr).unwrap();
        s1.write_all(b"GET /api/state HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut raw1 = String::new();
        s1.read_to_string(&mut raw1).unwrap();
        assert!(raw1.starts_with("HTTP/1.1 200 OK"));
        let body1 = raw1.split("\r\n\r\n").nth(1).unwrap();
        let snap1: CompanionStateSnapshot = serde_json::from_str(body1).unwrap();
        assert!(snap1.dlive_connected);
        assert_eq!(snap1.talk_light, TalkLightState::Off);

        // POST /api/press -> recall_scene 14
        let payload = r#"{"action":"recall_scene","value":14}"#;
        let req = format!(
            "POST /api/press HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        let mut s2 = TcpStream::connect(http_addr).unwrap();
        s2.write_all(req.as_bytes()).unwrap();
        let mut raw2 = String::new();
        s2.read_to_string(&mut raw2).unwrap();
        assert!(raw2.starts_with("HTTP/1.1 200 OK"));
        let body2 = raw2.split("\r\n\r\n").nth(1).unwrap();
        let json2: serde_json::Value = serde_json::from_str(body2).unwrap();
        assert_eq!(json2["ok"], true);
        assert_eq!(json2["state"]["current_scene"], 14);

        let tcp_wire = rx_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            DliveMidiParser::new(0).feed(&tcp_wire),
            vec![DliveMessage::SceneRecall { scene_number: 14 }]
        );

        // POST /api/press -> toggle_talkback
        let tb_payload = r#"{"action":"toggle_talkback"}"#;
        let tb_req = format!(
            "POST /api/press HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            tb_payload.len(),
            tb_payload
        );
        let mut s3 = TcpStream::connect(http_addr).unwrap();
        s3.write_all(tb_req.as_bytes()).unwrap();
        let mut raw3 = String::new();
        s3.read_to_string(&mut raw3).unwrap();
        assert!(raw3.starts_with("HTTP/1.1 200 OK"));
        let body3 = raw3.split("\r\n\r\n").nth(1).unwrap();
        let json3: serde_json::Value = serde_json::from_str(body3).unwrap();
        assert_eq!(json3["state"]["talkback_active"], true);
        assert_eq!(json3["state"]["talk_light"], "TalkbackAmber");

        bus.stop();
        let _ = server_handle.join();
    }

    #[test]
    fn companion_bidirectional_feedback_stage_actions_origin_and_token_check() {
        let cfg = BridgeBusConfig {
            dlive_enabled: false,
            pipe_enabled: false,
            companion_enabled: true,
            companion_port: 0,
            companion_token: Some("comp-secret-42".to_string()),
            ..BridgeBusConfig::default()
        };
        let mut bus = BridgeBusHandle::start(cfg);
        for _ in 0..50 {
            if bus.companion_addr().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let addr = bus.companion_addr().unwrap();

        // Missing token -> 403 Forbidden
        let unauth = r#"{"action":"stage_clock_play_pause"}"#;
        let req_unauth = format!(
            "POST /api/press HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            unauth.len(),
            unauth
        );
        let mut s_unauth = TcpStream::connect(addr).unwrap();
        s_unauth.write_all(req_unauth.as_bytes()).unwrap();
        let mut r_unauth = String::new();
        s_unauth.read_to_string(&mut r_unauth).unwrap();
        assert!(r_unauth.starts_with("HTTP/1.1 403 Forbidden"));

        // Evil Origin -> 403 Forbidden
        let mut s_orig = TcpStream::connect(addr).unwrap();
        s_orig
            .write_all(b"GET /api/state HTTP/1.1\r\nHost: localhost\r\nOrigin: https://evil.example\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut r_orig = String::new();
        s_orig.read_to_string(&mut r_orig).unwrap();
        assert!(r_orig.starts_with("HTTP/1.1 403 Forbidden"));

        // Authorized POST /api/feedback updates state & queues stage action
        let fb = r#"{"deck_a_playing":true,"stage_clock_bpm":130.0,"stage_clock_role":"Master"}"#;
        let req_fb = format!(
            "POST /api/feedback HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: comp-secret-42\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            fb.len(),
            fb
        );
        let mut s_fb = TcpStream::connect(addr).unwrap();
        s_fb.write_all(req_fb.as_bytes()).unwrap();
        let mut r_fb = String::new();
        s_fb.read_to_string(&mut r_fb).unwrap();
        assert!(r_fb.starts_with("HTTP/1.1 200 OK"));
        assert!(r_fb.contains("\"deck_a_playing\":true"));
        assert!(r_fb.contains("\"stage_clock_role\":\"Master\""));

        let actions = bus.take_pending_stage_actions();
        assert!(actions.iter().any(|a| a == "stage_bpm:130.00"));
        assert!(actions.iter().any(|a| a == "stage_role:Master"));

        bus.stop();
    }

    #[test]
    fn mobile_foh_html5_companion_faders_talk_light_and_track_status_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp_addr = listener.local_addr().unwrap();

        let (rx_tx, rx_rx) = mpsc::channel::<Vec<u8>>();
        let server_handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
            let mut buf = [0u8; 512];
            for _ in 0..80 {
                if let Ok(n) = stream.read(&mut buf) {
                    if n > 0 {
                        let _ = rx_tx.send(buf[..n].to_vec());
                    }
                }
            }
        });

        let cfg = BridgeBusConfig {
            dlive_enabled: true,
            dlive_host: "127.0.0.1".to_string(),
            dlive_port: tcp_addr.port(),
            pipe_enabled: false,
            companion_enabled: true,
            companion_port: 0,
            companion_token: Some("foh-pin-77".to_string()),
            ..BridgeBusConfig::default()
        };
        let mut bus = BridgeBusHandle::start(cfg);
        for _ in 0..50 {
            if bus.status().dlive_connected && bus.companion_addr().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let addr = bus.companion_addr().unwrap();

        bus.update_track_status(Some(CompanionTrackStatus {
            deck: "Deck A".to_string(),
            title: "Warehouse Groove".to_string(),
            artist: "DJ Link".to_string(),
            bpm: Some(128.0),
            key: "8A".to_string(),
            prolink_locked: true,
            prolink_bpm: 128.0,
            prolink_master_player: Some(1),
            prolink_beat_within_bar: 2,
        }));

        // 1. GET /mobile serves responsive HTML5 web companion with FOH faders, Talk Light & track status
        let mut s_html = TcpStream::connect(addr).unwrap();
        s_html
            .write_all(b"GET /mobile HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut raw_html = String::new();
        s_html.read_to_string(&mut raw_html).unwrap();
        assert!(raw_html.starts_with("HTTP/1.1 200 OK"));
        assert!(raw_html.contains("text/html"));
        assert!(raw_html.contains("Mobile FOH Companion"));
        assert!(raw_html.contains("Warehouse Groove"));
        assert!(raw_html.contains("/api/fader"));

        // 2. POST /api/fader sends dLive Fader MIDI and updates CompanionStateSnapshot
        let fader_body = r#"{"target":"Input(1)","level_db":-6.5}"#;
        let fader_req = format!(
            "POST /api/fader HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: foh-pin-77\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            fader_body.len(),
            fader_body
        );
        let mut s_fader = TcpStream::connect(addr).unwrap();
        s_fader.write_all(fader_req.as_bytes()).unwrap();
        let mut raw_fader = String::new();
        s_fader.read_to_string(&mut raw_fader).unwrap();
        assert!(raw_fader.starts_with("HTTP/1.1 200 OK"));
        let fader_json: serde_json::Value =
            serde_json::from_str(raw_fader.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(fader_json["ok"], true);
        assert_eq!(fader_json["channel"]["target"], "Input(1)");
        assert!((fader_json["channel"]["level_db"].as_f64().unwrap() - (-6.5)).abs() < 0.01);

        // 3. POST /api/mute & POST /api/press toggle_on_air
        let mute_body = r#"{"target":"Input(1)","muted":true}"#;
        let mute_req = format!(
            "POST /api/mute HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: foh-pin-77\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            mute_body.len(),
            mute_body
        );
        let mut s_mute = TcpStream::connect(addr).unwrap();
        s_mute.write_all(mute_req.as_bytes()).unwrap();
        let mut raw_mute = String::new();
        s_mute.read_to_string(&mut raw_mute).unwrap();
        assert!(raw_mute.contains("\"muted\":true"));

        let oa_body = r#"{"action":"toggle_on_air"}"#;
        let oa_req = format!(
            "POST /api/press HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: foh-pin-77\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            oa_body.len(),
            oa_body
        );
        let mut s_oa = TcpStream::connect(addr).unwrap();
        s_oa.write_all(oa_req.as_bytes()).unwrap();
        let mut raw_oa = String::new();
        s_oa.read_to_string(&mut raw_oa).unwrap();
        assert!(raw_oa.contains("\"talk_light\":\"OnAirRed\""));

        let mut parser = DliveMidiParser::new(0);
        let mut decoded = Vec::new();
        while let Ok(chunk) = rx_rx.recv_timeout(Duration::from_millis(300)) {
            decoded.extend(parser.feed(&chunk));
        }
        assert!(decoded.iter().any(|m| matches!(
            m,
            DliveMessage::Fader { target: DliveTarget::Input(1), level_db } if (*level_db - (-6.5)).abs() < 1.0
        )));
        assert!(decoded.iter().any(|m| matches!(
            m,
            DliveMessage::Mute { target: DliveTarget::Input(1), muted: true }
        )));

        bus.stop();
        let _ = server_handle.join();
    }
}
