//! Expandable FOH Mixing & Mastering Desk state model (`Console Mix`),
//! supporting configurable `DECKS` (Master Mix & individual Deck A–H) sources,
//! hardware ASIO/WASAPI inputs, Bus/Returns, dual `PA Main` & `Stream Out` masters,
//! FOH snapshots, built-in DSP chains, and Windows VST3 catalog discovery.

use crate::audio_io::ConsoleAudioEngine;
use crate::bus_dsp::CrossoverBandMode;
use crate::foh_calibration::FohCalibrationEngine;
use crate::lan_zone::{LanZoneConfig, LanZoneTransmitter};
use crate::qr_web_stream::{QrStreamConfig, QrWebStreamServer};
use crate::telemetry::TelemetrySnapshot;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_INPUT_CHANNELS: usize = 32;
pub const MAX_BUSES: usize = 8;
pub const LOW_CUT_PRESETS_HZ: &[u16] = &[30, 40, 60, 80, 100, 120, 140, 160];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppAudioKind {
    Game,
    MusicBrowser,
    CommsVoice,
    MediaPlayer,
    ForageSynth,
}

impl AppAudioKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Game => "App · Game",
            Self::MusicBrowser => "App · Music / Browser",
            Self::CommsVoice => "App · Discord / Calls",
            Self::MediaPlayer => "App · Media Player",
            Self::ForageSynth => "App · Combine:Forage",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelSource {
    DecksMainMix { instance: u8 },
    DecksDeck { instance: u8, deck: u8 },
    SystemLoopback,
    ProcessLoopback(AppAudioKind),
    AsioStereoPair(usize),
    AsioMono(usize),
    BusSum(usize),
}

impl ChannelSource {
    pub fn label(self) -> String {
        match self {
            Self::DecksMainMix { instance } => format!("DECKS #{} Mix", instance + 1),
            Self::DecksDeck { instance, deck } => {
                let letter = (b'A' + deck.min(7)) as char;
                format!("DECKS #{} · Deck {letter}", instance + 1)
            }
            Self::SystemLoopback => "System Audio (WASAPI)".to_string(),
            Self::ProcessLoopback(app) => app.label().to_string(),
            Self::AsioStereoPair(pair) => {
                let ch1 = pair * 2 + 1;
                format!("ASIO Ext. {ch1}/{}", ch1 + 1)
            }
            Self::AsioMono(ch) => format!("ASIO {} (Mono)", ch + 1),
            Self::BusSum(0) => "DECKS Sum + Sends A".to_string(),
            Self::BusSum(b) => format!("Sends {}", (b'A' + (b as u8).min(7)) as char),
        }
    }

    pub fn common_input_options() -> Vec<Self> {
        let mut opts = Vec::new();
        for inst in 0..2u8 {
            opts.push(Self::DecksMainMix { instance: inst });
            for d in 0..4u8 {
                opts.push(Self::DecksDeck { instance: inst, deck: d });
            }
        }
        opts.push(Self::SystemLoopback);
        opts.push(Self::ProcessLoopback(AppAudioKind::Game));
        opts.push(Self::ProcessLoopback(AppAudioKind::MusicBrowser));
        opts.push(Self::ProcessLoopback(AppAudioKind::CommsVoice));
        opts.push(Self::ProcessLoopback(AppAudioKind::MediaPlayer));
        opts.push(Self::ProcessLoopback(AppAudioKind::ForageSynth));
        for inst in 2..4u8 {
            opts.push(Self::DecksMainMix { instance: inst });
        }
        for pair in 0..8 {
            opts.push(Self::AsioStereoPair(pair));
        }
        for ch in 0..8 {
            opts.push(Self::AsioMono(ch));
        }
        opts
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BusOutputTarget {
    #[default]
    StandardMaster,
    SpeakerHardware,
    BluetoothSpeaker,
    VirtualMicCable,
    LanZoneTx,
    QrWebStream,
}

impl BusOutputTarget {
    pub const ALL: &'static [Self] = &[
        Self::StandardMaster,
        Self::SpeakerHardware,
        Self::BluetoothSpeaker,
        Self::VirtualMicCable,
        Self::LanZoneTx,
        Self::QrWebStream,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::StandardMaster => "Masters (PA / Stream)",
            Self::SpeakerHardware => "Speakers (Per-Device EQ)",
            Self::BluetoothSpeaker => "Bluetooth Out (Synced)",
            Self::VirtualMicCable => "Virtual Cable (Calls/OBS)",
            Self::LanZoneTx => "LAN Zone TX (Mini PC)",
            Self::QrWebStream => "QR Multi-Stem Web",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConsolePresetMode {
    #[default]
    FohDecks,
    SystemEqAndStream,
    BarMultiZone,
    ChurchLivePaQr,
}

impl ConsolePresetMode {
    pub const ALL: &'static [Self] = &[
        Self::FohDecks,
        Self::SystemEqAndStream,
        Self::BarMultiZone,
        Self::ChurchLivePaQr,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FohDecks => "Preset: FOH / DECKS",
            Self::SystemEqAndStream => "Preset: System EQ + Stream",
            Self::BarMultiZone => "Preset: Bar / Club LAN Zones",
            Self::ChurchLivePaQr => "Preset: Church / PA + QR",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelTarget {
    PaAndStream,
    PaOnly,
    StreamOnly,
    Bus(usize),
    NoOutput,
}

impl ChannelTarget {
    pub const ALL_OPTIONS: &'static [Self] = &[
        Self::PaAndStream,
        Self::PaOnly,
        Self::StreamOnly,
        Self::Bus(0),
        Self::Bus(1),
        Self::NoOutput,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PaAndStream => "PA + Stream",
            Self::PaOnly => "PA Only",
            Self::StreamOnly => "Stream Only",
            Self::Bus(0) => "Bus A (DECKS Sum)",
            Self::Bus(1) => "Bus B (Ambience)",
            Self::Bus(_) => "Sub-Bus",
            Self::NoOutput => "No Output",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MonitorMode {
    In,
    #[default]
    Auto,
    Off,
}

impl MonitorMode {
    pub const ALL: &'static [Self] = &[Self::In, Self::Auto, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::In => "In",
            Self::Auto => "Auto",
            Self::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CueListenMode {
    #[default]
    Pfl,
    Afl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MasterCueMode {
    #[default]
    Pfl,
    Afl,
    Mix,
}

impl MasterCueMode {
    pub const ALL: &'static [Self] = &[Self::Pfl, Self::Afl, Self::Mix];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pfl => "PFL",
            Self::Afl => "AFL",
            Self::Mix => "MIX",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DspDeviceKind {
    TrimAndColor,
    ConsoleEq,
    DynComp,
    MultibandGlue,
    RoomEq,
    Crossover,
    FeedbackNotch,
    TruePeakLimiter,
    VoiceEnhance,
}

impl DspDeviceKind {
    pub const ALL_BUILTIN: &'static [Self] = &[
        Self::TrimAndColor,
        Self::ConsoleEq,
        Self::DynComp,
        Self::MultibandGlue,
        Self::RoomEq,
        Self::Crossover,
        Self::FeedbackNotch,
        Self::TruePeakLimiter,
        Self::VoiceEnhance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TrimAndColor => "Trim & Color",
            Self::ConsoleEq => "Console EQ",
            Self::DynComp => "Dyn Comp",
            Self::MultibandGlue => "Multiband Glue",
            Self::RoomEq => "Room EQ 31-Bd",
            Self::Crossover => "Crossover LR4",
            Self::FeedbackNotch => "Feedback Notch",
            Self::TruePeakLimiter => "True-Peak Lim",
            Self::VoiceEnhance => "VoiceEnhance",
        }
    }

    pub fn browser_label(self) -> &'static str {
        match self {
            Self::TrimAndColor => "Trim, Phase & Tape Color",
            Self::ConsoleEq => "Console 4-Band / Parametric EQ",
            Self::DynComp => "Dynamic Channel Compressor",
            Self::MultibandGlue => "Multiband Bus Glue",
            Self::RoomEq => "Auto-EQ / Room EQ 31-Band",
            Self::Crossover => "PA Crossover (24dB Linkwitz-Riley)",
            Self::FeedbackNotch => "Feedback Destroyer / Notch",
            Self::TruePeakLimiter => "4x True-Peak Limiter",
            Self::VoiceEnhance => "VoiceEnhance Speech Clarity",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum InsertKind {
    BuiltinDsp(DspDeviceKind),
    Vst3Plugin {
        vendor: String,
        path: String,
        latency_ms: f32,
        gui_open: bool,
    },
    ClapPlugin {
        vendor: String,
        path: String,
        latency_ms: f32,
        gui_open: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DspParams {
    pub trim_db: f32,
    pub drive_pct: f32,
    pub low_cut_hz: u16,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub comp_thresh_db: f32,
    pub limiter_ceiling_db: f32,
    pub mix_pct: f32,
    pub gr_db: f32,
    pub oversample_2x: bool,
    pub delay_ms: f32,
    pub xover_low_hz: f32,
    pub xover_high_hz: f32,
    pub xover_mode: CrossoverBandMode,
}

impl Default for DspParams {
    fn default() -> Self {
        Self {
            trim_db: 0.0,
            drive_pct: 12.0,
            low_cut_hz: 30,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            comp_thresh_db: -12.0,
            limiter_ceiling_db: -0.3,
            mix_pct: 100.0,
            gr_db: -1.4,
            oversample_2x: true,
            delay_ms: 0.0,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
            xover_mode: CrossoverBandMode::FullRange,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InsertSlot {
    pub id: u64,
    pub name: String,
    pub kind: InsertKind,
    pub enabled: bool,
    pub params: DspParams,
}

impl InsertSlot {
    pub fn builtin(id: u64, kind: DspDeviceKind) -> Self {
        Self {
            id,
            name: kind.label().to_string(),
            kind: InsertKind::BuiltinDsp(kind),
            enabled: true,
            params: DspParams::default(),
        }
    }

    pub fn vst3(id: u64, name: &str, vendor: &str, path: &str, latency_ms: f32) -> Self {
        Self {
            id,
            name: format!("{name} [VST3]"),
            kind: InsertKind::Vst3Plugin {
                vendor: vendor.to_string(),
                path: path.to_string(),
                latency_ms,
                gui_open: false,
            },
            enabled: true,
            params: DspParams::default(),
        }
    }

    pub fn clap(id: u64, name: &str, vendor: &str, path: &str, latency_ms: f32) -> Self {
        Self {
            id,
            name: format!("{name} [CLAP]"),
            kind: InsertKind::ClapPlugin {
                vendor: vendor.to_string(),
                path: path.to_string(),
                latency_ms,
                gui_open: false,
            },
            enabled: true,
            params: DspParams::default(),
        }
    }

    pub fn is_vst3(&self) -> bool {
        matches!(self.kind, InsertKind::Vst3Plugin { .. })
    }

    pub fn is_clap(&self) -> bool {
        matches!(self.kind, InsertKind::ClapPlugin { .. })
    }

    pub fn latency_ms(&self) -> f32 {
        match &self.kind {
            InsertKind::BuiltinDsp(DspDeviceKind::MultibandGlue) => 0.45,
            InsertKind::BuiltinDsp(DspDeviceKind::TruePeakLimiter) => 0.35,
            InsertKind::BuiltinDsp(_) => 0.08,
            InsertKind::Vst3Plugin { latency_ms, .. } => *latency_ms,
            InsertKind::ClapPlugin { latency_ms, .. } => *latency_ms,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelRole {
    Input,
    BusReturn,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleChannel {
    pub id: u64,
    pub name: String,
    pub short_type: String,
    pub role: ChannelRole,
    pub color_rgb: [u8; 3],
    pub source: ChannelSource,
    pub monitor: MonitorMode,
    pub target: ChannelTarget,
    pub gain_db: f32,
    pub low_cut_enabled: bool,
    pub low_cut_hz: u16,
    pub phase_invert: bool,
    pub sat_enabled: bool,
    pub sat_drive_pct: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub inserts: Vec<InsertSlot>,
    pub sends_post: bool,
    pub sends_db: [f32; 2],
    pub pan: f32,
    pub muted: bool,
    pub soloed: bool,
    pub cue_active: bool,
    pub cue_mode: CueListenMode,
    pub fader_db: f32,
    pub meter_l: f32,
    pub meter_r: f32,
    pub clipped: bool,
    pub snapshot_participate: [bool; 3],
    pub bus_delay_ms: f32,
    pub bus_output: BusOutputTarget,
    pub bus_dest_detail: String,
    pub xover_mode: CrossoverBandMode,
    pub xover_low_hz: f32,
    pub xover_high_hz: f32,
}

impl ConsoleChannel {
    pub fn total_latency_ms(&self) -> f32 {
        self.inserts
            .iter()
            .filter(|s| s.enabled)
            .map(InsertSlot::latency_ms)
            .sum()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MasterStripState {
    pub title: String,
    pub subtitle: String,
    pub accent_rgb: [u8; 3],
    pub trim_db: f32,
    pub lufs: f32,
    pub true_peak_dbtp: f32,
    pub gr_db: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub ceiling_db: f32,
    pub room_or_norm_on: bool,
    pub limiter_on: bool,
    pub cue_out_label: String,
    pub main_out_label: String,
    pub cue_level_pct: f32,
    pub master_cue_mode: MasterCueMode,
    pub inserts: Vec<InsertSlot>,
    pub pan: f32,
    pub muted: bool,
    pub solo_or_live: bool,
    pub cue_active: bool,
    pub cue_mode: CueListenMode,
    pub fader_db: f32,
    pub meter_l: f32,
    pub meter_r: f32,
    pub clipped: bool,
    pub stream_bitrate_mbps: f32,
}

impl MasterStripState {
    pub fn total_latency_ms(&self) -> f32 {
        self.inserts
            .iter()
            .filter(|s| s.enabled)
            .map(InsertSlot::latency_ms)
            .sum()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChannelSnapPose {
    pub gain_db: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub fader_db: f32,
    pub muted: bool,
    pub sends_db: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FohSnapshot {
    pub name: String,
    pub captured: bool,
    pub poses: Vec<(u64, ChannelSnapPose)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StripSelection {
    #[default]
    InputZero,
    Input(usize),
    Bus(usize),
    PaMaster,
    StreamMaster,
}

impl StripSelection {
    pub fn normalized(self) -> Self {
        match self {
            Self::InputZero => Self::Input(0),
            other => other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BottomRackTab {
    #[default]
    DeviceRack,
    HealthAndDumps,
    GuestQr,
    ShowSync,
    FohIo,
    FohControl,
}

impl BottomRackTab {
    pub const ALL: &'static [Self] = &[
        Self::DeviceRack,
        Self::HealthAndDumps,
        Self::GuestQr,
        Self::ShowSync,
        Self::FohIo,
        Self::FohControl,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DeviceRack => "Device Rack",
            Self::HealthAndDumps => "Health & Dumps",
            Self::GuestQr => "Guest QR",
            Self::ShowSync => "Show Sync",
            Self::FohIo => "FOH I/O",
            Self::FohControl => "FOH Ctrl",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionToggles {
    pub snap: bool,
    pub eq_trim: bool,
    pub inserts: bool,
    pub io: bool,
    pub sends: bool,
    pub returns: bool,
    pub device_rack: bool,
    pub health: bool,
}

impl Default for SectionToggles {
    fn default() -> Self {
        Self {
            snap: true,
            eq_trim: true,
            inserts: true,
            io: true,
            sends: true,
            returns: true,
            device_rack: true,
            health: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BrowserFilter {
    #[default]
    All,
    Dsp,
    Vst3,
    Clap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginFormatKind {
    Vst3,
    Clap,
}

impl PluginFormatKind {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Vst3 => "VST3",
            Self::Clap => "CLAP",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCatalogEntry {
    pub name: String,
    pub vendor: String,
    pub path: String,
    pub format: PluginFormatKind,
    pub latency_ms_tenths: u16,
}

pub type Vst3CatalogEntry = PluginCatalogEntry;

impl PluginCatalogEntry {
    pub fn latency_ms(&self) -> f32 {
        self.latency_ms_tenths as f32 / 10.0
    }
}

pub struct ConsoleMixState {
    pub next_id: u64,
    pub channels: Vec<ConsoleChannel>,
    pub buses: Vec<ConsoleChannel>,
    pub pa_master: MasterStripState,
    pub stream_master: MasterStripState,
    pub snapshots: [FohSnapshot; 3],
    pub active_snapshot: usize,
    pub active_preset: ConsolePresetMode,
    pub selected: StripSelection,
    pub browser_filter: BrowserFilter,
    pub vst3_catalog: Vec<PluginCatalogEntry>,
    pub bottom_tab: BottomRackTab,
    pub toggles: SectionToggles,
    pub stream_monitor_mode: usize, // 0=PA, 1=STRM, 2=Off
    pub status_message: String,
    pub session_name: String,
    pub qr_config: QrStreamConfig,
    pub qr_server: Option<QrWebStreamServer>,
    pub lan_zones: Vec<LanZoneConfig>,
    pub lan_tx: Option<LanZoneTransmitter>,
    pub plugin_rack: crate::plugin_rack::ConsolePluginRack,
}

impl Default for ConsoleMixState {
    fn default() -> Self {
        let mut next_id = 1u64;
        let mut alloc_id = || {
            let id = next_id;
            next_id += 1;
            id
        };

        // Muted DECKS-aligned studio color stripes (Aggregate Sub-Bus topology, zero double-summing)
        let ch1 = ConsoleChannel {
            id: alloc_id(),
            name: "1 · DECKS #1 A".into(),
            short_type: "ST".into(),
            role: ChannelRole::Input,
            color_rgb: [0x35, 0x6A, 0xC0],
            source: ChannelSource::DecksDeck { instance: 0, deck: 0 },
            monitor: MonitorMode::In,
            target: ChannelTarget::Bus(0),
            gain_db: 1.5,
            low_cut_enabled: true,
            low_cut_hz: 30,
            phase_invert: false,
            sat_enabled: true,
            sat_drive_pct: 18.0,
            eq_low_db: 1.2,
            eq_mid_db: -1.8,
            eq_high_db: 1.5,
            inserts: vec![
                InsertSlot {
                    params: DspParams {
                        trim_db: 1.5,
                        drive_pct: 18.0,
                        low_cut_hz: 30,
                        ..DspParams::default()
                    },
                    ..InsertSlot::builtin(alloc_id(), DspDeviceKind::TrimAndColor)
                },
                InsertSlot {
                    params: DspParams {
                        eq_low_db: 1.2,
                        eq_mid_db: -1.8,
                        eq_high_db: 1.5,
                        ..DspParams::default()
                    },
                    ..InsertSlot::builtin(alloc_id(), DspDeviceKind::ConsoleEq)
                },
                InsertSlot::vst3(
                    alloc_id(),
                    "Pro-Q 3",
                    "FabFilter",
                    r"C:\Program Files\Common Files\VST3\FabFilter Pro-Q 3.vst3",
                    0.8,
                ),
            ],
            sends_post: true,
            sends_db: [-80.0, -28.0],
            pan: 0.0,
            muted: false,
            soloed: false,
            cue_active: true,
            cue_mode: CueListenMode::Pfl,
            fader_db: -1.2,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [false, true, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        };

        let ch2 = ConsoleChannel {
            id: alloc_id(),
            name: "2 · DECKS #1 B".into(),
            short_type: "ST".into(),
            role: ChannelRole::Input,
            color_rgb: [0x2B, 0x7E, 0x96],
            source: ChannelSource::DecksDeck { instance: 0, deck: 1 },
            monitor: MonitorMode::In,
            target: ChannelTarget::Bus(0),
            gain_db: 0.0,
            low_cut_enabled: true,
            low_cut_hz: 40,
            phase_invert: false,
            sat_enabled: false,
            sat_drive_pct: 0.0,
            eq_low_db: -1.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.8,
            inserts: vec![
                InsertSlot::builtin(alloc_id(), DspDeviceKind::ConsoleEq),
                InsertSlot::vst3(
                    alloc_id(),
                    "Pro-C 2",
                    "FabFilter",
                    r"C:\Program Files\Common Files\VST3\FabFilter Pro-C 2.vst3",
                    1.1,
                ),
            ],
            sends_post: true,
            sends_db: [-80.0, -24.0],
            pan: 0.0,
            muted: false,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: -3.0,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [false, true, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        };

        let ch3 = ConsoleChannel {
            id: alloc_id(),
            name: "3 · DECKS #2 Mix".into(),
            short_type: "ST".into(),
            role: ChannelRole::Input,
            color_rgb: [0x6A, 0x54, 0xA6],
            source: ChannelSource::DecksMainMix { instance: 1 },
            monitor: MonitorMode::Auto,
            target: ChannelTarget::PaAndStream,
            gain_db: 0.5,
            low_cut_enabled: true,
            low_cut_hz: 30,
            phase_invert: false,
            sat_enabled: false,
            sat_drive_pct: 0.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            inserts: vec![InsertSlot::builtin(alloc_id(), DspDeviceKind::ConsoleEq)],
            sends_post: true,
            sends_db: [-80.0, -80.0],
            pan: 0.0,
            muted: false,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Afl,
            fader_db: -4.5,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [false, true, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        };

        let ch4 = ConsoleChannel {
            id: alloc_id(),
            name: "4 · Ext In 1/2".into(),
            short_type: "HW".into(),
            role: ChannelRole::Input,
            color_rgb: [0xB4, 0x87, 0x2A],
            source: ChannelSource::AsioStereoPair(0),
            monitor: MonitorMode::In,
            target: ChannelTarget::PaAndStream,
            gain_db: 4.0,
            low_cut_enabled: true,
            low_cut_hz: 60,
            phase_invert: true,
            sat_enabled: false,
            sat_drive_pct: 0.0,
            eq_low_db: -3.0,
            eq_mid_db: 1.5,
            eq_high_db: 0.0,
            inserts: vec![
                InsertSlot::builtin(alloc_id(), DspDeviceKind::TrimAndColor),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::DynComp),
            ],
            sends_post: false,
            sends_db: [-80.0, -16.0],
            pan: 0.2,
            muted: false,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: -4.8,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [false, false, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        };

        let ch5 = ConsoleChannel {
            id: alloc_id(),
            name: "5 · Mic / Talk".into(),
            short_type: "MN".into(),
            role: ChannelRole::Input,
            color_rgb: [0x3C, 0x8A, 0x52],
            source: ChannelSource::AsioMono(2),
            monitor: MonitorMode::In,
            target: ChannelTarget::PaAndStream,
            gain_db: 18.0,
            low_cut_enabled: true,
            low_cut_hz: 120,
            phase_invert: false,
            sat_enabled: false,
            sat_drive_pct: 0.0,
            eq_low_db: -5.0,
            eq_mid_db: 3.0,
            eq_high_db: 1.5,
            inserts: vec![
                InsertSlot::builtin(alloc_id(), DspDeviceKind::VoiceEnhance),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::FeedbackNotch),
            ],
            sends_post: false,
            sends_db: [-80.0, -24.0],
            pan: 0.0,
            muted: true,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: -80.0,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [false, false, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        };

        let bus_a = ConsoleChannel {
            id: alloc_id(),
            name: "A · DECKS Sum".into(),
            short_type: "BUS".into(),
            role: ChannelRole::BusReturn,
            color_rgb: [0xB8, 0x5A, 0x24],
            source: ChannelSource::BusSum(0),
            monitor: MonitorMode::In,
            target: ChannelTarget::PaAndStream,
            gain_db: 0.0,
            low_cut_enabled: false,
            low_cut_hz: 30,
            phase_invert: false,
            sat_enabled: true,
            sat_drive_pct: 12.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 1.0,
            inserts: vec![
                InsertSlot::vst3(
                    alloc_id(),
                    "SSL Comp",
                    "Solid State Logic",
                    r"C:\Program Files\Common Files\VST3\SSL Native Bus Compressor 2.vst3",
                    0.5,
                ),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::TrimAndColor),
            ],
            sends_post: true,
            sends_db: [-80.0, -80.0],
            pan: 0.0,
            muted: false,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: -2.4,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [false, true, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        };

        let bus_b = ConsoleChannel {
            id: alloc_id(),
            name: "B · Ambience".into(),
            short_type: "RET".into(),
            role: ChannelRole::BusReturn,
            color_rgb: [0x85, 0x6E, 0x52],
            source: ChannelSource::BusSum(1),
            monitor: MonitorMode::In,
            target: ChannelTarget::StreamOnly,
            gain_db: 0.0,
            low_cut_enabled: true,
            low_cut_hz: 140,
            phase_invert: false,
            sat_enabled: false,
            sat_drive_pct: 0.0,
            eq_low_db: -4.0,
            eq_mid_db: 0.0,
            eq_high_db: -2.0,
            inserts: vec![
                InsertSlot::vst3(
                    alloc_id(),
                    "Valhalla",
                    "Valhalla DSP",
                    r"C:\Program Files\Common Files\VST3\ValhallaRoom.vst3",
                    0.0,
                ),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::ConsoleEq),
            ],
            sends_post: true,
            sends_db: [-80.0, -80.0],
            pan: 0.0,
            muted: false,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: -11.0,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [false, false, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        };

        let pa_master = MasterStripState {
            title: "PA Main".into(),
            subtitle: "MASTER".into(),
            accent_rgb: [0xB4, 0x87, 0x2A],
            trim_db: 0.0,
            lufs: -8.4,
            true_peak_dbtp: -0.3,
            gr_db: -1.8,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            ceiling_db: -0.3,
            room_or_norm_on: true,
            limiter_on: true,
            cue_out_label: "ASIO 5/6 Phones".into(),
            main_out_label: "ASIO 1/2 PA L/R".into(),
            cue_level_pct: 75.0,
            master_cue_mode: MasterCueMode::Pfl,
            inserts: vec![
                InsertSlot::builtin(alloc_id(), DspDeviceKind::RoomEq),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::FeedbackNotch),
                InsertSlot::vst3(
                    alloc_id(),
                    "Ozone 11",
                    "iZotope",
                    r"C:\Program Files\Common Files\VST3\iZotope Ozone 11.vst3",
                    2.4,
                ),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::TruePeakLimiter),
            ],
            pan: 0.0,
            muted: false,
            solo_or_live: false,
            cue_active: true,
            cue_mode: CueListenMode::Pfl,
            fader_db: -0.3,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            stream_bitrate_mbps: 0.0,
        };

        let stream_master = MasterStripState {
            title: "Stream Out".into(),
            subtitle: "VOD".into(),
            accent_rgb: [0x2B, 0x7E, 0x96],
            trim_db: 0.0,
            lufs: -14.1,
            true_peak_dbtp: -1.0,
            gr_db: -1.2,
            eq_low_db: 0.0,
            eq_mid_db: 0.5,
            ceiling_db: -1.0,
            room_or_norm_on: true,
            limiter_on: true,
            cue_out_label: "Stream Mix Bus".into(),
            main_out_label: "YT + Twitch + VOD".into(),
            cue_level_pct: 100.0,
            master_cue_mode: MasterCueMode::Afl,
            inserts: vec![
                InsertSlot::builtin(alloc_id(), DspDeviceKind::ConsoleEq),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::MultibandGlue),
                InsertSlot::vst3(
                    alloc_id(),
                    "Pro-L 2",
                    "FabFilter",
                    r"C:\Program Files\Common Files\VST3\FabFilter Pro-L 2.vst3",
                    1.5,
                ),
                InsertSlot::builtin(alloc_id(), DspDeviceKind::TruePeakLimiter),
            ],
            pan: 0.0,
            muted: false,
            solo_or_live: true,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: -1.0,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            stream_bitrate_mbps: 6.0,
        };

        let channels = vec![ch1, ch2, ch3, ch4, ch5];
        let buses = vec![bus_a, bus_b];
        let headliner_poses = capture_poses(&channels, &buses);

        let snapshots = [
            FohSnapshot {
                name: "Soundcheck".into(),
                captured: true,
                poses: headliner_poses.clone(),
            },
            FohSnapshot {
                name: "Opener".into(),
                captured: true,
                poses: headliner_poses.clone(),
            },
            FohSnapshot {
                name: "Headliner".into(),
                captured: true,
                poses: headliner_poses,
            },
        ];

        Self {
            next_id,
            channels,
            buses,
            pa_master,
            stream_master,
            snapshots,
            active_snapshot: 2,
            active_preset: ConsolePresetMode::FohDecks,
            selected: StripSelection::Input(0),
            browser_filter: BrowserFilter::All,
            vst3_catalog: default_plugin_catalog(),
            bottom_tab: BottomRackTab::DeviceRack,
            toggles: SectionToggles::default(),
            stream_monitor_mode: 1,
            status_message: "Console Mix ready — assign any channel to System Audio, Apps, DECKS Mix/Deck A–H, or ASIO I/O.".into(),
            session_name: "Main_Show_48k.cns".into(),
            qr_config: QrStreamConfig::default(),
            qr_server: None,
            lan_zones: vec![LanZoneConfig::default()],
            lan_tx: LanZoneTransmitter::bind_any().ok(),
            plugin_rack: crate::plugin_rack::ConsolePluginRack::new(48_000, 1024),
        }
    }
}

impl ConsoleMixState {
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn any_solo_active(&self) -> bool {
        self.channels.iter().any(|c| c.soloed) || self.buses.iter().any(|b| b.soloed)
    }

    pub fn clear_all_solos(&mut self) {
        for c in &mut self.channels {
            c.soloed = false;
        }
        for b in &mut self.buses {
            b.soloed = false;
        }
        self.status_message = "Cleared all active channel solos.".into();
    }

    pub fn add_channel(&mut self, source: ChannelSource) -> Option<usize> {
        if self.channels.len() >= MAX_INPUT_CHANNELS {
            self.status_message = format!("Channel limit reached ({MAX_INPUT_CHANNELS} input strips).");
            return None;
        }
        let num = self.channels.len() + 1;
        let palette = [
            [0x35, 0x6A, 0xC0],
            [0x2B, 0x7E, 0x96],
            [0x6A, 0x54, 0xA6],
            [0xB4, 0x87, 0x2A],
            [0x3C, 0x8A, 0x52],
            [0xB8, 0x5A, 0x24],
        ];
        let color_rgb = palette[(num - 1) % palette.len()];
        let (short_type, suffix) = match source {
            ChannelSource::DecksMainMix { instance } => {
                ("ST".to_string(), format!("DECKS #{} Mix", instance + 1))
            }
            ChannelSource::DecksDeck { instance, deck } => (
                "ST".to_string(),
                format!("DECKS #{} {}", instance + 1, (b'A' + deck.min(7)) as char),
            ),
            ChannelSource::SystemLoopback => ("SYS".to_string(), "System Audio".to_string()),
            ChannelSource::ProcessLoopback(app) => ("APP".to_string(), app.label().replace("App · ", "")),
            ChannelSource::AsioStereoPair(p) => {
                ("HW".to_string(), format!("Ext {}/{}", p * 2 + 1, p * 2 + 2))
            }
            ChannelSource::AsioMono(c) => ("MN".to_string(), format!("In {}", c + 1)),
            ChannelSource::BusSum(_) => ("BUS".to_string(), "Bus Feed".to_string()),
        };
        let eq_id = self.alloc_id();
        let ch_id = self.alloc_id();
        self.channels.push(ConsoleChannel {
            id: ch_id,
            name: format!("{num} · {suffix}"),
            short_type,
            role: ChannelRole::Input,
            color_rgb,
            source,
            monitor: MonitorMode::In,
            target: ChannelTarget::PaAndStream,
            gain_db: 0.0,
            low_cut_enabled: false,
            low_cut_hz: 40,
            phase_invert: false,
            sat_enabled: false,
            sat_drive_pct: 0.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            inserts: vec![InsertSlot::builtin(eq_id, DspDeviceKind::ConsoleEq)],
            sends_post: true,
            sends_db: [-80.0, -80.0],
            pan: 0.0,
            muted: false,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: 0.0,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [true, true, true],
            bus_delay_ms: 0.0,
            bus_output: BusOutputTarget::StandardMaster,
            bus_dest_detail: String::new(),
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        });
        let idx = self.channels.len() - 1;
        self.selected = StripSelection::Input(idx);
        self.status_message = format!("Added channel {} ({}).", self.channels[idx].name, source.label());
        Some(idx)
    }

    pub fn remove_channel(&mut self, idx: usize) -> bool {
        if self.channels.len() <= 1 || idx >= self.channels.len() {
            return false;
        }
        let removed = self.channels.remove(idx);
        self.selected = StripSelection::Input(idx.min(self.channels.len() - 1));
        self.status_message = format!("Removed channel {}.", removed.name);
        true
    }

    pub fn store_snapshot(&mut self, snap_idx: usize) {
        if snap_idx >= self.snapshots.len() {
            return;
        }
        let poses = capture_poses(&self.channels, &self.buses);
        self.snapshots[snap_idx].poses = poses;
        self.snapshots[snap_idx].captured = true;
        self.active_snapshot = snap_idx;
        self.status_message = format!("Stored FOH Snapshot {}: {}.", snap_idx + 1, self.snapshots[snap_idx].name);
    }

    pub fn recall_snapshot(&mut self, snap_idx: usize) {
        if snap_idx >= self.snapshots.len() {
            return;
        }
        self.active_snapshot = snap_idx;
        let poses = self.snapshots[snap_idx].poses.clone();
        for ch in self.channels.iter_mut().chain(self.buses.iter_mut()) {
            if let Some((_, pose)) = poses.iter().find(|(id, _)| *id == ch.id) {
                ch.gain_db = pose.gain_db;
                ch.eq_low_db = pose.eq_low_db;
                ch.eq_mid_db = pose.eq_mid_db;
                ch.eq_high_db = pose.eq_high_db;
                ch.fader_db = pose.fader_db;
                ch.muted = pose.muted;
                ch.sends_db = pose.sends_db;
            }
        }
        self.status_message = format!("Recalled FOH Snapshot {}: {}.", snap_idx + 1, self.snapshots[snap_idx].name);
    }

    pub fn selected_label(&self) -> String {
        match self.selected.normalized() {
            StripSelection::Input(i) => self
                .channels
                .get(i)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "1 · DECKS Mix".into()),
            StripSelection::Bus(i) => self
                .buses
                .get(i)
                .map(|b| b.name.clone())
                .unwrap_or_else(|| "A · Glue Bus".into()),
            StripSelection::PaMaster => "PA Main".into(),
            StripSelection::StreamMaster => "Stream Out".into(),
            StripSelection::InputZero => "1 · DECKS Mix".into(),
        }
    }

    pub fn selected_inserts_mut(&mut self) -> Option<&mut Vec<InsertSlot>> {
        match self.selected.normalized() {
            StripSelection::Input(i) => self.channels.get_mut(i).map(|c| &mut c.inserts),
            StripSelection::Bus(i) => self.buses.get_mut(i).map(|b| &mut b.inserts),
            StripSelection::PaMaster => Some(&mut self.pa_master.inserts),
            StripSelection::StreamMaster => Some(&mut self.stream_master.inserts),
            StripSelection::InputZero => self.channels.get_mut(0).map(|c| &mut c.inserts),
        }
    }

    pub fn insert_builtin_on_selected(&mut self, kind: DspDeviceKind) {
        let id = self.alloc_id();
        let target_name = self.selected_label();
        if let Some(list) = self.selected_inserts_mut() {
            list.push(InsertSlot::builtin(id, kind));
            self.status_message = format!("Inserted {} on {}.", kind.label(), target_name);
        }
    }

    pub fn insert_vst3_on_selected(&mut self, entry: &PluginCatalogEntry) {
        let id = self.alloc_id();
        let target_name = self.selected_label();
        let lat = entry.latency_ms();
        let fmt_tag = entry.format.tag();
        if let Some(list) = self.selected_inserts_mut() {
            let slot = match entry.format {
                PluginFormatKind::Vst3 => {
                    InsertSlot::vst3(id, &entry.name, &entry.vendor, &entry.path, lat)
                }
                PluginFormatKind::Clap => {
                    InsertSlot::clap(id, &entry.name, &entry.vendor, &entry.path, lat)
                }
            };
            list.push(slot);
            self.status_message = format!("Loaded {fmt_tag} {} on {}.", entry.name, target_name);
        }
    }

    pub fn rescan_vst3_catalog(&mut self) {
        let mut found = Vec::new();
        for dir in combine_io::plugin_host::default_vst3_search_dirs() {
            found.extend(scan_windows_bundles_with_ext(&dir, "vst3", PluginFormatKind::Vst3));
        }
        for dir in combine_io::plugin_host::default_clap_search_dirs() {
            found.extend(scan_windows_bundles_with_ext(&dir, "clap", PluginFormatKind::Clap));
        }
        if found.is_empty() {
            self.vst3_catalog = default_plugin_catalog();
            self.status_message = "Plugin scan: using bundled VST3 + CLAP reference catalog.".into();
        } else {
            found.sort_by(|a, b| a.name.cmp(&b.name));
            found.dedup_by(|a, b| a.path == b.path);
            let count = found.len();
            self.vst3_catalog = found;
            self.status_message = format!("Plugin scan complete: discovered {count} VST3/CLAP plugin(s).");
        }
    }

    pub fn add_bus(&mut self, name: &str, bus_output: BusOutputTarget) -> Option<usize> {
        if self.buses.len() >= MAX_BUSES {
            self.status_message = format!("Bus limit reached ({MAX_BUSES} buses/zones).");
            return None;
        }
        let b_idx = self.buses.len();
        let letter = (b'A' + (b_idx as u8).min(7)) as char;
        let eq_id = self.alloc_id();
        let id = self.alloc_id();
        let detail = match bus_output {
            BusOutputTarget::VirtualMicCable => "CABLE Input (VB-Audio)".to_string(),
            BusOutputTarget::BluetoothSpeaker => "Bluetooth Speaker".to_string(),
            BusOutputTarget::LanZoneTx => format!("192.168.1.{}:8790", 50 + b_idx),
            BusOutputTarget::QrWebStream => format!("QR :{} ({} Stems)", self.qr_config.port, self.qr_config.elements.len()),
            BusOutputTarget::SpeakerHardware => "Default Speakers".to_string(),
            BusOutputTarget::StandardMaster => String::new(),
        };
        let short_type = match bus_output {
            BusOutputTarget::BluetoothSpeaker => "BT",
            BusOutputTarget::VirtualMicCable => "VMIC",
            BusOutputTarget::LanZoneTx => "ZONE",
            BusOutputTarget::QrWebStream => "QR",
            BusOutputTarget::SpeakerHardware => "SPK",
            BusOutputTarget::StandardMaster => "BUS",
        }
        .to_string();
        self.buses.push(ConsoleChannel {
            id,
            name: format!("{letter} · {name}"),
            short_type,
            role: ChannelRole::BusReturn,
            color_rgb: [0x2B, 0x7E, 0x96],
            source: ChannelSource::BusSum(b_idx),
            monitor: MonitorMode::In,
            target: ChannelTarget::PaAndStream,
            gain_db: 0.0,
            low_cut_enabled: false,
            low_cut_hz: 30,
            phase_invert: false,
            sat_enabled: false,
            sat_drive_pct: 0.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            inserts: vec![InsertSlot::builtin(eq_id, DspDeviceKind::ConsoleEq)],
            sends_post: true,
            sends_db: [-80.0, -80.0],
            pan: 0.0,
            muted: false,
            soloed: false,
            cue_active: false,
            cue_mode: CueListenMode::Pfl,
            fader_db: 0.0,
            meter_l: 0.0,
            meter_r: 0.0,
            clipped: false,
            snapshot_participate: [true, true, true],
            bus_delay_ms: if bus_output == BusOutputTarget::BluetoothSpeaker { 140.0 } else { 0.0 },
            bus_output,
            bus_dest_detail: detail,
            xover_mode: CrossoverBandMode::FullRange,
            xover_low_hz: 120.0,
            xover_high_hz: 3200.0,
        });
        if bus_output == BusOutputTarget::LanZoneTx {
            let z_id = (self.lan_zones.len() + 1) as u8;
            self.lan_zones.push(LanZoneConfig {
                zone_id: z_id,
                zone_name: format!("{letter} · {name}"),
                dest_addr: format!("192.168.1.{}:8790", 50 + b_idx),
                enabled: true,
                delay_ms: 35.0,
                ..LanZoneConfig::default()
            });
        }
        self.status_message = format!("Added output bus {letter} · {name}.");
        Some(b_idx)
    }

    pub fn toggle_qr_server(&mut self) {
        if let Some(mut srv) = self.qr_server.take() {
            srv.stop();
            self.qr_config.enabled = false;
            self.status_message = "Stopped QR Multi-Stem Web Stream server.".into();
            return;
        }
        let mut cfg = self.qr_config.clone();
        cfg.enabled = true;
        match QrWebStreamServer::start("0.0.0.0", cfg.port, cfg.clone()) {
            Ok(srv) => {
                let url = srv.url();
                self.qr_config.port = srv.listen_port();
                self.qr_config.enabled = true;
                self.qr_server = Some(srv);
                self.status_message = format!("QR Multi-Stem Web Stream LIVE at {url}");
            }
            Err(e) => {
                self.status_message = e;
            }
        }
    }

    pub fn apply_preset(&mut self, mode: ConsolePresetMode) {
        self.active_preset = mode;
        match mode {
            ConsolePresetMode::FohDecks => {
                let qr = self.qr_server.take();
                let cat = self.vst3_catalog.clone();
                let rack = std::mem::replace(
                    &mut self.plugin_rack,
                    crate::plugin_rack::ConsolePluginRack::new(48_000, 1024),
                );
                *self = Self::default();
                self.vst3_catalog = cat;
                self.qr_server = qr;
                self.plugin_rack = rack;
                self.status_message = "Applied Preset: FOH / DECKS Aggregate Sub-Bus.".into();
            }
            ConsolePresetMode::SystemEqAndStream => {
                self.channels.truncate(5);
                if self.channels.len() >= 5 {
                    self.channels[0].name = "1 · System Audio".into();
                    self.channels[0].short_type = "SYS".into();
                    self.channels[0].source = ChannelSource::SystemLoopback;
                    self.channels[0].target = ChannelTarget::Bus(0);
                    self.channels[0].inserts = vec![InsertSlot::builtin(self.alloc_id(), DspDeviceKind::RoomEq)];

                    self.channels[1].name = "2 · Game Audio".into();
                    self.channels[1].short_type = "APP".into();
                    self.channels[1].source = ChannelSource::ProcessLoopback(AppAudioKind::Game);
                    self.channels[1].target = ChannelTarget::PaAndStream;

                    self.channels[2].name = "3 · Music / App".into();
                    self.channels[2].short_type = "APP".into();
                    self.channels[2].source = ChannelSource::ProcessLoopback(AppAudioKind::MusicBrowser);
                    self.channels[2].target = ChannelTarget::PaAndStream;

                    self.channels[3].name = "4 · Calls In".into();
                    self.channels[3].short_type = "APP".into();
                    self.channels[3].source = ChannelSource::ProcessLoopback(AppAudioKind::CommsVoice);
                    self.channels[3].target = ChannelTarget::PaOnly; // Headphones/PA only, excluded from stream!

                    self.channels[4].name = "5 · Studio Mic".into();
                    self.channels[4].short_type = "CLAP".into();
                    self.channels[4].source = ChannelSource::AsioMono(0);
                    self.channels[4].target = ChannelTarget::Bus(1);
                    self.channels[4].muted = false;
                    self.channels[4].fader_db = 0.0;
                    self.channels[4].inserts = vec![
                        InsertSlot::builtin(self.alloc_id(), DspDeviceKind::VoiceEnhance),
                        InsertSlot::clap(
                            self.alloc_id(),
                            "LSP Compressor",
                            "LSP",
                            r"C:\Program Files\Common Files\CLAP\lsp-plugins.clap",
                            0.2,
                        ),
                    ];
                }
                if self.buses.len() >= 2 {
                    self.buses[0].name = "A · Bluetooth+Wired".into();
                    self.buses[0].short_type = "BT".into();
                    self.buses[0].bus_output = BusOutputTarget::BluetoothSpeaker;
                    self.buses[0].bus_delay_ms = 145.0;
                    self.buses[0].bus_dest_detail = "Bluetooth Speaker (+145 ms sync)".into();
                    self.buses[0].inserts = vec![InsertSlot::builtin(self.alloc_id(), DspDeviceKind::RoomEq)];

                    self.buses[1].name = "B · Virtual Mic".into();
                    self.buses[1].short_type = "VMIC".into();
                    self.buses[1].bus_output = BusOutputTarget::VirtualMicCable;
                    self.buses[1].bus_dest_detail = "CABLE Input (Discord / Zoom / OBS)".into();
                    self.buses[1].fader_db = 0.0;
                }
                self.session_name = "System_Stream_Sync.cns".into();
                self.status_message = "Preset loaded: System/App Loopback, 145ms BT Sync, CLAP Mic -> Virtual Cable, Clean Stream Submix.".into();
            }
            ConsolePresetMode::BarMultiZone => {
                self.channels.truncate(5);
                if self.channels.len() >= 4 {
                    self.channels[0].name = "1 · DECKS #1 A".into();
                    self.channels[0].source = ChannelSource::DecksDeck { instance: 0, deck: 0 };
                    self.channels[0].target = ChannelTarget::Bus(0);
                    self.channels[1].name = "2 · DECKS #1 B".into();
                    self.channels[1].source = ChannelSource::DecksDeck { instance: 0, deck: 1 };
                    self.channels[1].target = ChannelTarget::Bus(0);
                    self.channels[2].name = "3 · Spotify / Venue".into();
                    self.channels[2].short_type = "APP".into();
                    self.channels[2].source = ChannelSource::ProcessLoopback(AppAudioKind::MusicBrowser);
                    self.channels[2].target = ChannelTarget::PaAndStream;
                    self.channels[3].name = "4 · Host / DJ Mic".into();
                    self.channels[3].short_type = "MN".into();
                    self.channels[3].source = ChannelSource::AsioMono(0);
                    self.channels[3].target = ChannelTarget::PaAndStream;
                }
                if self.buses.len() >= 2 {
                    self.buses[0].name = "A · Main Bar Zone".into();
                    self.buses[0].short_type = "SPK".into();
                    self.buses[0].bus_output = BusOutputTarget::SpeakerHardware;
                    self.buses[0].bus_delay_ms = 0.0;
                    self.buses[0].bus_dest_detail = "Bar PA Speakers (24/7)".into();

                    self.buses[1].name = "B · Terrace LAN PC".into();
                    self.buses[1].short_type = "ZONE".into();
                    self.buses[1].bus_output = BusOutputTarget::LanZoneTx;
                    self.buses[1].bus_delay_ms = 42.0;
                    self.buses[1].bus_dest_detail = "192.168.1.50:8790 (Mini PC)".into();
                    self.buses[1].fader_db = -3.0;
                }
                self.session_name = "Bar_MultiZone_24_7.cns".into();
                self.status_message = "Preset loaded: 24/7 Bar & Terrace Combine LAN Zones with independent EQ, level & delay.".into();
            }
            ConsolePresetMode::ChurchLivePaQr => {
                self.channels.truncate(5);
                if self.channels.len() >= 5 {
                    self.channels[0].name = "1 · Pastor Mic".into();
                    self.channels[0].short_type = "MN".into();
                    self.channels[0].source = ChannelSource::AsioMono(0);
                    self.channels[0].target = ChannelTarget::Bus(0);
                    self.channels[0].inserts = vec![
                        InsertSlot::builtin(self.alloc_id(), DspDeviceKind::VoiceEnhance),
                        InsertSlot::builtin(self.alloc_id(), DspDeviceKind::FeedbackNotch),
                    ];
                    self.channels[1].name = "2 · Choir / Keys".into();
                    self.channels[1].short_type = "HW".into();
                    self.channels[1].source = ChannelSource::AsioStereoPair(1);
                    self.channels[1].target = ChannelTarget::Bus(0);
                    self.channels[2].name = "3 · Worship / Music".into();
                    self.channels[2].source = ChannelSource::DecksMainMix { instance: 0 };
                    self.channels[2].target = ChannelTarget::Bus(0);
                    self.channels[3].name = "4 · Translation".into();
                    self.channels[3].short_type = "MN".into();
                    self.channels[3].source = ChannelSource::AsioMono(4);
                    self.channels[3].target = ChannelTarget::Bus(1);
                    self.channels[4].name = "5 · Overflow Feed".into();
                    self.channels[4].muted = false;
                    self.channels[4].fader_db = -4.0;
                }
                if self.buses.len() >= 2 {
                    self.buses[0].name = "A · PA Xover/AutoEQ".into();
                    self.buses[0].short_type = "PA".into();
                    self.buses[0].bus_output = BusOutputTarget::SpeakerHardware;
                    self.buses[0].bus_delay_ms = 18.0;
                    self.buses[0].xover_mode = CrossoverBandMode::MidHighTops;
                    self.buses[0].bus_dest_detail = "FOH PA (Auto-EQ + LR4 + Notch)".into();
                    self.buses[0].inserts = vec![
                        InsertSlot::builtin(self.alloc_id(), DspDeviceKind::RoomEq),
                        InsertSlot::builtin(self.alloc_id(), DspDeviceKind::Crossover),
                        InsertSlot::builtin(self.alloc_id(), DspDeviceKind::FeedbackNotch),
                    ];

                    self.buses[1].name = "B · QR Assistive".into();
                    self.buses[1].short_type = "QR".into();
                    self.buses[1].bus_output = BusOutputTarget::QrWebStream;
                    self.buses[1].bus_dest_detail = format!("LAN QR :{} (4 Stems)", self.qr_config.port);
                    self.buses[1].fader_db = 0.0;
                }
                self.session_name = "Church_FOH_QR_Stream.cns".into();
                self.bottom_tab = BottomRackTab::GuestQr;
                self.status_message = "Preset loaded: Hardwareless PA Processor + 4-Stem QR Mobile Stream (note Wi-Fi latency applies).".into();
            }
        }
    }

    /// Returns any DECKS instance index (0-based) that has BOTH its raw `Main Mix`
    /// and an individual `Deck A–H` active (unmuted, monitor != Off, routed out) simultaneously.
    pub fn double_sum_conflict_instances(&self) -> Vec<u8> {
        let mut main_active = [false; 8];
        let mut deck_active = [false; 8];
        for ch in &self.channels {
            let live = !ch.muted
                && ch.monitor != MonitorMode::Off
                && ch.target != ChannelTarget::NoOutput;
            if !live {
                continue;
            }
            match ch.source {
                ChannelSource::DecksMainMix { instance } if (instance as usize) < 8 => {
                    main_active[instance as usize] = true;
                }
                ChannelSource::DecksDeck { instance, .. } if (instance as usize) < 8 => {
                    deck_active[instance as usize] = true;
                }
                _ => {}
            }
        }
        (0..8u8)
            .filter(|&i| main_active[i as usize] && deck_active[i as usize])
            .collect()
    }

    /// Synchronizes live channel/bus/master meter ballistics and loudness readouts
    /// from DECKS telemetry, hardware ASIO/WASAPI peaks, and FOH calibration.
    pub fn sync_from_telemetry(
        &mut self,
        snap: &TelemetrySnapshot,
        audio: &ConsoleAudioEngine,
        cal: &FohCalibrationEngine,
        broadcast_active: bool,
    ) {
        let any_solo = self.any_solo_active();
        let mut bus_l = [0.0f32; 2];
        let mut bus_r = [0.0f32; 2];
        let mut pa_l = 0.0f32;
        let mut pa_r = 0.0f32;
        let mut strm_l = 0.0f32;
        let mut strm_r = 0.0f32;

        for ch in &mut self.channels {
            let raw_in = match ch.source {
                ChannelSource::DecksMainMix { instance: 0 } => snap.master_level.clamp(0.0, 1.25),
                ChannelSource::DecksMainMix { instance } => {
                    // Secondary DECKS instances map cleanly to external/aux telemetry or ASIO pairs once connected
                    audio
                        .input_peak((instance as usize) * 2 + 4)
                        .max(audio.input_peak((instance as usize) * 2 + 5))
                }
                ChannelSource::DecksDeck { instance: 0, deck } => snap
                    .decks
                    .get(deck as usize)
                    .map(|d| d.level_peak.clamp(0.0, 1.25))
                    .unwrap_or(0.0),
                ChannelSource::DecksDeck { instance, deck } => {
                    let base = (instance as usize) * 8 + (deck as usize) * 2;
                    audio.input_peak(base).max(audio.input_peak(base + 1))
                }
                ChannelSource::SystemLoopback => audio.input_peak(0).max(audio.input_peak(1)).max(snap.master_level * 0.65),
                ChannelSource::ProcessLoopback(app) => {
                    let base = match app {
                        AppAudioKind::Game => 0.48,
                        AppAudioKind::MusicBrowser => 0.62,
                        AppAudioKind::CommsVoice => 0.34,
                        AppAudioKind::MediaPlayer => 0.42,
                        AppAudioKind::ForageSynth => 0.56,
                    };
                    audio.input_peak(2).max(snap.master_level * base)
                }
                ChannelSource::AsioStereoPair(pair) => {
                    let l = audio.input_peak(pair * 2);
                    let r = audio.input_peak(pair * 2 + 1);
                    l.max(r)
                }
                ChannelSource::AsioMono(c) => audio.input_peak(c),
                ChannelSource::BusSum(_) => 0.0,
            };

            let (raw_l, raw_r) = match ch.source {
                ChannelSource::AsioStereoPair(pair) => (
                    audio.input_peak(pair * 2),
                    audio.input_peak(pair * 2 + 1),
                ),
                _ => (raw_in, raw_in * 0.97),
            };

            let gain_lin = db_to_linear(ch.gain_db);
            let fader_lin = if ch.muted || (any_solo && !ch.soloed) || ch.monitor == MonitorMode::Off {
                0.0
            } else {
                db_to_linear(ch.fader_db)
            };
            let (pan_l, pan_r) = pan_gains(ch.pan);
            let out_l = (raw_l * gain_lin * fader_lin * pan_l).clamp(0.0, 1.25);
            let out_r = (raw_r * gain_lin * fader_lin * pan_r).clamp(0.0, 1.25);

            ch.meter_l = out_l.clamp(0.0, 1.0);
            ch.meter_r = out_r.clamp(0.0, 1.0);
            if out_l > 0.995 || out_r > 0.995 {
                ch.clipped = true;
            }

            // Fan sends to buses A/B
            for b in 0..2 {
                if ch.sends_db[b] > -75.0 {
                    let send_lin = db_to_linear(ch.sends_db[b]);
                    let base = if ch.sends_post { out_l.max(out_r) } else { raw_in * gain_lin };
                    bus_l[b] = (bus_l[b] + base * send_lin).min(1.1);
                    bus_r[b] = (bus_r[b] + base * send_lin * 0.98).min(1.1);
                }
            }

            match ch.target {
                ChannelTarget::PaAndStream => {
                    pa_l = (pa_l + out_l * 0.55).min(1.15);
                    pa_r = (pa_r + out_r * 0.55).min(1.15);
                    strm_l = (strm_l + out_l * 0.52).min(1.15);
                    strm_r = (strm_r + out_r * 0.52).min(1.15);
                }
                ChannelTarget::PaOnly => {
                    pa_l = (pa_l + out_l * 0.55).min(1.15);
                    pa_r = (pa_r + out_r * 0.55).min(1.15);
                }
                ChannelTarget::StreamOnly => {
                    strm_l = (strm_l + out_l * 0.52).min(1.15);
                    strm_r = (strm_r + out_r * 0.52).min(1.15);
                }
                ChannelTarget::Bus(b) if b < 2 => {
                    bus_l[b] = (bus_l[b] + out_l).min(1.15);
                    bus_r[b] = (bus_r[b] + out_r).min(1.15);
                }
                ChannelTarget::Bus(_) | ChannelTarget::NoOutput => {}
            }
        }

        for (b_idx, bus) in self.buses.iter_mut().enumerate() {
            let b_in_l = bus_l.get(b_idx).copied().unwrap_or(0.0);
            let b_in_r = bus_r.get(b_idx).copied().unwrap_or(0.0);
            let fader_lin = if bus.muted || (any_solo && !bus.soloed) {
                0.0
            } else {
                db_to_linear(bus.fader_db)
            };
            let out_l = (b_in_l * fader_lin).clamp(0.0, 1.0);
            let out_r = (b_in_r * fader_lin).clamp(0.0, 1.0);
            bus.meter_l = out_l;
            bus.meter_r = out_r;
            match bus.target {
                ChannelTarget::PaAndStream => {
                    pa_l = (pa_l + out_l * 0.4).min(1.1);
                    pa_r = (pa_r + out_r * 0.4).min(1.1);
                    strm_l = (strm_l + out_l * 0.4).min(1.1);
                    strm_r = (strm_r + out_r * 0.4).min(1.1);
                }
                ChannelTarget::PaOnly => {
                    pa_l = (pa_l + out_l * 0.4).min(1.1);
                    pa_r = (pa_r + out_r * 0.4).min(1.1);
                }
                ChannelTarget::StreamOnly => {
                    strm_l = (strm_l + out_l * 0.4).min(1.1);
                    strm_r = (strm_r + out_r * 0.4).min(1.1);
                }
                _ => {}
            }
        }

        let pa_scale = if self.pa_master.muted {
            0.0
        } else {
            db_to_linear(self.pa_master.fader_db)
        };
        let pa_base = pa_l.max(snap.master_level * 0.92);
        self.pa_master.meter_l = (pa_base * pa_scale).clamp(0.0, 1.0);
        self.pa_master.meter_r = (pa_r.max(snap.master_level * 0.90) * pa_scale).clamp(0.0, 1.0);
        self.pa_master.gr_db = snap.limiter_gr_db;
        if let Some(lufs) = snap.lufs {
            self.pa_master.lufs = lufs;
        }
        self.pa_master.solo_or_live = any_solo;

        let strm_scale = if self.stream_master.muted {
            0.0
        } else {
            db_to_linear(self.stream_master.fader_db)
        };
        let strm_base = strm_l.max(snap.master_level * 0.78);
        self.stream_master.meter_l = (strm_base * strm_scale).clamp(0.0, 1.0);
        self.stream_master.meter_r = (strm_r.max(snap.master_level * 0.76) * strm_scale).clamp(0.0, 1.0);
        if cal.mastering_telemetry.lufs_integrated.is_finite()
            && cal.mastering_telemetry.lufs_integrated > -70.0
        {
            self.stream_master.lufs = cal.mastering_telemetry.lufs_integrated;
            self.stream_master.true_peak_dbtp = cal.mastering_telemetry.true_peak_dbtp;
        }
        if broadcast_active {
            self.stream_master.solo_or_live = true;
        }
    }
}

fn capture_poses(channels: &[ConsoleChannel], buses: &[ConsoleChannel]) -> Vec<(u64, ChannelSnapPose)> {
    channels
        .iter()
        .chain(buses.iter())
        .map(|c| {
            (
                c.id,
                ChannelSnapPose {
                    gain_db: c.gain_db,
                    eq_low_db: c.eq_low_db,
                    eq_mid_db: c.eq_mid_db,
                    eq_high_db: c.eq_high_db,
                    fader_db: c.fader_db,
                    muted: c.muted,
                    sends_db: c.sends_db,
                },
            )
        })
        .collect()
}

pub fn db_to_linear(db: f32) -> f32 {
    if !db.is_finite() || db <= -79.5 {
        0.0
    } else {
        10.0f32.powf(db / 20.0)
    }
}

pub fn pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    let l = if p > 0.0 { 1.0 - p * 0.5 } else { 1.0 };
    let r = if p < 0.0 { 1.0 + p * 0.5 } else { 1.0 };
    (l, r)
}

pub fn format_db_short(db: f32) -> String {
    if !db.is_finite() || db <= -79.5 {
        "-∞".to_string()
    } else if db >= 0.05 {
        format!("+{db:.1}")
    } else {
        format!("{db:.1}")
    }
}

pub fn format_pan_short(pan: f32) -> String {
    let pct = (pan.clamp(-1.0, 1.0) * 50.0).round() as i32;
    if pct == 0 {
        "C".to_string()
    } else if pct < 0 {
        format!("L{}", -pct)
    } else {
        format!("R{pct}")
    }
}

fn default_plugin_catalog() -> Vec<PluginCatalogEntry> {
    vec![
        PluginCatalogEntry {
            name: "FabFilter Pro-Q 3".into(),
            vendor: "FabFilter".into(),
            path: r"C:\Program Files\Common Files\VST3\FabFilter Pro-Q 3.vst3".into(),
            format: PluginFormatKind::Vst3,
            latency_ms_tenths: 8,
        },
        PluginCatalogEntry {
            name: "FabFilter Pro-C 2".into(),
            vendor: "FabFilter".into(),
            path: r"C:\Program Files\Common Files\VST3\FabFilter Pro-C 2.vst3".into(),
            format: PluginFormatKind::Vst3,
            latency_ms_tenths: 11,
        },
        PluginCatalogEntry {
            name: "FabFilter Pro-L 2".into(),
            vendor: "FabFilter".into(),
            path: r"C:\Program Files\Common Files\VST3\FabFilter Pro-L 2.vst3".into(),
            format: PluginFormatKind::Vst3,
            latency_ms_tenths: 15,
        },
        PluginCatalogEntry {
            name: "SSL Native Bus Compressor 2".into(),
            vendor: "Solid State Logic".into(),
            path: r"C:\Program Files\Common Files\VST3\SSL Native Bus Compressor 2.vst3".into(),
            format: PluginFormatKind::Vst3,
            latency_ms_tenths: 5,
        },
        PluginCatalogEntry {
            name: "TDR Nova (Voice/EQ)".into(),
            vendor: "Tokyo Dawn Labs".into(),
            path: r"C:\Program Files\Common Files\CLAP\TDR Nova.clap".into(),
            format: PluginFormatKind::Clap,
            latency_ms_tenths: 4,
        },
        PluginCatalogEntry {
            name: "LSP Compressor (Calls)".into(),
            vendor: "LSP Plugins".into(),
            path: r"C:\Program Files\Common Files\CLAP\lsp-plugins.clap".into(),
            format: PluginFormatKind::Clap,
            latency_ms_tenths: 2,
        },
    ]
}

/// Scans a directory up to depth 2 for `.vst3` plugin files/bundles.
pub fn scan_windows_vst3_bundles(root: &Path) -> Vec<PluginCatalogEntry> {
    scan_windows_bundles_with_ext(root, "vst3", PluginFormatKind::Vst3)
}

pub fn scan_windows_bundles_with_ext(
    root: &Path,
    target_ext: &str,
    format: PluginFormatKind,
) -> Vec<PluginCatalogEntry> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case(target_ext) {
                out.push(catalog_entry_from_path(&p, format));
                continue;
            }
        }
        if p.is_dir() {
            if let Ok(sub) = std::fs::read_dir(&p) {
                for s in sub.flatten() {
                    let sp = s.path();
                    if sp
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case(target_ext))
                    {
                        out.push(catalog_entry_from_path(&sp, format));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn catalog_entry_from_path(path: &PathBuf, format: PluginFormatKind) -> PluginCatalogEntry {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Plugin")
        .to_string();
    let vendor = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .filter(|s| !s.eq_ignore_ascii_case("VST3") && !s.eq_ignore_ascii_case("CLAP"))
        .unwrap_or(format.tag())
        .to_string();
    PluginCatalogEntry {
        name: stem,
        vendor,
        path: path.to_string_lossy().into_owned(),
        format,
        latency_ms_tenths: if format == PluginFormatKind::Clap { 4 } else { 10 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::TelemetryStore;

    #[test]
    fn starter_console_layout_and_expandability() {
        let mut mix = ConsoleMixState::default();
        assert_eq!(mix.channels.len(), 5);
        assert_eq!(mix.buses.len(), 2);
        assert_eq!(
            mix.channels[0].source,
            ChannelSource::DecksDeck { instance: 0, deck: 0 }
        );
        assert_eq!(
            mix.channels[1].source,
            ChannelSource::DecksDeck { instance: 0, deck: 1 }
        );
        assert_eq!(
            mix.channels[2].source,
            ChannelSource::DecksMainMix { instance: 1 }
        );
        assert_eq!(mix.channels[0].target, ChannelTarget::Bus(0));
        assert_eq!(mix.channels[1].target, ChannelTarget::Bus(0));
        assert!(mix.double_sum_conflict_instances().is_empty());
        assert_eq!(mix.pa_master.title, "PA Main");
        assert_eq!(mix.stream_master.title, "Stream Out");

        let idx = mix
            .add_channel(ChannelSource::DecksDeck { instance: 0, deck: 2 })
            .unwrap();
        assert_eq!(idx, 5);
        assert_eq!(mix.channels[5].name, "6 · DECKS #1 C");
        assert!(mix.remove_channel(5));
        assert_eq!(mix.channels.len(), 5);

        // Adding raw DECKS #1 Main Mix while #1 Deck A/B are live triggers per-instance Double-Sum Guard
        let ov_idx = mix
            .add_channel(ChannelSource::DecksMainMix { instance: 0 })
            .unwrap();
        assert_eq!(mix.double_sum_conflict_instances(), vec![0]);
        mix.channels[ov_idx].muted = true;
        assert!(mix.double_sum_conflict_instances().is_empty());
    }

    #[test]
    fn snapshots_store_and_recall_channel_levels() {
        let mut mix = ConsoleMixState::default();
        mix.channels[0].fader_db = -6.0;
        mix.channels[0].muted = true;
        mix.store_snapshot(0);

        mix.channels[0].fader_db = 0.0;
        mix.channels[0].muted = false;
        mix.recall_snapshot(0);

        assert!((mix.channels[0].fader_db - (-6.0)).abs() < 0.01);
        assert!(mix.channels[0].muted);
        assert_eq!(mix.active_snapshot, 0);
    }

    #[test]
    fn telemetry_sync_respects_mute_and_solo() {
        let mut mix = ConsoleMixState::default();
        let store = TelemetryStore::with_paths(
            PathBuf::from("nonexistent.json"),
            PathBuf::from("nonexistent_dumps"),
            true,
        );
        let snap = store.snapshot.unwrap();
        let mut audio = ConsoleAudioEngine::default();
        audio.populate_demo_state();
        let cal = FohCalibrationEngine::default();

        mix.channels[0].muted = false;
        mix.channels[4].muted = true;
        mix.sync_from_telemetry(&snap, &audio, &cal, false);
        assert!(mix.channels[0].meter_l > 0.0);
        assert_eq!(mix.channels[4].meter_l, 0.0);

        // Solo ch 2 silences ch 1
        mix.channels[1].soloed = true;
        mix.sync_from_telemetry(&snap, &audio, &cal, false);
        assert_eq!(mix.channels[0].meter_l, 0.0);
        assert!(mix.channels[1].meter_l > 0.0);
        mix.clear_all_solos();
        assert!(!mix.any_solo_active());
    }

    #[test]
    fn vst3_scanner_discovers_bundles_in_temp_dir() {
        let dir = std::env::temp_dir().join(format!("combine-vst3-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("FabFilter")).unwrap();
        std::fs::create_dir_all(dir.join("FabFilter").join("TestEq.vst3")).unwrap();

        let found = scan_windows_vst3_bundles(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "TestEq");
        assert_eq!(found[0].vendor, "FabFilter");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clap_scanner_and_presets_cover_system_bt_vmic_zones_and_qr() {
        let dir = std::env::temp_dir().join(format!("combine-clap-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("TDR")).unwrap();
        std::fs::write(dir.join("TDR").join("Nova.clap"), b"clap").unwrap();

        let found = scan_windows_bundles_with_ext(&dir, "clap", PluginFormatKind::Clap);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].format, PluginFormatKind::Clap);
        assert_eq!(found[0].name, "Nova");
        let _ = std::fs::remove_dir_all(&dir);

        let mut mix = ConsoleMixState::default();
        mix.apply_preset(ConsolePresetMode::SystemEqAndStream);
        assert_eq!(mix.channels[0].source, ChannelSource::SystemLoopback);
        assert_eq!(mix.buses[0].bus_output, BusOutputTarget::BluetoothSpeaker);
        assert!((mix.buses[0].bus_delay_ms - 145.0).abs() < 0.01);
        assert_eq!(mix.buses[1].bus_output, BusOutputTarget::VirtualMicCable);

        mix.apply_preset(ConsolePresetMode::BarMultiZone);
        assert_eq!(mix.buses[1].bus_output, BusOutputTarget::LanZoneTx);

        mix.apply_preset(ConsolePresetMode::ChurchLivePaQr);
        assert_eq!(mix.buses[1].bus_output, BusOutputTarget::QrWebStream);
        assert_eq!(mix.buses[0].xover_mode, CrossoverBandMode::MidHighTops);
    }

    #[test]
    fn forage_synth_process_loopback_source_is_selectable_and_routable() {
        let src = ChannelSource::ProcessLoopback(AppAudioKind::ForageSynth);
        assert_eq!(src.label(), "App · Combine:Forage");
        assert!(ChannelSource::common_input_options().contains(&src));

        let mut mix = ConsoleMixState::default();
        let idx = mix.add_channel(src).expect("should add ForageSynth strip");
        assert_eq!(mix.channels[idx].short_type, "APP");
        assert_eq!(mix.channels[idx].source, src);
        assert!(mix.channels[idx].name.contains("Combine:Forage"));
    }
}
