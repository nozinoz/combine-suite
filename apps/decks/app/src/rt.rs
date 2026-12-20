//! The real-time link between the user interface and the audio thread.
//!
//! The audio thread owns the engine that makes the sound (`RtEngine`); nothing else touches it
//! while a sound card plays. It waits between callbacks in an `EngineSlot`, from which the audio
//! supervisor takes it back when a stream ends or stalls. The user interface works on its own copy, the mirror, as it always
//! did. Once per frame `Link::push` compares the mirror with what the audio engine is known to
//! hold and sends the differences as commands through a lock-free queue (one batch per frame,
//! taken in whole by the audio thread), and `Link::pull` brings the newest status the audio
//! thread published (play positions, meters, the tempo master ...) into the mirror, with the
//! user interface's own changes that are still on their way put back on top.
//!
//! Big things (decoded tracks, cue lists, beat grids, effect instances, loop recorder buffers)
//! are made off the audio thread and handed in inside the commands; what they replace goes back
//! through a second queue and is dropped by the user interface. The audio thread never locks,
//! allocates or touches files.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64};
use std::time::{Duration, Instant};

use rtrb::{Consumer, Producer, RingBuffer};

use crate::engine::{Deck, Engine, EqType, Level, NDECKS, RingIn, RingOut, Routing, XfSide};
use crate::fx::{self, FxKind, FxMode, FxProc, FxRack, FxRouting, FxUnit, MixerFxKind, NUNITS};
use crate::grid::{CuePoint, Grid};
use crate::health::Stats;
use crate::looprec::{self, LoopRec};
use crate::mixer::{FilterType, LimiterType};
use crate::outputs::{ExtOptions, MixingMode, OutputMap};
use crate::stemdeck::{StemCtl, StemPack, Stems};
use crate::track::Track;

/// Room for commands from the user interface (a frame sends a few; a fresh start a few hundred).
pub const CMD_QUEUE: usize = 4096;
/// Room for replaced objects on their way back to the user interface.
pub const TRASH_QUEUE: usize = 4096;

/// The plain values of a struct the link keeps in step: a copy struct, one enum variant per
/// field (a changed value), and reading, writing and comparing.
macro_rules! synced {
    ($(#[$m:meta])* $vals:ident, $field:ident, $target:ty { $($f:ident : $t:ty),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub struct $vals {
            $(pub $f: $t),*
        }
        /// One changed value.
        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy, Debug)]
        pub enum $field {
            $($f($t)),*
        }
        impl $vals {
            pub fn read(x: &$target) -> Self {
                $vals { $($f: x.$f),* }
            }
            #[allow(dead_code)]
            pub fn write(&self, x: &mut $target) {
                $(x.$f = self.$f;)*
            }
            /// Every value that is different in `new`, in field order.
            pub fn diff(&self, new: &Self, mut out: impl FnMut($field)) {
                $(if self.$f != new.$f {
                    out($field::$f(new.$f));
                })*
            }
        }
        impl $field {
            pub fn apply(self, x: &mut $target) {
                match self {
                    $($field::$f(v) => x.$f = v),*
                }
            }
        }
    };
}

synced!(
    /// A deck's controls and play state (everything but the track, cues, grid and DSP state).
    DeckVals, DeckField, Deck {
        lib_idx: Option<usize>,
        pos: f64,
        covered: bool,
        start_refused: bool,
        playing: bool,
        tempo: f32,
        range: f32,
        bend: f32,
        keylock: bool,
        key_shift: i32,
        key_fine: f64,
        sync: bool,
        loop_keylock: bool,
        loop_keylock_hand: bool,
        loop_kl_full: bool,
        loopdeck: bool,
        analysing: bool,
        cue: f64,
        grid_locked: bool,
        sel_cue: Option<usize>,
        sel_grid: Option<usize>,
        edits: u64,
        loop_on: bool,
        loop_in: f64,
        loop_out: f64,
        loop_idx: usize,
        latency: f64,
        qjump: Option<crate::engine::QJump>,
        trim: f64,
        fader_tempo: Option<f32>,
        was_playing: bool,
        resync: bool,
        flux: bool,
        flux_pos: Option<f64>,
        reverse: bool,
        jump_hold: bool,
        hold: Option<f64>,
        cup_held: bool,
        scratch: Option<bool>,
        beat_tick: bool,
        ended: bool,
        snap: bool,
        quant: bool,
        cup_release: bool,
        stop_at_end: bool,
        keylock_scratch: bool,
        autodetect_secs: f64,
        gain: f32,
        gain_view: bool,
        auto_gain_db: Option<f32>,
        eq: [f32; 3],
        kill: [bool; 3],
        eq_midlow: f32,
        kill_midlow: bool,
        pan: f32,
        filter: f32,
        volume: f32,
        stem: [StemCtl; 4],
        stems_off: bool,
        stems_debleed: combine_engine::stems::DeBleedPreset,
        rmx: crate::remix::RemixCtl,
        rmx_st: [crate::remix::SlotState; crate::remix::NSLOTS],
        live: bool,
        fx: [bool; NUNITS],
        mfx_on: bool,
        mfx_sel: usize,
        cue_phones: bool,
        xf_side: XfSide,
        meter: f32,
        dvs_enabled: bool,
        dvs_carrier: combine_engine::dvs::DvsCarrier,
        dvs_rpm_mode: combine_engine::dvs::DvsRpmMode,
        dvs_invert: bool,
    }
);

synced!(
    /// The engine's own controls, preferences and play state.
    EngVals, EngField, Engine {
        xfader: f32,
        xf_curve: f32,
        xf_target: Option<f32>,
        master_vol: f32,
        iso: [f32; 3],
        iso_on: bool,
        fx_ret_knob: f32,
        master_meter: [f32; 2],
        fx_clock: f64,
        eq_type: EqType,
        out_sr: f32,
        master_deck: Option<usize>,
        loops_kept_clock: u32,
        loop_kl_limit: u8,
        loops_kl_auto: u32,
        loops_kl_auto_decks: u8,
        loops_kl_auto_why: u8,
        routing: Routing,
        cue_mix: f32,
        cue_vol: f32,
        preview_pos: f64,
        preview_playing: bool,
        rec_frames: u64,
        dropped: u64,
        auto_fade_secs: f32,
        bend_sens: f32,
        beat_sync: bool,
        phase_sync_on_exit: bool,
        cue_stab_glide: bool,
        sync_to_clock: bool,
        snap: bool,
        quant: bool,
        cup_release: bool,
        stop_at_end: bool,
        keylock_scratch: bool,
        fade_markers: bool,
        autodetect_secs: f64,
        mute_cd: bool,
        fade_started: Option<(usize, usize)>,
        filter_type: FilterType,
        autogain: bool,
        limiter_on: bool,
        multicore: bool,
        limiter_type: LimiterType,
        headroom_db: f32,
        headroom_meters: bool,
        max_boost_db: f32,
        max_ceiling_db: f32,
        max_release: u8,
        master_mono: bool,
        monitor_mono: bool,
        mixing: MixingMode,
        outputs: OutputMap,
        ext: ExtOptions,
        rec_gain: f32,
        rec_meter: [f32; 2],
        auto_master: bool,
        clock_bpm: f64,
        clock_bend: f32,
        clock_tick: bool,
        on_air_master: bool,
        aux_vol: f32,
        aux_meter: f32,
        level_epoch: u32,
        master_true_peak_dbtp: f32,
    }
);

synced!(
    /// The LOOP RECORDER's controls and state (its buffers travel in `Cmd::LoopBufs`).
    LrVals, LrField, LoopRec {
        size: u32,
        source: looprec::Source,
        dry_wet: f32,
        gain_db: f32,
        gain_user: bool,
        decay: f32,
        rec_latency: f32,
        state: looprec::State,
        playing: bool,
        overdub: bool,
        has_undo: bool,
        has_redo: bool,
        len: usize,
        beats: f64,
        pos: usize,
        want: usize,
        dub_from_main: bool,
        dub_fallback: bool,
        dub_erle_db: f32,
        dub_rho: f32,
        dub_fell_back: bool,
        dub_no_echo: bool,
        dub_return_db: f32,
        dub_seq: u32,
        lvl_play_db: f32,
        lvl_seq: u32,
        lock_deck: i8,
        lock_lost: bool,
        pend: u8,
        anchor: f64,
        trim_s: u16,
        trim_e: u16,
        has_kept: bool,
    }
);

synced!(
    /// An FX unit's controls (only the user interface changes them).
    FxVals, FxField, FxUnit {
        mode: FxMode,
        routing: FxRouting,
        on: bool,
        dw: f32,
        kinds: [FxKind; 3],
        k: [f32; 3],
        b: [bool; 3],
        slot_on: [bool; 3],
        amount: [f32; 3],
        gdef: [fx::Snapshot; 3],
        lfo_resets: u32,
        pp: crate::pattern::PpCtl,
    }
);

synced!(
    /// FX preferences the audio thread uses.
    RackVals, RackField, FxRack {
        four: bool,
        mixer_slots: [MixerFxKind; 4],
    }
);

/// What the audio thread publishes after every callback.
#[derive(Clone, Copy, Debug)]
pub struct Snap {
    /// Commands taken in so far.
    pub applied: u64,
    /// Frames rendered so far.
    pub frames: u64,
    pub decks: [DeckVals; NDECKS],
    pub eng: EngVals,
    pub lr: LrVals,
    /// HV-156: each Loop Deck's four loops' state (None: the deck has no loops on the audio side).
    pub ld: [Option<[LrVals; crate::loopdeck::LANES]>; NDECKS],
    /// HV-156: each loop's hand-over statistics (the audio thread's, for the test run's state line).
    pub ldx: [Option<[(u32, f32, f32, f32); crate::loopdeck::LANES]>; NDECKS],
    /// The master limiter's lowest gain since the user interface last read the status.
    pub lim_min_gain: f32,
    /// Each FX unit's Pattern Player hits and the clock beat of the last (test runs log them).
    pub pp: [(u32, f64); NUNITS],
    /// rc.41: each deck's output level and its stems' (test runs log them).
    pub lv: [(Level, [Level; 4]); NDECKS],
    /// HV-192 diagnostic: why each deck's playing flag changed, and what its stems did (counters).
    pub diag: [crate::playdiag::DeckDiag; NDECKS],
    /// Wave 2 DVS decoded state per deck (`combine_engine::dvs::DvsOutput`).
    pub dvs: [combine_engine::dvs::DvsOutput; NDECKS],
}

impl Snap {
    fn read(e: &Engine, applied: u64, frames: u64) -> Snap {
        Snap {
            applied,
            frames,
            decks: std::array::from_fn(|i| DeckVals::read(&e.decks[i])),
            eng: EngVals::read(e),
            lr: LrVals::read(&e.looprec),
            ld: std::array::from_fn(|i| e.loopdecks[i].as_ref().map(|l| std::array::from_fn(|k| LrVals::read(&l.lanes[k].rec)))),
            ldx: std::array::from_fn(|i| e.loopdecks[i].as_ref().map(|l| std::array::from_fn(|k| (l.lanes[k].ctx.ho_count, l.lanes[k].ctx.ho_rate, l.lanes[k].ctx.ho_jump, l.lanes[k].ctx.in_peak)))),
            lim_min_gain: e.limiters[0].min_gain,
            pp: std::array::from_fn(|u| e.fx.units[u].pp_status()),
            lv: std::array::from_fn(|d| (e.decks[d].out_lv, e.decks[d].stem_lv)),
            diag: std::array::from_fn(|d| e.decks[d].diag),
            dvs: std::array::from_fn(|d| e.decks[d].dvs_state),
        }
    }
}

/// HV-114: what `Cmd::LoopLoad` carries (and brings back: the old buffers, to be dropped off the audio thread).
pub use crate::looprec::LoopLoad;

/// LOOP RECORDER buttons, carried out on the audio thread (they work on the recorded audio).
#[derive(Clone, Copy, Debug)]
pub enum LrOp {
    Record { bpm: f64, sr: f32 },
    Play,
    Delete,
    UndoRedo,
    /// HV-147: lock the loop to this deck (0..3), or to the Master Clock (-1).
    Lock(i8),
}

/// HV-156: what one loop of a Loop Deck is told (the same buttons and settings as the LOOP RECORDER's, per loop).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaneOp {
    /// Record (first pass or overdub); the loop's buffers were sent before (`Cmd::LaneBufs`).
    Record { bpm: f64, sr: f32 },
    Play,
    /// HV-156: start or stop the loop: at once (`instant`) or on the next beat of the Master Clock.
    Trigger { instant: bool },
    Delete,
    UndoRedo,
    Size(u32),
    Source(looprec::Source),
    DryWet(f32),
    GainDb(f32),
    Decay(f32),
    RecLatency(f32),
    /// The loop's own level in the deck (0..1) and mute.
    Level(f32),
    Mute(bool),
    /// Record a chosen deck's own sound instead of the main mix.
    SrcDeck(Option<usize>),
    /// HV-156 (trim): the loop's start and end trims (sixteenths of a beat), and a step back through them.
    Trim { start: u16, end: u16 },
    TrimUndo,
    /// HV-156 (delete undo): let a deleted loop's buffers go (the safety cap).
    ReleaseKept,
}

/// A command for the audio thread. Replaced objects come back in the same envelope.
pub enum Cmd {
    /// HV-156: a Loop Deck's four loops (made by the user interface, buffers and key locks included) put on a deck, or taken off (None);
    /// what was there comes back through the trash.
    LoopDeck(usize, Option<Box<crate::loopdeck::LoopDeck>>),
    /// HV-156: larger buffers for one loop of a Loop Deck (deck, loop).
    LaneBufs(usize, usize, Box<[Vec<[f32; 2]>; 3]>),
    /// HV-156 (6): a stored loop (from LIST, fitted to the Master Clock) put into loop `.1` of the Loop Deck on deck `.0`; the loop's old buffers come
    /// back in the same envelope.
    LaneLoad(usize, usize, Box<LoopLoad>),
    /// HV-156: a button or setting of one loop of a Loop Deck (deck, loop).
    LaneOp(usize, usize, LaneOp),
    Deck(usize, DeckField),
    /// A new play position. `at`: the status the user interface moved the playhead from (frames
    /// rendered), set when the move keeps the beat phase: the frames played since are added
    /// (`catch_up`), so it still does when it reaches the audio thread.
    Pos(usize, f64, Option<u64>),
    /// The Flux playhead, which always runs on: the frames played since `at` are added.
    Flux(usize, Option<f64>, u64),
    Eng(EngField),
    Lr(LrField),
    Fx(usize, FxField),
    Rack(RackField),
    Track(usize, Option<Arc<Track>>),
    /// HV-081: a deck's stems with their stretchers and buffers (made by the user interface).
    Stems(usize, Option<Box<StemPack>>),
    /// HV-103: a deck's key lock made again with the engine the preference now names.
    Keylock(usize, Option<Box<crate::stretch::Keylock>>),
    /// HV-020: a Remix Deck's samples.
    Remix(usize, Option<Arc<crate::remix::RemixSet>>),
    Cues(usize, Vec<CuePoint>),
    Grid(usize, Grid),
    Preview(Option<Arc<Track>>),
    /// An effect instance for unit, channel, slot.
    FxProc(usize, usize, usize, Option<Box<FxProc>>),
    /// HV-020: a buffer for a copy of the LOOP RECORDER's loop (Capture into a Remix Deck cell),
    /// with a tag; it comes back filled through the trash.
    LoopGrab(Box<Vec<[f32; 2]>>, u64),
    /// HV-156: a copy of one Loop Deck loop (deck, loop) for the loop store; it comes back as a grab with the same tag.
    LaneGrab(usize, usize, Box<Vec<[f32; 2]>>, u64),
    /// Larger LOOP RECORDER buffers (buffer, undo, redo).
    LoopBufs(Box<[Vec<[f32; 2]>; 3]>),
    /// HV-114: a loop from the loop store put into the LOOP RECORDER: buffers (made here), the loop's frames and beats.
    LoopLoad(Box<LoopLoad>),
    /// HV-149: a test tone on an output pair (None stops it).
    Tone(Option<crate::testtone::Tone>),
    LoopOp(LrOp),
    /// Input Aux samples from the input device.
    AuxRing(Option<RingOut>),
    /// The mix recorder's feed.
    RecFeed(Option<RingIn>),
}

/// Where a playhead the user interface moved to `pos` is now: the frames the audio thread played
/// since the status it saw (`at`) are added (forward play only), so a jump that keeps the beat
/// phase still does when it arrives.
pub fn catch_up(d: &Deck, pos: f64, at: u64, now: u64, out_sr: f32) -> f64 {
    let Some(t) = &d.track else { return pos };
    if !d.playing || d.reverse || now <= at {
        return pos;
    }
    // at most half a second: an older status means the sound card was away
    let n = ((now - at) as f64).min(out_sr as f64 * 0.5);
    let mut p = pos + n * d.speed() * t.sr as f64 / out_sr.max(1.0) as f64;
    let len = d.loop_out - d.loop_in;
    if d.loop_on && len > 0.0 && pos < d.loop_out {
        while p >= d.loop_out {
            p -= len;
        }
    }
    p.clamp(0.0, (t.frames as f64 - 1.0).max(0.0))
}

/// The same for the Flux playhead, which runs forward at the playing speed even in reverse.
fn flux_catch_up(d: &Deck, pos: f64, at: u64, now: u64, out_sr: f32) -> f64 {
    let Some(t) = &d.track else { return pos };
    if !d.playing || now <= at {
        return pos;
    }
    let n = ((now - at) as f64).min(out_sr as f64 * 0.5);
    (pos + n * d.speed() * t.sr as f64 / out_sr.max(1.0) as f64).min((t.frames as f64 - 1.0).max(0.0))
}

/// Does the move of the playhead from `b` to `a` keep the beat phase (QUANT, a synced deck,
/// a beat jump, Flux handing back)? Only then does it need catching up.
fn keeps_phase(b: &DeckVals, a: &DeckVals, d: &Deck) -> bool {
    if !(b.playing && a.playing) || a.reverse || d.track.is_none() {
        return false;
    }
    if a.quant || a.sync {
        return true;
    }
    if let (Some(f), None) = (b.flux_pos, a.flux_pos) {
        if (a.pos - f).abs() < 1.0 {
            return true;
        }
    }
    let beats = (a.pos - b.pos) / d.beat_len().max(1.0);
    (beats - beats.round()).abs() < 1e-3
}

#[cfg(test)]
thread_local! {
    /// Tests: the next `process` on this thread panics.
    pub static TEST_PANIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The audio thread's side: the engine, the command queue in, the trash and status out.
pub struct RtEngine {
    pub engine: Engine,
    rx: Consumer<Cmd>,
    cmd_rx: combine_engine::cmd_ring::CommandRx,
    trash: Producer<Cmd>,
    status: triple_buffer::Input<Snap>,
    applied: u64,
    frames: u64,
    lim_min: f32,
    pub stats: Arc<Stats>,
}

impl RtEngine {
    /// HV-168 trace (test builds, HARVESTA_STAB_TRACE=1): the decks that are in a stab, or have just started or stopped, before
    /// and after a block. Lock-free; see stabtrace.rs.
    fn trace_decks(&mut self, after: bool) {
        use crate::stabtrace::*;
        for (i, d) in self.engine.decks.iter().enumerate() {
            if !(d.playing || d.hold.is_some() || d.just_started || d.defer_stop) {
                continue;
            }
            let mut f = if after { F_AFTER } else { F_BEFORE };
            for (c, b) in [(d.playing, F_PLAYING), (d.hold.is_some(), F_HOLD), (d.just_started, F_JUST_STARTED), (d.defer_stop, F_DEFER_STOP), (d.stab_unaligned, F_UNALIGNED), (d.glide_on, F_GLIDE), (d.sync, F_SYNC), (d.defer_hold_clear, F_DEFER_HOLD)] {
                if c {
                    f |= b;
                }
            }
            audio(self.frames, i, d.pos, d.speed(), f);
        }
    }

    /// One audio callback: take the user interface's commands, render, publish the status.
    pub fn process(&mut self, out: &mut [f32], channels: usize) {
        #[cfg(test)]
        if TEST_PANIC.with(|p| p.replace(false)) {
            panic!("test: the engine panics in a callback");
        }
        let _probe = crate::audioprobe::enter();
        crate::cbmarks::begin();
        self.apply_commands();
        self.engine.drain_cmd_ring(&mut self.cmd_rx);
        crate::cbmarks::mark(crate::cbmarks::Sec::Commands);
        let trace = crate::stabtrace::enabled();
        if trace {
            self.trace_decks(false);
        }
        self.engine.render(out, channels);
        if trace {
            self.trace_decks(true);
        }
        // HV-156: buffers a bar swap put out go to the trash (freed off the audio thread)
        for i in 0..NDECKS {
            for k in 0..crate::loopdeck::LANES {
                let b = self.engine.loopdecks[i].as_mut().and_then(|ld| ld.lanes[k].rec.retired.take());
                if let Some(b) = b {
                    self.throw(Cmd::LaneLoad(i, k, b));
                }
            }
        }
        // HV-168: a deck that started in this block's commands has sounded for a block: its waiting stop is made now
        for d in self.engine.decks.iter_mut() {
            d.just_started = false;
            if std::mem::take(&mut d.defer_hold_clear) {
                d.hold = None;
            }
            if std::mem::take(&mut d.defer_stop) {
                if d.playing {
                    d.diag.stop(crate::playdiag::Why::DeferStop);
                }
                d.playing = false;
                // the release sent the deck back to its cue point (a held stab starts at it): it is there again
                d.pos = d.cue;
            }
        }
        self.frames += (out.len() / channels.max(1)) as u64;
        self.publish();
        self.finish_marks(out.len() / channels.max(1));
    }

    /// HV-192 diagnostic: a callback that ran past half its period hands its section times (plain
    /// numbers) to the statistics, with which decks and loops were playing; nothing else happens
    /// here, and nothing at all for a callback within the half period.
    #[inline]
    fn finish_marks(&mut self, frames: usize) {
        crate::cbmarks::mark(crate::cbmarks::Sec::Publish);
        let (total, marks) = crate::cbmarks::finish();
        let period = frames as u64 * 1_000_000_000 / (self.engine.out_sr as u64).max(1);
        if total * 2 > period {
            let mut mask = 0u64;
            for (i, d) in self.engine.decks.iter().enumerate() {
                mask |= (d.playing as u64) << i;
            }
            let mut lanes = 0u64;
            for ld in self.engine.loopdecks.iter().flatten() {
                lanes += ld.lanes.iter().filter(|l| l.rec.playing).count() as u64;
            }
            self.stats.slow_marks(total, &marks, mask, lanes);
        }
    }
    /// No sound card: commands are still taken in and the status published, so the user
    /// interface stays in step while a device is away (decks keep their position).
    pub fn idle(&mut self) {
        self.apply_commands();
        self.publish();
    }
    /// Change the output rate. Allocates: only while no stream runs.
    pub fn set_rate(&mut self, sr: f32) {
        self.engine.set_rate(sr);
    }
    #[cfg(test)]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    fn apply_commands(&mut self) {
        while let Ok(c) = self.rx.pop() {
            self.apply(c);
            self.applied += 1;
        }
        self.stats.commands.store(self.applied, Relaxed);
    }

    fn publish(&mut self) {
        // the gain-reduction meter: lowest gain since the user interface last looked
        if self.status.consumed() {
            self.lim_min = 1.0;
        }
        let lim = &mut self.engine.limiters[0];
        self.lim_min = self.lim_min.min(lim.min_gain);
        lim.min_gain = 1.0;
        self.stats.dropped.store(self.engine.dropped, Relaxed);
        let s = self.status.input_buffer_mut();
        *s = Snap::read(&self.engine, self.applied, self.frames);
        s.lim_min_gain = self.lim_min;
        self.status.publish();
    }

    /// Hand a replaced object back. If the trash is full it is leaked (and counted) rather than
    /// freed here.
    fn throw(&mut self, c: Cmd) {
        if let Err(rtrb::PushError::Full(c)) = self.trash.push(c) {
            std::mem::forget(c);
            self.stats.leaked.fetch_add(1, Relaxed);
        }
    }

    fn apply(&mut self, c: Cmd) {
        let (frames, sr) = (self.frames, self.engine.out_sr);
        let e = &mut self.engine;
        let old = match c {
            Cmd::Deck(i, f) => {
                let d = &mut e.decks[i];
                match f {
                    // HV-156: a deck a Large Loop Deck covers cannot start: the start is refused here, so its flag never becomes true
                    DeckField::playing(true) | DeckField::hold(Some(_)) if d.covered => {
                        d.start_refused = true;
                        d.diag.refuse();
                    }
                    // HV-168: a stop that arrives in the same commands as the start waits until a block has been made
                    DeckField::playing(false) if d.just_started => d.defer_stop = true,
                    DeckField::hold(None) if d.just_started => d.defer_hold_clear = true,
                    _ => {
                        let was = d.playing;
                        f.apply(d);
                        if matches!(f, DeckField::hold(Some(_))) {
                            d.defer_hold_clear = false;
                        }
                        if matches!(f, DeckField::playing(true)) {
                            d.defer_stop = false;
                            if !was {
                                d.just_started = true;
                            }
                        }
                    }
                }
                None
            }
            Cmd::Pos(i, p, at) => {
                let d = &mut e.decks[i];
                d.pos = match at {
                    Some(at) => catch_up(d, p, at, frames, sr),
                    None => p,
                };
                None
            }
            Cmd::Flux(i, f, at) => {
                let d = &mut e.decks[i];
                d.flux_pos = f.map(|v| flux_catch_up(d, v, at, frames, sr));
                None
            }
            Cmd::Eng(f) => {
                f.apply(e);
                None
            }
            Cmd::Lr(f) => {
                f.apply(&mut e.looprec);
                None
            }
            Cmd::Fx(u, FxField::lfo_resets(n)) => {
                let unit = &mut e.fx.units[u];
                if unit.lfo_resets != n {
                    unit.lfo_reset();
                    unit.lfo_resets = n;
                }
                None
            }
            Cmd::Fx(u, f) => {
                f.apply(&mut e.fx.units[u]);
                None
            }
            Cmd::Rack(f) => {
                f.apply(&mut e.fx);
                None
            }
            Cmd::Track(i, t) => std::mem::replace(&mut e.decks[i].track, t).map(|o| Cmd::Track(i, Some(o))),
            Cmd::Stems(i, p) => e.decks[i].install_stems(p).map(|o| Cmd::Stems(i, Some(o))),
            Cmd::Keylock(i, k) => std::mem::replace(&mut e.decks[i].kl, k).map(|o| Cmd::Keylock(i, Some(o))),
            Cmd::Remix(i, r) => std::mem::replace(&mut e.decks[i].remix, r).map(|o| Cmd::Remix(i, Some(o))),
            Cmd::Cues(i, v) => Some(Cmd::Cues(i, std::mem::replace(&mut e.decks[i].cues, v))),
            Cmd::Grid(i, g) => Some(Cmd::Grid(i, std::mem::replace(&mut e.decks[i].grid, g))),
            Cmd::Preview(t) => std::mem::replace(&mut e.preview, t).map(|o| Cmd::Preview(Some(o))),
            Cmd::FxProc(u, d, s, Some(p)) => e.fx.units[u].install(d, s, p).map(|o| Cmd::FxProc(u, d, s, Some(o))),
            Cmd::FxProc(_, _, _, None) => None,
            Cmd::LoopGrab(mut b, tag) => {
                e.looprec.copy_loop(&mut b);
                Some(Cmd::LoopGrab(b, tag))
            }
            Cmd::LaneGrab(i, k, mut b, tag) => {
                match e.loopdecks[i].as_ref() {
                    Some(ld) => ld.lanes[k].rec.copy_loop(&mut b),
                    None => b.truncate(0),
                }
                Some(Cmd::LoopGrab(b, tag))
            }
            Cmd::LoopBufs(b) => {
                let old = e.looprec.swap_buffers(*b);
                Some(Cmd::LoopBufs(Box::new(old)))
            }
            Cmd::LoopLoad(l) => {
                let l = *l;
                let old = e.looprec.install(l.bufs, l.len, l.beats);
                Some(Cmd::LoopLoad(Box::new(LoopLoad { bufs: old, len: 0, beats: 0.0, trim: (0, 0) })))
            }
            Cmd::LoopDeck(i, ld) => std::mem::replace(&mut e.loopdecks[i], ld).map(|o| Cmd::LoopDeck(i, Some(o))),
            Cmd::LaneBufs(i, k, mut b) => {
                // (the old buffers go back in the same envelope: nothing is allocated here)
                if let Some(ld) = e.loopdecks[i].as_mut() {
                    let new = std::mem::replace(&mut *b, [Vec::new(), Vec::new(), Vec::new()]);
                    *b = ld.lanes[k].rec.swap_buffers(new);
                }
                Some(Cmd::LaneBufs(i, k, b))
            }
            Cmd::LaneLoad(i, k, mut l) => {
                let playing = e.loopdecks[i].as_ref().is_some_and(|ld| ld.lanes[k].rec.state == looprec::State::Ready && ld.lanes[k].rec.playing);
                if playing {
                    // HV-156: into a PLAYING loop: kept aside, swapped in on the next bar; a swap that was already waiting goes back
                    e.loopdecks[i].as_mut().and_then(|ld| ld.lanes[k].rec.queue_swap(l)).map(|old| Cmd::LaneLoad(i, k, old))
                } else {
                    if let Some(ld) = e.loopdecks[i].as_mut() {
                        let lane = &mut ld.lanes[k];
                        lane.rec.drop_pending();
                        let bufs = std::mem::take(&mut l.bufs);
                        l.bufs = lane.rec.install(bufs, l.len, l.beats);
                        lane.rec.set_trim_raw(l.trim);
                        // a loop from the list plays on the Master Clock, as the Loop Recorder's does: no source deck, no hand-over in progress
                        lane.rec.lock_deck = -1;
                        lane.ctx.ramp = false;
                        lane.ctx.track_id = 0;
                        lane.ctx.expect = None;
                        l.len = 0;
                    }
                    Some(Cmd::LaneLoad(i, k, l))
                }
            }
            Cmd::LaneOp(i, k, op) => {
                if let LaneOp::Record { bpm, sr } = op {
                    // (HV-156 (5): on an empty loop the Record button first picks what the loop locks to, as the Loop Recorder's does)
                    e.lane_record(i, k, bpm, sr);
                } else if let Some(ld) = e.loopdecks[i].as_mut() {
                    let lane = &mut ld.lanes[k];
                    match op {
                        LaneOp::Record { .. } => {}
                        LaneOp::Play => lane.rec.play_button(),
                        LaneOp::Trigger { instant } => lane.rec.trigger(instant),
                        LaneOp::Delete => lane.rec.delete(),
                        LaneOp::UndoRedo => {
                            // on an empty row UNDO brings a deleted loop back
                            if !lane.rec.restore_kept() {
                                lane.rec.undo_redo();
                            }
                        }
                        LaneOp::ReleaseKept => {
                            lane.rec.release_kept();
                        }
                        LaneOp::Trim { start, end } => lane.rec.set_trim(start, end),
                        LaneOp::TrimUndo => {
                            lane.rec.trim_undo();
                        }
                        LaneOp::Size(n) => lane.rec.size = n,
                        LaneOp::Source(s) => lane.rec.source = s,
                        LaneOp::DryWet(v) => lane.rec.dry_wet = v,
                        LaneOp::GainDb(v) => lane.rec.gain_db = v,
                        LaneOp::Decay(v) => lane.rec.decay = v,
                        LaneOp::RecLatency(v) => lane.rec.rec_latency = v,
                        LaneOp::Level(v) => lane.level = v,
                        LaneOp::Mute(m) => lane.mute = m,
                        LaneOp::SrcDeck(d) => lane.src_deck = d,
                    }
                }
                None
            }
            Cmd::Tone(t) => {
                e.tone = t;
                None
            }
            Cmd::LoopOp(op) => {
                match op {
                    LrOp::Record { bpm, sr } => e.loop_record(bpm, sr),
                    LrOp::Lock(d) => e.loop_lock(d),
                    LrOp::Play => e.looprec.play_button(),
                    LrOp::Delete => e.looprec.delete(),
                    LrOp::UndoRedo => e.looprec.undo_redo(),
                }
                None
            }
            Cmd::AuxRing(r) => std::mem::replace(&mut e.aux_ring, r).map(|o| Cmd::AuxRing(Some(o))),
            Cmd::RecFeed(r) => std::mem::replace(&mut e.rec_feed, r).map(|o| Cmd::RecFeed(Some(o))),
        };
        if let Some(o) = old {
            self.throw(o);
        }
    }
}

/// Where the engine waits between the callbacks of a main stream. Each callback takes it out for
/// the length of one call and puts it back; the audio supervisor takes it for good when it closes
/// the stream, or finds it stalled. Atomics only, so the callback never locks or allocates.
///
/// Once the supervisor holds the engine no callback is inside it (a callback holds the only
/// pointer while it renders), and every later callback (one from a stalled stream that wakes up
/// after all) finds the slot empty and plays silence. The slot itself lives as long as anyone
/// holds it, the callback included, so a late callback never touches freed memory.
pub struct EngineSlot {
    /// The engine (from `Box::into_raw`) while it waits here; null while a callback has it, before
    /// it is put in, and after the supervisor took it.
    engine: AtomicPtr<RtEngine>,
    /// Set when the supervisor takes the engine: callbacks no longer take it out.
    revoked: AtomicBool,
    /// Callbacks so far, rendered or silent: the supervisor's watchdog looks at it.
    beats: AtomicU64,
    /// Frames of the latest callback.
    frames: AtomicU32,
    /// Callbacks in which the engine panicked (caught: that callback plays silence and the engine
    /// stays in the slot); the supervisor logs them.
    panics: AtomicU32,
}

// the engine is handed between threads through the slot
const _: fn() = || {
    fn send<T: Send>() {}
    send::<RtEngine>();
};

impl EngineSlot {
    /// An empty slot for a new stream (callbacks play silence until the engine is put in).
    pub fn new() -> Arc<EngineSlot> {
        Arc::new(EngineSlot { engine: AtomicPtr::new(std::ptr::null_mut()), revoked: AtomicBool::new(false), beats: AtomicU64::new(0), frames: AtomicU32::new(0), panics: AtomicU32::new(0) })
    }

    /// Put the engine in (once, after the stream opened).
    pub fn put(&self, rt: Box<RtEngine>) {
        let old = self.engine.swap(Box::into_raw(rt), AcqRel);
        debug_assert!(old.is_null(), "the slot had an engine already");
    }

    /// One callback: render with the engine, or silence when it is not here (not put in yet, or
    /// taken by the supervisor). Returns whether it rendered.
    pub fn render(&self, out: &mut [f32], channels: usize) -> bool {
        self.beats.fetch_add(1, Relaxed);
        self.frames.store((out.len() / channels.max(1)) as u32, Relaxed);
        if self.revoked.load(Acquire) {
            out.fill(0.0);
            return false;
        }
        let p = self.engine.swap(std::ptr::null_mut(), Acquire);
        if p.is_null() {
            out.fill(0.0);
            return false;
        }
        // SAFETY: `p` came out of the slot, which leaves it null: this callback holds the only
        // pointer to the engine until it puts it back.
        //
        // A panic in the engine must not leave the callback: an ASIO driver's callback is
        // `extern "C"` (unwinding out of it ends the program), and on any other driver it would end
        // the stream's thread with the engine's pointer taken out of the slot and never put back
        // (the supervisor would then have no engine to reopen with). Nothing is allocated unless
        // one happens.
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { (*p).process(out, channels) })).is_ok();
        self.engine.store(p, Release);
        if !ok {
            out.fill(0.0);
            self.panics.fetch_add(1, Relaxed);
        }
        ok
    }

    /// Callbacks whose engine panicked so far.
    pub fn panics(&self) -> u32 {
        self.panics.load(Relaxed)
    }

    /// The supervisor takes the engine for good: callbacks stop taking it out, and one that has it
    /// now is waited for (up to `wait`). None when that callback does not let go.
    pub fn take(&self, wait: Duration) -> Option<Box<RtEngine>> {
        self.revoked.store(true, SeqCst);
        let until = Instant::now() + wait;
        loop {
            let p = self.engine.swap(std::ptr::null_mut(), AcqRel);
            if !p.is_null() {
                // SAFETY: the pointer came from `Box::into_raw` in `put`, and taking it out of the
                // slot leaves no other pointer to it (callbacks see the slot empty from now on).
                return Some(unsafe { Box::from_raw(p) });
            }
            if Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    /// Callbacks so far (rendered or silent).
    pub fn beats(&self) -> u64 {
        self.beats.load(Relaxed)
    }

    /// Frames of the latest callback (0 before the first).
    pub fn frames(&self) -> u32 {
        self.frames.load(Relaxed)
    }

    /// Look at the engine as a callback would (tests).
    #[cfg(test)]
    pub fn peek<R>(&self, f: impl FnOnce(&mut RtEngine) -> R) -> Option<R> {
        let p = self.engine.swap(std::ptr::null_mut(), Acquire);
        if p.is_null() {
            return None;
        }
        // SAFETY: as in `render`.
        let r = f(unsafe { &mut *p });
        self.engine.store(p, Release);
        Some(r)
    }
}

impl Drop for EngineSlot {
    fn drop(&mut self) {
        let p = *self.engine.get_mut();
        if !p.is_null() {
            // SAFETY: nobody else holds the slot any more, so the engine in it is ours.
            drop(unsafe { Box::from_raw(p) });
        }
    }
}

/// An edit of the user interface the audio thread has not taken yet (put back on top of each
/// newer status).
#[derive(Clone, Copy, Debug)]
enum Edit {
    Deck(usize, DeckField),
    Pos(usize, f64, Option<u64>),
    Flux(usize, Option<f64>, u64),
    Eng(EngField),
    Lr(LrField),
}

/// The user interface's side of the link.
pub struct Link {
    tx: Producer<Cmd>,
    pub cmd_tx: combine_engine::cmd_ring::CommandTx,
    trash: Consumer<Cmd>,
    status: triple_buffer::Output<Snap>,
    /// What the audio engine holds, as far as the user interface knows (the newest status with
    /// the edits in flight on top).
    base: Snap,
    fx_base: [FxVals; NUNITS],
    rack_base: RackVals,
    tracks: [Option<Arc<Track>>; NDECKS],
    /// HV-081: the stems the audio decks were given.
    stems: [Option<Stems>; NDECKS],
    /// HV-103: the key lock engine the audio decks' key locks were made with.
    kl_engine: crate::stretch::KeyEngine,
    remix: [Option<Arc<crate::remix::RemixSet>>; NDECKS],
    preview: Option<Arc<Track>>,
    cues: [Vec<CuePoint>; NDECKS],
    grids: [Grid; NDECKS],
    /// Effect instances the audio engine has, per unit, channel, slot.
    procs: [[[Option<FxKind>; 3]; fx::NCH]; NUNITS],
    loop_cap: usize,
    /// HV-156: which decks the audio engine holds a Loop Deck's loops for.
    ld_present: [bool; NDECKS],
    pending: VecDeque<(u64, Edit)>,
    /// Commands handed over so far (sent, or waiting for room in the queue).
    sent: u64,
    /// The Pattern Players' hits in the newest status.
    pp: [(u32, f64); NUNITS],
    /// The decks' and stems' levels in the newest status.
    lv: [(Level, [Level; 4]); NDECKS],
    waiting: VecDeque<Vec<Cmd>>,
    ops: Vec<Cmd>,
    grabs: Vec<(u64, Vec<[f32; 2]>)>,
    /// Frames rendered at the status the mirror shows.
    frames: u64,
    /// HV-192 diagnostic: the health events for a deck's playing state and its stems.
    watch: crate::playdiag::Watch,
}

/// Make the two sides for `engine`, which goes to the audio thread. The user interface's mirror
/// must start out the same (both made by `Engine::new` with the same rate).
pub fn pair(mut engine: Engine) -> (Link, RtEngine) {
    // the key lock stretchers are made here, off the audio thread
    engine.stretch_prepare();
    // HV-094: the Multi-Core Processing workers
    engine.pool_prepare();
    let (tx, rx) = RingBuffer::new(CMD_QUEUE);
    let (cmd_tx, cmd_rx) = combine_engine::cmd_ring::channel(CMD_QUEUE);
    let (ttx, trx) = RingBuffer::new(TRASH_QUEUE);
    let snap = Snap::read(&engine, 0, 0);
    let (sin, sout) = triple_buffer::triple_buffer(&snap);
    let link = Link {
        tx,
        cmd_tx,
        trash: trx,
        status: sout,
        base: snap,
        fx_base: std::array::from_fn(|u| FxVals::read(&engine.fx.units[u])),
        rack_base: RackVals::read(&engine.fx),
        tracks: std::array::from_fn(|i| engine.decks[i].track.clone()),
        stems: std::array::from_fn(|_| None),
        kl_engine: crate::stretch::key_engine(),
        remix: std::array::from_fn(|_| None),
        preview: engine.preview.clone(),
        cues: std::array::from_fn(|i| engine.decks[i].cues.clone()),
        grids: std::array::from_fn(|i| engine.decks[i].grid.clone()),
        procs: std::array::from_fn(|u| std::array::from_fn(|d| std::array::from_fn(|s| engine.fx.units[u].proc_kind(d, s)))),
        ld_present: std::array::from_fn(|i| engine.loopdecks[i].is_some()),
        loop_cap: engine.looprec.capacity(),
        pending: VecDeque::new(),
        sent: 0,
        pp: [(0, 0.0); NUNITS],
        lv: [(Level::default(), [Level::default(); 4]); NDECKS],
        waiting: VecDeque::new(),
        ops: Vec::new(),
        grabs: Vec::new(),
        frames: 0,
        watch: crate::playdiag::Watch::new(),
    };
    let rt = RtEngine { engine, rx, cmd_rx, trash: ttx, status: sin, applied: 0, frames: 0, lim_min: 1.0, stats: Arc::new(Stats::default()) };
    (link, rt)
}

fn same_track(a: &Option<Arc<Track>>, b: &Option<Arc<Track>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl Link {
    /// HV-114: put a stored loop (already fitted to the Master Clock) into the LOOP RECORDER: the buffers are made here,
    /// at least as large as the recorder's capacity so a later recording needs no new ones.
    pub fn load_loop(&mut self, samples: Vec<[f32; 2]>, beats: f64) {
        let len = samples.len();
        let cap = self.loop_cap.max(len);
        self.loop_cap = cap;
        let mut a = samples;
        a.resize(cap, [0.0; 2]);
        self.send(Cmd::LoopLoad(Box::new(LoopLoad { bufs: [a, vec![[0.0; 2]; cap], vec![[0.0; 2]; cap]], len, beats, trim: (0, 0) })));
    }

    /// Queue a command that is not a plain change of the mirror (a button of the LOOP RECORDER,
    /// a new Input Aux or recorder ring). Sent with the next `push`, after the frame's changes.
    pub fn send(&mut self, c: Cmd) {
        self.ops.push(c);
    }

    /// HV-156 (6): put a stored loop (already fitted to the Master Clock) into loop `lane` of the Loop Deck on `deck`: the buffers are made here, at
    /// least `cap` frames (the loop's capacity) so that a later recording needs no new ones.
    pub fn load_lane(&mut self, deck: usize, lane: usize, samples: Vec<[f32; 2]>, beats: f64, cap: usize) {
        self.load_lane_trim(deck, lane, samples, beats, cap, (0, 0));
    }
    /// `load_lane` with the loop's trims (start, end: sixteenths of a beat) from the store.
    pub fn load_lane_trim(&mut self, deck: usize, lane: usize, samples: Vec<[f32; 2]>, beats: f64, cap: usize, trim: (u16, u16)) {
        let len = samples.len();
        let cap = cap.max(len);
        let mut a = samples;
        a.resize(cap, [0.0; 2]);
        self.ops.push(Cmd::LaneLoad(deck, lane, Box::new(LoopLoad { bufs: [a, vec![[0.0; 2]; cap], vec![[0.0; 2]; cap]], len, beats, trim })));
    }

    /// HV-156: a button of one loop of a Loop Deck. Record first sends that loop's buffers, made here (the recorder only resizes them when
    /// they are too small, which would allocate on the audio thread).
    pub fn lane_op(&mut self, deck: usize, lane: usize, op: LaneOp, size: u32) {
        if let LaneOp::Record { bpm, sr } = op {
            let n = LoopRec::capacity_for(size, bpm, sr);
            self.ops.push(Cmd::LaneBufs(deck, lane, Box::new([vec![[0.0; 2]; n], vec![[0.0; 2]; n], vec![[0.0; 2]; n]])));
        }
        self.ops.push(Cmd::LaneOp(deck, lane, op));
    }

    /// HV-020: loop copies that came back (`Cmd::LoopGrab`), with their tags.
    pub fn take_grabs(&mut self) -> Vec<(u64, Vec<[f32; 2]>)> {
        std::mem::take(&mut self.grabs)
    }

    /// Each FX unit's Pattern Player hits and the clock beat of the last, as the audio thread
    /// last reported (test runs log them).
    pub fn pp_hits(&self) -> [(u32, f64); NUNITS] {
        self.pp
    }

    /// Each deck's output level and its stems', as the audio thread last reported.
    pub fn levels(&self) -> [(Level, [Level; 4]); NDECKS] {
        self.lv
    }

    /// Commands not yet taken by the audio thread (sent or waiting), for tests and the log.
    pub fn backlog(&self) -> usize {
        self.pending.len().max(self.waiting.iter().map(|b| b.len()).sum())
    }

    /// Start of a frame: send what changed outside the last frame, then show the newest status.
    pub fn pull(&mut self, e: &mut Engine) {
        self.push(e);
        while let Ok(c) = self.trash.pop() {
            if let Cmd::LoopGrab(b, tag) = c {
                self.grabs.push((tag, *b));
            }
        }
        if !self.status.update() {
            return;
        }
        let s = *self.status.output_buffer();
        while self.pending.front().is_some_and(|(i, _)| *i < s.applied) {
            self.pending.pop_front();
        }
        for (d, (v, dvs_out)) in e.decks.iter_mut().zip(s.decks.iter().zip(s.dvs.iter())) {
            v.write(d);
            d.dvs_state = *dvs_out;
        }
        s.eng.write(e);
        s.lr.write(&mut e.looprec);
        for i in 0..NDECKS {
            if let (Some(ld), Some(vals)) = (e.loopdecks[i].as_mut(), s.ld[i].as_ref()) {
                for k in 0..crate::loopdeck::LANES {
                    vals[k].write(&mut ld.lanes[k].rec);
                    if let Some(x) = s.ldx[i].as_ref() {
                        (ld.lanes[k].ctx.ho_count, ld.lanes[k].ctx.ho_rate, ld.lanes[k].ctx.ho_jump, ld.lanes[k].ctx.in_peak) = x[k];
                    }
                }
            }
        }
        e.limiters[0].min_gain = s.lim_min_gain;
        self.frames = s.frames;
        self.pp = s.pp;
        self.lv = s.lv;
        // our own changes still on their way stay visible
        for (_, ed) in self.pending.iter() {
            match *ed {
                Edit::Deck(i, f) => f.apply(&mut e.decks[i]),
                Edit::Pos(i, p, at) => {
                    let sr = e.out_sr;
                    let d = &mut e.decks[i];
                    d.pos = match at {
                        Some(at) => catch_up(d, p, at, s.frames, sr),
                        None => p,
                    };
                }
                Edit::Flux(i, f, at) => {
                    let sr = e.out_sr;
                    let d = &mut e.decks[i];
                    d.flux_pos = f.map(|v| flux_catch_up(d, v, at, s.frames, sr));
                }
                Edit::Eng(f) => f.apply(e),
                Edit::Lr(f) => f.apply(&mut e.looprec),
            }
        }
        let truth: [bool; NDECKS] = std::array::from_fn(|i| s.decks[i].playing);
        let now = std::time::Instant::now();
        self.watch.look(&s.diag, &truth, &mut e.decks, now);
        self.watch.loops(&s.lv, &s.ld, now);
        self.watch.master(&s.eng, &s.decks, &s.ld, now);
        self.watch.keylock(&s.eng, &s.decks, &s.ld, now);
        self.watch.fx_state(e, now);
        self.base.decks = std::array::from_fn(|i| DeckVals::read(&e.decks[i]));
        self.base.eng = EngVals::read(e);
        self.base.lr = LrVals::read(&e.looprec);
    }

    /// End of a frame: send every change of the mirror as one batch.
    pub fn push(&mut self, e: &mut Engine) {
        let mut out: Vec<Cmd> = Vec::new();
        let mut edits: Vec<(u64, Edit)> = Vec::new();
        let first = self.sent;
        let at = self.frames;
        for i in 0..NDECKS {
            // HV-168: this mirror is linked to an audio thread, and what a stab press did is sent now
            e.decks[i].linked = true;
            e.decks[i].stab_unsent = false;
            let (b, a) = (self.base.decks[i], DeckVals::read(&e.decks[i]));
            if b == a {
                continue;
            }
            let keep = keeps_phase(&b, &a, &e.decks[i]);
            b.diff(&a, |f| {
                let n = first + out.len() as u64;
                let (c, ed) = match f {
                    DeckField::pos(p) => (Cmd::Pos(i, p, keep.then_some(at)), Edit::Pos(i, p, keep.then_some(at))),
                    DeckField::flux_pos(fp) => (Cmd::Flux(i, fp, at), Edit::Flux(i, fp, at)),
                    f => (Cmd::Deck(i, f), Edit::Deck(i, f)),
                };
                out.push(c);
                edits.push((n, ed));
            });
            self.base.decks[i] = a;
        }
        let a = EngVals::read(e);
        self.base.eng.diff(&a, |f| {
            edits.push((first + out.len() as u64, Edit::Eng(f)));
            out.push(Cmd::Eng(f));
        });
        self.base.eng = a;
        let a = LrVals::read(&e.looprec);
        self.base.lr.diff(&a, |f| {
            edits.push((first + out.len() as u64, Edit::Lr(f)));
            out.push(Cmd::Lr(f));
        });
        self.base.lr = a;
        for u in 0..NUNITS {
            let a = FxVals::read(&e.fx.units[u]);
            self.fx_base[u].diff(&a, |f| out.push(Cmd::Fx(u, f)));
            self.fx_base[u] = a;
        }
        let a = RackVals::read(&e.fx);
        self.rack_base.diff(&a, |f| out.push(Cmd::Rack(f)));
        self.rack_base = a;
        // HV-103: another key lock engine was chosen: every deck gets new key locks (and stems new
        // stretchers), made here, off the audio thread
        let now = crate::stretch::key_engine();
        if now != self.kl_engine {
            self.kl_engine = now;
            for i in 0..NDECKS {
                out.push(Cmd::Keylock(i, Some(Box::new(crate::stretch::Keylock::new(e.out_sr)))));
                if let Some(st) = e.decks[i].stems.clone() {
                    out.push(Cmd::Stems(i, Some(StemPack::new(st, e.out_sr))));
                }
            }
        }
        // the big things, handed over when they change
        for i in 0..NDECKS {
            let d = &e.decks[i];
            if !same_track(&self.tracks[i], &d.track) {
                self.tracks[i] = d.track.clone();
                out.push(Cmd::Track(i, d.track.clone()));
            }
            // HV-081: the stems with their stretchers, made here (after the song they belong to)
            let same_stems = match (&self.stems[i], &d.stems) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if !same_stems {
                self.stems[i] = d.stems.clone();
                out.push(Cmd::Stems(i, d.stems.clone().map(|st| StemPack::new(st, e.out_sr))));
            }
            let same_remix = match (&self.remix[i], &d.remix) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if !same_remix {
                self.remix[i] = d.remix.clone();
                out.push(Cmd::Remix(i, d.remix.clone()));
            }
            if self.cues[i] != d.cues {
                self.cues[i] = d.cues.clone();
                out.push(Cmd::Cues(i, d.cues.clone()));
            }
            if self.grids[i] != d.grid {
                self.grids[i] = d.grid.clone();
                out.push(Cmd::Grid(i, d.grid.clone()));
            }
        }
        // HV-156: a deck that became a Loop Deck gets its own loops on the audio side (made here, never on the audio thread); one that
        // stopped being one has them taken off (they come back through the trash and are dropped here)
        for i in 0..NDECKS {
            let want = e.decks[i].loopdeck && e.loopdecks[i].is_some();
            if want && !self.ld_present[i] {
                self.ld_present[i] = true;
                out.push(Cmd::LoopDeck(i, Some(Box::new(crate::loopdeck::LoopDeck::new_for_engine(e.out_sr)))));
            } else if !want && self.ld_present[i] {
                self.ld_present[i] = false;
                out.push(Cmd::LoopDeck(i, None));
            }
        }
        if !same_track(&self.preview, &e.preview) {
            self.preview = e.preview.clone();
            out.push(Cmd::Preview(e.preview.clone()));
        }
        // effect instances for channels assigned to a unit (as FxRack::prepare does), made here
        for u in 0..e.fx.count() {
            let unit = &e.fx.units[u];
            // a Pattern Player unit needs no effect instances (its kit is static, pattern.rs)
            if unit.routing == FxRouting::Send || unit.mode == FxMode::PatternPlayer {
                continue;
            }
            for d in 0..NDECKS {
                if !e.decks[d].fx[u] {
                    continue;
                }
                for s in 0..3 {
                    let want = unit.kinds[s];
                    if (s == 0 || unit.mode == FxMode::Group) && self.procs[u][d][s] != Some(want) {
                        self.procs[u][d][s] = Some(want);
                        out.push(Cmd::FxProc(u, d, s, Some(Box::new(FxProc::new(want, e.out_sr)))));
                    }
                }
            }
        }
        for c in std::mem::take(&mut self.ops) {
            if let Cmd::LoopOp(LrOp::Record { bpm, sr }) = c {
                // a recording needs buffers of its length: made here, before the button
                let n = LoopRec::capacity_for(e.looprec.size, bpm, sr);
                if n > self.loop_cap {
                    self.loop_cap = n;
                    out.push(Cmd::LoopBufs(Box::new([vec![[0.0; 2]; n], vec![[0.0; 2]; n], vec![[0.0; 2]; n]])));
                }
            }
            out.push(c);
        }
        if out.is_empty() {
            self.flush();
            return;
        }
        self.sent += out.len() as u64;
        self.pending.extend(edits);
        self.waiting.push_back(out);
        self.flush();
    }

    /// Hand waiting batches to the queue, each in one piece (the audio thread never sees half a
    /// frame's changes); one larger than the whole queue goes in parts.
    fn flush(&mut self) {
        while let Some(b) = self.waiting.front_mut() {
            let room = self.tx.slots();
            let n = if b.len() <= room {
                b.len()
            } else if b.len() > CMD_QUEUE && room > 0 {
                room
            } else {
                return;
            };
            if let Ok(chunk) = self.tx.write_chunk_uninit(n) {
                chunk.fill_from_iter(b.drain(..n));
            }
            if b.is_empty() {
                self.waiting.pop_front();
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::engine::LOOP_SIZES;
    use std::sync::Mutex;

    /// A click track: a short burst on every beat (`bpm`, grid from frame 0).
    pub fn clicks(secs: f64, bpm: f64) -> Arc<Track> {
        let sr = 44100usize;
        let frames = (secs * sr as f64) as usize;
        let beat = 60.0 / bpm * sr as f64;
        let mut data = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let ph = (i as f64 % beat) / sr as f64;
            let v = if ph < 0.02 { 0.4 * (2.0 * std::f64::consts::PI * 880.0 * ph).sin() as f32 } else { 0.0 };
            data.push(v);
            data.push(v);
        }
        Arc::new(Track {
            title: "clicks".into(),
            artist: String::new(),
            sr: sr as u32,
            data,
            frames,
            bpm,
            grid_offset: 0.0,
            auto_bpm: bpm,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
            key: None,
        })
    }

    pub fn phase_gap(e: &Engine, a: usize, b: usize) -> f64 {
        let dp = (e.decks[a].phase() - e.decks[b].phase()).abs();
        if dp > 0.5 { 1.0 - dp } else { dp }
    }

    #[test]
    fn a_start_command_on_a_covered_deck_never_sets_the_playing_flag() {
        let mut ui = Engine::new(44100.0);
        let (mut link, mut rt) = pair(Engine::new(44100.0));
        ui.decks[2].load(clicks(20.0, 120.0), Some(2));
        ui.decks[2].covered = true;
        link.push(&mut ui);
        ui.decks[2].playing = true; // a start from any route
        link.push(&mut ui);
        rt.apply_commands();
        assert!(!rt.engine.decks[2].playing && rt.engine.decks[2].start_refused, "refused in the command handler, before any render");
        let mut buf = vec![0.0f32; 2 * 512];
        rt.process(&mut buf, 2);
        assert!(buf.iter().all(|x| *x == 0.0) && !rt.engine.decks[2].playing && rt.engine.decks[2].track.is_some());
        link.pull(&mut ui);
        assert!(!ui.decks[2].playing, "the next state read says stopped");
    }

    #[test]
    fn changes_reach_the_audio_engine_and_status_comes_back() {
        let mut ui = Engine::new(44100.0);
        let (mut link, mut rt) = pair(Engine::new(44100.0));
        ui.decks[0].load(clicks(20.0, 120.0), Some(0));
        ui.decks[0].playing = true;
        ui.decks[0].eq[1] = 0.2;
        ui.xfader = -0.5;
        ui.fx.units[0].dw = 0.9;
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 512];
        rt.process(&mut buf, 2);
        let e = &rt.engine;
        assert!(e.decks[0].track.is_some() && e.decks[0].playing);
        assert_eq!((e.decks[0].eq[1], e.xfader, e.fx.units[0].dw), (0.2, -0.5, 0.9));
        assert!(e.decks[0].pos > 500.0, "rendered {}", e.decks[0].pos);
        assert!(buf.iter().any(|x| x.abs() > 0.01), "silent");
        // the status: the playhead moved and the tempo master was picked on the audio thread
        link.pull(&mut ui);
        assert_eq!(ui.decks[0].pos, rt.engine.decks[0].pos);
        assert_eq!(ui.master_deck, Some(0));
        // an edit not yet taken stays visible over a newer status that does not have it
        rt.process(&mut buf, 2);
        ui.decks[0].volume = 0.3;
        link.push(&mut ui);
        link.pull(&mut ui);
        assert_eq!((ui.decks[0].volume, rt.engine.decks[0].volume), (0.3, 1.0));
        assert_eq!(ui.decks[0].pos, rt.engine.decks[0].pos, "the rest of the status is shown");
        rt.process(&mut buf, 2);
        link.pull(&mut ui);
        assert_eq!((ui.decks[0].volume, rt.engine.decks[0].volume), (0.3, 0.3));
        assert_eq!(link.backlog(), 0);
        // a replaced track comes back to be dropped here
        let old = ui.decks[0].track.clone().unwrap();
        ui.decks[0].load(clicks(5.0, 100.0), Some(1));
        link.push(&mut ui);
        rt.process(&mut buf, 2);
        assert_eq!(Arc::strong_count(&old), 2, "held here and by the trash on its way back");
        link.pull(&mut ui);
        assert_eq!(Arc::strong_count(&old), 1, "dropped by the user interface");
    }

    #[test]
    fn a_beat_jump_keeps_the_phase_while_in_flight() {
        let mut ui = Engine::new(44100.0);
        let (mut link, mut rt) = pair(Engine::new(44100.0));
        let mut buf = vec![0.0f32; 2 * 512];
        ui.quant = false;
        ui.decks[0].load(clicks(60.0, 120.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        for _ in 0..20 {
            rt.process(&mut buf, 2);
        }
        link.pull(&mut ui);
        let ph = ui.decks[0].phase();
        // jump 4 beats; the audio thread renders twice before it takes the jump
        ui.push_switches();
        ui.decks[0].beat_jump(4.0);
        rt.process(&mut buf, 2);
        rt.process(&mut buf, 2);
        link.push(&mut ui);
        rt.process(&mut buf, 2);
        let e = &rt.engine.decks[0];
        let expect = (ph + 3.0 * 512.0 / 22050.0).rem_euclid(1.0);
        assert!((e.phase() - expect).abs() < 1e-6, "phase {} want {expect}", e.phase());
        // without QUANT a plain seek lands where it was asked
        ui.decks[0].seek_to(44100.0 * 10.3);
        let want = ui.decks[0].pos;
        link.push(&mut ui);
        rt.process(&mut buf, 2);
        assert!((rt.engine.decks[0].pos - (want + 512.0)).abs() < 1e-6, "{} want {}", rt.engine.decks[0].pos, want + 512.0);
    }

    #[test]
    fn hv099_the_audio_thread_makes_a_quantized_jump_on_its_beat() {
        let mut ui = Engine::new(44100.0);
        let (mut link, mut rt) = pair(Engine::new(44100.0));
        let mut buf = vec![0.0f32; 2 * 512];
        ui.decks[0].load(clicks(60.0, 120.0), Some(0));
        ui.decks[0].playing = true;
        ui.push_switches();
        link.push(&mut ui);
        for _ in 0..20 {
            rt.process(&mut buf, 2);
        }
        link.pull(&mut ui);
        // the hotcue at beat 40, pressed on a mirror that is a block behind the audio thread
        let mut c = crate::grid::CuePoint::new(crate::grid::CueType::Cue, 40.0 * 22050.0, 0.0);
        c.hotcue = Some(0);
        ui.decks[0].cues.push(c);
        ui.decks[0].hotcue_down(0);
        ui.decks[0].hotcue_up(0);
        let q = ui.decks[0].qjump.unwrap();
        rt.process(&mut buf, 2);
        link.push(&mut ui);
        let mut fired = None;
        for k in 0..100 {
            let before = rt.engine.decks[0].pos;
            rt.process(&mut buf, 2);
            if rt.engine.decks[0].qjump.is_none() && fired.is_none() {
                fired = Some((k, before));
            }
        }
        let (k, before) = fired.expect("the jump was made");
        assert!(before < q.fire && q.fire <= before + 512.0, "made in the block that reached the beat");
        link.pull(&mut ui);
        assert!(ui.decks[0].qjump.is_none(), "the mirror hears of it");
        // the playhead goes on with the phase an uninterrupted deck would have
        let d = &rt.engine.decks[0];
        let want = d.grid.phase(before + (100 - k) as f64 * 512.0);
        let dp = (d.grid.phase(d.pos) - want).rem_euclid(1.0);
        assert!(d.pos > q.target && dp.min(1.0 - dp) * 22050.0 < 1e-3, "{} samples off", dp.min(1.0 - dp) * 22050.0);
    }

    #[test]
    fn a_stored_loop_is_put_into_the_loop_recorder_with_buffers_made_off_the_audio_thread() {
        // HV-114: Cmd::LoopLoad carries the buffers; the recorder plays the loop at once and the mirror shows it
        let mut ui = Engine::new(1000.0);
        let (mut link, mut rt) = pair(Engine::new(1000.0));
        link.load_loop(vec![[0.5, 0.5]; 1000], 2.0);
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 100];
        rt.process(&mut buf, 2);
        assert_eq!(rt.engine.looprec.state, looprec::State::Ready);
        assert_eq!(rt.engine.looprec.len, 1000);
        assert!(rt.engine.looprec.playing && !rt.engine.looprec.overdub);
        assert_eq!(rt.engine.looprec.capacity(), 1000);
        link.pull(&mut ui);
        assert_eq!(ui.looprec.state, looprec::State::Ready, "the mirror shows the loop that was brought back");
        assert_eq!(ui.looprec.len, 1000);
    }

    #[test]
    fn loop_recorder_buffers_are_made_off_the_audio_thread() {
        let mut ui = Engine::new(1000.0);
        let (mut link, mut rt) = pair(Engine::new(1000.0));
        ui.looprec.size = 4;
        link.send(Cmd::LoopOp(LrOp::Record { bpm: 120.0, sr: 1000.0 }));
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 500];
        rt.process(&mut buf, 2);
        assert_eq!(rt.engine.looprec.capacity(), LoopRec::capacity_for(4, 120.0, 1000.0));
        assert_eq!(rt.engine.looprec.state, looprec::State::Recording);
        for _ in 0..4 {
            rt.process(&mut buf, 2);
        }
        link.pull(&mut ui);
        assert_eq!(ui.looprec.state, looprec::State::Ready, "the mirror shows the audio side's loop");
        assert!((ui.looprec.len as i64 - 2000).abs() <= 2, "4 beats of 500 frames, ended by the clock: {}", ui.looprec.len);
        assert_eq!(ui.looprec.capacity(), 0, "the mirror holds no audio");
    }

    #[test]
    fn a_finished_loop_comes_back_through_the_link_for_the_loop_store() {
        // HV-114 as the user interface does it: the first pass ends, a copy is asked for, and it comes back filled
        let mut ui = Engine::new(1000.0);
        let (mut link, mut rt) = pair(Engine::new(1000.0));
        ui.looprec.size = 4;
        link.send(Cmd::LoopOp(LrOp::Record { bpm: 120.0, sr: 1000.0 }));
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 500];
        for _ in 0..5 {
            rt.process(&mut buf, 2);
            link.pull(&mut ui);
        }
        assert_eq!(ui.looprec.state, looprec::State::Ready);
        link.send(Cmd::LoopGrab(Box::new(vec![[0.0; 2]; ui.looprec.len]), 1 << 40));
        link.push(&mut ui);
        rt.process(&mut buf, 2);
        link.pull(&mut ui);
        let got = link.take_grabs();
        assert_eq!(got.len(), 1, "the copy came back");
        assert_eq!(got[0].0, 1 << 40);
        assert!((got[0].1.len() as i64 - 2000).abs() <= 2, "the whole loop: {}", got[0].1.len());
    }

    #[test]
    fn the_buttons_record_clear_and_record_again_with_nothing_left_of_the_first_loop() {
        // the user's path through the on-screen buttons, the X1 and the keyboard (all send these ops): Record, the first
        // pass ends, DEL, Record again: a fresh first pass, then a Record on the ready loop overdubs only when pressed
        let sr = 44100.0;
        let mut ui = Engine::new(sr);
        let (mut link, mut rt) = pair(Engine::new(sr));
        ui.decks[0].load(clicks(30.0, 120.0), Some(0));
        ui.decks[0].playing = true;
        ui.looprec.size = 4;
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 441];
        let run = |rt: &mut RtEngine, link: &mut Link, ui: &mut Engine, blocks: usize, buf: &mut Vec<f32>| {
            for _ in 0..blocks {
                rt.process(buf, 2);
                link.pull(ui);
            }
        };
        let bpm = 120.0;
        link.send(Cmd::LoopOp(LrOp::Record { bpm, sr }));
        link.push(&mut ui);
        run(&mut rt, &mut link, &mut ui, 400, &mut buf); // 4 s: the 2 s pass ended on its own
        assert_eq!(rt.engine.looprec.state, looprec::State::Ready);
        assert!(!rt.engine.looprec.overdub, "overdub is off after the first pass");
        let mut first = vec![[0.0f32; 2]; rt.engine.looprec.len];
        rt.engine.looprec.copy_loop(&mut first);
        let first_peak = first.iter().fold(0.0f32, |m, v| m.max(v[0].abs()));
        assert!(first_peak > 0.05, "the first loop has the clicks: {first_peak}");
        // the music stops; DEL clears the recorder completely
        ui.decks[0].playing = false;
        link.push(&mut ui);
        link.send(Cmd::LoopOp(LrOp::Delete));
        link.push(&mut ui);
        run(&mut rt, &mut link, &mut ui, 2, &mut buf);
        assert_eq!((rt.engine.looprec.state, rt.engine.looprec.overdub, rt.engine.looprec.playing), (looprec::State::Empty, false, false));
        // Record again: a brand-new first pass of silence, nothing of the first loop in it
        link.send(Cmd::LoopOp(LrOp::Record { bpm, sr }));
        link.push(&mut ui);
        run(&mut rt, &mut link, &mut ui, 400, &mut buf);
        assert_eq!(rt.engine.looprec.state, looprec::State::Ready, "a new loop was recorded");
        let l = &rt.engine.looprec;
        let mut second = vec![[0.0f32; 2]; l.len];
        l.copy_loop(&mut second);
        assert!(second.iter().all(|v| v[0].abs() < 1e-6 && v[1].abs() < 1e-6), "nothing of the first loop is in the second");
        assert!(!l.overdub && !l.has_undo, "no overdub after the first pass");
        // only a press on the ready loop starts an overdub; the next press ends it
        link.send(Cmd::LoopOp(LrOp::Record { bpm, sr }));
        link.push(&mut ui);
        run(&mut rt, &mut link, &mut ui, 1, &mut buf);
        assert!(rt.engine.looprec.overdub);
        link.send(Cmd::LoopOp(LrOp::Record { bpm, sr }));
        link.push(&mut ui);
        run(&mut rt, &mut link, &mut ui, 1, &mut buf);
        assert!(!rt.engine.looprec.overdub);
    }

    #[test]
    fn render_completes_while_the_ui_holds_its_engine() {
        // the user interface keeps its mirror locked (a long frame); the audio thread does not
        // share that lock, so it renders on and the status still comes through afterwards
        let mirror = Arc::new(Mutex::new(Engine::new(44100.0)));
        let (mut link, mut rt) = pair(Engine::new(44100.0));
        {
            let mut ui = mirror.lock().unwrap();
            ui.decks[0].load(clicks(30.0, 124.0), Some(0));
            ui.decks[0].playing = true;
            link.push(&mut ui);
        }
        let guard = mirror.lock().unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let audio = std::thread::spawn(move || {
            let mut buf = vec![0.0f32; 2 * 512];
            let t0 = std::time::Instant::now();
            for _ in 0..200 {
                rt.process(&mut buf, 2);
            }
            let _ = done_tx.send(t0.elapsed());
            rt
        });
        let took = done_rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the audio thread was blocked by the user interface");
        // 200 callbacks of 512 frames are 2.3 s of sound: that they render faster than real time is an upper wall bound,
        // the ignored gate below (HV-227); here the proof is that the thread finished at all while the UI held its lock
        let _ = took;
        drop(guard);
        let rt = audio.join().unwrap();
        let mut ui = mirror.lock().unwrap();
        link.pull(&mut ui);
        assert_eq!(ui.decks[0].pos, rt.engine.decks[0].pos);
        assert!(ui.decks[0].pos > 200.0 * 512.0 * 0.99);
    }

    /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored render_while_the_ui_holds_its_engine_speed --test-threads=1`.
    /// 200 callbacks of 512 frames (2.3 s of sound) render in under 2.3 s while the UI holds its lock: the median of 3.
    #[test]
    #[ignore = "perf-gate: UI lock contention timing gate"]
    fn render_while_the_ui_holds_its_engine_speed_median_of_three_under_2_3_s() {
        let mut secs: Vec<f64> = (0..3)
            .map(|_| {
                let mirror = Arc::new(Mutex::new(Engine::new(44100.0)));
                let (mut link, mut rt) = pair(Engine::new(44100.0));
                {
                    let mut ui = mirror.lock().unwrap();
                    ui.decks[0].load(clicks(30.0, 124.0), Some(0));
                    ui.decks[0].playing = true;
                    link.push(&mut ui);
                }
                let _guard = mirror.lock().unwrap();
                let mut buf = vec![0.0f32; 2 * 512];
                let t0 = std::time::Instant::now();
                for _ in 0..200 {
                    rt.process(&mut buf, 2);
                }
                t0.elapsed().as_secs_f64()
            })
            .collect();
        secs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("GATE rt_render_200_callbacks_s sorted: {:?} median {:?}", secs, secs[1]);
        assert!(secs[1] < 2.3, "rendering took a median of {:.2} s of {secs:.2?}", secs[1]);
    }

    /// A UI frame of a long set: knobs move, sometimes a beat jump, a hotcue, an FX change.
    fn ui_frame(ui: &mut Engine, link: &mut Link, f: u64) {
        link.pull(ui);
        let t = f as f32 * 0.01;
        ui.decks[0].eq[0] = 0.5 + 0.3 * t.sin();
        ui.decks[1].filter = 0.5 + 0.2 * (t * 0.7).sin();
        ui.xfader = (t * 0.05).sin();
        ui.push_switches();
        match f % 600 {
            100 => ui.decks[0].beat_jump(4.0),
            150 => ui.decks[0].beat_jump(-4.0),
            200 => ui.decks[1].hotcue_down(0),
            201 => ui.decks[1].hotcue_up(0),
            300 => ui.fx.units[0].on = !ui.fx.units[0].on,
            400 => ui.fx.select(0, 0, if f % 1200 == 400 { fx::FxKind::Flanger } else { fx::FxKind::Delay }),
            500 => {
                ui.decks[0].store_cue();
            }
            _ => {}
        }
        link.push(ui);
    }

    #[test]
    fn ten_minutes_of_two_synced_decks() {
        use std::sync::atomic::{AtomicBool, AtomicU64};
        let _w = alloc::watch_lock();
        let sr = 48000.0;
        let mut ui = Engine::new(sr);
        let (mut link, rt) = pair(Engine::new(sr));
        ui.decks[0].load(clicks(40.0, 124.0), Some(0));
        ui.decks[1].load(clicks(40.0, 128.0), Some(1));
        for d in 0..2 {
            ui.decks[d].fx[0] = true;
            // 16-beat loops keep both decks going for the whole set
            ui.decks[d].loop_idx = 9;
        }
        assert_eq!(LOOP_SIZES[9], 16.0);
        ui.fx.units[0].on = true;
        ui.fx.select(0, 0, fx::FxKind::Delay);
        // deck A starts and becomes tempo master; deck B joins synced (rt.process below)
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let mut rt = rt;
        let mut buf = vec![0.0f32; 2 * 512];
        rt.process(&mut buf, 2);
        link.pull(&mut ui);
        ui.decks[1].sync = true;
        ui.decks[1].playing = true;
        link.push(&mut ui);
        // the audio thread and "the user interface" run side by side, one UI frame per two
        // callbacks, in step through atomics (a channel could allocate on the audio thread)
        let blocks = (10.5 * 60.0 * sr as f64 / 512.0) as u64;
        let done = Arc::new(AtomicU64::new(0));
        let ui_done = Arc::new(AtomicU64::new(0));
        let finished = Arc::new(AtomicBool::new(false));
        let (d2, u2, f2) = (done.clone(), ui_done.clone(), finished.clone());
        let audio = std::thread::spawn(move || {
            rt.process(&mut buf, 2);
            let before = rt.engine.footprint();
            let allocs = alloc::count_on_this_thread(|| {
                for b in 0..blocks {
                    rt.process(&mut buf, 2);
                    assert!(buf.iter().all(|x| x.is_finite()), "not finite at block {b}");
                    d2.store(b + 1, Relaxed);
                    if b % 2 == 1 {
                        while u2.load(Relaxed) < (b + 1) / 2 {
                            std::thread::yield_now();
                        }
                    }
                }
            });
            f2.store(true, Relaxed);
            (rt, before, allocs)
        });
        let mut f = 0u64;
        let mut looped = false;
        loop {
            if done.load(Relaxed) >= (f + 1) * 2 {
                if !looped && f > 4 {
                    ui.push_switches();
                    for d in 0..2 {
                        ui.decks[d].toggle_loop();
                    }
                    looped = true;
                }
                ui_frame(&mut ui, &mut link, f);
                f += 1;
                ui_done.store(f, Relaxed);
            } else if finished.load(Relaxed) {
                break;
            } else {
                std::thread::yield_now();
            }
        }
        let (mut rt, before, allocs) = audio.join().unwrap();
        let mut buf = vec![0.0f32; 2 * 512];
        rt.process(&mut buf, 2);
        link.pull(&mut ui);
        let e = &rt.engine;
        assert!(rt.frames() as f64 >= 10.0 * 60.0 * sr as f64, "{} frames", rt.frames());
        assert!(e.decks[0].playing && e.decks[1].playing && e.decks[0].loop_on && e.decks[1].loop_on);
        // the crossfader swings over the 10 minutes, and the tempo master follows the deck on air
        // (Only On-Air Decks can be Tempo Master, on by default)
        eprintln!("ten minutes: master {:?}, phase gap {:.5} beats", e.master_deck, phase_gap(e, 0, 1));
        assert!((e.decks[0].bpm().unwrap() - e.decks[1].bpm().unwrap()).abs() < 0.001);
        assert!(phase_gap(e, 0, 1) < 0.002, "phase gap {}", phase_gap(e, 0, 1));
        assert_eq!(e.footprint(), before, "engine-owned memory grew");
        assert!(e.decks[0].cues.len() <= 1 && e.decks[1].cues.len() <= 1);
        assert_eq!(link.backlog(), 0, "commands piled up");
        assert_eq!(rt.stats.leaked.load(Relaxed), 0);
        assert_eq!(ui.decks[0].pos, e.decks[0].pos, "the mirror is in step");
        if let Some(n) = allocs {
            assert_eq!(n, 0, "the audio thread allocated or freed {n} times during the set");
        }
    }

    #[test]
    fn steady_state_render_does_not_allocate() {
        let _w = alloc::watch_lock();
        let sr = 48000.0;
        let mut ui = Engine::new(sr);
        let (mut link, mut rt) = pair(Engine::new(sr));
        for d in 0..2 {
            ui.decks[d].load(clicks(30.0, 122.0 + 4.0 * d as f64), Some(d));
            ui.decks[d].playing = true;
            ui.decks[d].tempo = 0.2;
            ui.decks[d].fx = [true, true, false, false];
            ui.decks[d].cue_phones = true;
            ui.decks[d].beat_tick = true;
        }
        ui.decks[1].sync = true;
        ui.routing = Routing::Device;
        ui.fx.units[0].on = true;
        ui.fx.select(0, 0, fx::FxKind::Reverb);
        ui.fx.units[1].on = true;
        ui.fx.set_mode(1, FxMode::Group);
        ui.fx.units[1].slot_on = [true; 3];
        ui.clock_tick = true;
        ui.limiter_type = LimiterType::Maximizer;
        // every ring the engine feeds or reads
        let (cue_in, mut cue_out) = RingBuffer::<f32>::new(1 << 16);
        let (rec_in, mut rec_out) = RingBuffer::<f32>::new(1 << 16);
        let (mut aux_in, aux_out) = RingBuffer::<f32>::new(1 << 16);
        rt.engine.cue_ring = Some(cue_in);
        link.send(Cmd::RecFeed(Some(rec_in)));
        link.send(Cmd::AuxRing(Some(aux_out)));
        ui.looprec.size = 8;
        link.send(Cmd::LoopOp(LrOp::Record { bpm: 120.0, sr }));
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 480];
        for _ in 0..50 {
            rt.process(&mut buf, 2);
        }
        let mut total = 0;
        let mut counted = false;
        for b in 0..3000 {
            // the user interface's side (another thread in the app, not counted): knobs move,
            // cues are stored, effects and tracks change, the loop recorder overdubs
            if b % 7 == 0 {
                link.pull(&mut ui);
                ui.decks[0].eq[1] = 0.5 + 0.4 * (b as f32 * 0.01).sin();
                ui.xfader = (b as f32 * 0.003).sin();
                ui.push_switches();
                match b {
                    700 => {
                        ui.decks[1].store_cue();
                    }
                    1400 => ui.fx.select(0, 0, fx::FxKind::Delay),
                    1505 => ui.decks[2].load(clicks(5.0, 100.0), Some(2)),
                    2100 => link.send(Cmd::LoopOp(LrOp::Record { bpm: 120.0, sr })),
                    2800 => ui.decks[0].beat_jump(8.0),
                    _ => {}
                }
                link.push(&mut ui);
            }
            if let Some(n) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                total += n;
                counted = true;
            }
            // the other ends keep the rings moving
            while cue_out.pop().is_ok() {}
            while rec_out.pop().is_ok() {}
            for _ in 0..960 {
                let _ = aux_in.push(0.01);
            }
        }
        assert!(buf.iter().any(|x| x.abs() > 0.001), "silent");
        assert_eq!(rt.engine.dropped, 0);
        assert_eq!(rt.engine.looprec.state, looprec::State::Ready);
        assert!(rt.engine.decks[2].track.is_some() && rt.engine.decks[1].cues.len() == 1);
        if counted {
            assert_eq!(total, 0, "the render path allocated or freed {total} times in 3000 callbacks");
        } else {
            eprintln!("allocation counting needs Windows; skipped");
        }
    }

    /// rc.41: a Pattern Player unit playing, ducking, with steps clicked, the sample and the
    /// pattern changed and Play / Stop pressed on the user interface's side, never allocates on
    /// the audio thread; its controls reach the audio engine through the link.
    #[test]
    fn pattern_player_render_does_not_allocate() {
        let _w = alloc::watch_lock();
        let sr = 48000.0;
        let mut ui = Engine::new(sr);
        let (mut link, mut rt) = pair(Engine::new(sr));
        for d in 0..2 {
            ui.decks[d].load(clicks(30.0, 124.0), Some(d));
            ui.decks[d].playing = true;
            ui.decks[d].fx = [true, true, false, false];
        }
        ui.fx.set_mode(0, FxMode::PatternPlayer);
        ui.fx.units[0].pp.ducking = true;
        ui.fx.units[0].routing = FxRouting::PostFader;
        let b = ui.fx_clock;
        ui.fx.pp_play(0, b);
        ui.fx.units[1].on = true;
        ui.fx.select(1, 0, fx::FxKind::Delay);
        link.push(&mut ui);
        let mut buf = vec![0.0f32; 2 * 480];
        for _ in 0..50 {
            rt.process(&mut buf, 2);
        }
        let mut total = 0;
        let mut counted = false;
        for b in 0..3000 {
            if b % 7 == 0 {
                link.pull(&mut ui);
                let p = &mut ui.fx.units[0].pp;
                match b {
                    700 => p.toggle_step(3),
                    1400 => p.step_sample(1),
                    1407 => p.set_pattern_knob(0.6),
                    2100 => p.pitch = 0.8,
                    2499 | 2506 => {
                        let beat = ui.fx_clock;
                        ui.fx.pp_play(0, beat);
                    }
                    _ => {}
                }
                link.push(&mut ui);
            }
            if let Some(n) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                total += n;
                counted = true;
            }
        }
        let a = &rt.engine.fx.units[0];
        assert_eq!(a.mode, FxMode::PatternPlayer);
        assert_eq!(a.pp, ui.fx.units[0].pp);
        assert!(a.pp_hits() > 20, "{}", a.pp_hits());
        assert!(buf.iter().any(|x| x.abs() > 0.0001), "silent");
        if counted {
            assert_eq!(total, 0, "the Pattern Player's render path allocated or freed {total} times in 3000 callbacks");
        } else {
            eprintln!("allocation counting needs Windows; skipped");
        }
    }

    #[test]
    fn external_mode_render_on_eight_channels_does_not_allocate() {
        use crate::outputs::{MixingMode, OutputMap};
        let _w = alloc::watch_lock();
        let sr = 48000.0;
        let ch = 8;
        let mut ui = Engine::new(sr);
        let (mut link, mut rt) = pair(Engine::new(sr));
        // the gig: four decks to the DB2, deck FX, per-deck limiters (the Maximizer, the
        // heaviest), the preview player and the clock tick on Output Preview, a headphone device
        ui.mixing = MixingMode::External;
        ui.outputs = OutputMap::for_device("Xone:DB2 USB ASIO driver", 8);
        ui.outputs.preview = [Some(6), Some(7)];
        ui.ext.limiter_type = LimiterType::Maximizer;
        for d in 0..NDECKS {
            ui.decks[d].load(clicks(30.0, 120.0 + d as f64), Some(d));
            ui.decks[d].playing = true;
            ui.decks[d].fx = [d % 2 == 0, d % 2 == 1, false, false];
            ui.decks[d].auto_gain_db = Some(-3.0);
        }
        ui.decks[1].sync = true;
        ui.decks[2].beat_tick = true;
        ui.fx.units[0].on = true;
        ui.fx.select(0, 0, fx::FxKind::Reverb);
        ui.fx.units[1].on = true;
        ui.fx.units[1].routing = FxRouting::PostFader;
        ui.clock_tick = true;
        ui.routing = Routing::Device;
        ui.preview = Some(clicks(30.0, 100.0));
        ui.preview_playing = true;
        let (cue_in, mut cue_out) = RingBuffer::<f32>::new(1 << 16);
        let (rec_in, mut rec_out) = RingBuffer::<f32>::new(1 << 16);
        rt.engine.cue_ring = Some(cue_in);
        link.send(Cmd::RecFeed(Some(rec_in)));
        link.push(&mut ui);
        // the DB2's fixed ASIO buffer: 512 frames
        let mut buf = vec![0.0f32; ch * 512];
        for _ in 0..50 {
            rt.process(&mut buf, ch);
        }
        let mut total = 0;
        let mut counted = false;
        let mut heard = [0.0f32; 8];
        for b in 0..3000 {
            if b % 7 == 0 {
                link.pull(&mut ui);
                // the internal mixer's knobs move but are bypassed; deck FX and the routing change
                ui.decks[0].eq[1] = 0.5 + 0.4 * (b as f32 * 0.01).sin();
                ui.xfader = (b as f32 * 0.003).sin();
                ui.push_switches();
                match b {
                    700 => ui.fx.select(0, 0, fx::FxKind::Delay),
                    1400 => ui.outputs.decks[3] = [Some(6), Some(7)],
                    2100 => ui.ext.limiter_type = LimiterType::Classic,
                    2800 => ui.decks[0].beat_jump(8.0),
                    _ => {}
                }
                link.push(&mut ui);
            }
            if let Some(n) = alloc::count_on_this_thread(|| rt.process(&mut buf, ch)) {
                total += n;
                counted = true;
            }
            for fr in buf.chunks(ch) {
                for c in 0..ch {
                    heard[c] = heard[c].max(fr[c].abs());
                }
            }
            while cue_out.pop().is_ok() {}
            while rec_out.pop().is_ok() {}
        }
        assert!(buf.iter().all(|x| x.is_finite()));
        assert!(heard.iter().all(|&h| h > 0.01), "every channel pair carries a deck: {heard:?}");
        assert_eq!(rt.engine.dropped, 0);
        assert_eq!(rt.engine.mixing, MixingMode::External);
        if counted {
            assert_eq!(total, 0, "the External render path allocated or freed {total} times in 3000 callbacks");
        } else {
            eprintln!("allocation counting needs Windows; skipped");
        }
    }

    #[test]
    fn a_callback_borrows_the_engine_from_its_slot_and_plays_silence_once_it_is_taken() {
        let _w = alloc::watch_lock();
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = pair(Engine::new(48000.0));
        ui.decks[0].load(clicks(30.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let slot = EngineSlot::new();
        let mut buf = vec![0.5f32; 2 * 512];
        // a callback before the engine is put in plays silence
        assert!(!slot.render(&mut buf, 2));
        assert!(buf.iter().all(|&x| x == 0.0));
        slot.put(Box::new(rt));
        let mut heard = 0.0f32;
        for _ in 0..20 {
            assert!(slot.render(&mut buf, 2));
            heard = buf.iter().fold(heard, |m, x| m.max(x.abs()));
        }
        assert!(heard > 0.01, "silent");
        // taking the engine out and putting it back neither allocates nor frees
        let n = alloc::count_on_this_thread(|| {
            for _ in 0..500 {
                slot.render(&mut buf, 2);
            }
        });
        let rt = slot.take(Duration::from_millis(100)).expect("the engine was not handed over");
        let pos = rt.engine.decks[0].pos;
        assert!(rt.engine.decks[0].playing && pos > 100_000.0, "{pos}");
        // a callback that wakes up after the takeover: silence, the engine untouched
        buf.fill(0.5);
        let late = alloc::count_on_this_thread(|| assert!(!slot.render(&mut buf, 2)));
        assert!(buf.iter().all(|&x| x == 0.0), "a late callback must be silent");
        assert_eq!(rt.engine.decks[0].pos, pos);
        assert_eq!(slot.beats(), 1 + 20 + 500 + 1);
        assert_eq!(slot.frames(), 512);
        assert!(slot.take(Duration::ZERO).is_none(), "taken twice");
        for c in [n, late].into_iter().flatten() {
            assert_eq!(c, 0, "the slot's callback path allocated or freed");
        }
    }

    #[test]
    fn a_panic_in_the_engine_is_caught_in_the_callback_and_the_engine_stays_in_its_slot() {
        let (_link, rt) = pair(Engine::new(48000.0));
        let slot = EngineSlot::new();
        slot.put(Box::new(rt));
        let mut buf = vec![0.5f32; 2 * 256];
        assert!(slot.render(&mut buf, 2));
        TEST_PANIC.with(|p| p.set(true));
        buf.fill(0.5);
        assert!(!slot.render(&mut buf, 2), "a callback that panicked must not count as rendered");
        assert!(buf.iter().all(|&x| x == 0.0), "a panicking callback must play silence");
        assert_eq!(slot.panics(), 1);
        // the next callback renders again, and the supervisor still gets the engine back
        assert!(slot.render(&mut buf, 2));
        assert!(slot.take(Duration::from_millis(100)).is_some(), "the engine was lost with the panic");
    }

    #[test]
    fn taking_the_engine_waits_for_a_callback_that_is_inside_it() {
        // callbacks run back to back on another thread; the supervisor gets the engine between
        // two of them, and every callback after that is silent
        let (_link, rt) = pair(Engine::new(48000.0));
        let slot = EngineSlot::new();
        slot.put(Box::new(rt));
        let s2 = slot.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let taken = Arc::new(AtomicU64::new(u64::MAX));
        let tk = taken.clone();
        let audio = std::thread::spawn(move || {
            let mut buf = vec![0.0f32; 2 * 256];
            let mut rendered_after = 0u64;
            while !st.load(Relaxed) {
                let b = s2.beats();
                if s2.render(&mut buf, 2) && b > tk.load(SeqCst) {
                    rendered_after += 1;
                }
            }
            rendered_after
        });
        while slot.beats() < 50 {
            std::thread::yield_now();
        }
        let rt = slot.take(Duration::from_secs(1)).expect("the engine was not handed over");
        taken.store(slot.beats(), SeqCst);
        let b = slot.beats();
        while slot.beats() < b + 50 {
            std::thread::yield_now();
        }
        stop.store(true, Relaxed);
        assert_eq!(audio.join().unwrap(), 0, "a callback rendered after the takeover");
        assert!(rt.frames() > 0);
    }

    /// A counting global allocator for the tests: counts allocations and frees made on one
    /// watched thread (by its OS thread id, which needs no allocation to read).
    pub mod alloc {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
        use std::sync::{Mutex, MutexGuard};

        struct Counting;
        static WATCH: AtomicU32 = AtomicU32::new(0);
        static COUNT: AtomicU64 = AtomicU64::new(0);

        #[cfg(windows)]
        fn thread_id() -> u32 {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetCurrentThreadId() -> u32;
            }
            // SAFETY: no arguments, no side effects.
            unsafe { GetCurrentThreadId() }
        }
        #[cfg(not(windows))]
        fn thread_id() -> u32 {
            0
        }

        #[inline]
        fn note() {
            let w = WATCH.load(SeqCst);
            if w != 0 && w == thread_id() {
                COUNT.fetch_add(1, SeqCst);
            }
        }

        // SAFETY: every call is passed on to the system allocator unchanged.
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, l: Layout) -> *mut u8 {
                note();
                unsafe { System.alloc(l) }
            }
            unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
                note();
                unsafe { System.alloc_zeroed(l) }
            }
            unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
                note();
                unsafe { System.dealloc(p, l) }
            }
            unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
                note();
                unsafe { System.realloc(p, l, n) }
            }
        }

        #[global_allocator]
        static GLOBAL: Counting = Counting;

        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        /// Both test locks, always in this order: a test needing both takes `workpool::STALL_LOCK` FIRST, then the watch lock (a test that took
        /// them the other way round deadlocked with one that took them this way: int.62/int.63 suites hung). Use this, never the two by hand.
        pub fn both_locks() -> (MutexGuard<'static, ()>, MutexGuard<'static, ()>) {
            let stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            (stall, watch_lock())
        }

        /// Tests that count take turns (one watched thread at a time). A test needing both this and `workpool::STALL_LOCK` takes
        /// STALL_LOCK first (`both_locks`).
        pub fn watch_lock() -> MutexGuard<'static, ()> {
            ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// Allocations and frees `f` makes on this thread (None where it cannot be counted).
        pub fn count_on_this_thread(f: impl FnOnce()) -> Option<u64> {
            let id = thread_id();
            if id == 0 {
                f();
                return None;
            }
            COUNT.store(0, SeqCst);
            WATCH.store(id, SeqCst);
            // the key lock stretcher is C++: its allocations are counted on its side
            crate::stretch::cpp_allocs::watch(id);
            f();
            WATCH.store(0, SeqCst);
            Some(COUNT.load(SeqCst) + crate::stretch::cpp_allocs::finish())
        }
    }

    /// HV-086 (Yoga, rc.49: 79 late callbacks in an hour with 4 decks, 31 of the late seconds
    /// within 3 s of one of 32 track loads): the audio side on a thread of its own, paced like a
    /// sound card (512 frames at 48 kHz), four decks playing with key lock, and a new real song
    /// loaded through the real hand-off (decode on a below-normal thread, `Deck::load`, `push`,
    /// `pull`) every HARVESTA_LOAD_EVERY seconds (default 10), for HARVESTA_SECS (default 120).
    /// HARVESTA_FILES: songs separated by ';' (the 6-minute ones are the worst). Prints the
    /// slowest callbacks, those within 3 s of a load, and the memory. Run it on 4 logical
    /// processors to look like the Yoga: `start /affinity F`.
    #[test]
    #[ignore = "perf-gate: concurrent deck load latency gate"]
    fn loads_while_four_decks_play_do_not_stall_the_audio_thread() {
        use std::sync::atomic::{AtomicBool, AtomicU64};
        use std::time::{Duration, Instant};
        let files: Vec<String> = std::env::var("HARVESTA_FILES").expect("HARVESTA_FILES").split(';').map(String::from).collect();
        let secs: f64 = std::env::var("HARVESTA_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(120.0);
        let every: f64 = std::env::var("HARVESTA_LOAD_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(10.0);
        let sr = 48_000.0;
        // HARVESTA_STEMDECKS=n: the first n decks are Stem Decks (blank stems: the song in "other")
        let stemdecks: usize = std::env::var("HARVESTA_STEMDECKS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut ui = Engine::new(sr);
        let (mut link, mut rt) = pair(Engine::new(sr));
        // four decks, key lock, tempo off the original so the stretchers work
        for d in 0..NDECKS {
            let t = Arc::new(crate::track::load_file_quiet(std::path::Path::new(&files[d % files.len()]), "t".into(), String::new()).expect("load"));
            if d < stemdecks {
                ui.decks[d].stems = Some(crate::stemdeck::stems_blank(&t));
            }
            ui.decks[d].load(t, Some(d));
            ui.decks[d].playing = true;
            ui.decks[d].keylock = true;
            ui.decks[d].tempo = 0.04 * (d as f32 + 1.0);
        }
        link.push(&mut ui);
        // HARVESTA_CHILDREN=n: n live-stems separation processes at once (rc.49 started one per
        // Stem Deck), each on its own deck's song, needing HARVESTA_STEMS_EXE (an app built with
        // stems) and the models; the stems go to a temporary store
        let children: usize = std::env::var("HARVESTA_CHILDREN").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let store = std::env::temp_dir().join(format!("hv-children-{}", std::process::id()));
        let _jobs: Vec<crate::livestems::LiveJob> = (0..children)
            .map(|k| {
                let f = std::path::PathBuf::from(&files[k % files.len()]);
                let t = ui.decks[k % NDECKS].track.clone().unwrap();
                let plan = crate::livestems::MlPlan { file: f, mode: crate::stems::Mode::Standard, models: crate::stems::models_dir(), store: store.clone(), compact: false };
                crate::livestems::LiveJob::start_with(t.clone(), crate::stemdeck::stems_blank(&t), 0.0, Some(plan), false)
            })
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let t0 = Instant::now();
        // (time since start in ms, callback ms)
        let log: Arc<Mutex<Vec<(f64, f64)>>> = Arc::new(Mutex::new(Vec::new()));
        let beats = Arc::new(AtomicU64::new(0));
        let audio = {
            let (stop, log, beats) = (stop.clone(), log.clone(), beats.clone());
            std::thread::Builder::new()
                .name("test audio".into())
                .spawn(move || {
                    crate::sys::boost_audio_thread(u64::MAX - 100);
                    let mut buf = vec![0.0f32; 2 * 512];
                    let period = Duration::from_secs_f64(512.0 / 48_000.0);
                    let mut next = Instant::now();
                    let mut local = Vec::new();
                    while !stop.load(SeqCst) {
                        let a = Instant::now();
                        rt.process(&mut buf, 2);
                        local.push((a.duration_since(t0).as_secs_f64() * 1000.0, a.elapsed().as_secs_f64() * 1000.0));
                        beats.fetch_add(1, SeqCst);
                        next += period;
                        while Instant::now() < next {
                            std::thread::yield_now();
                        }
                    }
                    *log.lock().unwrap() = local;
                    rt
                })
                .unwrap()
        };
        let mut loads: Vec<f64> = Vec::new();
        let mut next_load = every;
        let mut which = 0usize;
        let mut pending: Option<(usize, std::sync::mpsc::Receiver<Track>)> = None;
        let mut peak_rss = 0u64;
        while t0.elapsed().as_secs_f64() < secs {
            // the user interface's frame: about 60 per second
            std::thread::sleep(Duration::from_millis(16));
            link.pull(&mut ui);
            peak_rss = peak_rss.max(crate::sys::process_rss_bytes().unwrap_or(0));
            if let Some((d, rx)) = &pending {
                if let Ok(t) = rx.try_recv() {
                    let d = *d;
                    loads.push(t0.elapsed().as_secs_f64() * 1000.0);
                    let t = Arc::new(t);
                    // a Stem Deck: the new song's stems go with it (the old ones are dropped)
                    ui.decks[d].stems = (d < stemdecks).then(|| crate::stemdeck::stems_blank(&t));
                    ui.decks[d].load(t, Some(100 + which));
                    ui.decks[d].playing = true;
                    pending = None;
                }
            } else if t0.elapsed().as_secs_f64() >= next_load {
                next_load += every;
                which += 1;
                let (d, f) = (which % NDECKS, files[which % files.len()].clone());
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::Builder::new()
                    .name("test loader".into())
                    .spawn(move || {
                        crate::sys::load_thread_priority();
                        let _ = tx.send(crate::track::load_file_quiet(std::path::Path::new(&f), "t".into(), String::new()).expect("load"));
                    })
                    .unwrap();
                pending = Some((d, rx));
            }
            link.push(&mut ui);
        }
        stop.store(true, SeqCst);
        let _rt = audio.join().unwrap();
        drop(_jobs);
        let _ = std::fs::remove_dir_all(&store);
        let log = log.lock().unwrap();
        let near = |t: f64| loads.iter().any(|&l| t >= l - 200.0 && t <= l + 3000.0);
        let worst_all = log.iter().map(|x| x.1).fold(0.0, f64::max);
        let (mut worst_near, mut worst_far, mut late_near, mut late_far) = (0.0f64, 0.0f64, 0, 0);
        for &(t, ms) in log.iter().skip(200) {
            let n = near(t);
            if n {
                worst_near = worst_near.max(ms);
            } else {
                worst_far = worst_far.max(ms);
            }
            if ms > 10.667 {
                if n { late_near += 1 } else { late_far += 1 }
            }
        }
        let mut top: Vec<&(f64, f64)> = log.iter().collect();
        top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        println!(
            "{} callbacks, {} loads; worst {worst_all:.2} ms; within -0.2..+3 s of a load: worst {worst_near:.2} ms, {late_near} late (over 10.67 ms); elsewhere: worst {worst_far:.2} ms, {late_far} late; peak RSS {:.0} MB",
            log.len(),
            loads.len(),
            peak_rss as f64 / 1e6
        );
        for (t, ms) in top.iter().take(8) {
            let since = loads.iter().map(|l| t - l).filter(|d| *d >= -200.0).fold(f64::MAX, f64::min);
            println!("  {ms:.2} ms at {:.1} s ({} ms after a load)", t / 1000.0, if since == f64::MAX { "no".to_string() } else { format!("{since:.0}") });
        }
    }

    /// HV-156: a deck becomes a Loop Deck, its loops are handed over, each of the four loops is recorded, overdubbed, undone and deleted on
    /// its own through the link, and the deck stops being one: the audio thread allocates and frees nothing in any of it.
    #[test]
    fn loop_deck_link_handoff_ops_and_removal_cost_the_audio_thread_no_allocation_and_the_loops_stay_independent() {
        use crate::loopdeck::LoopDeck;
        let _w = alloc::watch_lock();
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[0].load(clicks(30.0, 120.0), Some(0));
        ui.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 512];
        let allocs = std::cell::Cell::new(0u64);
        let mut counted = false;
        let phase = std::cell::Cell::new(0u32);
        let mut step = |ui: &mut Engine, link: &mut Link, rt: &mut RtEngine, n: usize| {
            for _ in 0..n {
                link.pull(ui);
                if let Some(c) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                    allocs.set(allocs.get() + c);
                    counted = true;
                    if c > 0 {
                        eprintln!("audio thread: {c} allocation(s) or free(s) in a callback, phase {}", phase.get());
                    }
                }
            }
        };
        // (a few callbacks first: deck A starting to play is not the Loop Deck's cost)
        step(&mut ui, &mut link, &mut rt, 20);
        allocs.set(0);
        ui.decks[1].loopdeck = true;
        ui.decks[1].sync = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        phase.set(1);
        step(&mut ui, &mut link, &mut rt, 6);
        assert!(rt.engine.loopdecks[1].is_some() && rt.engine.decks[1].loopdeck, "the loops arrived on the audio side");
        // loop 0 then loop 2: a first pass of 4 beats each (2 s at 120 BPM), from the main mix (the click track on deck A)
        for k in [0usize, 2] {
            ui.loopdecks[1].as_mut().unwrap().lanes[k].rec.size = 4;
            link.send(Cmd::LaneOp(1, k, LaneOp::Size(4)));
            link.send(Cmd::LaneOp(1, k, LaneOp::Source(looprec::Source::Main)));
            link.lane_op(1, k, LaneOp::Record { bpm: 120.0, sr: SRL }, 4);
            phase.set(10 + k as u32);
            step(&mut ui, &mut link, &mut rt, 260);
        }
        let states = |rt: &RtEngine| std::array::from_fn::<_, 4, _>(|k| rt.engine.loopdecks[1].as_ref().unwrap().lanes[k].rec.state);
        assert_eq!(states(&rt), [looprec::State::Ready, looprec::State::Empty, looprec::State::Ready, looprec::State::Empty], "two loops recorded, two still empty");
        step(&mut ui, &mut link, &mut rt, 4);
        assert_eq!(ui.loopdecks[1].as_ref().unwrap().lanes[2].rec.state, looprec::State::Ready, "the mirror shows the audio side's loop");
        // an overdub on loop 0 and its undo: loop 2 is not touched; DEL on loop 0: loop 2 stays
        let two = (rt.engine.loopdecks[1].as_ref().unwrap().lanes[2].rec.len, rt.engine.loopdecks[1].as_ref().unwrap().lanes[2].rec.has_undo);
        link.lane_op(1, 0, LaneOp::Record { bpm: 120.0, sr: SRL }, 4);
        phase.set(20);
        step(&mut ui, &mut link, &mut rt, 20);
        assert!(rt.engine.loopdecks[1].as_ref().unwrap().lanes[0].rec.overdub);
        link.lane_op(1, 0, LaneOp::Record { bpm: 120.0, sr: SRL }, 4);
        link.lane_op(1, 0, LaneOp::UndoRedo, 4);
        phase.set(21);
        step(&mut ui, &mut link, &mut rt, 4);
        link.lane_op(1, 0, LaneOp::Delete, 4);
        link.lane_op(1, 2, LaneOp::Level(0.5), 4);
        link.lane_op(1, 2, LaneOp::Mute(true), 4);
        phase.set(22);
        step(&mut ui, &mut link, &mut rt, 4);
        let ld = rt.engine.loopdecks[1].as_ref().unwrap();
        assert_eq!(ld.lanes[0].rec.state, looprec::State::Empty, "loop 0 deleted");
        assert_eq!((ld.lanes[2].rec.state, ld.lanes[2].rec.len, ld.lanes[2].rec.has_undo), (looprec::State::Ready, two.0, two.1), "loop 2 untouched");
        assert!((ld.lanes[2].level - 0.5).abs() < 1e-6 && ld.lanes[2].mute && !ld.lanes[0].mute, "levels and mutes are per loop");
        // the deck stops being a Loop Deck: the loops are taken off, and dropped on this side
        ui.decks[1].loopdeck = false;
        ui.loopdecks[1] = None;
        phase.set(30);
        step(&mut ui, &mut link, &mut rt, 6);
        assert!(rt.engine.loopdecks[1].is_none());
        if counted {
            assert_eq!(allocs.get(), 0, "the audio thread allocated or freed {} times", allocs.get());
        }
    }

    /// HV-156 (6): a stored loop from LIST is put into ONE loop of a Loop Deck through the link: that loop plays at once on the Master Clock,
    /// the other three are not touched, the buffers are made off the audio thread, and a loop that was there is replaced and freed off it.
    #[test]
    fn a_stored_loop_goes_into_one_loop_of_a_loop_deck_and_the_other_loops_are_untouched() {
        use crate::loopdeck::LoopDeck;
        let _locks = alloc::both_locks();
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.decks[1].sync = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let allocs = std::cell::Cell::new(0u64);
        let mut counted = false;
        let peak = std::cell::Cell::new(0.0f32);
        let mut step = |ui: &mut Engine, link: &mut Link, rt: &mut RtEngine, n: usize| {
            for _ in 0..n {
                link.pull(ui);
                if let Some(c) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                    allocs.set(allocs.get() + c);
                    counted = true;
                }
                peak.set(buf.iter().fold(peak.get(), |m, v| m.max(v.abs())));
            }
        };
        step(&mut ui, &mut link, &mut rt, 6);
        allocs.set(0);
        // loop 2 gets a stored loop of 4 beats (2 s at 120 BPM): the audio side plays it, the other loops stay empty
        link.load_lane(1, 2, vec![[0.5, 0.5]; 96000], 4.0, 96000);
        step(&mut ui, &mut link, &mut rt, 4);
        let lanes = |rt: &RtEngine| std::array::from_fn::<_, 4, _>(|k| rt.engine.loopdecks[1].as_ref().unwrap().lanes[k].rec.state);
        assert_eq!(lanes(&rt), [looprec::State::Empty, looprec::State::Empty, looprec::State::Ready, looprec::State::Empty], "only loop 3 holds the stored loop");
        let l = &rt.engine.loopdecks[1].as_ref().unwrap().lanes[2];
        assert_eq!(l.rec.len, 96000, "the whole loop");
        assert!(l.rec.lock_deck < 0 && !l.ctx.ramp, "on the Master Clock, no hand-over");
        assert_eq!(ui.loopdecks[1].as_ref().unwrap().lanes[2].rec.state, looprec::State::Ready, "the mirror shows it");
        // it plays through the deck's channel
        peak.set(0.0);
        step(&mut ui, &mut link, &mut rt, 40);
        assert!(peak.get() > 0.01, "the loaded loop is heard: {}", peak.get());
        // a second load replaces the first (its buffers come back and are freed off the audio thread); DEL still works on that loop alone
        link.load_lane(1, 2, vec![[0.25, 0.25]; 48000], 2.0, 96000);
        step(&mut ui, &mut link, &mut rt, 4);
        // (into a loop that is playing it waits for the next bar: the old one plays on, the screen says so)
        assert_eq!(rt.engine.loopdecks[1].as_ref().unwrap().lanes[2].rec.len, 96000, "not yet");
        assert_eq!(ui.loopdecks[1].as_ref().unwrap().lanes[2].rec.pend, 3, "the mirror shows \"loading at next bar\"");
        step(&mut ui, &mut link, &mut rt, 700);
        assert_eq!(rt.engine.loopdecks[1].as_ref().unwrap().lanes[2].rec.len, 48000, "replaced at the bar");
        assert_eq!(ui.loopdecks[1].as_ref().unwrap().lanes[2].rec.pend, 0);
        link.lane_op(1, 2, LaneOp::Delete, 4);
        step(&mut ui, &mut link, &mut rt, 4);
        assert_eq!(lanes(&rt), [looprec::State::Empty; 4], "deleted");
        if counted {
            assert_eq!(allocs.get(), 0, "the audio thread allocated or freed {} times", allocs.get());
        }
    }

    /// HV-156 (a): DEL on ONE loop of a Loop Deck, through the link: that loop stops and empties, the sound of the others goes on, and the
    /// audio thread allocates and frees nothing.
    #[test]
    fn deleting_one_loop_of_a_loop_deck_empties_it_alone_and_costs_no_allocation() {
        use crate::loopdeck::LoopDeck;
        let _locks = alloc::both_locks();
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.decks[1].sync = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let allocs = std::cell::Cell::new(0u64);
        let peak = std::cell::Cell::new(0.0f32);
        let mut counted = false;
        let mut step = |ui: &mut Engine, link: &mut Link, rt: &mut RtEngine, n: usize| {
            for _ in 0..n {
                link.pull(ui);
                if let Some(c) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                    allocs.set(allocs.get() + c);
                    counted = true;
                }
                peak.set(buf.iter().fold(peak.get(), |m, v| m.max(v.abs())));
            }
        };
        step(&mut ui, &mut link, &mut rt, 6);
        allocs.set(0);
        link.load_lane(1, 0, vec![[0.5, 0.5]; 96000], 4.0, 96000);
        link.load_lane(1, 1, vec![[0.25, 0.25]; 96000], 4.0, 96000);
        step(&mut ui, &mut link, &mut rt, 20);
        let st = |rt: &RtEngine| std::array::from_fn::<_, 4, _>(|k| rt.engine.loopdecks[1].as_ref().unwrap().lanes[k].rec.state);
        assert_eq!(st(&rt), [looprec::State::Ready, looprec::State::Ready, looprec::State::Empty, looprec::State::Empty]);
        link.lane_op(1, 0, LaneOp::Delete, 4);
        step(&mut ui, &mut link, &mut rt, 4);
        assert_eq!(st(&rt), [looprec::State::Empty, looprec::State::Ready, looprec::State::Empty, looprec::State::Empty], "only loop 1 was cleared");
        assert!(!rt.engine.loopdecks[1].as_ref().unwrap().lanes[0].rec.playing, "and it no longer plays");
        peak.set(0.0);
        step(&mut ui, &mut link, &mut rt, 40);
        assert!(peak.get() > 0.01 && peak.get() < 0.4, "loop 2 (0.25) goes on, loop 1 (0.5) is gone: {}", peak.get());
        link.lane_op(1, 1, LaneOp::Delete, 4);
        step(&mut ui, &mut link, &mut rt, 4);
        peak.set(0.0);
        step(&mut ui, &mut link, &mut rt, 40);
        assert!(peak.get() < 1e-4, "all cleared: silent {}", peak.get());
        if counted {
            assert_eq!(allocs.get(), 0, "the audio thread allocated or freed {} times", allocs.get());
        }
    }

    /// HV-156 (1)(5): eight loops on a Loop Deck, each with its own trigger through the link: an INSTANT trigger flips that loop at once, a
    /// queued one waits for a beat of the Master Clock, the other seven are never touched, and the audio thread allocates nothing.
    #[test]
    fn eight_loops_of_a_loop_deck_each_have_their_own_trigger_and_cost_the_audio_thread_no_allocation() {
        use crate::loopdeck::{LoopDeck, LANES};
        let _locks = alloc::both_locks();
        const SRL: f32 = 48000.0;
        assert_eq!(LANES, 8);
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.decks[1].sync = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let allocs = std::cell::Cell::new(0u64);
        let mut counted = false;
        let mut step = |ui: &mut Engine, link: &mut Link, rt: &mut RtEngine, n: usize| {
            for _ in 0..n {
                link.pull(ui);
                if let Some(c) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                    allocs.set(allocs.get() + c);
                    counted = true;
                }
            }
        };
        step(&mut ui, &mut link, &mut rt, 6);
        allocs.set(0);
        for k in 0..LANES {
            link.load_lane(1, k, vec![[0.05, 0.05]; 96000], 4.0, 96000);
        }
        step(&mut ui, &mut link, &mut rt, 20);
        let playing = |rt: &RtEngine| std::array::from_fn::<bool, 8, _>(|k| rt.engine.loopdecks[1].as_ref().unwrap().lanes[k].rec.playing);
        assert_eq!(playing(&rt), [true; 8], "all eight loops play");
        // loop 8 stops at once; loop 3 is queued to stop on the beat
        link.lane_op(1, 7, LaneOp::Trigger { instant: true }, 4);
        link.lane_op(1, 2, LaneOp::Trigger { instant: false }, 4);
        step(&mut ui, &mut link, &mut rt, 1);
        let p = playing(&rt);
        assert!(!p[7] && p[2], "the instant one stopped, the queued one waits: {p:?}");
        step(&mut ui, &mut link, &mut rt, 400); // more than two beats at the default tempo
        let p = playing(&rt);
        assert!(!p[2] && !p[7], "the queued one stopped on a beat: {p:?}");
        assert!((0..6).filter(|&k| k != 2).all(|k| p[k]), "the others played on: {p:?}");
        link.lane_op(1, 7, LaneOp::Delete, 4);
        step(&mut ui, &mut link, &mut rt, 4);
        let st = rt.engine.loopdecks[1].as_ref().unwrap().lanes[7].rec.state;
        assert_eq!(st, looprec::State::Empty, "loop 8 cleared");
        if counted {
            assert_eq!(allocs.get(), 0, "the audio thread allocated or freed {} times", allocs.get());
        }
    }

    /// HV-156 (save): a copy of ONE Loop Deck loop comes back through the link with its tag: the whole loop, the others untouched.
    #[test]
    fn a_copy_of_one_loop_deck_loop_comes_back_with_its_tag_for_the_loop_store() {
        use crate::loopdeck::LoopDeck;
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.decks[1].sync = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let mut step = |ui: &mut Engine, link: &mut Link, rt: &mut RtEngine, n: usize| {
            for _ in 0..n {
                link.pull(ui);
                rt.process(&mut buf, 2);
            }
        };
        step(&mut ui, &mut link, &mut rt, 6);
        link.load_lane(1, 3, vec![[0.5, -0.5]; 96000], 4.0, 96000);
        link.load_lane(1, 4, vec![[0.25, 0.25]; 48000], 2.0, 96000);
        step(&mut ui, &mut link, &mut rt, 20);
        link.send(Cmd::LaneGrab(1, 3, Box::new(vec![[0.0; 2]; 96000]), (1 << 40) + 7));
        link.send(Cmd::LaneGrab(1, 5, Box::new(vec![[0.0; 2]; 1000]), (1 << 40) + 8));
        step(&mut ui, &mut link, &mut rt, 4);
        let got = link.take_grabs();
        assert_eq!(got.len(), 2);
        let a = got.iter().find(|g| g.0 == (1 << 40) + 7).unwrap();
        assert_eq!(a.1.len(), 96000, "the whole of loop 4");
        assert_eq!(a.1[0], [0.5, -0.5]);
        let b = got.iter().find(|g| g.0 == (1 << 40) + 8).unwrap();
        assert!(b.1.is_empty(), "an empty loop gives nothing to save");
        assert_eq!(rt.engine.loopdecks[1].as_ref().unwrap().lanes[4].rec.len, 48000, "the other loop is untouched");
    }

    /// HV-156 (trim): trim changes and the step back go through the link, show in the mirror, and allocate nothing on the audio thread.
    #[test]
    fn trim_changes_reach_the_loop_and_the_mirror_without_allocating_on_the_audio_thread() {
        use crate::loopdeck::LoopDeck;
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.decks[1].sync = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let (mut allocs, mut counted) = (0u64, false);
        for n in 0..60 {
            link.pull(&mut ui);
            match n {
                4 => link.load_lane_trim(1, 3, vec![[0.3, 0.3]; 96000], 4.0, 96000, (8, 0)),
                10 => link.lane_op(1, 3, LaneOp::Trigger { instant: true }, 4),
                20 => link.lane_op(1, 3, LaneOp::Trim { start: 16, end: 4 }, 4),
                30 => link.lane_op(1, 3, LaneOp::Trim { start: 0, end: 0 }, 4),
                40 => link.lane_op(1, 3, LaneOp::TrimUndo, 4),
                _ => {}
            }
            // (counted from the first trim change on: the load and the trigger before it are not what this test is about)
            if n < 15 {
                rt.process(&mut buf, 2);
            } else if let Some(c) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                allocs += c;
                counted = true;
            }
            if n == 8 {
                link.pull(&mut ui);
                assert_eq!(ui.loopdecks[1].as_ref().unwrap().lanes[3].rec.trim_s, 8, "the trim the loop came with, in the mirror");
            }
            if n == 25 {
                link.pull(&mut ui);
                let r = &ui.loopdecks[1].as_ref().unwrap().lanes[3].rec;
                assert_eq!((r.trim_s, r.trim_e), (16, 4));
            }
            if n == 45 {
                link.pull(&mut ui);
                let r = &ui.loopdecks[1].as_ref().unwrap().lanes[3].rec;
                assert_eq!((r.trim_s, r.trim_e), (16, 4), "undo stepped back from none to the last trim");
            }
        }
        if counted {
            assert_eq!(allocs, 0, "the audio thread allocated {allocs} times");
        }
    }

    /// HV-156 (delete undo): a delete and its undo go through the link, show in the mirror and allocate nothing on the audio thread; the loop plays again.
    #[test]
    fn delete_and_undo_through_the_link_keep_the_loop_without_allocating_on_the_audio_thread() {
        use crate::loopdeck::LoopDeck;
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.decks[1].sync = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let (mut allocs, mut counted) = (0u64, false);
        for n in 0..90 {
            link.pull(&mut ui);
            match n {
                4 => link.load_lane(1, 3, vec![[0.3, 0.3]; 96000], 4.0, 96000),
                10 => link.lane_op(1, 3, LaneOp::Trigger { instant: true }, 4),
                20 => link.lane_op(1, 3, LaneOp::Delete, 4),
                40 => link.lane_op(1, 3, LaneOp::UndoRedo, 4),
                _ => {}
            }
            if n < 15 {
                rt.process(&mut buf, 2);
            } else if let Some(c) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                allocs += c;
                counted = true;
            }
            if n == 30 {
                link.pull(&mut ui);
                let r = &ui.loopdecks[1].as_ref().unwrap().lanes[3].rec;
                assert!(r.has_kept && r.state == looprec::State::Empty, "deleted, and it can come back");
            }
            if n == 45 {
                link.pull(&mut ui);
                let r = &ui.loopdecks[1].as_ref().unwrap().lanes[3].rec;
                assert!(!r.has_kept && r.state == looprec::State::Ready, "brought back");
            }
        }
        if counted {
            assert_eq!(allocs, 0, "the audio thread allocated {allocs} times");
        }
    }

    /// HV-156 (sizes): asking for a loop's picture (a copy through the link) changes nothing the audio thread plays and allocates nothing there.
    #[test]
    fn a_peaks_request_leaves_the_loop_output_bit_identical_and_allocates_nothing() {
        use crate::loopdeck::LoopDeck;
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        const SRL: f32 = 48000.0;
        let run = |ask: bool| -> (Vec<u32>, u64, bool) {
            let mut ui = Engine::new(SRL);
            let (mut link, mut rt) = pair(Engine::new(SRL));
            ui.auto_master = false;
            ui.decks[1].loopdeck = true;
            ui.decks[1].sync = true;
            ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
            let mut buf = vec![0.0f32; 2 * 512];
            let (mut out, mut allocs, mut counted) = (Vec::new(), 0u64, false);
            for n in 0..60 {
                link.pull(&mut ui);
                if n == 4 {
                    let tone: Vec<[f32; 2]> = (0..96000).map(|i| { let v = (i as f32 * 0.05).sin() * 0.4; [v, -v] }).collect();
                    link.load_lane(1, 3, tone, 4.0, 96000);
                }
                if n == 10 {
                    link.lane_op(1, 3, LaneOp::Trigger { instant: true }, 4);
                }
                if n == 20 && ask {
                    link.send(Cmd::LaneGrab(1, 3, Box::new(vec![[0.0; 2]; 96000]), crate::loopdeck::peaks_tag(1, 3)));
                }
                let a = alloc::count_on_this_thread(|| rt.process(&mut buf, 2));
                if let Some(c) = a {
                    allocs += c;
                    counted = true;
                }
                out.extend(buf.iter().map(|f| f.to_bits()));
            }
            link.pull(&mut ui);
            if ask {
                let got = link.take_grabs();
                assert!(got.iter().any(|g| g.0 == crate::loopdeck::peaks_tag(1, 3) && g.1.len() == 96000), "the copy came back");
            }
            (out, allocs, counted)
        };
        let (plain, _, _) = run(false);
        let (asked, allocs, counted) = run(true);
        assert!(plain.iter().any(|&b| f32::from_bits(b) != 0.0), "the loop played");
        assert_eq!(plain, asked, "the loop's output is bit-identical with and without the request");
        if counted {
            assert_eq!(allocs, 0, "the audio thread allocated {allocs} times");
        }
    }

    /// HV-156 (DEL): DEL on each of the eight rows clears only that row (the others keep their loops and go on playing), and DEL on an empty row
    /// is a safe no-op; the audio thread allocates and frees nothing.
    #[test]
    fn del_on_each_of_the_eight_rows_clears_only_that_row_and_on_an_empty_row_does_nothing() {
        use crate::loopdeck::{LoopDeck, LANES};
        let _locks = alloc::both_locks();
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let allocs = std::cell::Cell::new(0u64);
        let mut counted = false;
        let mut step = |ui: &mut Engine, link: &mut Link, rt: &mut RtEngine, n: usize| {
            for _ in 0..n {
                link.pull(ui);
                if let Some(c) = alloc::count_on_this_thread(|| rt.process(&mut buf, 2)) {
                    allocs.set(allocs.get() + c);
                    counted = true;
                }
            }
        };
        step(&mut ui, &mut link, &mut rt, 6);
        allocs.set(0);
        let row = |rt: &RtEngine, k: usize| {
            let r = &rt.engine.loopdecks[1].as_ref().unwrap().lanes[k].rec;
            (r.state, r.playing, r.len)
        };
        for k in 0..LANES {
            link.load_lane(1, k, vec![[0.02, 0.02]; 96000], 4.0, 96000);
        }
        step(&mut ui, &mut link, &mut rt, 20);
        // DEL on an empty row is nothing: row 8 is cleared first, then DEL again on it
        link.lane_op(1, 7, LaneOp::Delete, 4);
        step(&mut ui, &mut link, &mut rt, 3);
        assert_eq!(row(&rt, 7).0, looprec::State::Empty);
        link.lane_op(1, 7, LaneOp::Delete, 4);
        step(&mut ui, &mut link, &mut rt, 3);
        assert_eq!(row(&rt, 7).0, looprec::State::Empty, "DEL on an empty row stays empty");
        assert!((0..7).all(|k| row(&rt, k) == (looprec::State::Ready, true, 96000)), "and the other rows are untouched");
        // then each of rows 1..7 in turn: only that one goes
        for d in 0..7 {
            link.lane_op(1, d, LaneOp::Delete, 4);
            step(&mut ui, &mut link, &mut rt, 3);
            for k in 0..LANES {
                let r = row(&rt, k);
                if k <= d || k == 7 {
                    assert_eq!((r.0, r.1), (looprec::State::Empty, false), "after DEL on row {} row {} is empty and stopped", d + 1, k + 1);
                } else {
                    assert_eq!(r, (looprec::State::Ready, true, 96000), "after DEL on row {} row {} is intact and playing", d + 1, k + 1);
                }
            }
        }
        if counted {
            assert_eq!(allocs.get(), 0, "the audio thread allocated or freed {} times", allocs.get());
        }
    }

    /// HV-156 (pending): the swap through the real mirror WITH the Master Clock running (4 beats a bar): a load into a playing row is queued
    /// (the mirror says "loading at next bar", pend == 3) until a bar line of the clock, then the new loop replaces the old and the mirror
    /// clears; a stopped master clock leaves it waiting.
    #[test]
    fn a_load_into_a_playing_row_waits_for_the_next_bar_of_a_running_master_clock_and_is_shown_until_then() {
        use crate::loopdeck::LoopDeck;
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        const SRL: f32 = 48000.0;
        let mut ui = Engine::new(SRL);
        let (mut link, mut rt) = pair(Engine::new(SRL));
        ui.auto_master = false;
        ui.decks[1].loopdeck = true;
        ui.loopdecks[1] = Some(Box::new(LoopDeck::new(SRL)));
        let mut buf = vec![0.0f32; 2 * 512];
        let mut step = |ui: &mut Engine, link: &mut Link, rt: &mut RtEngine, n: usize| {
            for _ in 0..n {
                link.pull(ui);
                rt.process(&mut buf, 2);
            }
        };
        step(&mut ui, &mut link, &mut rt, 6);
        link.load_lane(1, 0, vec![[0.5, 0.5]; 96000], 4.0, 96000);
        step(&mut ui, &mut link, &mut rt, 20);
        let mirror = |ui: &Engine| {
            let r = &ui.loopdecks[1].as_ref().unwrap().lanes[0].rec;
            (r.pend, r.len)
        };
        assert_eq!(mirror(&ui), (0, 96000), "the first load is in, nothing waits");
        link.load_lane(1, 0, vec![[0.25, 0.25]; 48000], 2.0, 96000);
        step(&mut ui, &mut link, &mut rt, 2);
        assert_eq!(mirror(&ui), (3, 96000), "the second load waits: the row says loading at next bar and still holds the old loop");
        let mut seen_wait = 0;
        let mut applied = false;
        for _ in 0..800 {
            step(&mut ui, &mut link, &mut rt, 1);
            let m = mirror(&ui);
            if m.0 == 3 {
                seen_wait += 1;
            } else {
                applied = true;
                assert_eq!(m, (0, 48000), "the new loop replaced the old on the bar");
                break;
            }
        }
        assert!(seen_wait > 10, "it was shown for a good while ({seen_wait} frames of the mirror)");
        assert!(applied, "and it happened on a bar line");
    }

}

/// HV-168 investigation: a short CUE stab through the real mirror -> Link -> audio thread path.
#[cfg(test)]
mod cue_stab_link_tests {
    use super::*;
    use crate::library::DEMOS;
    use std::fmt::Write as _;

    fn track(i: usize) -> Arc<Track> {
        static C: std::sync::OnceLock<Vec<Arc<Track>>> = std::sync::OnceLock::new();
        C.get_or_init(|| DEMOS.iter().map(|d| Arc::new(crate::track::demo_track(d.title, d.bpm, d.bars, d.root, d.style))).collect())[i].clone()
    }

    const SR: f32 = 48000.0;
    const CB_MS: f64 = 512.0 / 48000.0 * 1000.0;

    /// A stab list [(press_ms, release_ms)] with UI frames every `frame_ms`, audio callbacks every 512 frames;
    /// how many stabs were heard (some callback in [press, release + 2 callbacks] carried sound from deck 1).
    fn run(stabs: &[(f64, f64)], frame_ms: f64, frame_phase: f64, sync: bool, hot: bool) -> (usize, Vec<bool>) {
        let mut ui = Engine::new(SR);
        let (mut link, mut rt) = pair(Engine::new(SR));
        ui.auto_master = false;
        ui.decks[1].load(track(0), Some(1));
        let cue = ui.decks[1].grid.pos_of_beat(8.0);
        ui.decks[1].cue = cue;
        ui.decks[1].pos = cue;
        if hot {
            let mut cp = crate::grid::CuePoint::new(crate::grid::CueType::Cue, cue, 0.0);
            cp.hotcue = Some(0);
            ui.decks[1].cues.push(cp);
        }
        if sync {
            ui.decks[0].load(track(1), Some(0));
            ui.decks[0].playing = true;
            ui.decks[0].sync = false;
            ui.master_deck = Some(0);
            ui.decks[1].sync = true;
        }
        let mut buf = vec![0.0f32; 2 * 512];
        link.pull(&mut ui);
        for _ in 0..4 {
            rt.process(&mut buf, 2);
            link.pull(&mut ui);
        }
        let t0 = 200.0; // all times are after this
        let end = stabs.last().map_or(0.0, |s| s.1) + 200.0;
        let mut ev: Vec<(f64, bool)> = stabs.iter().flat_map(|&(p, r)| [(t0 + p, true), (t0 + r, false)]).collect();
        ev.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut ei = 0;
        let mut heard = vec![false; stabs.len()];
        let (mut next_frame, mut next_cb) = (frame_phase, 0.0);
        let mut t = 0.0;
        while t < t0 + end {
            // the next thing to happen: a UI frame or an audio callback
            if next_frame <= next_cb {
                t = next_frame;
                next_frame += frame_ms;
                // the frame: the controller's presses are applied first, then the link
                while ei < ev.len() && ev[ei].0 <= t {
                    let d = &mut ui.decks[1];
                    match (ev[ei].1, hot) {
                        (true, false) => d.cue_down(),
                        (false, false) => d.cue_up(),
                        (true, true) => d.hotcue_down(0),
                        (false, true) => d.hotcue_up(0),
                    }
                    ei += 1;
                }
                link.pull(&mut ui);
            } else {
                t = next_cb;
                next_cb += CB_MS;
                rt.process(&mut buf, 2);
                // sound from deck 1 in this callback: credit the stab it falls in (press .. release + one callback)
                if rt.engine.decks[1].playing || rt.engine.decks[1].hold.is_some() {
                    let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                    if peak > 0.001 || sync {
                        for (i, &(p, r)) in stabs.iter().enumerate() {
                            if t >= t0 + p && t <= t0 + r + 2.0 * CB_MS {
                                heard[i] = true;
                            }
                        }
                    }
                }
            }
        }
        (heard.iter().filter(|h| **h).count(), heard)
    }

    #[test]
    fn cue_stab_through_the_link() {
        let mut out = String::new();
        writeln!(out, "## single stab, no sync: share of 60 press phases (across 16.7 ms) that gave NO sound, by stab length").unwrap();
        for frame_ms in [16.667, 8.333, 33.3] {
            let mut row = format!("UI frame {frame_ms:5.1} ms: ");
            for dur in [5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.0, 90.0] {
                let mut none = 0;
                for k in 0..60 {
                    let p = 100.0 + k as f64 * 0.7;
                    let (n, _) = run(&[(p, p + dur)], frame_ms, 3.0, false, false);
                    if n == 0 {
                        none += 1;
                    }
                }
                write!(row, "{dur:.0}ms:{:>3.0}%  ", none as f64 / 60.0 * 100.0).unwrap();
            }
            writeln!(out, "{row}").unwrap();
        }
        for (label, sync, hot) in [("sync off", false, false), ("sync on (deck A master)", true, false), ("hotcue, sync off", false, true)] {
            for dur in [40.0, 60.0] {
                let spacing = 60000.0 / 128.0 / 4.0;
                let stabs: Vec<(f64, f64)> = (0..64).map(|i| (100.0 + i as f64 * spacing, 100.0 + i as f64 * spacing + dur)).collect();
                let (n, heard) = run(&stabs, 16.667, 5.0, sync, hot);
                let missed: Vec<usize> = heard.iter().enumerate().filter(|(_, h)| !**h).map(|(i, _)| i + 1).collect();
                writeln!(out, "## 64 stabs, 1/4-beat spacing at 128 BPM, {dur:.0} ms long, {label}: heard {n}/64, missed {missed:?}").unwrap();
            }
        }
        let _ = std::fs::write(r"C:\HvCapture\cue-link.txt", &out);
        println!("{out}");
    }

    // ---- HV-168: every press counts ---------------------------------------------------------------------------

    /// A mirror and its audio engine, deck 0 cued on a beat, synced to the Master Clock (so only deck 0 is heard).
    fn linked_rig() -> (Engine, Link, RtEngine) {
        let mut ui = Engine::new(SR);
        let (mut link, mut rt) = pair(Engine::new(SR));
        ui.auto_master = false;
        ui.decks[0].load(track(0), Some(0));
        let cue = ui.decks[0].grid.pos_of_beat(8.0);
        ui.decks[0].cue = cue;
        ui.decks[0].pos = cue;
        ui.decks[0].sync = true;
        ui.clock_as_master();
        ui.clock_bpm = 128.0;
        let mut buf = vec![0.0f32; 2 * 512];
        link.pull(&mut ui);
        for _ in 0..6 {
            rt.process(&mut buf, 2);
            link.pull(&mut ui);
        }
        (ui, link, rt)
    }

    fn peak(buf: &[f32]) -> f32 {
        buf.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    }

    #[test]
    fn a_press_and_release_inside_one_ui_frame_still_sounds() {
        for hot in [false, true] {
            let (mut ui, mut link, mut rt) = linked_rig();
            let cue = ui.decks[0].cue;
            if hot {
                let mut cp = crate::grid::CuePoint::new(crate::grid::CueType::Cue, cue, 0.0);
                cp.hotcue = Some(0);
                ui.decks[0].cues.push(cp);
                link.pull(&mut ui);
            }
            let mut buf = vec![0.0f32; 2 * 512];
            // one frame: the press and the release together (a stab under a frame, or a stall that queued both)
            if hot { ui.decks[0].hotcue_down(0) } else { ui.decks[0].cue_down() }
            if hot { ui.decks[0].hotcue_up(0) } else { ui.decks[0].cue_up() }
            assert!(ui.decks[0].playing, "hot {hot}: the release waits for its press to go out");
            link.pull(&mut ui);
            rt.process(&mut buf, 2);
            assert!(peak(&buf) > 0.001, "hot {hot}: the press sounded ({})", peak(&buf));
            // the next frame: the status comes in, the release goes out and the deck is back at its cue, stopped
            link.pull(&mut ui);
            ui.deck_release_for_test();
            link.pull(&mut ui);
            rt.process(&mut buf, 2);
            assert!(!rt.engine.decks[0].playing && rt.engine.decks[0].pos == cue, "hot {hot}: stopped at the cue");
            link.pull(&mut ui);
            assert!(!ui.decks[0].playing && ui.decks[0].pos == cue && ui.decks[0].hold.is_none());
        }
    }

    #[test]
    fn a_start_and_its_stop_in_one_batch_of_commands_still_sounds_for_a_block() {
        let (mut ui, mut link, mut rt) = linked_rig();
        let cue = ui.decks[0].cue;
        let mut buf = vec![0.0f32; 2 * 512];
        // frame 1: the press goes out
        ui.decks[0].cue_down();
        ui.decks[0].cue_up();
        link.pull(&mut ui);
        // frame 2: the release goes out, before the audio thread took frame 1's commands in (a fast UI, a slow callback)
        ui.deck_release_for_test();
        link.pull(&mut ui);
        rt.process(&mut buf, 2);
        assert!(peak(&buf) > 0.001, "one block of the stab sounded ({})", peak(&buf));
        assert!(!rt.engine.decks[0].playing && rt.engine.decks[0].pos == cue && rt.engine.decks[0].hold.is_none());
        // and a following ordinary play is not touched by a leftover stop
        ui.decks[0].toggle_play();
        link.pull(&mut ui);
        rt.process(&mut buf, 2);
        assert!(rt.engine.decks[0].playing && !rt.engine.decks[0].defer_stop);
    }

    /// Where a stab press and release come from.
    #[derive(Clone, Copy, Debug)]
    enum Via {
        Direct,
        X1,
        Midi,
    }

    fn apply_effect(ui: &mut Engine, e: crate::keyboard::Effect) -> Option<bool> {
        use crate::keyboard::Effect;
        match e {
            Effect::Press(crate::keyboard::Ctl::Cue, Some(d)) => {
                ui.decks[d].cue_down();
                Some(true)
            }
            Effect::Release(crate::keyboard::Ctl::Cue, Some(d)) => {
                ui.decks[d].cue_up();
                Some(false)
            }
            _ => None,
        }
    }

    /// One press (`down`) or release on deck 0's CUE, through the chosen controller path; Some(down) when it was applied.
    fn press(via: Via, ui: &mut Engine, mapper: &mut crate::x1::Mapper, midi: &mut crate::keyboard::Mapping, down: bool) -> usize {
        let mut applied = 0;
        match via {
            Via::Direct => {
                applied += apply_effect(ui, if down { crate::keyboard::Effect::Press(crate::keyboard::Ctl::Cue, Some(0)) } else { crate::keyboard::Effect::Release(crate::keyboard::Ctl::Cue, Some(0)) }).is_some() as usize;
            }
            Via::X1 => {
                let input = crate::x1::Input::Button(crate::x1::Button::Transport(crate::x1::LEFT, crate::x1::Tb::Cue), down);
                for a in mapper.input(input, ui) {
                    if let crate::x1::Act::Key(e) = a {
                        applied += apply_effect(ui, e).is_some() as usize;
                    }
                }
            }
            Via::Midi => {
                for e in midi.dispatch_midi("unit", crate::midi::MidiSrc::note(0, 0x01), if down { 127 } else { 0 }, 0) {
                    applied += apply_effect(ui, e).is_some() as usize;
                }
            }
        }
        applied
    }

    /// `n` stabs at a quarter beat (128 BPM) of `stab_ms` each through `via`, UI frames of `frame_ms`, a stall of
    /// 300 ms every 10 s when `stall`. Returns (presses applied, releases applied, stabs heard, frames that applied a
    /// press and let no sound out before the next frame, callbacks run).
    fn run_stabs(via: Via, n: usize, stab_ms: f64, frame_ms: f64, stall: bool) -> (usize, usize, usize, usize, usize) {
        let (mut ui, mut link, mut rt) = linked_rig();
        let mut mapper = crate::x1::Mapper::new([0, 1]);
        let mut midi = crate::controllers::mixtrack_pro_fx(None, None);
        let spacing = 60000.0 / 128.0 / 4.0;
        let t0 = 200.0;
        // the events in time order: (time, down, stab index)
        let mut ev: Vec<(f64, bool, usize)> = Vec::new();
        for i in 0..n {
            ev.push((t0 + i as f64 * spacing, true, i));
            ev.push((t0 + i as f64 * spacing + stab_ms, false, i));
        }
        let end = ev.last().map_or(0.0, |e| e.0) + 400.0;
        let mut ei = 0;
        let (mut downs, mut ups, mut cbs) = (0usize, 0usize, 0usize);
        let mut buf = vec![0.0f32; 2 * 512];
        let (mut next_frame, mut next_cb) = (3.0f64, 0.0f64);
        let mut sound_times: Vec<f64> = Vec::new();
        let mut press_frames: Vec<f64> = Vec::new();
        let mut stabs_heard = vec![false; n];
        let mut applied_at: Vec<(f64, f64)> = vec![(f64::INFINITY, f64::INFINITY); n];
        let mut stalls_done = 0usize;
        loop {
            let t = next_frame.min(next_cb);
            if t > end {
                break;
            }
            if next_frame <= next_cb {
                let now = next_frame;
                // a stall: this frame comes 300 ms late, the events queued up meanwhile (at 3 s and 6 s)
                if stall && stalls_done < 2 && now >= 3000.0 * (stalls_done as f64 + 1.0) {
                    stalls_done += 1;
                    next_frame = now + 300.0;
                    continue;
                }
                let mut had_press = false;
                while ei < ev.len() && ev[ei].0 <= now {
                    let (_, down, i) = ev[ei];
                    let k = press(via, &mut ui, &mut mapper, &mut midi, down);
                    if down {
                        downs += k;
                        had_press |= k > 0;
                        applied_at[i].0 = now;
                    } else {
                        ups += k;
                        applied_at[i].1 = now;
                    }
                    ei += 1;
                }
                if had_press {
                    press_frames.push(now);
                }
                ui.deck_release_for_test();
                link.pull(&mut ui);
                next_frame += frame_ms;
            } else {
                rt.process(&mut buf, 2);
                cbs += 1;
                if peak(&buf) > 0.001 {
                    sound_times.push(next_cb);
                }
                next_cb += CB_MS;
            }
        }
        for i in 0..n {
            let (a, b) = applied_at[i];
            let hi = if b.is_finite() { b + frame_ms + 3.0 * CB_MS } else { a + 4.0 * CB_MS };
            stabs_heard[i] = a.is_finite() && sound_times.iter().any(|&s| s > a && s <= hi);
        }
        let silent_frames = press_frames.iter().filter(|&&f| !sound_times.iter().any(|&s| s > f && s <= f + frame_ms + 2.0 * CB_MS)).count();
        // the end state: every release came, the deck is stopped at its cue
        assert!(!ui.decks[0].playing && ui.decks[0].hold.is_none(), "{via:?}: the deck ends stopped");
        (downs, ups, stabs_heard.iter().filter(|h| **h).count(), silent_frames, cbs)
    }

    #[test]
    fn sixty_four_stabs_at_a_quarter_beat_all_count_through_the_x1_the_midi_path_and_a_stall() {
        for via in [Via::Direct, Via::X1, Via::Midi] {
            for stab_ms in [10.0, 40.0, 60.0] {
                let (d, u, heard, silent, _) = run_stabs(via, 64, stab_ms, 16.667, false);
                assert_eq!((d, u), (64, 64), "{via:?} {stab_ms} ms: every press and release applied");
                assert_eq!(heard, 64, "{via:?} {stab_ms} ms: 64 of 64 stabs sounded");
                assert_eq!(silent, 0);
            }
            // across the stall: every press and release is still applied, in order, and every frame that applied a press
            // let sound out (stabs inside one stalled frame share its sound)
            let (d, u, heard, silent, cbs) = run_stabs(via, 64, 40.0, 16.667, true);
            assert_eq!((d, u), (64, 64), "{via:?} stall: every press and release applied");
            assert_eq!(silent, 0, "{via:?} stall: no frame with a press stayed silent");
            assert!(heard >= 56, "{via:?} stall: {heard} stabs heard, the stalled frame's stabs share one sound");
            assert!(cbs > 600, "the audio callbacks ran all through the stall ({cbs})");
        }
    }
    /// A song of one 30 ms click at every beat (124 BPM, grid at 0): sound only when the playhead is on a beat.
    fn hat_track() -> Arc<Track> {
        let sr = 44100u32;
        let frames = (sr as usize) * 200;
        let beat = 60.0 / 124.0 * sr as f64;
        let mut data = vec![0.0f32; frames * 2];
        let mut k = 0.0f64;
        while (k * beat) as usize + 1400 < frames {
            let at = (k * beat).ceil() as usize;
            for i in at..at + 1300 {
                let t = (i - at) as f32;
                let v = 0.5 * (1.0 - t / 1300.0) * (t * 0.9).sin();
                data[2 * i] = v;
                data[2 * i + 1] = v;
            }
            k += 1.0;
        }
        Arc::new(Track { title: "hat".into(), artist: "a".into(), sr, data, frames, bpm: 124.0, grid_offset: 0.0, auto_bpm: 124.0, auto_grid: 0.0, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1], key: None, stream: None })
    }

    /// HV-168 rc.1 blocker: a stab deck BeatSynced to a playing master DECK (not the Master Clock), as on the Yoga.
    fn deck_master_rig(glide: bool) -> (Engine, Link, RtEngine) {
        let mut ui = Engine::new(SR);
        let (mut link, mut rt) = pair(Engine::new(SR));
        ui.auto_master = false;
        ui.cue_stab_glide = glide;
        ui.beat_sync = true;
        ui.decks[1].load(track(1), Some(1));
        ui.decks[0].load(hat_track(), Some(0));
        let cue = ui.decks[0].grid.pos_of_beat(8.0);
        ui.decks[0].cue = cue;
        ui.decks[0].pos = cue;
        ui.decks[1].playing = true;
        ui.decks[1].volume = 0.0;
        ui.master_deck = Some(1);
        let mut buf = vec![0.0f32; 2 * 512];
        link.pull(&mut ui);
        for _ in 0..40 {
            rt.process(&mut buf, 2);
            link.pull(&mut ui);
        }
        (ui, link, rt)
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Ev {
        Down,
        Up,
        Play,
        SyncOn,
    }

    /// The app's frame order, with callbacks between: a frame is `pull` (which sends what is left, then reads the audio status),
    /// housekeeping (a release due), the events that came since (the keyboard), `push`. `stall`: [(from_ms, to_ms)] windows where no
    /// frame runs. Returns the callbacks' (time, peak, deck 0 playing in the audio engine).
    fn session(glide: bool, hat: bool, evs: &[(f64, Ev)], stall: &[(f64, f64)], end: f64) -> Vec<(f64, f32, bool)> {
        let (mut ui, mut link, mut rt) = deck_master_rig(glide);
        if !hat {
            ui.decks[0].load(track(0), Some(0));
            let cue = ui.decks[0].grid.pos_of_beat(8.0);
            ui.decks[0].cue = cue;
            ui.decks[0].pos = cue;
        }
        ui.decks[0].sync = false;
        let (mut next_frame, mut next_cb) = (3.0f64, 0.0f64);
        let mut ei = 0;
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 2 * 512];
        while next_frame.min(next_cb) < end {
            if next_frame <= next_cb {
                let now = next_frame;
                if let Some(w) = stall.iter().find(|w| now >= w.0 && now < w.1) {
                    next_frame = w.1;
                    continue;
                }
                link.pull(&mut ui);
                ui.deck_release_for_test();
                while ei < evs.len() && evs[ei].0 <= now {
                    let d = &mut ui.decks[0];
                    match evs[ei].1 {
                        Ev::Down => d.cue_down(),
                        Ev::Up => d.cue_up(),
                        Ev::Play => d.toggle_play(),
                        Ev::SyncOn => d.sync = true,
                    }
                    ei += 1;
                }
                link.push(&mut ui);
                // after a stall the next frame follows at once (the queue of frames is empty): 2 ms
                next_frame += if stall.iter().any(|w| (now - w.1).abs() < 0.5) { 2.0 } else { 16.667 };
            } else {
                rt.process(&mut buf, 2);
                out.push((next_cb, peak(&buf), rt.engine.decks[0].playing));
                next_cb += CB_MS;
            }
        }
        out
    }

    fn loud_in(r: &[(f64, f32, bool)], a: f64, b: f64) -> usize {
        r.iter().filter(|c| c.0 >= a && c.0 <= b && c.1 > 0.001).count()
    }

    #[test]
    fn hv168_stabs_after_sync_on_inside_a_stall_and_play_to_latch_with_a_master_deck_all_sound() {
        let mut report = String::new();
        for glide in [false, true] {
            // (a) stab 1 held across SYNC on, then stab 2 (a song of one click per beat)
            let r = session(glide, true, &[(100.0, Ev::Down), (1100.0, Ev::SyncOn), (1700.0, Ev::Up), (8000.0, Ev::Down), (9600.0, Ev::Up)], &[], 10500.0);
            writeln!(report, "glide={glide} (a) stab 1 {} loud callbacks, stab 2 {} loud callbacks", loud_in(&r, 100.0, 1800.0), loud_in(&r, 8000.0, 9700.0)).unwrap();
            assert!(loud_in(&r, 100.0, 1800.0) > 0 && loud_in(&r, 8000.0, 9700.0) > 0, "glide={glide}: a stab held across SYNC on, and the first one after it, sounded");
            // (b) 10 press+release pairs, each inside a 300 ms freeze (the stall of the Yoga run)
            let mut evs = vec![(50.0, Ev::SyncOn)];
            let mut stall = Vec::new();
            for n in 0..10 {
                let t = 1000.0 + n as f64 * 2000.0 + n as f64 * 1.7;
                stall.push((t, t + 300.0));
                evs.push((t + 80.0, Ev::Down));
                evs.push((t + 180.0, Ev::Up));
            }
            let r = session(glide, true, &evs, &stall, 22000.0);
            let silent: Vec<usize> = (0..10).filter(|n| { let t = 1000.0 + *n as f64 * 2000.0 + *n as f64 * 1.7; loud_in(&r, t + 290.0, t + 700.0) == 0 }).collect();
            for n in 0..10 {
                let t = 1000.0 + n as f64 * 2000.0 + n as f64 * 1.7;
                let first: Vec<String> = r.iter().filter(|c| c.0 >= t + 295.0 && c.0 <= t + 330.0).map(|c| format!("{:.0}:{:.2}", c.0 - t - 300.0, c.1)).collect();
                writeln!(report, "glide={glide}   pair {n}: callbacks after the thaw (ms:peak) {first:?}").unwrap();
            }
            writeln!(report, "glide={glide} (b) stall pairs with no sound (0-based): {silent:?}").unwrap();
            assert!(silent.is_empty(), "glide={glide}: a press and release in one frozen frame sounded every time (silent: {silent:?})");
            // (c) PLAY during a held stab: stays playing after CUE is released
            let r = session(glide, false, &[(50.0, Ev::SyncOn), (100.0, Ev::Down), (500.0, Ev::Play), (1000.0, Ev::Up)], &[], 2500.0);
            let n_after = r.iter().filter(|c| c.0 > 1200.0 && c.2).count();
            writeln!(report, "glide={glide} (c) latch: {n_after} callbacks of {} after release with the deck playing", r.iter().filter(|c| c.0 > 1200.0).count()).unwrap();
            assert_eq!(n_after, r.iter().filter(|c| c.0 > 1200.0).count(), "glide={glide}: PLAY during a held stab latches");
        }
        let _ = std::fs::write("C:/HvCapture/a168/repro1.txt", &report);
        println!("{report}");
    }

    /// HV-168 acceptance: PLAY during a held CUE latches, in both modes, whenever it comes: in the frame of the CUE press, one frame
    /// after, later, and with the CUE release one frame before, in the same frame as, one frame after or long after the PLAY. The deck
    /// is playing, on both sides of the link, and heard, to the end.
    #[test]
    fn hv168_play_during_a_held_cue_latches_whenever_it_comes_in_both_modes() {
        let fr = 16.667;
        let mut cases = 0;
        for glide in [false, true] {
            for k in [0.0, 1.0, 2.0, 5.0, 20.0, 60.0] {
                for j in [-1.0, -0.03, 0.0, 1.0, 30.0] {
                    if k + j < 0.0 {
                        continue;
                    }
                    let (down, play, up) = (100.0, 100.0 + k * fr, 100.0 + (k + j) * fr);
                    let evs = [(50.0, Ev::SyncOn), (down, Ev::Down), (play, Ev::Play), (up, Ev::Up)];
                    // (events at the same time apply in the order written: CUE, PLAY, then the release when j == 0; j == -1 puts the
                    // release a frame before PLAY)
                    let mut evs: Vec<(f64, Ev)> = evs.to_vec();
                    evs.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let r = session(glide, false, &evs, &[], up.max(play) + 2500.0);
                    let end = up.max(play) + 2500.0;
                    let late: Vec<_> = r.iter().filter(|c| c.0 > end - 1200.0).collect();
                    assert!(!late.is_empty());
                    assert!(late.iter().all(|c| c.2), "glide={glide} PLAY +{k} frames, release {j:+} frames from it: the deck was still playing at the end");
                    assert!(late.iter().all(|c| c.1 > 0.001), "glide={glide} PLAY +{k}, release {j:+}: and heard");
                    cases += 1;
                }
            }
        }
        assert!(cases >= 50, "{cases} cases");
    }

}
