//! Trellis controller cue & beat-tick automation sequence document model.
//!
//! Backed directly by `combine_api::trellis` and `combine_engine::trellis`
//! so sequences stay deterministic in `BeatTick` (1/960 beat) without drift.

use combine_api::trellis::{BeatTick, EventShape, TrellisElement, TrellisEvent, TrellisMode};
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
}
