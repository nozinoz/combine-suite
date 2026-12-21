//! Combine API: shared command envelopes, time types, IDs, scopes, and error codes.
//!
//! Boundary rule: zero dependencies on `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `serde`.

pub mod audiolink;
pub mod console;
pub mod crate_sync;
pub mod pipe_door;
pub mod plugin_host;
pub mod qr;
pub mod stems;
pub mod trellis;
pub mod ws_door;

/// API contract version for Combine Engine <-> Module communication.
pub const API_VERSION: u32 = 1;

/// Logical deck identifier (4-deck architecture).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeckId {
    A = 0,
    B = 1,
    C = 2,
    D = 3,
}

impl DeckId {
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::A),
            1 => Some(Self::B),
            2 => Some(Self::C),
            3 => Some(Self::D),
            _ => None,
        }
    }
}

/// Monotonic timestamp in nanoseconds for command ordering and latency measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TimestampNs(pub u64);

/// Origin of a command submitted to the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandSource {
    Ui,
    Controller,
    Automation,
    Internal,
}

/// Low-latency controller/UI commands routed directly to the audio engine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ControllerCommand {
    PlayToggle(DeckId),
    Cue(DeckId, bool),
    ChannelFader(DeckId, f32),
    JogDelta(DeckId, f32),
    StemMute(DeckId, u8, bool),
}

/// Envelope wrapping every command sent down to `combine-engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandEnvelope<T> {
    pub seq: u64,
    pub timestamp: TimestampNs,
    pub source: CommandSource,
    pub payload: T,
}

impl<T> CommandEnvelope<T> {
    #[inline]
    pub const fn new(seq: u64, timestamp: TimestampNs, source: CommandSource, payload: T) -> Self {
        Self {
            seq,
            timestamp,
            source,
            payload,
        }
    }
}

/// Standard engine error codes returned across module boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineError {
    InvalidDeck,
    QueueFull,
    AudioOffline,
    UnsupportedSampleRate,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_id_round_trips() {
        for i in 0..4 {
            let d = DeckId::from_index(i).expect("valid deck");
            assert_eq!(d.index(), i);
        }
        assert_eq!(DeckId::from_index(4), None);
    }

    #[test]
    fn command_envelope_preserves_fields() {
        let env = CommandEnvelope::new(42, TimestampNs(1_000_000), CommandSource::Controller, 99u32);
        assert_eq!(env.seq, 42);
        assert_eq!(env.timestamp, TimestampNs(1_000_000));
        assert_eq!(env.source, CommandSource::Controller);
        assert_eq!(env.payload, 99u32);
    }
}
