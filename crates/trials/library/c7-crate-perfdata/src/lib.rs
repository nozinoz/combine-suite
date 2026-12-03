//! V2-C7 / Crate T7: shared performance data (crate-record.md 3.5, 3.8, 7.3).
//!
//! - `cp1`: our time origin, the measurement that fixes it, and a decode on it.
//! - `units`: an app's numbers (ms, seconds, samples, Mixxx's doubled samples, 1/150 s,
//!   float32 seconds, beats) to and from frames, with the app's rounding.
//! - `grid`: anchors, the packed blob, beats to frames.
//! - `blobs`: the hash-named blob store (raw copies of imported data, packed grids).
//! - `profile`: per-app profiles with the MP3 offset model; data files in `profiles/`.
//! - `store`: cues, grid and origins in the C4 schema; import, export, derived `edited_since`,
//!   pending cues of missing files.
//! - `offset`: the cue offset tool's core (V2-082).

pub mod blobs;
pub mod cp1;
pub mod grid;
pub mod offset;
pub mod profile;
pub mod store;
pub mod units;

#[cfg(test)]
mod tests;
