//! Combine IO: sound cards (cpal/ASIO), audio supervisor, thread priority, and stem child process.
//!
//! Boundary rule: zero `egui` or `eframe`.

pub mod decks_audio_tap;
pub mod door_io;
pub mod msgpack;
pub mod photon_ipc;
pub mod plugin_host;
pub mod stems_runtime;
pub mod testtone;

pub use combine_engine::API_VERSION;
