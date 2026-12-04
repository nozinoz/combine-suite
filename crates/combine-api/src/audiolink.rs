//! Combine AudioLink core types & session protocol (v3, UC-1: 3 DJs / 1 Core).

/// Role of a participant in an AudioLink session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioLinkRole {
    /// Owns the master clock and core session state.
    Master,
    /// Participating DJ (up to 3 DJs per Core in UC-1).
    Dj,
    /// Read-only observer (Combine Console / monitor).
    Watch,
}

/// Gliding tempo state for smooth beat-locked transitions across peers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlidingTempo {
    pub current_bpm: f32,
    pub target_bpm: f32,
    pub glide_beats: f32,
}

/// Session-level AudioLink state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioLinkSession {
    pub session_id: u64,
    pub active_djs: u8,
    pub max_djs: u8,
    pub tempo: GlidingTempo,
}

impl AudioLinkSession {
    pub const UC1_MAX_DJS: u8 = 3;

    #[inline]
    pub const fn new(session_id: u64, bpm: f32) -> Self {
        Self {
            session_id,
            active_djs: 1,
            max_djs: Self::UC1_MAX_DJS,
            tempo: GlidingTempo {
                current_bpm: bpm,
                target_bpm: bpm,
                glide_beats: 0.0,
            },
        }
    }

    #[inline]
    pub const fn can_join_dj(&self) -> bool {
        self.active_djs < self.max_djs
    }
}
