//! Trellis (controller cues) audio-thread evaluator and hand-takeover state (Stage 3).

use combine_api::trellis::{BeatTick, EventShape, TrellisEvent, TrellisMode};

/// Evaluates a sorted slice of `TrellisEvent`s at a given `BeatTick` without allocation.
///
/// Returns `None` if `events` is empty or `tick` is before the first event.
pub fn evaluate_lane(events: &[TrellisEvent], tick: BeatTick) -> Option<f32> {
    if events.is_empty() || tick < events[0].tick {
        return None;
    }

    // Find the last event at or before `tick`.
    let idx = events.partition_point(|e| e.tick <= tick).saturating_sub(1);
    let current = events[idx];

    match current.shape {
        EventShape::Step => Some(current.value),
        EventShape::Linear => {
            if let Some(next) = events.get(idx + 1) {
                let span = next.tick.0 - current.tick.0;
                if span <= 0 {
                    return Some(current.value);
                }
                let t = (tick.0 - current.tick.0) as f32 / span as f32;
                Some(current.value + (next.value - current.value) * t)
            } else {
                Some(current.value)
            }
        }
    }
}

/// Tracks hand takeover and automatic 1-bar idle return for a single Trellis lane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrellisTakeover {
    pub mode: TrellisMode,
    pub hand_active: bool,
    pub hand_value: f32,
    pub last_hand_tick: BeatTick,
}

impl Default for TrellisTakeover {
    fn default() -> Self {
        Self {
            mode: TrellisMode::Overlay,
            hand_active: false,
            hand_value: 0.5,
            last_hand_tick: BeatTick(0),
        }
    }
}

impl TrellisTakeover {
    /// Called when a human moves the control.
    pub fn on_hand_move(&mut self, tick: BeatTick, value: f32) {
        self.hand_active = true;
        self.hand_value = value;
        self.last_hand_tick = tick;
    }

    /// Resolve the active value at `tick`, returning to overlay after 1 bar of hand stillness.
    pub fn resolve(&mut self, tick: BeatTick, overlay_value: Option<f32>) -> Option<f32> {
        if self.mode == TrellisMode::Clean {
            return None;
        }
        if self.hand_active {
            if tick.0 - self.last_hand_tick.0 >= BeatTick::TICKS_PER_BAR {
                self.hand_active = false;
            } else {
                return Some(self.hand_value);
            }
        }
        overlay_value
    }
}

/// A multi-lane Trellis automation deck (up to 4 decks, 5 core lanes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TrellisDeck {
    pub filter: TrellisTakeover,
    pub fx_amount: TrellisTakeover,
    pub fx_on_off: TrellisTakeover,
}

/// Multi-deck Trellis scene holding 4 decks and a named preset kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrellisPreset {
    FilterSweep,
    EchoBuild,
    StemDrop,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TrellisScene {
    pub decks: [TrellisDeck; 4],
}

impl TrellisScene {
    pub fn apply_preset(&mut self, deck_idx: usize, preset: TrellisPreset, tick: BeatTick) {
        if let Some(d) = self.decks.get_mut(deck_idx) {
            match preset {
                TrellisPreset::FilterSweep => d.filter.on_hand_move(tick, 0.25),
                TrellisPreset::EchoBuild => d.fx_amount.on_hand_move(tick, 0.75),
                TrellisPreset::StemDrop => d.fx_on_off.on_hand_move(tick, 1.0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_and_step_evaluation() {
        let events = [
            TrellisEvent {
                tick: BeatTick(0),
                audio_frame_anchor: 0,
                value: 0.0,
                shape: EventShape::Linear,
            },
            TrellisEvent {
                tick: BeatTick(960),
                audio_frame_anchor: 22050,
                value: 1.0,
                shape: EventShape::Step,
            },
        ];

        assert_eq!(evaluate_lane(&events, BeatTick(0)), Some(0.0));
        assert!((evaluate_lane(&events, BeatTick(480)).unwrap() - 0.5).abs() < 1e-6);
        assert_eq!(evaluate_lane(&events, BeatTick(960)), Some(1.0));
        assert_eq!(evaluate_lane(&events, BeatTick(1920)), Some(1.0));
    }

    #[test]
    fn hand_takeover_returns_after_one_bar() {
        let mut t = TrellisTakeover::default();
        t.on_hand_move(BeatTick(100), 0.25);
        assert_eq!(t.resolve(BeatTick(500), Some(0.8)), Some(0.25));
        assert!(t.hand_active);

        // After 1 bar (3840 ticks), control returns to overlay.
        assert_eq!(
            t.resolve(BeatTick(100 + BeatTick::TICKS_PER_BAR), Some(0.8)),
            Some(0.8)
        );
        assert!(!t.hand_active);
    }
}
