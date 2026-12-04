//! Watch-only Combine Console contract types (Stage 2).
//!
//! The Console is a second-process client that only observes engine state
//! (`Scope::Observe`); it never mutates audio state.

use crate::DeckId;

/// Access scope for local doors (named pipe / localhost).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Observe,
    Control,
    Admin,
}

/// Real-time audio callback overload meter.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OverloadMeter {
    /// True when the audio callback exceeded its block budget.
    pub overloaded: bool,
    /// Cumulative count of overloads since engine start.
    pub overload_count: u64,
    /// Ratio of callback work time to block duration (0.0..=1.0+).
    pub busy_ratio: f32,
}

/// Read-only summary of a single deck for the Console strip.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConsoleDeckState {
    pub playing: bool,
    pub bpm: f32,
    pub level_peak: f32,
    pub cue_active: bool,
}

/// Watch-only snapshot delivered to the Combine Console process.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConsoleSnapshot {
    pub epoch: u32,
    pub master_bpm: f32,
    pub gig_mode: bool,
    pub overload: OverloadMeter,
    pub decks: [ConsoleDeckState; 4],
}

impl ConsoleSnapshot {
    #[inline]
    pub const fn deck(&self, id: DeckId) -> &ConsoleDeckState {
        &self.decks[id.index()]
    }
}
