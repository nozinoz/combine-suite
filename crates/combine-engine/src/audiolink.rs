//! AudioLink gliding tempo follower for `combine-engine` (v3).

use combine_api::audiolink::{AudioLinkRole, AudioLinkSession, GlidingTempo};

/// Advances `GlidingTempo` smoothly on the audio thread without allocation.
pub struct AudioLinkClock {
    pub role: AudioLinkRole,
    pub session: AudioLinkSession,
}

impl AudioLinkClock {
    pub const fn new(session_id: u64, role: AudioLinkRole, bpm: f32) -> Self {
        Self {
            role,
            session: AudioLinkSession::new(session_id, bpm),
        }
    }

    /// Set a new target BPM to glide toward over `glide_beats`.
    pub fn set_target_bpm(&mut self, target_bpm: f32, glide_beats: f32) {
        self.session.tempo.target_bpm = target_bpm;
        self.session.tempo.glide_beats = glide_beats.max(0.0);
    }

    /// Advance the gliding tempo by `elapsed_beats` and return the current BPM.
    pub fn step(&mut self, elapsed_beats: f32) -> f32 {
        let GlidingTempo {
            current_bpm,
            target_bpm,
            glide_beats,
        } = self.session.tempo;

        if glide_beats <= 0.0 || elapsed_beats >= glide_beats {
            self.session.tempo.current_bpm = target_bpm;
            self.session.tempo.glide_beats = 0.0;
        } else if elapsed_beats > 0.0 {
            let frac = elapsed_beats / glide_beats;
            self.session.tempo.current_bpm = current_bpm + (target_bpm - current_bpm) * frac;
            self.session.tempo.glide_beats = glide_beats - elapsed_beats;
        }
        self.session.tempo.current_bpm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uc1_session_caps_at_three_djs() {
        let mut s = AudioLinkSession::new(1, 124.0);
        assert!(s.can_join_dj());
        s.active_djs = 3;
        assert!(!s.can_join_dj());
    }

    #[test]
    fn gliding_tempo_reaches_target() {
        let mut clk = AudioLinkClock::new(1, AudioLinkRole::Master, 120.0);
        clk.set_target_bpm(128.0, 4.0);
        let mid = clk.step(2.0);
        assert!((mid - 124.0).abs() < 1e-5);
        let end = clk.step(2.0);
        assert!((end - 128.0).abs() < 1e-5);
    }
}
