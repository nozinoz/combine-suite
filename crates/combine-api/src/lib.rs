//! Combine API: shared command envelopes, time types, IDs, scopes, and error codes.
//!
//! Boundary rule: zero dependencies on `egui`, `eframe`, `cpal`, `windows-sys`, or `ort`.

/// API contract version for Combine Engine <-> Module communication.
pub const API_VERSION: u32 = 1;
