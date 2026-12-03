//! Combine Engine: pure DSP, clock, timeline, mixer, decks, and effects.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)` in product code.

pub mod truepeak;

pub use combine_api::API_VERSION;
