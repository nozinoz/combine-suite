//! Combine Engine: pure DSP, clock, timeline, mixer, decks, and effects.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)` in product code.

pub mod audiolink;
pub mod autogrid;
pub mod channel_strip;
pub mod clean_dsp;
pub mod cmd_ring;
pub mod console_protocols;
pub mod deck_dsp;
pub mod dlive_midi;
pub mod dsp_pick;
pub mod flight_recorder;
pub mod graph;
pub mod isolator;
pub mod link_clock;
pub mod master_bus;
pub mod mastering;
pub mod mixer;
pub mod multitrack_ring;
pub mod orig_dsp;
pub mod pattern_deck;
pub mod show_automation;
pub mod stems;
pub mod timecode;
pub mod trellis;
pub mod truepeak;

pub use combine_api::API_VERSION;
