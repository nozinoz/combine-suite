//! Beat Sync on real audio, rendered offline through the engine (`Engine::render`), with the two decks
//! on separate outputs (External mixing) so each deck's sound can be analysed on its own.
//! `#[ignore]`: needs the audio folder, see grid_verify.rs.
//!
//! Per pair of tracks (Traktor's grids, loaded the way the app loads them):
//!  - deck A plays; 2 s later deck B is started with SYNC on at a random place in its track;
//!  - 5 simulated minutes follow with master tempo changes (steps, a ramp, a pitch bend), a loop on B
//!    and beat jumps on B;
//!  - after every block the grid phase of B against A is read (the engine's own error);
//!  - the kicks of both rendered outputs are found (peaks of the onset function) and paired, per
//!    window of 8 s, and three things are taken from the pairs:
//!      lag    = when B's kick sounds against A's (what the DJ hears; positive: B late),
//!      resid  = lag minus what the two grids alone predict for these two kicks, which is the error
//!               of the engine and of the audio path (resampling, key lock) with the tracks' own
//!               grid-to-kick offsets taken out,
//!      jitter = how far the single pairs scatter around the window's median.

use std::path::Path;
use std::sync::Arc;

use crate::autogrid::{HOP, onset_function};
use crate::engine::Engine;
use crate::grid::Grid;
use crate::grid_verify::*;
use crate::outputs::{MixingMode, pair};
use crate::track::{self, Track};

const OUT_SR: f32 = 48000.0;
const BLOCK: usize = 512;
const SECS: f64 = 300.0;

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

/// A track as the app loads it from a collection that came from Traktor: the audio through the
/// normal loader, tempo and grid from the NML entry (browser_logic::prepare_loaded / after_deck_load).
fn load_like_the_app(dir: &Path, it: &Item, mode: GridSource) -> (Arc<Track>, Item) {
    let path = dir.join(&it.file);
    let mut t = match mode {
        // the decode the app used before the Traktor timeline, analysed with the placement it had
        GridSource::HarvestaOld => {
            let d = track::decode_file(&path, track::Timeline::Gapless).unwrap();
            let mut t = track::analyse(String::new(), String::new(), d.sr, d.data);
            let (b, g) = crate::grid_exp::old_grid(&t.data, t.sr, t.bpm);
            t.bpm = b;
            t.grid_offset = g;
            t
        }
        _ => track::load_file(&path, String::new(), String::new()).unwrap(),
    };
    if mode == GridSource::Traktor {
        t.bpm = it.bpm;
        t.grid_offset = it.grid_ms / 1000.0 * t.sr as f64;
    }
    let item = Item { idx: it.idx, file: it.file.clone(), format: it.format.clone(), bpm: t.bpm, grid_ms: t.grid_offset / t.sr as f64 * 1000.0, orig: it.orig.clone() };
    (Arc::new(t), item)
}

/// Whose beat grid the decks use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GridSource {
    /// The grid markers imported from the user's Traktor collection (the app's normal case).
    Traktor,
    /// Harvesta's own analysis as it is now.
    Harvesta,
    /// Harvesta's own analysis as it was before this work (gapless decode, low-band grid).
    HarvestaOld,
}

fn put_on_deck(e: &mut Engine, d: usize, t: &Arc<Track>, it: &Item) {
    e.decks[d].load(t.clone(), Some(d));
    e.decks[d].grid = Grid::from_secs(&[(it.grid_ms / 1000.0, it.bpm)], t.sr as f64, t.frames as f64, it.bpm);
}

fn new_engine() -> Engine {
    let mut e = Engine::new(OUT_SR);
    e.stretch_prepare();
    e.mixing = MixingMode::External;
    e.outputs.decks[0] = pair(0);
    e.outputs.decks[1] = pair(2);
    e.ext.limiter = false;
    e.ext.autogain = false;
    e
}

#[derive(Clone, Default)]
pub struct PairResult {
    pub a: usize,
    pub b: usize,
    pub bpm_a: f64,
    pub bpm_b: f64,
    /// Engine grid-phase gap after the first snap, ms: median, 99th percentile, maximum (all blocks, and away from events).
    pub gap_typ: f64,
    pub gap_p99: f64,
    pub gap_max: f64,
    pub gap_max_calm: f64,
    pub windows: usize,
    pub lag_med: f64,
    pub lag_abs_med: f64,
    pub lag_abs_max: f64,
    pub resid_med: f64,
    pub resid_max: f64,
    pub jitter_med: f64,
    /// The audio path's own delay of each deck's kicks against its playhead: median and worst window, ms.
    pub delay_med: f64,
    pub delay_max: f64,
    pub log: String,
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Kick events of a rendered output: (time in s, strength), local maxima of the onset function
/// above 35 % of its 95th percentile, at least 60 ms apart.
fn kick_events(out: &[f32], sr: u32) -> Vec<(f64, f64)> {
    let on = onset_function(out, sr).grid;
    let rate = sr as f64 / HOP as f64;
    let mut s = on.clone();
    s.sort_by(|a, b| a.total_cmp(b));
    let thr = 0.35 * s[(s.len() as f64 * 0.95) as usize] as f64;
    let min_gap = (0.06 * rate) as usize;
    let mut ev: Vec<(f64, f64)> = Vec::new();
    let mut last = 0usize;
    let w = 6usize;
    for i in w..on.len().saturating_sub(w + 1) {
        let v = on[i] as f64;
        if v < thr || (i - w..=i + w).any(|j| on[j] > on[i]) {
            continue;
        }
        let (a, b, c) = (on[i - 1] as f64, on[i] as f64, on[i + 1] as f64);
        let den = a - 2.0 * b + c;
        let frac = if den.abs() > 1e-12 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 };
        let t = (i as f64 + frac + 0.5) / rate;
        if !ev.is_empty() && i - last < min_gap {
            if v > ev.last().unwrap().1 {
                *ev.last_mut().unwrap() = (t, v);
                last = i;
            }
            continue;
        }
        ev.push((t, v));
        last = i;
    }
    ev
}

/// Position (track frames) and speed (track frames per output second) of a deck at output time `t`,
/// from the block-start and block-end positions; None in a block with a loop wrap or a jump.
fn pos_at(t: f64, p0: &[f64], p1: &[f64], sr_track: f64) -> Option<(f64, f64)> {
    let per_s = OUT_SR as f64 / BLOCK as f64;
    let b = (t * per_s) as usize;
    if b >= p0.len() {
        return None;
    }
    let frac = t * per_s - b as f64;
    let dur = BLOCK as f64 / OUT_SR as f64;
    let rate = (p1[b] - p0[b]) / dur; // frames per second over the block
    // a block that moved by anything but about its length times a speed near 1 had a jump or wrap in it
    if rate < 0.5 * sr_track || rate > 1.5 * sr_track {
        return None;
    }
    Some((p0[b] + (p1[b] - p0[b]) * frac, rate))
}

/// Offset of a time (track seconds) from the nearest grid line (positive: after the line).
fn from_grid(secs: f64, it: &Item) -> f64 {
    let p = 60.0 / it.bpm;
    let t = secs - it.grid_ms / 1000.0;
    t - (t / p).round() * p
}

pub fn run_pair(dir: &Path, ia0: &Item, ib0: &Item, seed: u64, keylock: bool, mode: GridSource) -> PairResult {
    let mut rng = Rng(seed | 1);
    let ((ta, ia), (tb, ib)) = (load_like_the_app(dir, ia0, mode), load_like_the_app(dir, ib0, mode));
    let (ia, ib) = (&ia, &ib);
    let mut e = new_engine();
    put_on_deck(&mut e, 0, &ta, ia);
    put_on_deck(&mut e, 1, &tb, ib);
    e.decks[0].keylock = keylock;
    e.decks[1].keylock = keylock;
    let range = e.decks[0].range as f64;
    let a_start = rng.range(6.0, 25.0);
    let b_start = rng.range(6.0, 30.0);
    e.decks[0].pos = a_start * ta.sr as f64;
    e.decks[0].playing = true;

    let total_blocks = ((SECS + 2.0) * OUT_SR as f64 / BLOCK as f64) as usize;
    let mut buf = vec![0.0f32; BLOCK * 4];
    let (mut out_a, mut out_b) = (Vec::<f32>::with_capacity(total_blocks * BLOCK * 2), Vec::<f32>::with_capacity(total_blocks * BLOCK * 2));
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    let (mut pa0, mut pa1, mut pb0, mut pb1) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut events: Vec<f64> = Vec::new();
    let per_s = OUT_SR as f64 / BLOCK as f64;
    let mut started = false;
    for blk in 0..total_blocks {
        let t = blk as f64 / per_s; // seconds since A started
        let tb_ = t - 2.0; // seconds since B was started
        if !started && t >= 2.0 {
            started = true;
            e.decks[1].pos = b_start * tb.sr as f64;
            e.decks[1].sync = true;
            e.decks[1].playing = true;
            events.push(t);
        }
        // the scenario, in seconds after B started
        let at = |s: f64| started && tb_ >= s && tb_ < s + 1.0 / per_s;
        if at(40.0) {
            e.decks[0].tempo = (3.0 / range) as f32;
            events.push(t);
        }
        if started && tb_ >= 60.0 && tb_ < 80.0 {
            e.decks[0].tempo = ((3.0 - 5.0 * (tb_ - 60.0) / 20.0) / range) as f32; // 3 % down to -2 %
        }
        if at(100.0) {
            e.decks[0].bend = 0.04;
            events.push(t);
        }
        if at(101.5) {
            e.decks[0].bend = 0.0;
            events.push(t);
        }
        if at(120.0) {
            e.push_switches();
            e.decks[1].set_loop_idx(7);
            e.decks[1].start_auto_loop();
            events.push(t);
        }
        if at(128.0) {
            e.decks[1].loop_off();
            events.push(t);
        }
        if at(150.0) {
            e.push_switches();
            e.decks[1].beat_jump(16.0);
            events.push(t);
        }
        if at(170.0) {
            e.decks[1].beat_jump(-8.0);
            events.push(t);
        }
        if at(200.0) {
            e.decks[0].tempo = (-4.0 / range) as f32;
            events.push(t);
        }
        if at(230.0) {
            e.decks[1].beat_jump(4.0);
            events.push(t);
        }
        if at(250.0) {
            e.decks[0].tempo = 0.0;
            events.push(t);
        }
        if at(270.0) {
            e.decks[1].set_loop_idx(8);
            e.decks[1].start_auto_loop();
            events.push(t);
        }
        if at(285.0) {
            e.decks[1].loop_off();
            events.push(t);
        }
        pa0.push(e.decks[0].pos);
        pb0.push(e.decks[1].pos);
        e.render(&mut buf, 4);
        pa1.push(e.decks[0].pos);
        pb1.push(e.decks[1].pos);
        for f in buf.chunks_exact(4) {
            out_a.extend_from_slice(&[f[0], f[1]]);
            out_b.extend_from_slice(&[f[2], f[3]]);
        }
        if started {
            let (pa, pb) = (e.decks[0].phase(), e.decks[1].phase());
            let mut d = pa - pb;
            if d > 0.5 {
                d -= 1.0;
            }
            if d < -0.5 {
                d += 1.0;
            }
            gaps.push((tb_, d.abs() * 60.0 / e.decks[0].bpm().unwrap_or(120.0) * 1000.0));
        }
    }
    // the engine's own error after the first snap, and away from the events (2 s after each)
    let calm = |s: f64| !events.iter().any(|&ev| s + 2.0 >= ev && s + 2.0 < ev + 2.0);
    let mut all: Vec<f64> = gaps.iter().filter(|g| g.0 > 4.0).map(|g| g.1).collect();
    let quiet_max = gaps.iter().filter(|g| g.0 > 4.0 && calm(g.0)).map(|g| g.1).fold(0.0, f64::max);

    // kicks of both outputs, with where in its track and how far from its grid each one is
    let (ea, eb) = (kick_events(&out_a, OUT_SR as u32), kick_events(&out_b, OUT_SR as u32));
    // the kicks of the original tracks, found the same way, tell where each kick lies against the grid
    let (ka, kb) = (kick_events(&ta.data, ta.sr), kick_events(&tb.data, tb.sr));
    let (sra, srb) = (ta.sr as f64, tb.sr as f64);
    let info = |ev: &[(f64, f64)], p0: &[f64], p1: &[f64], sr: f64, it: &Item, orig: &[(f64, f64)]| -> Vec<(f64, f64, f64)> {
        // (output time, offset of that kick from the grid in output seconds, 1)
        ev.iter()
            .filter_map(|&(t, _)| {
                let (p, rate) = pos_at(t, p0, p1, sr)?;
                // the kick of the original track the playhead was at
                let tau0 = p / sr;
                let k = orig.iter().filter(|k| (k.0 - tau0).abs() < 0.03).min_by(|x, y| (x.0 - tau0).abs().total_cmp(&(y.0 - tau0).abs()))?;
                // how much later than the playhead passes it the kick is heard (the audio path's delay)
                Some((t, from_grid(k.0, it) * sr / rate, (tau0 - k.0) * sr / rate * 1000.0))
            })
            .collect()
    };
    let (ia_, ib_) = (info(&ea, &pa0, &pa1, sra, ia, &ka), info(&eb, &pb0, &pb1, srb, ib, &kb));
    let (mut lags, mut resid, mut jit, mut win_n) = (Vec::new(), Vec::new(), Vec::new(), 0usize);
    let (mut dly_a, mut dly_b): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    let mut log = String::new();
    let (win, hop) = (8.0, 4.0);
    let mut w0 = 2.0 + 6.0;
    while w0 + win <= SECS + 2.0 {
        // pair every kick of A in the window with the nearest of B within 30 ms
        let mut diffs = Vec::new();
        let mut res = Vec::new();
        for &(ta_, oa, _) in ia_.iter().filter(|k| k.0 >= w0 && k.0 < w0 + win) {
            if let Some(&(tb_, ob, _)) = ib_.iter().filter(|k| (k.0 - ta_).abs() < 0.03).min_by(|x, y| (x.0 - ta_).abs().total_cmp(&(y.0 - ta_).abs())) {
                diffs.push((tb_ - ta_) * 1000.0);
                // what the grids predict: the kicks would coincide if each sat on its grid line
                res.push((tb_ - ta_ - (ob - oa)) * 1000.0);
            }
        }
        if diffs.len() >= 10 {
            let lag = pct(&mut diffs.clone(), 0.5);
            let r = pct(&mut res.clone(), 0.5);
            let mut dev: Vec<f64> = diffs.iter().map(|d| (d - lag).abs()).collect();
            let j = pct(&mut dev, 0.5);
            let mut da: Vec<f64> = ia_.iter().filter(|k| k.0 >= w0 && k.0 < w0 + win).map(|k| k.2).collect();
            let mut db: Vec<f64> = ib_.iter().filter(|k| k.0 >= w0 && k.0 < w0 + win).map(|k| k.2).collect();
            let (da, db) = (pct(&mut da, 0.5), pct(&mut db, 0.5));
            lags.push(lag);
            resid.push(r);
            jit.push(j);
            dly_a.push(da);
            dly_b.push(db);
            win_n += 1;
            log.push_str(&format!("   t {:5.1}s  pairs {:3}  lag {:6.2} ms  resid {:6.2} ms  jitter {:5.2} ms | path delay A {:5.2} B {:5.2} ms\n", w0 - 2.0, diffs.len(), lag, r, j, da, db));
        }
        w0 += hop;
    }
    let abs_l: Vec<f64> = lags.iter().map(|l| l.abs()).collect();
    let abs_r: Vec<f64> = resid.iter().map(|l| l.abs()).collect();
    let abs_d: Vec<f64> = dly_a.iter().chain(dly_b.iter()).map(|l| l.abs()).collect();
    PairResult {
        a: ia.idx,
        b: ib.idx,
        bpm_a: ia.bpm,
        bpm_b: ib.bpm,
        gap_typ: pct(&mut all.clone(), 0.5),
        gap_p99: pct(&mut all, 0.99),
        gap_max: gaps.iter().filter(|g| g.0 > 4.0).map(|g| g.1).fold(0.0, f64::max),
        gap_max_calm: quiet_max,
        windows: win_n,
        lag_med: pct(&mut lags.clone(), 0.5),
        lag_abs_med: pct(&mut abs_l.clone(), 0.5),
        lag_abs_max: abs_l.iter().cloned().fold(0.0, f64::max),
        resid_med: pct(&mut abs_r.clone(), 0.5),
        resid_max: abs_r.iter().cloned().fold(0.0, f64::max),
        jitter_med: pct(&mut jit.clone(), 0.5),
        delay_med: pct(&mut abs_d.clone(), 0.5),
        delay_max: abs_d.iter().cloned().fold(0.0, f64::max),
        log: format!("A starts {a_start:.1}s, B at {b_start:.1}s\n{log}"),
    }
}

/// Pairs of tracks for the runs: long enough for 5 minutes at up to +8 % from a start 30 s in, in a
/// dance tempo, with tempos 2 BPM to 8 % apart. Deterministic.
pub fn choose_pairs<'a>(items: &'a [Item], lens: &std::collections::HashMap<usize, f64>, n: usize) -> Vec<(&'a Item, &'a Item)> {
    let cand: Vec<&Item> = items.iter().filter(|i| lens.get(&i.idx).copied().unwrap_or(0.0) > 390.0 && (100.0..=135.0).contains(&i.bpm)).collect();
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let mut pairs: Vec<(&Item, &Item)> = Vec::new();
    let mut guard = 0;
    while pairs.len() < n && guard < 100000 {
        guard += 1;
        let a = cand[(rng.next() * cand.len() as f64) as usize];
        let b = cand[(rng.next() * cand.len() as f64) as usize];
        if a.idx == b.idx || pairs.iter().any(|p| p.0.idx == a.idx && p.1.idx == b.idx) {
            continue;
        }
        if (a.bpm - b.bpm).abs() < 2.0 || (a.bpm - b.bpm).abs() / a.bpm > 0.08 {
            continue;
        }
        pairs.push((a, b));
    }
    pairs
}

/// Seconds of every track, from the grid measurement's csv.
pub fn lengths() -> std::collections::HashMap<usize, f64> {
    let csv = std::fs::read_to_string(out_dir().join("grids.csv")).unwrap_or_default();
    csv.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            Some((f.first()?.parse().ok()?, f.get(7)?.parse().ok()?))
        })
        .collect()
}

#[test]
#[ignore = "env: requires real audio directory"]
fn beat_sync_on_real_audio() {
    let Some(dir) = audio_dir() else { return };
    let n_pairs: usize = std::env::var("HARVESTA_PAIRS").ok().and_then(|v| v.parse().ok()).unwrap_or(24);
    let keylock = std::env::var("HARVESTA_KEYLOCK").map(|v| v != "0").unwrap_or(true);
    let mode = match std::env::var("HARVESTA_GRID").unwrap_or_default().as_str() {
        "harvesta" => GridSource::Harvesta,
        "old" => GridSource::HarvestaOld,
        _ => GridSource::Traktor,
    };
    let items = manifest(&dir);
    let pairs = choose_pairs(&items, &lengths(), n_pairs);
    eprintln!("{} pairs, grids: {:?}, key lock {}", pairs.len(), mode, keylock);
    let jobs: Vec<Item> = (0..pairs.len()).map(|k| Item { idx: k, file: String::new(), format: String::new(), bpm: 0.0, grid_ms: 0.0, orig: String::new() }).collect();
    let t0 = std::time::Instant::now();
    let res = parallel(&jobs, 4, |j| {
        let (a, b) = pairs[j.idx];
        run_pair(&dir, a, b, 1000 + j.idx as u64 * 7919, keylock, mode)
    });
    let mut text = String::from("pair,A,B,bpmA,bpmB,gap_med_ms,gap_p99_ms,gap_max_ms,gap_max_calm_ms,windows,lag_med_ms,lag_abs_med_ms,lag_abs_max_ms,resid_abs_med_ms,resid_abs_max_ms,jitter_med_ms,delay_med_ms,delay_max_ms\n");
    for (k, r) in res.iter().enumerate() {
        text.push_str(&format!(
            "{k},{},{},{:.3},{:.3},{:.4},{:.4},{:.4},{:.4},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}\n",
            r.a, r.b, r.bpm_a, r.bpm_b, r.gap_typ, r.gap_p99, r.gap_max, r.gap_max_calm, r.windows, r.lag_med, r.lag_abs_med, r.lag_abs_max, r.resid_med, r.resid_max, r.jitter_med, r.delay_med, r.delay_max
        ));
    }
    let tag = std::env::var("HARVESTA_TAG").unwrap_or_default();
    std::fs::write(out_dir().join(format!("sync{tag}.csv")), &text).unwrap();
    let mut det = String::new();
    for (k, r) in res.iter().enumerate() {
        det.push_str(&format!("pair {k}: A {} ({:.2} BPM) + B {} ({:.2} BPM)\n{}\n", r.a, r.bpm_a, r.b, r.bpm_b, r.log));
    }
    std::fs::write(out_dir().join(format!("sync{tag}_detail.txt")), det).unwrap();
    eprintln!("{text}\n{:?}", t0.elapsed());
}

// ---------------------------------------------------------------- regression test, no audio files

/// Two synthetic kick tracks (click + sub tone, known beat times) through the engine with SYNC,
/// each deck on its own output: the kicks of the two outputs must land together. Guards the whole
/// chain (grid phase, resampling, key lock) the way the real-audio run above measures it.
fn synthetic_sync_lag_ms(keylock: bool) -> f64 {
    let sr = 44100u32;
    let make = |bpm: f64, first: f64, ramp: f64| {
        let mut t = track::analyse(String::new(), String::new(), sr, crate::autogrid::test_kicks(bpm, first, ramp, 80.0, sr));
        t.bpm = bpm;
        t.grid_offset = first * sr as f64;
        let it = Item { idx: 0, file: String::new(), format: String::new(), bpm, grid_ms: first * 1000.0, orig: String::new() };
        (Arc::new(t), it)
    };
    let ((ta, ia), (tb, ib)) = (make(124.0, 0.3, 0.012), make(128.0, 0.11, 0.012));
    let mut e = new_engine();
    put_on_deck(&mut e, 0, &ta, &ia);
    put_on_deck(&mut e, 1, &tb, &ib);
    e.decks[0].keylock = keylock;
    e.decks[1].keylock = keylock;
    e.decks[0].playing = true;
    let (mut out_a, mut out_b) = (Vec::new(), Vec::new());
    let mut buf = vec![0.0f32; BLOCK * 4];
    let blocks = (40.0 * OUT_SR as f64 / BLOCK as f64) as usize;
    for blk in 0..blocks {
        if blk == (2.0 * OUT_SR as f64 / BLOCK as f64) as usize {
            e.decks[1].pos = 3.37 * sr as f64; // joins out of phase
            e.decks[1].sync = true;
            e.decks[1].playing = true;
        }
        e.render(&mut buf, 4);
        for f in buf.chunks_exact(4) {
            out_a.extend_from_slice(&[f[0], f[1]]);
            out_b.extend_from_slice(&[f[2], f[3]]);
        }
    }
    let (ea, eb) = (kick_events(&out_a, OUT_SR as u32), kick_events(&out_b, OUT_SR as u32));
    let mut d: Vec<f64> = ea
        .iter()
        .filter(|k| k.0 > 12.0)
        .filter_map(|&(t, _)| eb.iter().filter(|k| (k.0 - t).abs() < 0.03).min_by(|x, y| (x.0 - t).abs().total_cmp(&(y.0 - t).abs())).map(|k| (k.0 - t) * 1000.0))
        .collect();
    assert!(d.len() > 30, "only {} kicks paired", d.len());
    pct(&mut d, 0.5)
}

#[test]
fn synthetic_kicks_land_together_through_the_engine() {
    let plain = synthetic_sync_lag_ms(false);
    let locked = synthetic_sync_lag_ms(true);
    eprintln!("synthetic kicks, B synced to A: lag {plain:.3} ms (key lock off), {locked:.3} ms (key lock on)");
    assert!(plain.abs() < 0.6, "key lock off: {plain} ms");
    assert!(locked.abs() < 1.5, "key lock on: {locked} ms");
}
