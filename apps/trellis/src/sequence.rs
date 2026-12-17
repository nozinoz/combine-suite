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
            Self::StemMute(i) => format!("Stem Mute {}", i + 1),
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
}
