//! EngineGraph: sums 4–8 DeckDsp channels (`A`–`H`) + cue bus + master bus, records block
//! timings, and produces `combine_api::console::{ConsoleSnapshot, ExtendedConsoleSnapshot}`.

pub use crate::deck_dsp::{DeckDsp, DeckInsertSlotRef, DeckKind};
use crate::drum_fill::DrumFillEngine;
use crate::flight_recorder::FlightRecorder;
use crate::plugin_runtime::DeckInsertBank;
use combine_api::EngineError;
use combine_api::console::{ConsoleDeckState, ConsoleSnapshot, ExtendedConsoleSnapshot};

/// Default backward-compatible deck count (`A`–`D`).
pub const DEFAULT_DECKS: usize = 4;
/// Maximum supported deck count (`A`–`H`, `Stage 5/6`).
pub const MAX_DECKS: usize = 8;

/// Routing destination for an individual deck channel inside the multi-deck mixer bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DeckBusRoute {
    #[default]
    Main,
    CueOnly,
    Aux(u8),
    Muted,
}

/// Multi-deck bus summing & headroom configuration for 4–8 decks (`A`–`H`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MultiDeckBusConfig {
    pub routes: [DeckBusRoute; MAX_DECKS],
    /// When true, applies `sqrt(4 / active_decks)` headroom scaling when > 4 decks are active.
    pub auto_headroom: bool,
    pub aux_gain: f32,
}

impl Default for MultiDeckBusConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiDeckBusConfig {
    pub const fn new() -> Self {
        Self {
            routes: [DeckBusRoute::Main; MAX_DECKS],
            auto_headroom: false,
            aux_gain: 1.0,
        }
    }

    #[inline]
    pub fn headroom_scale(&self, active_decks: u8) -> f32 {
        if !self.auto_headroom || active_decks <= 4 {
            1.0
        } else {
            (4.0 / active_decks.clamp(4, MAX_DECKS as u8) as f32).sqrt()
        }
    }
}

/// 4–8 deck audio graph (`A`–`D` default, `E`–`H` optional) with cue bus, master bus,
/// multi-deck routing, and flight recorder.
pub struct EngineGraph {
    pub decks: [DeckDsp; 4],
    pub extra_decks: [DeckDsp; 4],
    pub active_decks: u8,
    pub bus_config: MultiDeckBusConfig,
    pub master_gain: f32,
    pub master_bpm: f32,
    pub epoch: u32,
    pub gig_mode: bool,
    pub frame: u64,
    pub recorder: FlightRecorder<256>,
}

impl EngineGraph {
    pub const fn new(sample_rate: f32) -> Self {
        Self::with_active_decks(sample_rate, DEFAULT_DECKS as u8)
    }

    pub const fn with_active_decks(sample_rate: f32, active_decks: u8) -> Self {
        let count = if active_decks < 4 {
            4
        } else if active_decks > MAX_DECKS as u8 {
            MAX_DECKS as u8
        } else {
            active_decks
        };
        Self {
            decks: [
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
            ],
            extra_decks: [
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
                DeckDsp::new(sample_rate),
            ],
            active_decks: count,
            bus_config: MultiDeckBusConfig::new(),
            master_gain: 1.0,
            master_bpm: 124.0,
            epoch: 1,
            gig_mode: false,
            frame: 0,
            recorder: FlightRecorder::new(),
        }
    }

    pub fn set_active_decks(&mut self, active_decks: u8) {
        self.active_decks = active_decks.clamp(DEFAULT_DECKS as u8, MAX_DECKS as u8);
    }

    #[inline]
    pub fn deck(&self, idx: usize) -> Option<&DeckDsp> {
        if idx < 4 {
            Some(&self.decks[idx])
        } else if idx < MAX_DECKS {
            Some(&self.extra_decks[idx - 4])
        } else {
            None
        }
    }

    #[inline]
    pub fn deck_mut(&mut self, idx: usize) -> Option<&mut DeckDsp> {
        if idx < 4 {
            Some(&mut self.decks[idx])
        } else if idx < MAX_DECKS {
            Some(&mut self.extra_decks[idx - 4])
        } else {
            None
        }
    }

    pub fn set_deck_kind(&mut self, idx: usize, kind: DeckKind) -> Result<(), EngineError> {
        let d = self.deck_mut(idx).ok_or(EngineError::InvalidDeck)?;
        d.kind = kind;
        Ok(())
    }

    pub fn set_deck_route(&mut self, idx: usize, route: DeckBusRoute) -> Result<(), EngineError> {
        if idx >= MAX_DECKS {
            return Err(EngineError::InvalidDeck);
        }
        self.bus_config.routes[idx] = route;
        Ok(())
    }

    /// Process one audio block across the primary 4 decks into `master_l/r` and `cue_l/r`.
    /// Zero-allocation on the audio thread (backward-compatible 4-deck signature).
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

    /// Process one audio block across up to `MAX_DECKS` (8 decks `A`–`H`) into `master_l/r`,
    /// `cue_l/r`, and optional `aux_l/r`, obeying `DeckBusRoute` and `auto_headroom` without allocating.
    #[allow(clippy::too_many_arguments)]
    pub fn process_multi_deck_block(
        &mut self,
        deck_l: &mut [&mut [f32]],
        deck_r: &mut [&mut [f32]],
        master_l: &mut [f32],
        master_r: &mut [f32],
        cue_l: &mut [f32],
        cue_r: &mut [f32],
        mut aux_l: Option<&mut [f32]>,
        mut aux_r: Option<&mut [f32]>,
        work_ns: u64,
        budget_ns: u64,
    ) {
        let frames = master_l.len().min(master_r.len()).min(cue_l.len()).min(cue_r.len());
        master_l[..frames].fill(0.0);
        master_r[..frames].fill(0.0);
        cue_l[..frames].fill(0.0);
        cue_r[..frames].fill(0.0);
        if let (Some(al), Some(ar)) = (aux_l.as_deref_mut(), aux_r.as_deref_mut()) {
            let af = frames.min(al.len()).min(ar.len());
            al[..af].fill(0.0);
            ar[..af].fill(0.0);
        }

        let count = (self.active_decks as usize)
            .min(MAX_DECKS)
            .min(deck_l.len())
            .min(deck_r.len());
        let headroom = self.bus_config.headroom_scale(self.active_decks);
        let aux_gain = self.bus_config.aux_gain;

        for d in 0..count {
            let route = self.bus_config.routes[d];
            let (cue_on, peak_or_skip) = {
                let deck = self.deck_mut(d).expect("d < MAX_DECKS");
                if route == DeckBusRoute::Muted {
                    deck.peak_level = 0.0;
                    (false, true)
                } else {
                    deck.process_block(deck_l[d], deck_r[d]);
                    (deck.cue, false)
                }
            };
            if peak_or_skip {
                continue;
            }
            let n = frames.min(deck_l[d].len()).min(deck_r[d].len());
            for i in 0..n {
                let sl = deck_l[d][i];
                let sr = deck_r[d][i];
                match route {
                    DeckBusRoute::Main => {
                        master_l[i] += sl * headroom;
                        master_r[i] += sr * headroom;
                    }
                    DeckBusRoute::Aux(_) => {
                        if let (Some(al), Some(ar)) = (aux_l.as_deref_mut(), aux_r.as_deref_mut())
                            && i < al.len()
                            && i < ar.len()
                        {
                            al[i] += sl * aux_gain;
                            ar[i] += sr * aux_gain;
                        }
                    }
                    DeckBusRoute::CueOnly | DeckBusRoute::Muted => {}
                }
                if cue_on || route == DeckBusRoute::CueOnly {
                    cue_l[i] += sl;
                    cue_r[i] += sr;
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

    /// Process 4–8 hybrid decks (`Track`, `LiveInput`, `StemRemix`, `Synth`) with per-deck
    /// [`DeckInsertBank`] plugin slots, optional [`DrumFillEngine`], and master insert chain.
    #[allow(clippy::too_many_arguments)]
    pub fn process_multi_deck_block_with_inserts(
        &mut self,
        deck_l: &mut [&mut [f32]],
        deck_r: &mut [&mut [f32]],
        master_l: &mut [f32],
        master_r: &mut [f32],
        cue_l: &mut [f32],
        cue_r: &mut [f32],
        mut aux_l: Option<&mut [f32]>,
        mut aux_r: Option<&mut [f32]>,
        mut inserts: Option<&mut DeckInsertBank>,
        mut drum_fill: Option<&mut DrumFillEngine>,
        start_beat: f64,
        work_ns: u64,
        budget_ns: u64,
    ) {
        let frames = master_l.len().min(master_r.len()).min(cue_l.len()).min(cue_r.len());
        master_l[..frames].fill(0.0);
        master_r[..frames].fill(0.0);
        cue_l[..frames].fill(0.0);
        cue_r[..frames].fill(0.0);
        if let (Some(al), Some(ar)) = (aux_l.as_deref_mut(), aux_r.as_deref_mut()) {
            let af = frames.min(al.len()).min(ar.len());
            al[..af].fill(0.0);
            ar[..af].fill(0.0);
        }

        let count = (self.active_decks as usize)
            .min(MAX_DECKS)
            .min(deck_l.len())
            .min(deck_r.len());
        let headroom = self.bus_config.headroom_scale(self.active_decks);
        let aux_gain = self.bus_config.aux_gain;

        for d in 0..count {
            let route = self.bus_config.routes[d];
            let (cue_on, muted) = {
                let deck = self.deck_mut(d).expect("d < MAX_DECKS");
                if route == DeckBusRoute::Muted {
                    deck.peak_level = 0.0;
                    (false, true)
                } else {
                    if deck.kind == DeckKind::Synth {
                        deck.synth.render_block(deck_l[d], deck_r[d]);
                    }
                    let host = inserts.as_deref_mut().and_then(|bank| bank.deck_mut(d));
                    deck.process_block_with_inserts(deck_l[d], deck_r[d], host);
                    (deck.cue, false)
                }
            };
            if muted {
                continue;
            }
            let n = frames.min(deck_l[d].len()).min(deck_r[d].len());
            for i in 0..n {
                let sl = deck_l[d][i];
                let sr = deck_r[d][i];
                match route {
                    DeckBusRoute::Main => {
                        master_l[i] += sl * headroom;
                        master_r[i] += sr * headroom;
                    }
                    DeckBusRoute::Aux(_) => {
                        if let (Some(al), Some(ar)) = (aux_l.as_deref_mut(), aux_r.as_deref_mut())
                            && i < al.len()
                            && i < ar.len()
                        {
                            al[i] += sl * aux_gain;
                            ar[i] += sr * aux_gain;
                        }
                    }
                    DeckBusRoute::CueOnly | DeckBusRoute::Muted => {}
                }
                if cue_on || route == DeckBusRoute::CueOnly {
                    cue_l[i] += sl;
                    cue_r[i] += sr;
                }
            }
        }

        if let Some(fill) = drum_fill.as_deref_mut() {
            fill.process_block(&mut master_l[..frames], &mut master_r[..frames], None, start_beat);
        }

        if let Some(bank) = inserts.as_deref_mut() {
            bank.process_master(&mut master_l[..frames], &mut master_r[..frames]);
        }

        for i in 0..frames {
            master_l[i] *= self.master_gain;
            master_r[i] *= self.master_gain;
        }

        self.recorder.record_block(self.frame, work_ns, budget_ns);
        self.frame = self.frame.saturating_add(frames as u64);
    }

    /// Build a watch-only `ConsoleSnapshot` from the primary 4 decks (`A`–`D`).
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
        let mut extra_decks = [ConsoleDeckState::default(); 4];
        for i in 0..4 {
            extra_decks[i] = ConsoleDeckState {
                playing: self.extra_decks[i].peak_level > 0.0,
                bpm: self.master_bpm,
                level_peak: self.extra_decks[i].peak_level,
                cue_active: self.extra_decks[i].cue,
            };
        }
        ExtendedConsoleSnapshot {
            base: self.snapshot(),
            active_decks: active_decks.clamp(4, MAX_DECKS as u8),
            extra_decks,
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

    #[test]
    fn eight_deck_graph_routes_extra_decks_e_to_h_and_preserves_4_deck_default() {
        let g4 = EngineGraph::new(48_000.0);
        assert_eq!(g4.active_decks, 4);
        assert_eq!(MAX_DECKS, 8);

        let mut g8 = EngineGraph::with_active_decks(48_000.0, 8);
        assert_eq!(g8.active_decks, 8);
        g8.set_deck_kind(4, DeckKind::LiveInput).unwrap();
        g8.set_deck_kind(5, DeckKind::StemRemix).unwrap();
        g8.set_deck_kind(6, DeckKind::Synth).unwrap();
        g8.set_deck_route(6, DeckBusRoute::Aux(1)).unwrap();
        g8.set_deck_route(7, DeckBusRoute::CueOnly).unwrap();
        assert_eq!(g8.set_deck_kind(8, DeckKind::Track), Err(EngineError::InvalidDeck));

        let mut bufs_l = vec![vec![0.0f32; 16]; 8];
        let mut bufs_r = vec![vec![0.0f32; 16]; 8];
        bufs_l[0].fill(0.2);
        bufs_r[0].fill(0.2);
        bufs_l[4].fill(0.3); // Deck E -> Main
        bufs_r[4].fill(0.3);
        bufs_l[6].fill(0.4); // Deck G -> Aux(1)
        bufs_r[6].fill(0.4);
        bufs_l[7].fill(0.25); // Deck H -> CueOnly
        bufs_r[7].fill(0.25);

        let mut slice_l: Vec<&mut [f32]> = bufs_l.iter_mut().map(|v| v.as_mut_slice()).collect();
        let mut slice_r: Vec<&mut [f32]> = bufs_r.iter_mut().map(|v| v.as_mut_slice()).collect();
        let mut ml = [0.0f32; 16];
        let mut mr = [0.0f32; 16];
        let mut cl = [0.0f32; 16];
        let mut cr = [0.0f32; 16];
        let mut al = [0.0f32; 16];
        let mut ar = [0.0f32; 16];

        g8.process_multi_deck_block(
            &mut slice_l,
            &mut slice_r,
            &mut ml,
            &mut mr,
            &mut cl,
            &mut cr,
            Some(&mut al),
            Some(&mut ar),
            200_000,
            1_000_000,
        );

        // Main sums Deck A (0.2) + Deck E (0.3) = 0.5; Aux sums Deck G (0.4); Cue sums Deck H (0.25).
        assert!((ml[0] - 0.5).abs() < 1e-5, "ml[0]={}", ml[0]);
        assert!((al[0] - 0.4).abs() < 1e-5, "al[0]={}", al[0]);
        assert!((cl[0] - 0.25).abs() < 1e-5, "cl[0]={}", cl[0]);

        let ext = g8.extended_snapshot(8, false, 0, -14.0, -14.0, 2);
        assert_eq!(ext.active_decks, 8);
        assert!(ext.extra_decks[0].playing); // Deck E active
        assert!(ext.extra_decks[2].playing); // Deck G active
        assert!(ext.extra_decks[3].playing); // Deck H active
    }
}
