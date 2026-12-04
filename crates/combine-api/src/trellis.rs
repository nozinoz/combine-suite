//! Trellis (controller cues) contract types (Stage 3).
//!
//! Positions are in `BeatTick` (1/960 of a beat) so repeated saves never drift.

/// Whole ticks of 1/960 beat, counted from the grid's first beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BeatTick(pub i64);

impl BeatTick {
    pub const TICKS_PER_BEAT: i64 = 960;
    pub const TICKS_PER_BAR: i64 = 960 * 4;

    #[inline]
    pub const fn from_beats(beats: i64) -> Self {
        Self(beats * Self::TICKS_PER_BEAT)
    }
}

/// The five supported Trellis elements (up to 10 lanes per overlay).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrellisElement {
    Filter,
    EffectAmount,
    EffectOnOff,
    EffectSetting(u8),
    StemMute(u8),
}

/// Interpolation shape between events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventShape {
    Step,
    Linear,
}

/// A single recorded controller-cue event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrellisEvent {
    pub tick: BeatTick,
    pub audio_frame_anchor: u64,
    pub value: f32,
    pub shape: EventShape,
}

/// Clean vs. Overlay playback switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TrellisMode {
    Clean,
    #[default]
    Overlay,
}
