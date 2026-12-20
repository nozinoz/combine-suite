//! Trellis controller cue & beat-tick automation sequence document model.
//!
//! Backed directly by `combine_api::trellis` and `combine_engine::trellis`
//! so sequences stay deterministic in `BeatTick` (1/960 beat) without drift.

use combine_api::trellis::{BeatTick, EventShape, TrellisElement, TrellisEvent, TrellisMode};
use combine_api::{ControllerCommand, DeckId};
use combine_engine::trellis::{evaluate_lane, TrellisPreset, TrellisScene, TrellisTakeover};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Step,
    Linear,
}

impl From<ShapeKind> for EventShape {
    fn from(s: ShapeKind) -> Self {
        match s {
            ShapeKind::Step => EventShape::Step,
            ShapeKind::Linear => EventShape::Linear,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SequencePoint {
    pub tick: i64,
    pub audio_frame_anchor: u64,
    pub value: f32,
    pub shape: ShapeKind,
}

impl SequencePoint {
    pub fn to_engine_event(&self) -> TrellisEvent {
        TrellisEvent {
            tick: BeatTick(self.tick),
            audio_frame_anchor: self.audio_frame_anchor,
            value: self.value.clamp(0.0, 1.0),
            shape: self.shape.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementKind {
    Filter,
    EffectAmount,
    EffectOnOff,
    StemMute(u8),
}

impl ElementKind {
    pub fn label(self) -> String {
        match self {
            Self::Filter => "Filter".into(),
            Self::EffectAmount => "FX Amount".into(),
            Self::EffectOnOff => "FX On/Off".into(),
            Self::StemMute(0) => "Drums".into(),
            Self::StemMute(1) => "Bass".into(),
            Self::StemMute(2) => "Vocals".into(),
            Self::StemMute(3) => "Other".into(),
            Self::StemMute(i) => format!("Stem {}", i + 1),
        }
    }

    /// Returns `(top, mid, bottom, unit)` axis labels for plotting this lane.
    pub fn y_axis_labels(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Filter => ("100%", "50%", "0%", "Hz %"),
            Self::EffectAmount => ("100%", "50%", "0%", "Wet %"),
            Self::EffectOnOff | Self::StemMute(_) => ("ON", "—", "OFF", "State"),
        }
    }

    /// Formats a normalized lane value with explicit units.
    pub fn format_value(self, value: f32) -> String {
        match self {
            Self::Filter | Self::EffectAmount => format!("{:.0}%", (value * 100.0).clamp(0.0, 100.0)),
            Self::EffectOnOff | Self::StemMute(_) => {
                if value >= 0.5 {
                    "ON".into()
                } else {
                    "OFF".into()
                }
            }
        }
    }

    pub fn default_shape(self) -> ShapeKind {
        match self {
            Self::Filter | Self::EffectAmount => ShapeKind::Linear,
            Self::EffectOnOff | Self::StemMute(_) => ShapeKind::Step,
        }
    }

    pub fn to_api(self) -> TrellisElement {
        match self {
            Self::Filter => TrellisElement::Filter,
            Self::EffectAmount => TrellisElement::EffectAmount,
            Self::EffectOnOff => TrellisElement::EffectOnOff,
            Self::StemMute(s) => TrellisElement::StemMute(s),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrellisLaneDoc {
    pub id: usize,
    pub deck: u8,
    pub element: ElementKind,
    pub mode: String,
    pub events: Vec<SequencePoint>,
}

impl TrellisLaneDoc {
    pub fn sort_points(&mut self) {
        self.events.sort_by_key(|p| p.tick);
    }

    pub fn evaluate_at(&self, tick: BeatTick) -> Option<f32> {
        if self.mode.eq_ignore_ascii_case("clean") {
            return None;
        }
        let engine_events: Vec<TrellisEvent> =
            self.events.iter().map(SequencePoint::to_engine_event).collect();
        evaluate_lane(&engine_events, tick)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrellisProject {
    pub name: String,
    pub bpm: f64,
    pub bars: u32,
    pub lanes: Vec<TrellisLaneDoc>,
}

impl TrellisProject {
    pub fn empty() -> Self {
        Self {
            name: "Untitled Sequence".into(),
            bpm: 124.0,
            bars: 4,
            lanes: Vec::new(),
        }
    }

    pub fn blank_template() -> Self {
        Self {
            name: "New Sequence".into(),
            bpm: 124.0,
            bars: 4,
            lanes: vec![
                TrellisLaneDoc {
                    id: 1,
                    deck: 0,
                    element: ElementKind::Filter,
                    mode: "overlay".into(),
                    events: Vec::new(),
                },
                TrellisLaneDoc {
                    id: 2,
                    deck: 0,
                    element: ElementKind::EffectAmount,
                    mode: "overlay".into(),
                    events: Vec::new(),
                },
                TrellisLaneDoc {
                    id: 3,
                    deck: 1,
                    element: ElementKind::StemMute(0),
                    mode: "overlay".into(),
                    events: Vec::new(),
                },
            ],
        }
    }

    #[allow(dead_code)]
    pub fn demo() -> Self {
        let b = BeatTick::TICKS_PER_BEAT;
        Self {
            name: "Club Opener Automation Overlay".into(),
            bpm: 124.0,
            bars: 8,
            lanes: vec![
                TrellisLaneDoc {
                    id: 1,
                    deck: 0,
                    element: ElementKind::Filter,
                    mode: "overlay".into(),
                    events: vec![
                        SequencePoint { tick: 0, audio_frame_anchor: 0, value: 0.5, shape: ShapeKind::Linear },
                        SequencePoint { tick: b * 4, audio_frame_anchor: 92903, value: 0.22, shape: ShapeKind::Linear },
                        SequencePoint { tick: b * 8, audio_frame_anchor: 185806, value: 0.5, shape: ShapeKind::Step },
                        SequencePoint { tick: b * 12, audio_frame_anchor: 278709, value: 0.80, shape: ShapeKind::Linear },
                        SequencePoint { tick: b * 16, audio_frame_anchor: 371612, value: 0.5, shape: ShapeKind::Step },
                    ],
                },
                TrellisLaneDoc {
                    id: 2,
                    deck: 0,
                    element: ElementKind::EffectAmount,
                    mode: "overlay".into(),
                    events: vec![
                        SequencePoint { tick: 0, audio_frame_anchor: 0, value: 0.0, shape: ShapeKind::Step },
                        SequencePoint { tick: b * 6, audio_frame_anchor: 139354, value: 0.72, shape: ShapeKind::Linear },
                        SequencePoint { tick: b * 8, audio_frame_anchor: 185806, value: 0.0, shape: ShapeKind::Step },
                    ],
                },
                TrellisLaneDoc {
                    id: 3,
                    deck: 1,
                    element: ElementKind::StemMute(0),
                    mode: "overlay".into(),
                    events: vec![
                        SequencePoint { tick: b * 4, audio_frame_anchor: 92903, value: 1.0, shape: ShapeKind::Step },
                        SequencePoint { tick: b * 8, audio_frame_anchor: 185806, value: 0.0, shape: ShapeKind::Step },
                    ],
                },
            ],
        }
    }

    pub fn apply_preset(&mut self, deck: u8, preset: TrellisPreset, tick: BeatTick) {
        let mut scene = TrellisScene::default();
        scene.apply_preset(deck as usize, preset, tick);
        let (target, val) = match preset {
            TrellisPreset::FilterSweep => (ElementKind::Filter, 0.25),
            TrellisPreset::EchoBuild => (ElementKind::EffectAmount, 0.75),
            TrellisPreset::StemDrop => (ElementKind::EffectOnOff, 1.0),
        };
        if let Some(lane) = self
            .lanes
            .iter_mut()
            .find(|l| l.deck == deck && l.element == target)
        {
            lane.events.push(SequencePoint {
                tick: tick.0,
                audio_frame_anchor: ((tick.0 as f64 / BeatTick::TICKS_PER_BEAT as f64)
                    * (60.0 / self.bpm.max(1.0))
                    * 48_000.0) as u64,
                value: val,
                shape: ShapeKind::Linear,
            });
            lane.sort_points();
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize error: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        serde_json::from_str(raw).map_err(|e| format!("Parse error: {e}"))
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        let s = self.to_json_pretty()?;
        std::fs::write(path, s).map_err(|e| format!("Write failed: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("Read failed: {e}"))?;
        Self::from_json(&raw)
    }
}

/// Simulates a physical controller hand takeover over the automation lane.
pub fn simulate_hand_takeover(
    lane: &TrellisLaneDoc,
    hand_tick: BeatTick,
    hand_value: f32,
    probe_tick: BeatTick,
) -> Option<f32> {
    let mut t = TrellisTakeover {
        mode: if lane.mode.eq_ignore_ascii_case("clean") {
            TrellisMode::Clean
        } else {
            TrellisMode::Overlay
        },
        ..Default::default()
    };
    t.on_hand_move(hand_tick, hand_value);
    let overlay = lane.evaluate_at(probe_tick);
    t.resolve(probe_tick, overlay)
}

/// Command captured in a Performance Capture (`PerfCapture`) session script.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PerfCaptureCommand {
    PlayToggle,
    Cue { active: bool },
    Fader { value: f32 },
    Filter { value: f32 },
}

impl PerfCaptureCommand {
    pub fn label(self) -> String {
        match self {
            Self::PlayToggle => "PlayToggle".into(),
            Self::Cue { active } => format!("Cue({})", if active { "ON" } else { "OFF" }),
            Self::Fader { value } => format!("Fader({value:.2})"),
            Self::Filter { value } => format!("Filter({value:.2})"),
        }
    }

    /// Maps play/cue/fader commands to the shared `combine_api::ControllerCommand` for decks A..D.
    pub fn to_controller_command(self, deck: u8) -> Option<ControllerCommand> {
        let deck_id = DeckId::from_index(deck as usize)?;
        match self {
            Self::PlayToggle => Some(ControllerCommand::PlayToggle(deck_id)),
            Self::Cue { active } => Some(ControllerCommand::Cue(deck_id, active)),
            Self::Fader { value } => Some(ControllerCommand::ChannelFader(deck_id, value)),
            Self::Filter { .. } => None,
        }
    }
}

/// Single timestamped event in a `PerfCaptureScript` timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfCaptureEvent {
    pub id: u64,
    pub tick: i64,
    pub deck: u8,
    pub command: PerfCaptureCommand,
    pub punch_in: bool,
    pub note: String,
}

/// Performance Capture (`PerfCapture`) JSON session script of play/cue/fader/filter commands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfCaptureScript {
    pub schema: String,
    pub session_name: String,
    pub bpm: f64,
    pub bars: u32,
    pub events: Vec<PerfCaptureEvent>,
}

impl PerfCaptureScript {
    pub fn empty() -> Self {
        Self {
            schema: "combine.perfcapture.v1".into(),
            session_name: "Untitled PerfCapture".into(),
            bpm: 124.0,
            bars: 4,
            events: Vec::new(),
        }
    }

    #[allow(dead_code)]
    pub fn demo() -> Self {
        let b = BeatTick::TICKS_PER_BEAT;
        Self {
            schema: "combine.perfcapture.v1".into(),
            session_name: "Club Opener PerfCapture".into(),
            bpm: 124.0,
            bars: 8,
            events: vec![
                PerfCaptureEvent {
                    id: 1,
                    tick: 0,
                    deck: 0,
                    command: PerfCaptureCommand::PlayToggle,
                    punch_in: false,
                    note: "Deck A drop-in".into(),
                },
                PerfCaptureEvent {
                    id: 2,
                    tick: b * 2,
                    deck: 0,
                    command: PerfCaptureCommand::Filter { value: 0.32 },
                    punch_in: false,
                    note: "LP sweep".into(),
                },
                PerfCaptureEvent {
                    id: 3,
                    tick: b * 4,
                    deck: 1,
                    command: PerfCaptureCommand::Cue { active: true },
                    punch_in: false,
                    note: "Deck B cue check".into(),
                },
                PerfCaptureEvent {
                    id: 4,
                    tick: b * 6,
                    deck: 1,
                    command: PerfCaptureCommand::Fader { value: 0.85 },
                    punch_in: true,
                    note: "Punch-in blend".into(),
                },
                PerfCaptureEvent {
                    id: 5,
                    tick: b * 8,
                    deck: 0,
                    command: PerfCaptureCommand::Filter { value: 0.50 },
                    punch_in: false,
                    note: "Reset filter".into(),
                },
            ],
        }
    }

    pub fn sort_events(&mut self) {
        self.events.sort_by_key(|e| (e.tick, e.id));
    }

    fn next_id(&self) -> u64 {
        self.events.iter().map(|e| e.id).max().unwrap_or(0) + 1
    }

    /// Punch-in edit: replaces existing events on `deck` inside `[start_tick, end_tick]`
    /// with new `punch_in = true` events, keeping other decks and out-of-range events intact.
    pub fn punch_in_replace(
        &mut self,
        deck: u8,
        start_tick: i64,
        end_tick: i64,
        replacements: Vec<(i64, PerfCaptureCommand, String)>,
    ) -> usize {
        let lo = start_tick.min(end_tick);
        let hi = start_tick.max(end_tick);
        let before = self.events.len();
        self.events
            .retain(|e| e.deck != deck || e.tick < lo || e.tick > hi);
        let removed = before - self.events.len();

        let mut next_id = self.next_id();
        for (tick, command, note) in replacements {
            self.events.push(PerfCaptureEvent {
                id: next_id,
                tick: tick.clamp(lo, hi),
                deck,
                command,
                punch_in: true,
                note,
            });
            next_id += 1;
        }
        self.sort_events();
        removed
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize PerfCapture error: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        serde_json::from_str(raw).map_err(|e| format!("Parse PerfCapture error: {e}"))
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        let s = self.to_json_pretty()?;
        std::fs::write(path, s).map_err(|e| format!("Write PerfCapture failed: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("Read PerfCapture failed: {e}"))?;
        Self::from_json(&raw)
    }
}

pub const TRELLIS_BANK_SCHEMA: &str = "combine.trellis.bank.v1";
pub const CONSOLE_CURVES_SCHEMA: &str = "combine.console.curves.v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrellisBank {
    pub schema: String,
    pub bank_name: String,
    pub projects: Vec<TrellisProject>,
}

impl TrellisBank {
    #[allow(dead_code)]
    pub fn demo() -> Self {
        let mut alt = TrellisProject::demo();
        alt.name = "Peak Hour Build Bank".into();
        alt.bpm = 128.0;
        Self {
            schema: TRELLIS_BANK_SCHEMA.into(),
            bank_name: "Combine Stage Bank".into(),
            projects: vec![TrellisProject::demo(), alt],
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize TrellisBank failed: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let bank: Self =
            serde_json::from_str(raw).map_err(|e| format!("Parse TrellisBank failed: {e}"))?;
        if bank.schema != TRELLIS_BANK_SCHEMA {
            return Err(format!("Unsupported Trellis bank schema: {}", bank.schema));
        }
        Ok(bank)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        let s = self.to_json_pretty()?;
        std::fs::write(path, s).map_err(|e| format!("Write TrellisBank failed: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw =
            std::fs::read_to_string(path).map_err(|e| format!("Read TrellisBank failed: {e}"))?;
        Self::from_json(&raw)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleCurvePoint {
    pub frame: u64,
    pub value: f32,
    pub curve: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleCurveLane {
    pub id: u32,
    pub name: String,
    pub deck: u8,
    pub target_kind: String,
    pub breakpoints: Vec<ConsoleCurvePoint>,
}

/// Portable Console Show Control curve bundle (`combine.console.curves.v1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShowControlCurveExport {
    pub schema: String,
    pub show_name: String,
    pub fps: f64,
    pub bpm: f64,
    pub lanes: Vec<ConsoleCurveLane>,
}

impl ShowControlCurveExport {
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|e| format!("Serialize Console curves failed: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(raw)
            .map_err(|e| format!("Parse Console curves failed: {e}"))?;
        if parsed.schema != CONSOLE_CURVES_SCHEMA {
            return Err(format!("Unsupported Console curve schema: {}", parsed.schema));
        }
        Ok(parsed)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        let s = self.to_json_pretty()?;
        std::fs::write(path, s).map_err(|e| format!("Write Console curves failed: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Read Console curves failed: {e}"))?;
        Self::from_json(&raw)
    }
}

impl TrellisProject {
    /// Exports Trellis automation lanes into a `combine.perfcapture.v1` script.
    pub fn to_perfcapture(&self) -> PerfCaptureScript {
        let mut events = Vec::new();
        let mut next_id = 1u64;
        for lane in &self.lanes {
            if lane.mode.eq_ignore_ascii_case("clean") {
                continue;
            }
            for pt in &lane.events {
                let cmd = match lane.element {
                    ElementKind::Filter => PerfCaptureCommand::Filter { value: pt.value },
                    ElementKind::EffectAmount => PerfCaptureCommand::Fader { value: pt.value },
                    ElementKind::EffectOnOff | ElementKind::StemMute(_) => PerfCaptureCommand::Cue {
                        active: pt.value >= 0.5,
                    },
                };
                events.push(PerfCaptureEvent {
                    id: next_id,
                    tick: pt.tick,
                    deck: lane.deck,
                    command: cmd,
                    punch_in: false,
                    note: format!("Trellis {} lane {}", lane.element.label(), lane.id),
                });
                next_id += 1;
            }
        }
        let mut script = PerfCaptureScript {
            schema: "combine.perfcapture.v1".into(),
            session_name: self.name.clone(),
            bpm: self.bpm,
            bars: self.bars,
            events,
        };
        script.sort_events();
        script
    }

    /// Reconstructs a `TrellisProject` from a `PerfCaptureScript`.
    #[allow(dead_code)]
    pub fn from_perfcapture(script: &PerfCaptureScript) -> Self {
        let mut lanes: Vec<TrellisLaneDoc> = Vec::new();
        let mut next_lane_id = 1usize;
        for ev in &script.events {
            let (element, value) = match ev.command {
                PerfCaptureCommand::Filter { value } => (ElementKind::Filter, value.clamp(0.0, 1.0)),
                PerfCaptureCommand::Fader { value } => {
                    (ElementKind::EffectAmount, value.clamp(0.0, 1.0))
                }
                PerfCaptureCommand::Cue { active } => {
                    (ElementKind::EffectOnOff, if active { 1.0 } else { 0.0 })
                }
                PerfCaptureCommand::PlayToggle => (ElementKind::EffectOnOff, 1.0),
            };
            let pos = if let Some(idx) = lanes
                .iter()
                .position(|l| l.deck == ev.deck && l.element == element)
            {
                idx
            } else {
                lanes.push(TrellisLaneDoc {
                    id: next_lane_id,
                    deck: ev.deck,
                    element,
                    mode: "overlay".into(),
                    events: Vec::new(),
                });
                next_lane_id += 1;
                lanes.len() - 1
            };
            let frame_anchor = ((ev.tick.max(0) as f64 / BeatTick::TICKS_PER_BEAT as f64)
                * (60.0 / script.bpm.max(1.0))
                * 48_000.0)
                .round() as u64;
            lanes[pos].events.push(SequencePoint {
                tick: ev.tick,
                audio_frame_anchor: frame_anchor,
                value,
                shape: match element {
                    ElementKind::Filter | ElementKind::EffectAmount => ShapeKind::Linear,
                    _ => ShapeKind::Step,
                },
            });
        }
        for lane in &mut lanes {
            lane.sort_points();
        }
        Self {
            name: script.session_name.clone(),
            bpm: script.bpm,
            bars: script.bars,
            lanes,
        }
    }

    /// Exports Trellis BeatTick lanes as frame-accurate Console Show Control automation curves.
    pub fn to_console_curves(&self, fps: f64) -> ShowControlCurveExport {
        let safe_fps = fps.max(1.0);
        let safe_bpm = self.bpm.max(20.0);
        let lanes = self
            .lanes
            .iter()
            .map(|lane| {
                let target_kind = match lane.element {
                    ElementKind::Filter => "hpf_freq",
                    ElementKind::EffectAmount => "send_level",
                    ElementKind::EffectOnOff => "fader",
                    ElementKind::StemMute(_) => "fader",
                }
                .to_string();
                let breakpoints = lane
                    .events
                    .iter()
                    .map(|pt| {
                        let beats = pt.tick.max(0) as f64 / BeatTick::TICKS_PER_BEAT as f64;
                        let secs = beats * (60.0 / safe_bpm);
                        let frame = (secs * safe_fps).round() as u64;
                        ConsoleCurvePoint {
                            frame,
                            value: pt.value,
                            curve: match pt.shape {
                                ShapeKind::Linear => "linear".into(),
                                ShapeKind::Step => "step".into(),
                            },
                        }
                    })
                    .collect();
                ConsoleCurveLane {
                    id: lane.id as u32,
                    name: format!("Deck {} · {}", (b'A' + lane.deck) as char, lane.element.label()),
                    deck: lane.deck,
                    target_kind,
                    breakpoints,
                }
            })
            .collect();
        ShowControlCurveExport {
            schema: CONSOLE_CURVES_SCHEMA.into(),
            show_name: self.name.clone(),
            fps: safe_fps,
            bpm: safe_bpm,
            lanes,
        }
    }

    /// Imports Console Show Control automation curves back into a `BeatTick` `TrellisProject`.
    pub fn from_console_curves(curves: &ShowControlCurveExport) -> Self {
        let safe_fps = curves.fps.max(1.0);
        let safe_bpm = curves.bpm.max(20.0);
        let lanes = curves
            .lanes
            .iter()
            .map(|cl| {
                let element = match cl.target_kind.as_str() {
                    "hpf_freq" => ElementKind::Filter,
                    "send_level" => ElementKind::EffectAmount,
                    _ => ElementKind::EffectOnOff,
                };
                let mut events: Vec<SequencePoint> = cl
                    .breakpoints
                    .iter()
                    .map(|bp| {
                        let secs = bp.frame as f64 / safe_fps;
                        let beats = secs * (safe_bpm / 60.0);
                        let tick = (beats * BeatTick::TICKS_PER_BEAT as f64).round() as i64;
                        SequencePoint {
                            tick,
                            audio_frame_anchor: (secs * 48_000.0).round() as u64,
                            value: bp.value.clamp(0.0, 1.0),
                            shape: if bp.curve.eq_ignore_ascii_case("step") {
                                ShapeKind::Step
                            } else {
                                ShapeKind::Linear
                            },
                        }
                    })
                    .collect();
                events.sort_by_key(|p| p.tick);
                TrellisLaneDoc {
                    id: cl.id as usize,
                    deck: cl.deck,
                    element,
                    mode: "overlay".into(),
                    events,
                }
            })
            .collect();
        Self {
            name: curves.show_name.clone(),
            bpm: safe_bpm,
            bars: 8,
            lanes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_and_lane_evaluation_match() {
        let proj = TrellisProject::demo();
        let json = proj.to_json_pretty().unwrap();
        let parsed = TrellisProject::from_json(&json).unwrap();
        assert_eq!(parsed, proj);

        let mid = parsed.lanes[0]
            .evaluate_at(BeatTick(BeatTick::TICKS_PER_BEAT * 2))
            .unwrap();
        assert!((mid - 0.36).abs() < 1e-4, "mid={mid}");
    }

    #[test]
    fn hand_takeover_overrides_then_returns_to_overlay_after_one_bar() {
        let proj = TrellisProject::demo();
        let lane = &proj.lanes[0];
        let during = simulate_hand_takeover(lane, BeatTick(960), 0.91, BeatTick(1920)).unwrap();
        assert!((during - 0.91).abs() < 1e-5);

        let after_bar = simulate_hand_takeover(
            lane,
            BeatTick(960),
            0.91,
            BeatTick(960 + BeatTick::TICKS_PER_BAR),
        )
        .unwrap();
        let overlay = lane
            .evaluate_at(BeatTick(960 + BeatTick::TICKS_PER_BAR))
            .unwrap();
        assert!((after_bar - overlay).abs() < 1e-5);
    }

    #[test]
    fn perfcapture_json_roundtrip_and_punch_in_replace_work() {
        let mut script = PerfCaptureScript::demo();
        let b = BeatTick::TICKS_PER_BEAT;
        let json = script.to_json_pretty().unwrap();
        let parsed = PerfCaptureScript::from_json(&json).unwrap();
        assert_eq!(parsed, script);
        assert_eq!(parsed.schema, "combine.perfcapture.v1");

        let dir = std::env::temp_dir().join(format!("trellis-pc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pc_file = dir.join("perfcapture.json");
        script.save_json(&pc_file).unwrap();
        let loaded = PerfCaptureScript::load_json(&pc_file).unwrap();
        assert_eq!(loaded, script);
        let _ = std::fs::remove_dir_all(&dir);

        // Punch-in on Deck A (deck=0) between beat 1 and beat 3 should replace tick=2*b filter
        // while keeping beat 0 and beat 8 on Deck A and all Deck B events untouched.
        let removed = script.punch_in_replace(
            0,
            b,
            b * 3,
            vec![
                (b * 2, PerfCaptureCommand::Filter { value: 0.78 }, "Punch HP sweep".into()),
                (b * 3, PerfCaptureCommand::Fader { value: 0.90 }, "Punch boost".into()),
            ],
        );
        assert_eq!(removed, 1);
        assert_eq!(script.events.len(), 6);
        assert!(script.events.iter().any(|e| e.tick == b * 2 && e.punch_in));
        assert!(script.events.iter().any(|e| e.tick == 0 && !e.punch_in));
        assert!(script.events.iter().any(|e| e.deck == 1 && e.tick == b * 4));
        assert_eq!(
            PerfCaptureCommand::PlayToggle.to_controller_command(0),
            Some(ControllerCommand::PlayToggle(DeckId::A))
        );
    }

    #[test]
    fn trellis_bank_perfcapture_and_console_curves_roundtrip_cleanly() {
        let bank = TrellisBank::demo();
        let json = bank.to_json_pretty().unwrap();
        let parsed_bank = TrellisBank::from_json(&json).unwrap();
        assert_eq!(parsed_bank, bank);
        assert_eq!(parsed_bank.projects.len(), 2);

        let proj = &bank.projects[0];
        let pc = proj.to_perfcapture();
        assert_eq!(pc.schema, "combine.perfcapture.v1");
        assert!(!pc.events.is_empty());
        let from_pc = TrellisProject::from_perfcapture(&pc);
        assert_eq!(from_pc.bpm, proj.bpm);
        assert!(!from_pc.lanes.is_empty());

        let curves = proj.to_console_curves(25.0);
        assert_eq!(curves.schema, CONSOLE_CURVES_SCHEMA);
        assert_eq!(curves.lanes.len(), proj.lanes.len());
        let curve_json = curves.to_json_pretty().unwrap();
        let parsed_curves = ShowControlCurveExport::from_json(&curve_json).unwrap();
        assert_eq!(parsed_curves, curves);

        let roundtrip_proj = TrellisProject::from_console_curves(&parsed_curves);
        assert_eq!(roundtrip_proj.lanes.len(), proj.lanes.len());
        assert!(
            (roundtrip_proj.lanes[0].events[1].tick - proj.lanes[0].events[1].tick).abs() <= 40,
            "25 fps frame quantization should stay within <1 frame of BeatTick"
        );
    }
}
