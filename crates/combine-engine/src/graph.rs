//! EngineGraph: sums 4 DeckDsp channels + cue bus + master bus, records block timings,
//! and produces `combine_api::console::ConsoleSnapshot`.

use crate::deck_dsp::DeckDsp;
use crate::flight_recorder::FlightRecorder;
use combine_api::console::{ConsoleDeckState, ConsoleSnapshot, ExtendedConsoleSnapshot};

/// 4-deck audio graph with cue bus, master bus, and flight recorder.
pub struct EngineGraph {
    pub decks: [DeckDsp; 4],
    pub master_gain: f32,
    pub master_bpm: f32,
    pub epoch: u32,
    pub gig_mode: bool,
    pub frame: u64,
    pub recorder: FlightRecorder<256>,
}

impl EngineGraph {
    pub const fn new(sample_rate: f32) -> Self {
        Self {
            decks: [
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
            ],
            master_gain: 1.0,
            master_bpm: 124.0,
            epoch: 1,
            gig_mode: false,
            frame: 0,
            recorder: FlightRecorder::new(),
        }
    }

    /// Process one audio block across all 4 decks into `master_l/r` and `cue_l/r`.
    /// Zero-allocation on the audio thread.
    pub fn process_block(
        &mut self,
        deck_l: &mut [&mut [f32]; 4],
        deck_r: &mut [&mut [f32]; 4],
        master_l: &mut [f32],
        master_r: &mut [f32],
        cue_l: &mut [f32],
        cue_r: &mut [f32],
        work_ns: u64,
        budget_ns: u64,
    ) {
        let frames = master_l.len().min(master_r.len()).min(cue_l.len()).min(cue_r.len());
        master_l[..frames].fill(0.0);
        master_r[..frames].fill(0.0);
        cue_l[..frames].fill(0.0);
        cue_r[..frames].fill(0.0);

        for d in 0..4 {
            self.decks[d].process_block(deck_l[d], deck_r[d]);
            let n = frames.min(deck_l[d].len()).min(deck_r[d].len());
            for i in 0..n {
                master_l[i] += deck_l[d][i];
                master_r[i] += deck_r[d][i];
                if self.decks[d].cue {
                    cue_l[i] += deck_l[d][i];
                    cue_r[i] += deck_r[d][i];
                }
            }
        }

        for i in 0..frames {
            master_l[i] *= self.master_gain;
            master_r[i] *= self.master_gain;
        }

        self.recorder.record_block(self.frame, work_ns, budget_ns);
        self.frame = self.frame.saturating_add(frames as u64);
    }

    /// Build a watch-only `ConsoleSnapshot` from the current engine state.
    pub fn snapshot(&self) -> ConsoleSnapshot {
        let mut decks = [ConsoleDeckState::default(); 4];
        for i in 0..4 {
            decks[i] = ConsoleDeckState {
                playing: self.decks[i].peak_level > 0.0,
                bpm: self.master_bpm,
                level_peak: self.decks[i].peak_level,
                cue_active: self.decks[i].cue,
            };
        }
        ConsoleSnapshot {
            epoch: self.epoch,
            master_bpm: self.master_bpm,
            gig_mode: self.gig_mode,
            overload: self.recorder.overload(),
            decks,
        }
    }

    /// Build an extended 4–8 deck (`A`–`H`) + `AudioLink` snapshot without breaking `snapshot()`.
    pub fn extended_snapshot(
        &self,
        active_decks: u8,
        link_enabled: bool,
        link_peers: u32,
        lufs_momentary: f32,
        lufs_integrated: f32,
        audiolink_channels: u8,
    ) -> ExtendedConsoleSnapshot {
        ExtendedConsoleSnapshot {
            base: self.snapshot(),
            active_decks: active_decks.clamp(4, 8),
            extra_decks: [ConsoleDeckState::default(); 4],
            link_enabled,
            link_peers,
            lufs_momentary,
            lufs_integrated,
            audiolink_channels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_graph_sums_decks_and_emits_snapshot() {
        let mut g = EngineGraph::new(48_000.0);
        g.decks[0].cue = true;
        let mut d0l = [0.25f32; 32];
        let mut d0r = [0.25f32; 32];
        let mut d1l = [0.25f32; 32];
        let mut d1r = [0.25f32; 32];
        let mut d2l = [0.0f32; 32];
        let mut d2r = [0.0f32; 32];
        let mut d3l = [0.0f32; 32];
        let mut d3r = [0.0f32; 32];

        let mut ml = [0.0f32; 32];
        let mut mr = [0.0f32; 32];
        let mut cl = [0.0f32; 32];
        let mut cr = [0.0f32; 32];

        g.process_block(
            &mut [&mut d0l, &mut d1l, &mut d2l, &mut d3l],
            &mut [&mut d0r, &mut d1r, &mut d2r, &mut d3r],
            &mut ml,
            &mut mr,
            &mut cl,
            &mut cr,
            400_000,
            1_000_000,
        );

        assert!((ml[0] - 0.5).abs() < 1e-6);
        assert!((cl[0] - 0.25).abs() < 1e-6);
        let snap = g.snapshot();
        assert_eq!(snap.epoch, 1);
        assert!(snap.decks[0].cue_active);
    }
}
