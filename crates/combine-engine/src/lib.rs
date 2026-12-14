//! Combine Engine: pure DSP, clock, timeline, mixer, decks, and effects.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)` in product code.

pub mod audiolink;
pub mod autogrid;
pub mod clean_dsp;
pub mod cmd_ring;
pub mod deck_dsp;
pub mod dsp_pick;
pub mod flight_recorder;
pub mod graph;
pub mod isolator;
pub mod link_clock;
pub mod master_bus;
pub mod mixer;
pub mod orig_dsp;
pub mod pattern_deck;
pub mod stems;
pub mod trellis;
pub mod truepeak;

pub use combine_api::API_VERSION;
