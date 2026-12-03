//! The shared result types: both candidates fill these, so they can be compared field by field.

/// Where a tag's bytes came from; the payloads are what a container stores:
/// Mp3 / Aiff: the GEOB (ID3v2 general object) data, `01 01` then base64 text for Markers2 (the raw bytes for
///   Markers_ and BeatGrid, which start with their own version bytes);
/// Flac / Ogg: the Vorbis comment value (text);
/// Mp4: the free-form atom data.
/// Use exactly the bytes of the fixture file of the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Mp3,
    Flac,
    Mp4,
    Ogg,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub index: u8,
    /// Milliseconds from the start of the audio as the tag stores them.
    pub position_ms: u32,
    pub color: [u8; 3],
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub index: u8,
    pub start_ms: u32,
    pub end_ms: u32,
    pub color: [u8; 3],
    pub locked: bool,
    pub label: String,
}

/// An entry of Markers2 the reader does not interpret, kept as bytes (name, payload) so a rewrite loses nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct RawEntry {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Markers2 {
    pub track_color: Option<[u8; 3]>,
    pub bpm_lock: Option<bool>,
    pub cues: Vec<Cue>,
    pub loops: Vec<Loop>,
    /// Every other entry (for example FLIP), in file order.
    pub other: Vec<RawEntry>,
}

/// The Markers_ tag: five cue slots, loop slots, a track colour. `kind`: 0 empty, 1 cue, 3 loop (as stored).
#[derive(Clone, Debug, PartialEq)]
pub struct MarkerV1 {
    pub kind: u8,
    pub start_ms: Option<u32>,
    pub end_ms: Option<u32>,
    pub color: [u8; 3],
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkersV1 {
    pub entries: Vec<MarkerV1>,
    pub track_color: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GridMarker {
    /// Seconds (a 32-bit float in the tag).
    pub position: f32,
    /// Non-terminal: the number of beats to the next marker. Terminal: 0.
    pub beats_to_next: u32,
    /// Terminal marker only: the BPM.
    pub bpm: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeatGrid {
    pub markers: Vec<GridMarker>,
    /// The footer byte after the markers.
    pub footer: u8,
}

pub type Res<T> = Result<T, String>;
