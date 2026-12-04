//! Combine Engine: pure DSP, clock, timeline, mixer, decks, and effects.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)` in product code.

pub mod audiolink;
pub mod autogrid;
pub mod clean_dsp;
pub mod cmd_ring;
pub mod dsp_pick;
pub mod flight_recorder;
pub mod isolator;
pub mod mixer;
pub mod orig_dsp;
pub mod trellis;
pub mod truepeak;

pub use combine_api::API_VERSION;
