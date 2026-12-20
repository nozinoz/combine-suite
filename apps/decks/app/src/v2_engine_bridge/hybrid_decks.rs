//! Zero-allocation 8-deck hybrid (`E-H` `Synth` / `StemRemix` / `LiveInput`) + `DrumFillEngine` + `PluginHost` audio runtime.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

use combine_engine::deck_dsp::DeckKind;
use combine_engine::drum_fill::{BuildupState, DrumFillEngine, RollDivision};
use combine_engine::graph::{DeckBusRoute, EngineGraph, MAX_DECKS};
use combine_engine::plugin_runtime::{DeckInsertBank, PluginBlock};

use crate::engine::MAX_BLOCK;

use super::clock_quant::{AtomicEhClockSync, QuantGrid};
use super::dvs::AtomicDvsDeckTelemetry;
use super::plugin_slots::{PluginSlotOp, PluginTarget};

/// Number of extra hybrid decks (`E`, `F`, `G`, `H`, mapped to `EngineGraph` slots `4..8`).
pub const EH_DECKS: usize = 4;

/// Synth voice waveform for hybrid E-H `DeckKind::Synth` slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SynthOscMode {
    Sine = 0,
    Saw = 1,
    Pulse = 2,
    SubBass = 3,
}

impl SynthOscMode {
    pub fn from_u8(v: u8) -> Self {
        match v % 4 {
            0 => Self::Sine,
            1 => Self::Saw,
            2 => Self::Pulse,
            _ => Self::SubBass,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sine => "SINE",
            Self::Saw => "SAW",
            Self::Pulse => "PULSE",
            Self::SubBass => "SUB",
        }
    }
}

/// UI-side configuration for one hybrid E-H deck (`E..H`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HybridSlotConfig {
    pub kind: DeckKind,
    pub active: bool,
    pub gain: f32,
    pub freq_hz: f32,
    pub cutoff_norm: f32,
    pub osc_mode: SynthOscMode,
    pub route: DeckBusRoute,
}

impl Default for HybridSlotConfig {
    fn default() -> Self {
        Self {
            kind: DeckKind::Synth,
            active: false,
            gain: 0.35,
            freq_hz: 110.0,
            cutoff_norm: 0.72,
            osc_mode: SynthOscMode::Saw,
            route: DeckBusRoute::Main,
        }
    }
}

/// Atomic state for one E-H hybrid slot shared lock-free between UI and audio thread.
pub struct AtomicHybridSlot {
    pub kind: AtomicU8,
    pub active: AtomicBool,
    pub gain_bits: AtomicU32,
    pub freq_bits: AtomicU32,
    pub cutoff_bits: AtomicU32,
    pub osc_mode: AtomicU8,
    pub route: AtomicU8,
}

impl AtomicHybridSlot {
    fn new(default_freq: f32) -> Self {
        let cfg = HybridSlotConfig {
            freq_hz: default_freq,
            ..HybridSlotConfig::default()
        };
        Self {
            kind: AtomicU8::new(deck_kind_to_u8(cfg.kind)),
            active: AtomicBool::new(cfg.active),
            gain_bits: AtomicU32::new(cfg.gain.to_bits()),
            freq_bits: AtomicU32::new(cfg.freq_hz.to_bits()),
            cutoff_bits: AtomicU32::new(cfg.cutoff_norm.to_bits()),
            osc_mode: AtomicU8::new(cfg.osc_mode as u8),
            route: AtomicU8::new(route_to_u8(cfg.route)),
        }
    }

    pub fn store(&self, cfg: HybridSlotConfig) {
        self.kind.store(deck_kind_to_u8(cfg.kind), Ordering::Relaxed);
        self.active.store(cfg.active, Ordering::Relaxed);
        self.gain_bits.store(cfg.gain.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
        self.freq_bits.store(cfg.freq_hz.clamp(27.5, 1760.0).to_bits(), Ordering::Relaxed);
        self.cutoff_bits.store(cfg.cutoff_norm.clamp(0.05, 1.0).to_bits(), Ordering::Relaxed);
        self.osc_mode.store(cfg.osc_mode as u8, Ordering::Relaxed);
        self.route.store(route_to_u8(cfg.route), Ordering::Relaxed);
    }

    pub fn load(&self) -> HybridSlotConfig {
        HybridSlotConfig {
            kind: deck_kind_from_u8(self.kind.load(Ordering::Relaxed)),
            active: self.active.load(Ordering::Relaxed),
            gain: f32::from_bits(self.gain_bits.load(Ordering::Relaxed)).clamp(0.0, 1.5),
            freq_hz: f32::from_bits(self.freq_bits.load(Ordering::Relaxed)).clamp(27.5, 1760.0),
            cutoff_norm: f32::from_bits(self.cutoff_bits.load(Ordering::Relaxed)).clamp(0.05, 1.0),
            osc_mode: SynthOscMode::from_u8(self.osc_mode.load(Ordering::Relaxed)),
            route: route_from_u8(self.route.load(Ordering::Relaxed)),
        }
    }
}

/// Lock-free atomic hub connecting `App` UI/script/door controls to `Engine` audio rendering.
pub struct V2RtShared {
    pub drum_fill_on: AtomicBool,
    pub drum_fill_density_bits: AtomicU32,
    pub drum_fill_div: AtomicU8,
    pub drum_fill_buildup_seq: AtomicU64,
    pub eh_bank_enabled: AtomicBool,
    pub plugin_chain_enabled: AtomicBool,
    pub plugin_slot_bypass: [AtomicBool; 2],
    pub slots: [AtomicHybridSlot; EH_DECKS],
    // Telemetry updated on audio thread, read lock-free by UI.
    pub buildup_active: AtomicBool,
    pub roll_hits_triggered: AtomicU64,
    pub crashes_triggered: AtomicU64,
    pub hybrid_peak_bits: AtomicU32,
    pub clock_sync: AtomicEhClockSync,
    pub dvs: [AtomicDvsDeckTelemetry; 4],
}

impl V2RtShared {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            drum_fill_on: AtomicBool::new(false),
            drum_fill_density_bits: AtomicU32::new(0.5f32.to_bits()),
            drum_fill_div: AtomicU8::new(2),
            drum_fill_buildup_seq: AtomicU64::new(0),
            eh_bank_enabled: AtomicBool::new(false),
            plugin_chain_enabled: AtomicBool::new(false),
            plugin_slot_bypass: [AtomicBool::new(false), AtomicBool::new(false)],
            slots: [
                AtomicHybridSlot::new(55.0),
                AtomicHybridSlot::new(110.0),
                AtomicHybridSlot::new(220.0),
                AtomicHybridSlot::new(330.0),
            ],
            buildup_active: AtomicBool::new(false),
            roll_hits_triggered: AtomicU64::new(0),
            crashes_triggered: AtomicU64::new(0),
            hybrid_peak_bits: AtomicU32::new(0.0f32.to_bits()),
            clock_sync: AtomicEhClockSync::new(),
            dvs: [
                AtomicDvsDeckTelemetry::new(),
                AtomicDvsDeckTelemetry::new(),
                AtomicDvsDeckTelemetry::new(),
                AtomicDvsDeckTelemetry::new(),
            ],
        })
    }

    pub fn trigger_drum_fill_buildup(&self) {
        self.drum_fill_buildup_seq.fetch_add(1, Ordering::Relaxed);
    }
}

/// Pre-allocated audio-thread DSP state for E-H hybrid decks, `DrumFillEngine`, and `DeckInsertBank`.
///
/// Every scratch buffer has fixed size `MAX_BLOCK` so steady-state `process_block` never allocates.
pub struct V2HybridAudio {
    pub graph: EngineGraph,
    pub drum_fill: DrumFillEngine,
    pub insert_bank: DeckInsertBank,
    plugin_op_rx: rtrb::Consumer<PluginSlotOp>,
    plugin_trash_tx: rtrb::Producer<Box<dyn PluginBlock>>,
    ui_plugin_endpoints: Option<(rtrb::Producer<PluginSlotOp>, rtrb::Consumer<Box<dyn PluginBlock>>)>,
    synth_phase: [f32; EH_DECKS],
    synth_lp: [f32; EH_DECKS],
    last_buildup_seq: u64,
    deck_l: Vec<Vec<f32>>,
    deck_r: Vec<Vec<f32>>,
    master_l: Vec<f32>,
    master_r: Vec<f32>,
    cue_l: Vec<f32>,
    cue_r: Vec<f32>,
    aux_l: Vec<f32>,
    aux_r: Vec<f32>,
    pub out_l: Vec<f32>,
    pub out_r: Vec<f32>,
    work_l: Vec<f32>,
    work_r: Vec<f32>,
    pub block_active: bool,
}

impl V2HybridAudio {
    pub fn new(sample_rate: f32) -> Self {
        let mut graph = EngineGraph::with_active_decks(sample_rate, 8);
        for d in 4..MAX_DECKS {
            let _ = graph.set_deck_kind(d, DeckKind::Synth);
            let _ = graph.set_deck_route(d, DeckBusRoute::Main);
        }
        let mut insert_bank = DeckInsertBank::new(sample_rate.max(8_000.0) as u32, MAX_BLOCK as u32);
        insert_bank.master = super::plugin_slots::build_default_insert_host(sample_rate.max(8_000.0) as u32, MAX_BLOCK as u32);
        let (plugin_op_tx, plugin_op_rx) = rtrb::RingBuffer::new(64);
        let (plugin_trash_tx, plugin_trash_rx) = rtrb::RingBuffer::new(64);
        Self {
            graph,
            drum_fill: DrumFillEngine::new(sample_rate, 124.0),
            insert_bank,
            plugin_op_rx,
            plugin_trash_tx,
            ui_plugin_endpoints: Some((plugin_op_tx, plugin_trash_rx)),
            synth_phase: [0.0; EH_DECKS],
            synth_lp: [0.0; EH_DECKS],
            last_buildup_seq: 0,
            deck_l: vec![vec![0.0; MAX_BLOCK]; MAX_DECKS],
            deck_r: vec![vec![0.0; MAX_BLOCK]; MAX_DECKS],
            master_l: vec![0.0; MAX_BLOCK],
            master_r: vec![0.0; MAX_BLOCK],
            cue_l: vec![0.0; MAX_BLOCK],
            cue_r: vec![0.0; MAX_BLOCK],
            aux_l: vec![0.0; MAX_BLOCK],
            aux_r: vec![0.0; MAX_BLOCK],
            out_l: vec![0.0; MAX_BLOCK],
            out_r: vec![0.0; MAX_BLOCK],
            work_l: vec![0.0; MAX_BLOCK],
            work_r: vec![0.0; MAX_BLOCK],
            block_active: false,
        }
    }

    /// Take the UI-side `rtrb` endpoints once at startup to connect [`PluginInsertRack`].
    pub fn take_plugin_ui_endpoints(
        &mut self,
    ) -> Option<(rtrb::Producer<PluginSlotOp>, rtrb::Consumer<Box<dyn PluginBlock>>)> {
        self.ui_plugin_endpoints.take()
    }

    /// Drain pending UI plugin slot mutations without blocking or allocating.
    pub fn drain_plugin_ops(&mut self) {
        while let Ok(op) = self.plugin_op_rx.pop() {
            match op {
                PluginSlotOp::Attach { target, block } => {
                    match target {
                        PluginTarget::Master => {
                            self.insert_bank.master.insert_block(block);
                        }
                        PluginTarget::Deck(d) => {
                            let _ = self.insert_bank.insert_deck_block(d, block);
                        }
                    }
                }
                PluginSlotOp::Detach { target, slot_idx } => {
                    let removed = match target {
                        PluginTarget::Master => self.insert_bank.master.remove_slot(slot_idx),
                        PluginTarget::Deck(d) => self
                            .insert_bank
                            .deck_mut(d)
                            .and_then(|h| h.remove_slot(slot_idx)),
                    };
                    if let Some(slot) = removed {
                        let _ = self.plugin_trash_tx.push(slot.block);
                    }
                }
                PluginSlotOp::SetBypass {
                    target,
                    slot_idx,
                    bypassed,
                } => match target {
                    PluginTarget::Master => {
                        let _ = self.insert_bank.master.set_bypass(slot_idx, bypassed);
                    }
                    PluginTarget::Deck(d) => {
                        if let Some(h) = self.insert_bank.deck_mut(d) {
                            let _ = h.set_bypass(slot_idx, bypassed);
                        }
                    }
                },
                PluginSlotOp::QueueParam {
                    target,
                    plugin_id,
                    param_id,
                    value,
                    ramp_samples,
                } => match target {
                    PluginTarget::Master => {
                        let _ = self.insert_bank.master.queue_parameter(
                            plugin_id,
                            param_id,
                            value,
                            ramp_samples,
                        );
                    }
                    PluginTarget::Deck(d) => {
                        let _ = self.insert_bank.queue_deck_parameter(
                            d,
                            plugin_id,
                            param_id,
                            value,
                            ramp_samples,
                        );
                    }
                },
            }
        }
    }

    /// True if deck `deck` has at least one active (non-bypassed) insert plugin slot.
    pub fn has_deck_inserts(&self, deck: usize) -> bool {
        self.insert_bank
            .deck(deck)
            .is_some_and(|h| h.slots().iter().any(|s| !s.bypassed))
    }

    /// Process per-deck insert plugin slots on interleaved stereo `buf` zero-alloc.
    pub fn process_deck_inserts(&mut self, deck: usize, buf: &mut [[f32; 2]]) {
        let frames = buf.len().min(MAX_BLOCK);
        if frames == 0 || !self.has_deck_inserts(deck) {
            return;
        }
        let d_slot = deck.min(MAX_DECKS - 1);
        for n in 0..frames {
            self.deck_l[d_slot][n] = buf[n][0];
            self.deck_r[d_slot][n] = buf[n][1];
        }
        self.insert_bank.process_deck(
            deck,
            &mut self.deck_l[d_slot][..frames],
            &mut self.deck_r[d_slot][..frames],
        );
        for n in 0..frames {
            buf[n][0] = self.deck_l[d_slot][n];
            buf[n][1] = self.deck_r[d_slot][n];
        }
    }

    /// Process master insert plugin slots on interleaved stereo `buf` zero-alloc.
    pub fn process_master_inserts(&mut self, shared: &V2RtShared, buf: &mut [[f32; 2]]) {
        let frames = buf.len().min(MAX_BLOCK);
        if frames == 0 || !shared.plugin_chain_enabled.load(Ordering::Relaxed) {
            return;
        }
        for idx in 0..2 {
            let _ = self
                .insert_bank
                .master
                .set_bypass(idx, shared.plugin_slot_bypass[idx].load(Ordering::Relaxed));
        }
        for n in 0..frames {
            self.master_l[n] = buf[n][0];
            self.master_r[n] = buf[n][1];
        }
        self.insert_bank
            .process_master(&mut self.master_l[..frames], &mut self.master_r[..frames]);
        for n in 0..frames {
            buf[n][0] = self.master_l[n];
            buf[n][1] = self.master_r[n];
        }
    }

    /// True if master insert chain is active and has non-bypassed slots.
    pub fn has_master_inserts(&self, shared: &V2RtShared) -> bool {
        shared.plugin_chain_enabled.load(Ordering::Relaxed)
            && self
                .insert_bank
                .master
                .slots()
                .iter()
                .any(|s| !s.bypassed)
    }

    /// Process master insert plugin slots directly on interleaved output pair `pair` zero-alloc.
    pub fn process_master_inserts_interleaved(
        &mut self,
        shared: &V2RtShared,
        out: &mut [f32],
        channels: usize,
        pair: [Option<u8>; 2],
    ) {
        if channels < 2 || !shared.plugin_chain_enabled.load(Ordering::Relaxed) {
            return;
        }
        let (Some(l_ch), Some(r_ch)) = (pair[0].map(|c| c as usize), pair[1].map(|c| c as usize))
        else {
            return;
        };
        if l_ch >= channels || r_ch >= channels {
            return;
        }
        let frames = (out.len() / channels).min(MAX_BLOCK);
        if frames == 0 {
            return;
        }
        for idx in 0..2 {
            let _ = self
                .insert_bank
                .master
                .set_bypass(idx, shared.plugin_slot_bypass[idx].load(Ordering::Relaxed));
        }
        for n in 0..frames {
            let base = n * channels;
            self.master_l[n] = out[base + l_ch];
            self.master_r[n] = out[base + r_ch];
        }
        self.insert_bank
            .process_master(&mut self.master_l[..frames], &mut self.master_r[..frames]);
        for n in 0..frames {
            let base = n * channels;
            out[base + l_ch] = self.master_l[n];
            out[base + r_ch] = self.master_r[n];
        }
    }

    /// Pre-render active E-H slots and `DrumFillEngine` into `self.out_l` / `self.out_r` zero-alloc.
    pub fn prepare_block(
        &mut self,
        shared: &V2RtShared,
        frames: usize,
        sr: f32,
        master_bpm: f64,
        beat0: f64,
        aux_in: &[[f32; 2]],
    ) {
        self.drain_plugin_ops();
        let frames = frames.min(MAX_BLOCK);
        shared.clock_sync.publish_master_clock(master_bpm, beat0);
        self.out_l[..frames].fill(0.0);
        self.out_r[..frames].fill(0.0);
        let fill_on = shared.drum_fill_on.load(Ordering::Relaxed);
        let any_slot = (0..EH_DECKS).any(|i| shared.slots[i].active.load(Ordering::Relaxed));
        let buildup = matches!(self.drum_fill.buildup, BuildupState::Active { .. });
        let plugin_on = shared.plugin_chain_enabled.load(Ordering::Relaxed);
        self.block_active = any_slot || fill_on || buildup || plugin_on || shared.drum_fill_buildup_seq.load(Ordering::Relaxed) != self.last_buildup_seq;
        if !self.block_active {
            return;
        }
        let mut wl = std::mem::take(&mut self.work_l);
        let mut wr = std::mem::take(&mut self.work_r);
        wl[..frames].fill(0.0);
        wr[..frames].fill(0.0);
        self.process_hybrid_and_fills_inner(shared, frames, sr, master_bpm, beat0, aux_in, &mut wl[..frames], &mut wr[..frames], false);
        self.out_l[..frames].copy_from_slice(&wl[..frames]);
        self.out_r[..frames].copy_from_slice(&wr[..frames]);
        self.work_l = wl;
        self.work_r = wr;
    }

    /// Render active E-H hybrid slots + `DrumFillEngine` + optional `PluginHost` chain zero-alloc
    /// into interleaved `[f32; 2]` `mix_out` slices (`frames <= MAX_BLOCK`).
    #[allow(clippy::too_many_arguments)]
    pub fn process_hybrid_and_fills(
        &mut self,
        shared: &V2RtShared,
        frames: usize,
        sr: f32,
        master_bpm: f64,
        beat0: f64,
        aux_in: &[[f32; 2]],
        mix_l: &mut [f32],
        mix_r: &mut [f32],
    ) {
        self.drain_plugin_ops();
        self.process_hybrid_and_fills_inner(
            shared,
            frames,
            sr,
            master_bpm,
            beat0,
            aux_in,
            mix_l,
            mix_r,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn process_hybrid_and_fills_inner(
        &mut self,
        shared: &V2RtShared,
        frames: usize,
        sr: f32,
        master_bpm: f64,
        beat0: f64,
        aux_in: &[[f32; 2]],
        mix_l: &mut [f32],
        mix_r: &mut [f32],
        run_master_inserts: bool,
    ) {
        let frames = frames.min(MAX_BLOCK).min(mix_l.len()).min(mix_r.len());
        if frames == 0 {
            return;
        }
        shared.clock_sync.publish_master_clock(master_bpm, beat0);

        // Check buildup button toggle sequence from UI/script.
        let seq = shared.drum_fill_buildup_seq.load(Ordering::Relaxed);
        if seq != self.last_buildup_seq {
            self.last_buildup_seq = seq;
            self.drum_fill.toggle_buildup(beat0);
        }

        let fill_on = shared.drum_fill_on.load(Ordering::Relaxed);
        let fill_density = f32::from_bits(shared.drum_fill_density_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let any_slot = (0..EH_DECKS).any(|i| shared.slots[i].active.load(Ordering::Relaxed));
        let plugin_on = shared.plugin_chain_enabled.load(Ordering::Relaxed);

        if !any_slot && !fill_on && !matches!(self.drum_fill.buildup, BuildupState::Active { .. }) && !plugin_on {
            shared.hybrid_peak_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
            return;
        }

        if any_slot {
            // Generate signals for E..H (slots 4..8) without heap allocations.
            for idx in 0..EH_DECKS {
                let d = 4 + idx;
                let cfg = shared.slots[idx].load();
                let _ = self.graph.set_deck_kind(d, cfg.kind);
                let _ = self.graph.set_deck_route(d, cfg.route);
                if !cfg.active {
                    self.deck_l[d][..frames].fill(0.0);
                    self.deck_r[d][..frames].fill(0.0);
                    continue;
                }
                let due_sample = shared
                    .clock_sync
                    .consume_due_sample_offset(idx, beat0, frames, sr, master_bpm);
                let pending_gate = shared.clock_sync.has_pending_trigger(idx);
                let (quant_grid, phase_locked) = shared.clock_sync.slot_quant(idx);
                if pending_gate && due_sample.is_none() {
                    self.deck_l[d][..frames].fill(0.0);
                    self.deck_r[d][..frames].fill(0.0);
                    continue;
                }
                let gate_start = due_sample.unwrap_or(0);
                if due_sample.is_some() {
                    // Phase-lock oscillator and envelope filter cleanly onto the quantized Trellis tick.
                    self.synth_phase[idx] = 0.0;
                    self.synth_lp[idx] = 0.0;
                }
                match cfg.kind {
                    DeckKind::Synth => {
                        let dt = cfg.freq_hz / sr.max(8_000.0);
                        let alpha = cfg.cutoff_norm.clamp(0.04, 1.0);
                        let g = cfg.gain;
                        for n in 0..frames {
                            if n < gate_start {
                                self.deck_l[d][n] = 0.0;
                                self.deck_r[d][n] = 0.0;
                                continue;
                            }
                            let p = self.synth_phase[idx];
                            let raw = match cfg.osc_mode {
                                SynthOscMode::Sine => (p * TAU).sin(),
                                SynthOscMode::Saw => 2.0 * p - 1.0,
                                SynthOscMode::Pulse => if p < 0.5 { 0.85 } else { -0.85 },
                                SynthOscMode::SubBass => (p * TAU).sin() * 0.75 + (p * TAU * 0.5).sin() * 0.35,
                            };
                            self.synth_lp[idx] += alpha * (raw - self.synth_lp[idx]);
                            let out = self.synth_lp[idx] * g;
                            self.deck_l[d][n] = out;
                            self.deck_r[d][n] = out;
                            self.synth_phase[idx] = (p + dt).fract();
                        }
                    }
                    DeckKind::LiveInput => {
                        for n in 0..frames {
                            if n < gate_start {
                                self.deck_l[d][n] = 0.0;
                                self.deck_r[d][n] = 0.0;
                                continue;
                            }
                            let s = aux_in.get(n).copied().unwrap_or([0.0; 2]);
                            self.deck_l[d][n] = s[0] * cfg.gain;
                            self.deck_r[d][n] = s[1] * cfg.gain;
                        }
                    }
                    DeckKind::StemRemix => {
                        // Harmonic stem-pulse remix voice phase-locked to Trellis beat quantization grid.
                        let bps = master_bpm.max(40.0) / 60.0;
                        let step_beats = if phase_locked && quant_grid != QuantGrid::Free {
                            quant_grid.beats().max(0.25)
                        } else {
                            0.5
                        };
                        let sr_f64 = sr.max(8_000.0) as f64;
                        let dt = cfg.freq_hz / sr.max(8_000.0);
                        for n in 0..frames {
                            if n < gate_start {
                                self.deck_l[d][n] = 0.0;
                                self.deck_r[d][n] = 0.0;
                                continue;
                            }
                            let beat_n = beat0 + (n as f64 / sr_f64) * bps;
                            let step_phase = (beat_n / step_beats).rem_euclid(1.0) as f32;
                            let env = (1.0 - step_phase).powf(2.0);
                            let p = self.synth_phase[idx];
                            let tone = ((p * TAU).sin() * 0.7 + (p * TAU * 1.5).sin() * 0.3) * env * cfg.gain;
                            self.deck_l[d][n] = tone;
                            self.deck_r[d][n] = tone;
                            self.synth_phase[idx] = (p + dt).fract();
                        }
                    }
                    DeckKind::Track => {
                        self.deck_l[d][..frames].fill(0.0);
                        self.deck_r[d][..frames].fill(0.0);
                    }
                }
            }

            // Route slots 4..8 through EngineGraph's 8-deck mixer without touching A-D buffers (`0..4` zeroed).
            for d in 0..4 {
                self.deck_l[d][..frames].fill(0.0);
                self.deck_r[d][..frames].fill(0.0);
                let _ = self.graph.set_deck_route(d, DeckBusRoute::Muted);
            }
            let [d0l, d1l, d2l, d3l, d4l, d5l, d6l, d7l] = self.deck_l.as_mut_slice() else { unreachable!() };
            let [d0r, d1r, d2r, d3r, d4r, d5r, d6r, d7r] = self.deck_r.as_mut_slice() else { unreachable!() };
            let mut l_slices: [&mut [f32]; MAX_DECKS] = [
                &mut d0l[..frames], &mut d1l[..frames], &mut d2l[..frames], &mut d3l[..frames],
                &mut d4l[..frames], &mut d5l[..frames], &mut d6l[..frames], &mut d7l[..frames],
            ];
            let mut r_slices: [&mut [f32]; MAX_DECKS] = [
                &mut d0r[..frames], &mut d1r[..frames], &mut d2r[..frames], &mut d3r[..frames],
                &mut d4r[..frames], &mut d5r[..frames], &mut d6r[..frames], &mut d7r[..frames],
            ];
            self.graph.process_multi_deck_block(
                &mut l_slices,
                &mut r_slices,
                &mut self.master_l[..frames],
                &mut self.master_r[..frames],
                &mut self.cue_l[..frames],
                &mut self.cue_r[..frames],
                Some(&mut self.aux_l[..frames]),
                Some(&mut self.aux_r[..frames]),
                0,
                10_000_000,
            );

            let mut peak = 0.0f32;
            for n in 0..frames {
                let l = self.master_l[n] + self.aux_l[n];
                let r = self.master_r[n] + self.aux_r[n];
                mix_l[n] += l;
                mix_r[n] += r;
                peak = peak.max(l.abs().max(r.abs()));
            }
            shared.hybrid_peak_bits.store(peak.to_bits(), Ordering::Relaxed);
        }

        // Beat-locked DrumFillEngine over master mix.
        self.drum_fill.grid.bpm = (master_bpm as f32).clamp(40.0, 220.0);
        self.drum_fill.grid.sample_rate = sr.max(8_000.0);
        self.drum_fill.fill_density = if fill_on { fill_density.max(0.25) } else { 0.0 };
        let _div_hint = match shared.drum_fill_div.load(Ordering::Relaxed) {
            0 => RollDivision::Quarter,
            1 => RollDivision::Eighth,
            2 => RollDivision::Sixteenth,
            _ => RollDivision::ThirtySecond,
        };
        let _ = self.drum_fill.process_block(&mut mix_l[..frames], &mut mix_r[..frames], None, beat0);
        shared.buildup_active.store(
            matches!(self.drum_fill.buildup, BuildupState::Active { .. }),
            Ordering::Relaxed,
        );
        shared.roll_hits_triggered.store(self.drum_fill.roll_hits_triggered, Ordering::Relaxed);
        shared.crashes_triggered.store(self.drum_fill.crashes_triggered, Ordering::Relaxed);

        // Optional PluginHost insert chain on master mix.
        if run_master_inserts && plugin_on {
            for idx in 0..2 {
                let _ = self
                    .insert_bank
                    .master
                    .set_bypass(idx, shared.plugin_slot_bypass[idx].load(Ordering::Relaxed));
            }
            self.insert_bank
                .process_master(&mut mix_l[..frames], &mut mix_r[..frames]);
        }
    }
}

fn deck_kind_to_u8(k: DeckKind) -> u8 {
    match k {
        DeckKind::Track => 0,
        DeckKind::LiveInput => 1,
        DeckKind::StemRemix => 2,
        DeckKind::Synth => 3,
    }
}

pub fn deck_kind_from_u8(v: u8) -> DeckKind {
    match v {
        0 => DeckKind::Track,
        1 => DeckKind::LiveInput,
        2 => DeckKind::StemRemix,
        _ => DeckKind::Synth,
    }
}

pub fn deck_kind_label(k: DeckKind) -> &'static str {
    match k {
        DeckKind::Track => "TRACK",
        DeckKind::LiveInput => "LIVE",
        DeckKind::StemRemix => "STEM",
        DeckKind::Synth => "SYNTH",
    }
}

pub fn next_deck_kind(k: DeckKind) -> DeckKind {
    match k {
        DeckKind::Synth => DeckKind::StemRemix,
        DeckKind::StemRemix => DeckKind::LiveInput,
        DeckKind::LiveInput => DeckKind::Track,
        DeckKind::Track => DeckKind::Synth,
    }
}

fn route_to_u8(r: DeckBusRoute) -> u8 {
    match r {
        DeckBusRoute::Main => 0,
        DeckBusRoute::Aux(_) => 1,
        DeckBusRoute::Muted => 2,
        DeckBusRoute::CueOnly => 3,
    }
}

fn route_from_u8(v: u8) -> DeckBusRoute {
    match v {
        1 => DeckBusRoute::Aux(0),
        2 => DeckBusRoute::Muted,
        3 => DeckBusRoute::CueOnly,
        _ => DeckBusRoute::Main,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_api::trellis::BeatTick;

    #[test]
    fn quantized_eh_synth_holds_until_beat_boundary_and_resets_phase() {
        let shared = V2RtShared::new();
        let mut audio = V2HybridAudio::new(48_000.0);
        shared.slots[0].store(HybridSlotConfig {
            kind: DeckKind::Synth,
            active: true,
            gain: 0.5,
            freq_hz: 220.0,
            cutoff_norm: 1.0,
            osc_mode: SynthOscMode::Sine,
            route: DeckBusRoute::Main,
        });
        shared.clock_sync.set_slot_quant(0, QuantGrid::Quarter, true);
        let target = shared
            .clock_sync
            .schedule_quantized_trigger(0, BeatTick(880), QuantGrid::Quarter);
        assert_eq!(target, BeatTick(BeatTick::TICKS_PER_BEAT));

        let aux = vec![[0.0; 2]; 1024];
        // Block at beat [0.90, 0.94] -> must remain silent while awaiting beat 1.0
        audio.prepare_block(&shared, 1024, 48_000.0, 120.0, 0.90, &aux);
        assert!(audio.out_l[..1024].iter().all(|&s| s == 0.0));
        assert!(shared.clock_sync.has_pending_trigger(0));

        // Block at beat [0.98, 1.02267] -> sample offset ~480 fires cleanly
        audio.prepare_block(&shared, 1024, 48_000.0, 120.0, 0.98, &aux);
        assert!(audio.out_l[..400].iter().all(|&s| s == 0.0));
        assert!(audio.out_l[480..1024].iter().any(|&s| s.abs() > 0.05));
        assert!(!shared.clock_sync.has_pending_trigger(0));
        assert_eq!(shared.clock_sync.quantized_triggers_fired.load(Ordering::Relaxed), 1);
    }
}
