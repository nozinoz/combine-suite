//! HV-231: one shared key-lock stretcher per group of loops in a Loop Deck (design: planning reference/research/hv231-shared-key-lock-design-2026-11-26.md).
//!
//! The loops of a deck that would stretch at the SAME speed (the speed `LoopRec::would_stretch` judges, to 0.05 %) share ONE `Keylock`. Its input is the
//! SUM of those loops' raw reads, each at its own position and weighted by that loop's level x wet gain x trim x its share (`s`), so what `tick_clocked`
//! and `LoopDeck::tick` did to a loop after the stretch is done before it. The stretcher is fed `lead` (about 90 ms) ahead of the playhead, so a weight
//! changed now is heard a delay `d` later; the loop's own PLAIN sound is therefore faded by the share as it was `d` frames ago (a ring of the share
//! per loop), which makes a loop joining or leaving a group a crossfade between the plain and the stretched sound, exactly in step with the stretcher.
//! No allocation after `new`.

use crate::engine::MAX_BLOCK;
use crate::loopdeck::{Lane, LANES};
use crate::looprec::{LoopRec, LoopSrc, KL_FADE_SECS};
use crate::stretch::{Block, Keylock, LoopSpan, Source};
use std::cell::Cell;

/// Stretchers a Loop Deck owns (the pool): speed groups beyond it play plain.
pub const GROUPS: usize = 5;
/// The share ring: more than the longest delay plus one block.
const RING: usize = 16384;
/// Loops whose speeds differ by less than this share a stretcher (the threshold `would_stretch` uses).
const SAME_SPEED: f64 = 0.0005;
/// The trims' ramp (looprec's XF_SECS).
const TRIM_FADE_SECS: f64 = 0.008;

struct Part<'a> {
    src: LoopSrc<'a>,
    /// Where this loop is against the group's reference (its leader), in frames.
    off: f64,
    g0: f32,
    g1: f32,
    trim: (u16, u16),
    beats: f64,
    fpb: f64,
    fade: f64,
}

/// The sum of a group's loops as a `Source` the stretcher reads.
pub struct LaneMix<'a> {
    parts: [Option<Part<'a>>; LANES],
    rate: u32,
    /// Input frames this block takes (the weights ramp from `g0` to `g1` over them; 0 = no ramp) and how many were read.
    ramp_n: f32,
    n: Cell<u32>,
}

impl Source for LaneMix<'_> {
    fn rate(&self) -> u32 {
        self.rate
    }
    fn len(&self) -> usize {
        usize::MAX
    }
    fn frame(&self, _i: usize) -> (f32, f32) {
        (0.0, 0.0)
    }
    fn id(&self) -> usize {
        // one group is one stream: the loops in it change, the stretcher goes on
        1
    }
    #[inline]
    fn read_at(&self, x: f64) -> [f32; 2] {
        let c = self.n.get();
        self.n.set(c.wrapping_add(1));
        let t = if self.ramp_n > 0.0 { (c as f32 / self.ramp_n).min(1.0) } else { 1.0 };
        let mut acc = [0.0f32; 2];
        for p in self.parts.iter().flatten() {
            let mut g = if p.g0 == p.g1 { p.g1 } else { p.g0 + (p.g1 - p.g0) * t };
            if g == 0.0 {
                continue;
            }
            let mut q = x + p.off;
            let len = p.src.len as f64;
            if q >= len {
                q %= len;
            }
            let mut v = crate::stretch::read_cubic(&p.src, q);
            if p.trim != (0, 0) {
                g *= LoopRec::trim_gain(p.trim, p.beats, p.fpb, p.fade, q);
            }
            if g != 1.0 {
                v = [v[0] * g, v[1] * g];
            }
            acc[0] += v[0];
            acc[1] += v[1];
        }
        acc
    }
}

/// The frame of the block at which `tick_clocked` carries out a quantised event: where the beat (kind 2) or the bar (kind 4) first passes, by the
/// same arithmetic the engine uses (`beat = b0 + inc * n`, the previous frame's beat before it; `q_beat` for the first frame).
fn event_frame(kind: u8, q_beat: f64, b0: f64, inc: f64, frames: usize) -> Option<usize> {
    let mut prev = q_beat;
    for n in 0..frames {
        let beat = b0 + inc * n as f64;
        let hit = if kind == 2 { beat.floor() > prev.floor() } else { (beat / 4.0).floor() > (prev / 4.0).floor() };
        if hit {
            return Some(n);
        }
        prev = beat;
    }
    None
}

/// One loop's place in the sharing.
struct LaneShare {
    grp: Option<u8>,
    /// The share the stretched sound has of this loop in the stretcher's input (0..1), the weight it was fed with last block, and the frames the
    /// stretched sound still has to be heard after the loop left the input.
    s: f32,
    g_prev: f32,
    tail: usize,
    active: bool,
    /// The ring of `s` per frame; `wc` is the write count, `w0` the count at the start of this block, `d` the stretcher's delay.
    ring: Vec<f32>,
    wc: usize,
    w0: usize,
    d: usize,
    /// The loop's mute and play state as the last block saw them (an instant gesture is a change of either).
    prev_mute: bool,
    prev_play: bool,
    /// The frame of this block at which the loop's own quantised event (stop on the beat, swap at the bar) is carried out: its plain sound is
    /// silent before it (its solo stretcher carries it) and whole after it.
    ev: Option<usize>,
}

struct KGroup {
    kl: Keylock,
    out: Vec<[f32; 2]>,
    speed: f64,
    leader: Option<usize>,
    pos1: f64,
    live: bool,
    ran: bool,
    /// The fallback for an instant gesture (design note, companion file): a group that loses a loop by a hand mute or stop is faded out (`tgt` 0) while a
    /// spare one (`follows` it) that never had the loop and is primed from the rest of the mix is faded in; `pres` is the presence 0..1 (equal power).
    pres: f32,
    tgt: f32,
    follows: Option<u8>,
    partner: Option<u8>,
    force_run: bool,
    gain0: f32,
    gain1: f32,
    frames: usize,
    /// On-beat stop or swap (HV-231, approach B): the group carries ONE loop that is about to stop or be replaced at a beat; its sound is cut to
    /// silence at frame `gate_at` of the block the event falls in, and the group is released after that block (`gate_done`). `fade_len` is the
    /// length of the cross-fade that split the loop out (frames; 0 = the standard 50 ms).
    solo: bool,
    gate_at: Option<usize>,
    gate_done: bool,
    fade_len: f32,
    /// A solo group: the group it was split from and the kind of event it waits for (a second loop with the same event, pressed while the split is
    /// fading, joins it: the group is started over from both loops).
    origin: Option<u8>,
    kind: u8,
}

pub struct Shared {
    groups: Vec<KGroup>,
    share: Vec<LaneShare>,
    rate: f64,
    /// Instant gestures (mute, stop of a loop in a group) take the loop out at once by the fallback instead of after the stretcher's delay.
    pub instant: bool,
    /// Quantised stops or swaps that found no spare stretcher in the pool and were heard late (the summed path's delay); counted, never silent.
    pub late_events: u32,
    /// Quantised stops or swaps split out into a solo stretcher (the counterpart of `late_events`).
    pub split_events: u32,
}

impl Shared {
    /// The pool of stretchers and the rings, made here (never on the audio thread). `split` = fix B (splitComputation) for these stretchers.
    pub fn new(sr: f32, split: bool) -> Shared {
        Shared {
            groups: (0..GROUPS)
                .map(|_| KGroup { kl: Keylock::new_split(sr, split), out: vec![[0.0; 2]; MAX_BLOCK], speed: 1.0, leader: None, pos1: 0.0, live: false, ran: false, pres: 1.0, tgt: 1.0, follows: None, partner: None, force_run: false, gain0: 1.0, gain1: 1.0, frames: 0, solo: false, gate_at: None, gate_done: false, fade_len: 0.0, origin: None, kind: 0 })
                .collect(),
            share: (0..LANES)
                .map(|_| LaneShare { grp: None, s: 0.0, g_prev: 0.0, tail: 0, active: false, ring: vec![0.0; RING], wc: 0, w0: 0, d: 0, prev_mute: false, prev_play: false, ev: None })
                .collect(),
            rate: sr as f64,
            instant: false,
            late_events: 0,
            split_events: 0,
        }
    }

    /// How many stretchers the lanes would use at the timelines `tl` (the count limit's unit): the distinct speeds among the loops that would
    /// stretch, at most the pool.
    pub fn count_groups(lanes: &[Lane; LANES], tl: &[(f64, f64); LANES]) -> usize {
        let mut seen = [0.0f64; LANES];
        let mut n = 0;
        for (l, t) in lanes.iter().zip(tl.iter()) {
            if l.rec.would_stretch(t.1) {
                let sp = t.1 * l.rec.len as f64 / l.rec.beats.max(1.0);
                if !seen[..n].iter().any(|s| (s - sp).abs() <= SAME_SPEED) {
                    seen[n] = sp;
                    n += 1;
                }
            }
        }
        n.min(GROUPS)
    }

    /// The stretchers that are running (for the health row and the tests).
    pub fn live_groups(&self) -> usize {
        self.groups.iter().filter(|g| g.live).count()
    }
    /// Times the pool's stretchers were primed since they were made (the tests).
    pub fn primes(&self) -> u64 {
        self.groups.iter().map(|g| g.kl.primes).sum()
    }
    /// The delay (output frames) between a change of a loop's weight in the stretcher's input and its being heard, for the loop's group (0 = none).
    pub fn delay_of(&self, k: usize) -> usize {
        self.share[k].d
    }

    /// The block `frames` long: decide the groups, move the shares, and run each group's stretcher over the sum of its loops' sound into its own
    /// block buffer. `budget` is how many cold stretchers may start now (each start is a burst); a group that cannot start waits a block.
    pub fn prepare(&mut self, lanes: &[Lane; LANES], tl: &[(f64, f64); LANES], frames: usize, keylock: bool, budget: &mut u32) {
        let ok = frames > 0 && frames <= MAX_BLOCK;
        let mut sp = [f64::NAN; LANES];
        for k in 0..LANES {
            let r = &lanes[k].rec;
            if ok && keylock && r.would_stretch(tl[k].1) {
                sp[k] = tl[k].1 * r.len as f64 / r.beats.max(1.0);
            }
        }
        let fade_frames = (KL_FADE_SECS * self.rate as f32).max(1.0);
        // HV-231 (approach B): a solo group whose loop has had its event (or whose request was cancelled) is released; the loop's own plain sound
        // carries it and, if it still plays, it joins a group again by the normal way (plain first, the stretched sound crossfaded in)
        for gi in 0..GROUPS {
            if !(self.groups[gi].live && self.groups[gi].solo) {
                continue;
            }
            let lane = (0..LANES).find(|&k| self.share[k].grp == Some(gi as u8));
            let cancelled = !self.groups[gi].gate_done && lane.is_some_and(|k| !matches!(lanes[k].rec.pending_kind().0, 2 | 4));
            if self.groups[gi].gate_done || cancelled || lane.is_none() {
                {
                    let g = &mut self.groups[gi];
                    g.live = false;
                    g.ran = false;
                    g.leader = None;
                    g.kl.stop();
                    g.pres = 1.0;
                    g.tgt = 1.0;
                    g.solo = false;
                    g.gate_at = None;
                    g.gate_done = false;
                    g.fade_len = 0.0;
                }
                for sh in self.share.iter_mut() {
                    if sh.grp == Some(gi as u8) {
                        sh.grp = None;
                        sh.s = 0.0;
                        sh.g_prev = 0.0;
                        sh.tail = 0;
                        sh.active = false;
                        sh.ev = None;
                    }
                }
            }
        }
        for sh in self.share.iter_mut() {
            sh.ev = None;
        }
        // a retiring group whose fade is over is released; its loops go on in the group that followed it
        for gi in 0..GROUPS {
            if self.groups[gi].live && self.groups[gi].tgt < 1.0 && self.groups[gi].pres <= 0.0 {
                let partner = self.groups[gi].partner;
                {
                    let g = &mut self.groups[gi];
                    g.live = false;
                    g.ran = false;
                    g.leader = None;
                    g.kl.stop();
                    g.pres = 1.0;
                    g.tgt = 1.0;
                    g.partner = None;
                    g.follows = None;
                    g.fade_len = 0.0;
                }
                for sh in self.share.iter_mut() {
                    if sh.grp == Some(gi as u8) {
                        sh.grp = partner;
                    }
                }
                if let Some(p) = partner {
                    self.groups[p as usize].follows = None;
                }
            }
        }
        // HV-231 (approach B): a loop of a steady group that waits for a quantised stop or swap is split out into its own solo stretcher NOW, so that
        // at the beat its sound can be cut at the frame (as the per-loop key lock is), without waiting for the stretcher's delay
        if ok && keylock {
            for k in 0..LANES {
                let (kind, _) = lanes[k].rec.pending_kind();
                if !(kind == 2 || kind == 4) {
                    continue;
                }
                let Some(g) = self.share[k].grp else { continue };
                let gi = g as usize;
                let (solo, live, steady) = {
                    let gr = &self.groups[gi];
                    (gr.solo, gr.live, gr.tgt >= 1.0 && gr.follows.is_none() && gr.partner.is_none())
                };
                if solo || !self.share[k].active {
                    continue;
                }
                if !live || !steady {
                    // a split of this group is still fading: a loop with the same event joins the solo group of that split (started over from both);
                    // anything else is heard late (counted)
                    let join = self.groups.iter().position(|s| s.live && s.solo && !s.gate_done && s.origin == Some(g) && s.kind == kind);
                    match join {
                        Some(si) => {
                            self.share[k].grp = Some(si as u8);
                            self.groups[si].kl.stop();
                            self.groups[si].force_run = true;
                            if let Some(g2) = self.groups[gi].partner {
                                let g2 = g2 as usize;
                                self.groups[g2].kl.stop();
                                self.groups[g2].force_run = true;
                            }
                            self.split_events += 1;
                        }
                        None => self.late_events += 1,
                    }
                    continue;
                }
                let others = (0..LANES).any(|j| j != k && self.share[j].grp == Some(g) && self.share[j].active && lanes[j].rec.pending_kind().0 == 0 && lanes[j].rec.playing);
                let mut spare = [usize::MAX; 2];
                let mut ns = 0;
                for (i, gr) in self.groups.iter().enumerate() {
                    if !gr.live && ns < 2 {
                        spare[ns] = i;
                        ns += 1;
                    }
                }
                let need = if others { 2 } else { 1 };
                if ns < need {
                    self.late_events += 1;
                    continue;
                }
                // the cross-fade: as long as the time to the event lets it be (down to 8 ms: the error of a press that close is at most that)
                let (b0, inc) = tl[k];
                let to_ev = if kind == 2 { ((b0.floor() + 1.0) - b0) / inc.max(1e-12) } else { (((b0 / 4.0).floor() + 1.0) * 4.0 - b0) / inc.max(1e-12) };
                let fade = (to_ev as f32).clamp((0.008 * self.rate as f32).max(1.0), fade_frames);
                let speed = self.groups[gi].speed;
                let sidx = spare[0];
                {
                    let n = &mut self.groups[sidx];
                    n.live = true;
                    n.speed = speed;
                    n.leader = None;
                    n.pres = 0.0;
                    n.tgt = 1.0;
                    n.follows = None;
                    n.partner = None;
                    n.force_run = true;
                    n.solo = true;
                    n.gate_at = None;
                    n.gate_done = false;
                    n.fade_len = fade;
                    n.origin = Some(g);
                    n.kind = kind;
                }
                if others {
                    let n = &mut self.groups[spare[1]];
                    n.live = true;
                    n.speed = speed;
                    n.leader = None;
                    n.pres = 0.0;
                    n.tgt = 1.0;
                    n.follows = Some(g);
                    n.partner = None;
                    n.force_run = true;
                    n.fade_len = fade;
                    self.groups[gi].partner = Some(spare[1] as u8);
                }
                self.groups[gi].tgt = 0.0;
                self.groups[gi].fade_len = fade;
                self.share[k].grp = Some(sidx as u8);
                self.split_events += 1;
            }
        }
        // the frame of this block at which each solo group's loop has its event: its sound is cut there, and its plain sound is heard from there
        for gi in 0..GROUPS {
            if !(self.groups[gi].live && self.groups[gi].solo) {
                continue;
            }
            let Some(k) = (0..LANES).find(|&k| self.share[k].grp == Some(gi as u8)) else { continue };
            let (kind, qb) = lanes[k].rec.pending_kind();
            if let Some(n) = event_frame(kind, qb, tl[k].0, tl[k].1, frames) {
                self.groups[gi].gate_at = Some(n);
                self.groups[gi].gate_done = true;
                for j in 0..LANES {
                    if self.share[j].grp == Some(gi as u8) {
                        self.share[j].ev = Some(n);
                    }
                }
            }
        }
        // the fallback: a loop of a steady group that the hand muted or stopped is taken out of the sound at once
        if self.instant && ok && keylock {
            let mut gest = [false; LANES];
            for k in 0..LANES {
                let sh = &self.share[k];
                gest[k] = sh.grp.is_some_and(|g| !self.groups[g as usize].solo) && sh.s >= 1.0 && ((lanes[k].mute && !sh.prev_mute) || (!lanes[k].rec.playing && sh.prev_play));
            }
            for gi in 0..GROUPS {
                let g = &self.groups[gi];
                if !g.live || g.tgt < 1.0 || g.follows.is_some() || g.partner.is_some() {
                    continue;
                }
                if !(0..LANES).any(|k| gest[k] && self.share[k].grp == Some(gi as u8)) {
                    continue;
                }
                let others = (0..LANES).any(|k| !gest[k] && self.share[k].grp == Some(gi as u8) && self.share[k].s > 0.0 && !lanes[k].mute && lanes[k].rec.playing);
                if others {
                    let spare = self.groups.iter().position(|g| !g.live);
                    let Some(g2) = spare else { continue };
                    if *budget == 0 {
                        continue;
                    }
                    *budget -= 1;
                    let speed = self.groups[gi].speed;
                    let n = &mut self.groups[g2];
                    n.live = true;
                    n.speed = speed;
                    n.leader = None;
                    n.pres = 0.0;
                    n.tgt = 1.0;
                    n.follows = Some(gi as u8);
                    n.partner = None;
                    n.force_run = true;
                    self.groups[gi].partner = Some(g2 as u8);
                }
                self.groups[gi].tgt = 0.0;
                for k in 0..LANES {
                    if gest[k] && self.share[k].grp == Some(gi as u8) {
                        let sh = &mut self.share[k];
                        sh.grp = None;
                        sh.s = 0.0;
                        sh.g_prev = 0.0;
                        sh.tail = 0;
                        sh.active = false;
                    }
                }
            }
        }
        for k in 0..LANES {
            self.share[k].prev_mute = lanes[k].mute;
            self.share[k].prev_play = lanes[k].rec.playing;
        }
        // which group each wanting loop belongs to
        for k in 0..LANES {
            if sp[k].is_nan() {
                continue;
            }
            if let Some(g) = self.share[k].grp {
                let grp = &self.groups[g as usize];
                if grp.live && (grp.speed - sp[k]).abs() <= SAME_SPEED {
                    continue;
                }
            }
            let mut pick = self.groups.iter().position(|g| g.live && !g.solo && g.tgt >= 1.0 && (g.speed - sp[k]).abs() <= SAME_SPEED);
            if pick.is_none() {
                pick = self.groups.iter().position(|g| !g.live);
                if let Some(gi) = pick {
                    let g = &mut self.groups[gi];
                    g.speed = sp[k];
                    g.live = true;
                    g.leader = None;
                }
            }
            let new = pick.map(|g| g as u8);
            let sh = &mut self.share[k];
            if sh.grp != new {
                sh.grp = new;
                sh.s = 0.0;
                sh.g_prev = 0.0;
                sh.tail = 0;
                sh.active = false;
            }
        }
        // a group nobody wants and nobody still hears is freed
        for gi in 0..GROUPS {
            if !self.groups[gi].live || self.groups[gi].solo || self.groups[gi].follows.is_some() || self.groups[gi].partner.is_some() || self.groups[gi].tgt < 1.0 {
                continue;
            }
            let mut used = false;
            for k in 0..LANES {
                let sh = &self.share[k];
                if sh.grp == Some(gi as u8) && (!sp[k].is_nan() || sh.active) {
                    used = true;
                }
            }
            if !used {
                let g = &mut self.groups[gi];
                g.live = false;
                g.ran = false;
                g.leader = None;
                g.pres = 1.0;
                g.kl.stop();
                for sh in self.share.iter_mut() {
                    if sh.grp == Some(gi as u8) {
                        sh.grp = None;
                        sh.s = 0.0;
                        sh.g_prev = 0.0;
                    }
                }
            }
        }
        // which groups run this block: a warm one always, a cold one only while a start is allowed
        for g in self.groups.iter_mut() {
            g.ran = false;
            if g.live {
                if g.kl.is_warm() || g.force_run {
                    g.ran = true;
                } else if *budget > 0 {
                    *budget -= 1;
                    g.ran = true;
                }
            }
            g.force_run = false;
            // the presence moves toward its target (equal power with the group that follows or is followed)
            let (p0, step) = (g.pres, frames as f32 / if g.fade_len > 0.0 { g.fade_len } else { fade_frames });
            g.pres = if g.pres < g.tgt { (g.pres + step).min(g.tgt) } else { (g.pres - step).max(g.tgt) };
            let gain = |p: f32| if p >= 1.0 { 1.0 } else { (p.max(0.0) * std::f32::consts::FRAC_PI_2).sin() };
            g.gain0 = gain(p0);
            g.gain1 = gain(g.pres);
            g.frames = frames;
        }
        // the shares, the weights, the rings
        let step = frames as f32 / (KL_FADE_SECS * self.rate as f32).max(1.0);
        let mut s1s = [0.0f32; LANES];
        let mut g0s = [0.0f32; LANES];
        let mut g1s = [0.0f32; LANES];
        for k in 0..LANES {
            let Some(gi) = self.share[k].grp else { continue };
            let gi = gi as usize;
            let (speed, ran) = (self.groups[gi].speed, self.groups[gi].ran);
            let d = {
                let kl = &self.groups[gi].kl;
                ((kl.lead_for(speed, 1.0) / speed.max(0.1)).round() as usize).min(RING - MAX_BLOCK - 1)
            };
            let sh = &mut self.share[k];
            let target = if !sp[k].is_nan() && ran { 1.0f32 } else { 0.0 };
            let s0 = sh.s;
            let s1 = if s0 < target { (s0 + step).min(target) } else { (s0 - step).max(target) };
            if !sh.active && s1 > 0.0 {
                sh.ring.iter_mut().for_each(|v| *v = 0.0);
                sh.active = true;
            }
            sh.d = d;
            sh.w0 = sh.wc;
            for n in 0..frames {
                let t = s0 + (s1 - s0) * (n + 1) as f32 / frames as f32;
                sh.ring[(sh.w0 + n) % RING] = t;
            }
            sh.wc = (sh.wc + frames) % RING;
            sh.s = s1;
            if s1 > 0.0 {
                sh.tail = d + (KL_FADE_SECS * self.rate as f32) as usize + frames;
            } else {
                sh.tail = sh.tail.saturating_sub(frames);
            }
            sh.active = s1 > 0.0 || sh.tail > 0;
            let r = &lanes[k];
            let lvl = if r.mute { 0.0 } else { r.level * r.rec.wet_gain() };
            let sinw = if s1 >= 1.0 { 1.0 } else { (s1 * std::f32::consts::FRAC_PI_2).sin() };
            s1s[k] = s1;
            g0s[k] = sh.g_prev;
            g1s[k] = lvl * sinw;
            sh.g_prev = g1s[k];
        }
        // each running group: the sum of its loops, stretched
        for gi in 0..GROUPS {
            if !self.groups[gi].ran {
                continue;
            }
            let mut feed = [false; LANES];
            let mut leader = None;
            let src = self.groups[gi].follows;
            for k in 0..LANES {
                let member = self.share[k].grp == Some(gi as u8) || (src.is_some() && self.share[k].grp == src);
                if member && (s1s[k] > 0.0 || g0s[k] > 0.0) && lanes[k].rec.raw_loop().1 > 0 {
                    feed[k] = true;
                    if leader.is_none() {
                        leader = Some(k);
                    }
                }
            }
            let abs = |k: usize| -> f64 {
                let r = &lanes[k].rec;
                (tl[k].0 - r.anchor) * (r.len as f64 / r.beats.max(1.0))
            };
            let g = &mut self.groups[gi];
            let (pos0, speed) = match leader {
                Some(l) => {
                    let a = abs(l);
                    if g.leader.is_some() && g.leader != Some(l) && g.kl.is_warm() {
                        // the reference moved to another loop: the stretcher's stream carries on in the new coordinates
                        g.kl.rebase(a - g.pos1);
                    }
                    g.leader = Some(l);
                    let sp_l = if sp[l].is_nan() { g.speed } else { sp[l] };
                    g.speed = sp_l;
                    (a, sp_l)
                }
                None => (g.pos1, g.speed),
            };
            let out_sr = lanes.iter().map(|l| l.rec.out_rate()).find(|r| *r > 0.0).unwrap_or(self.rate);
            let mut parts: [Option<Part>; LANES] = std::array::from_fn(|_| None);
            for k in 0..LANES {
                if !feed[k] {
                    continue;
                }
                let r = &lanes[k].rec;
                let (buf, len) = r.raw_loop();
                let fpb = len as f64 / r.beats.max(1.0);
                parts[k] = Some(Part {
                    src: LoopSrc { buf, len, sr: out_sr.round() as u32, id: 0 },
                    off: abs(k) - pos0,
                    g0: if src.is_some() { g1s[k] } else { g0s[k] },
                    g1: g1s[k],
                    trim: (r.trim_s, r.trim_e),
                    beats: r.beats.max(1.0),
                    fpb,
                    fade: (TRIM_FADE_SECS * out_sr).max(1.0),
                });
            }
            let mix = LaneMix { parts, rate: out_sr.round() as u32, ramp_n: (frames as f64 * speed) as f32, n: Cell::new(0) };
            let pos1 = pos0 + speed * frames as f64;
            let b = Block { track: &mix, out_sr, pos0, pos1, speed, key: 0.0, want: true, lp: LoopSpan { on: false, start: 0.0, end: 0.0 } };
            for y in g.out[..frames].iter_mut() {
                *y = [0.0; 2];
            }
            g.kl.process(&b, &mut g.out[..frames]);
            g.pos1 = pos1;
        }
    }

    /// The share of loop `k`'s plain sound to be heard at frame `n` of the block (1 when its sound is not in a group).
    #[inline]
    pub fn plain_w(&self, k: usize, n: usize) -> f32 {
        let sh = &self.share[k];
        if let Some(e) = sh.ev {
            return if n >= e { 1.0 } else { 0.0 };
        }
        if !sh.active {
            return 1.0;
        }
        let h = sh.ring[(sh.w0 + n + RING - sh.d) % RING];
        if h >= 1.0 {
            0.0
        } else if h <= 0.0 {
            1.0
        } else {
            (h * std::f32::consts::FRAC_PI_2).cos()
        }
    }

    /// The groups' stretched sound at frame `n` of the block.
    #[inline]
    pub fn sum_at(&self, n: usize) -> [f32; 2] {
        let mut a = [0.0f32; 2];
        for g in self.groups.iter() {
            if g.ran {
                if g.gate_at.is_some_and(|e| n >= e) {
                    continue;
                }
                if let Some(y) = g.out.get(n) {
                    if g.gain0 == 1.0 && g.gain1 == 1.0 {
                        a[0] += y[0];
                        a[1] += y[1];
                    } else {
                        let t = (n + 1) as f32 / g.frames.max(1) as f32;
                        let k = g.gain0 + (g.gain1 - g.gain0) * t;
                        a[0] += y[0] * k;
                        a[1] += y[1] * k;
                    }
                }
            }
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRATE: f64 = 48000.0;
    const BLK: usize = 480;

    fn tone_loop(len: usize, f: f32) -> Vec<[f32; 2]> {
        (0..len)
            .map(|i| {
                let v = (i as f32 * f).sin() * 0.3 + ((i / 5000) as f32 * 0.7).sin() * 0.05;
                [v, v * 0.8]
            })
            .collect()
    }

    fn part(buf: &[[f32; 2]], off: f64) -> Part<'_> {
        Part { src: LoopSrc { buf, len: buf.len(), sr: 48000, id: 1 }, off, g0: 1.0, g1: 1.0, trim: (0, 0), beats: 8.0, fpb: buf.len() as f64 / 8.0, fade: 384.0 }
    }

    fn mix_of<'a>(parts: Vec<Part<'a>>) -> LaneMix<'a> {
        let mut arr: [Option<Part<'a>>; LANES] = std::array::from_fn(|_| None);
        for (i, p) in parts.into_iter().enumerate() {
            arr[i] = Some(p);
        }
        LaneMix { parts: arr, rate: 48000, ramp_n: 0.0, n: Cell::new(0) }
    }

    /// 1. A group of one loop at weight 1 is the per-loop key lock: the same bits as a `Keylock` run over the loop itself on a silent block.
    #[test]
    fn a_group_of_one_lane_is_bit_identical_to_the_per_lane_key_lock() {
        let buf = tone_loop(190_000, 0.011);
        let len = buf.len();
        let speed = 1.06;
        let mut solo = Keylock::new(48000.0);
        let mut grp = Keylock::new(48000.0);
        let src = LoopSrc { buf: &buf, len, sr: 48000, id: 1 };
        let mix = mix_of(vec![part(&buf, 0.0)]);
        let abs0 = 20_000.0;
        for blk in 0..200 {
            let pos0 = abs0 + blk as f64 * speed * BLK as f64;
            let pos1 = pos0 + speed * BLK as f64;
            let a = Block { track: &src, out_sr: SRATE, pos0, pos1, speed, key: 0.0, want: true, lp: LoopSpan { on: true, start: 0.0, end: len as f64 } };
            let b = Block { track: &mix, out_sr: SRATE, pos0, pos1, speed, key: 0.0, want: true, lp: LoopSpan { on: false, start: 0.0, end: 0.0 } };
            let mut ya = vec![[0.0f32; 2]; BLK];
            let mut yb = vec![[0.0f32; 2]; BLK];
            solo.process(&a, &mut ya);
            grp.process(&b, &mut yb);
            assert!(ya == yb, "block {blk} differs");
        }
        assert_eq!(solo.primes, grp.primes);
    }

    /// Level of a sinusoid at `hz` in `v` (a Goertzel sum).
    fn level_at(v: &[f32], hz: f64) -> f64 {
        let w = std::f64::consts::TAU * hz / SRATE;
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, x) in v.iter().enumerate() {
            re += *x as f64 * (w * i as f64).cos();
            im += *x as f64 * (w * i as f64).sin();
        }
        (re * re + im * im).sqrt() / v.len() as f64 * 2.0
    }

    /// 2. Three loops (other length, other place) in one group against the three stretched one by one and summed. The stretch is not linear and its
    /// output phases are arbitrary, so the waveforms are not compared (the residual of two correct renderings is large); the LEVEL of each loop's tone in
    /// the group's sound against the summed stretchers' is: within 1.5 dB at each of the three pitches (the pitch is kept: key lock).
    #[test]
    fn n_lanes_in_one_group_match_the_sum_of_per_lane_key_locks_within_tolerance() {
        let bufs = [tone_loop(190_000, 0.011), tone_loop(150_000, 0.017), tone_loop(230_000, 0.0067)];
        let offs = [0.0, 31_000.0, 8_000.0];
        let speed = 1.04;
        let mix = mix_of((0..3).map(|i| part(&bufs[i], offs[i])).collect());
        let mut grp = Keylock::new(48000.0);
        let mut solos: Vec<Keylock> = (0..3).map(|_| Keylock::new(48000.0)).collect();
        let (mut lg, mut ls) = (Vec::new(), Vec::new());
        for blk in 0..300 {
            let pos0 = 20_000.0 + blk as f64 * speed * BLK as f64;
            let pos1 = pos0 + speed * BLK as f64;
            let b = Block { track: &mix, out_sr: SRATE, pos0, pos1, speed, key: 0.0, want: true, lp: LoopSpan { on: false, start: 0.0, end: 0.0 } };
            let mut yg = vec![[0.0f32; 2]; BLK];
            grp.process(&b, &mut yg);
            let mut sum = vec![[0.0f32; 2]; BLK];
            for i in 0..3 {
                let src = LoopSrc { buf: &bufs[i], len: bufs[i].len(), sr: 48000, id: 1 };
                let a = Block { track: &src, out_sr: SRATE, pos0: pos0 + offs[i], pos1: pos1 + offs[i], speed, key: 0.0, want: true, lp: LoopSpan { on: true, start: 0.0, end: bufs[i].len() as f64 } };
                let mut y = vec![[0.0f32; 2]; BLK];
                solos[i].process(&a, &mut y);
                for (s, v) in sum.iter_mut().zip(y.iter()) {
                    s[0] += v[0];
                    s[1] += v[1];
                }
            }
            if blk >= 100 {
                lg.extend(yg.iter().map(|f| f[0]));
                ls.extend(sum.iter().map(|f| f[0]));
            }
        }
        let peak = |v: &[f32], hz: f64| (-12..=12).map(|k| level_at(v, hz + k as f64 * 0.25)).fold((0.0f64, 0.0f64), |m, x| if x > m.0 { (x, 0.0) } else { m }).0;
        let mut worst = 0.0f64;
        for f in [0.011f64, 0.017, 0.0067] {
            let hz = f * SRATE / std::f64::consts::TAU;
            let (a, b) = (peak(&lg, hz), peak(&ls, hz));
            let db = 20.0 * (a / b.max(1e-12)).log10();
            eprintln!("tone {hz:.1} Hz: group {a:.4}, sum of stretchers {b:.4}: {db:+.2} dB (at the exact pitch: {:.4} / {:.4})", level_at(&lg, hz), level_at(&ls, hz));
            worst = worst.max(db.abs());
        }
        assert!(worst < 1.5, "a tone differs by {worst:.2} dB");
    }
}
