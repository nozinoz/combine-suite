//! HV-084 phase D: live stems for a song played on a Stem Deck before its stems were made
//! ("Make stems live while a song plays", Preferences > Loading, off by default: it breaks the
//! rule that nothing separates while a deck plays, so it waits for its own 3-hour soak).
//!
//! The user's words (9 Nov 2026): the stems start rough and get better while the song plays. Here
//! that is three levels, kept per block of `LIVE_BLOCK` frames, and a level only ever replaces a
//! lower one:
//! - level 0: the song as it is, all in "other" (`stems_blank`): the deck sounds as the song;
//! - level 1 (`ROUGH`): an instant split by plain signal processing (`instant`), made here in
//!   about a second per minute of song, from the playhead outwards;
//! - level 2 (`LIVE`): HT-Demucs, window by window, from the playhead on ahead of it, in a child
//!   process (`--separate-live`, stems.rs) at below-normal priority on half the cores;
//! - level 3 (`FULL`): the finished stems (the same as Generate Stems makes; they go into the
//!   store too, so the next load has them at once).
//!
//! Stems are written into the deck's own buffers (`StemAudio::write`, atomics) while it plays,
//! never near the playhead (`GUARD_BEHIND` / `GUARD_AHEAD`): a stretch there waits until the
//! playhead has moved on. Each write is cross-faded at its ends, and "other" is always the song
//! less the other three, so the four add up to the song at every level. The audio thread never
//! waits on any of it.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use combine_api::DeckId;
use combine_api::stems::StemMode;
use combine_engine::stems::{
    LookaheadStemConfig, StemAlgorithm, collapse_drum_sep_to_four_lanes, lookahead_stem_channel,
};
use combine_io::photon_ipc::{PhotonInstall, PhotonStreamConfig, PhotonStreamSession};
use combine_io::stems_runtime::{BarChunkSchedulerConfig, RollingLookaheadBarScheduler};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

use crate::stemdeck::Stems;
use crate::stems::LIVE_BLOCK;
use crate::track::Track;

/// HV-086 (the Yoga's one-hour benchmark, 15 Nov 2026: 31 separation processes, 2 to 4 at once,
/// 79 late callbacks and a 2.5 GB peak): only one separation runs at a time on this computer,
/// whether it is a deck's live stems or a queued song. A deck that wants its stems while one is
/// being made queues its song instead (it plays the full mix, its stems load when its turn is done).
///
/// HV-098 (rulings of 16 Nov 2026): `queue_busy` is a song the USER asked for being made or waiting
/// ahead; the library's backlog does not count (a deck's song goes ahead of it and a library song
/// being made is stopped and queued again).
pub fn may_start_live(other_live_running: bool, queue_busy: bool) -> bool {
    !other_live_running && !queue_busy
}

/// A live pass whose song left the deck goes on in the background from this share of the HT-Demucs
/// pass on, and is dropped (and its song queued again, first in line) below it.
pub const KEEP_GOING_FROM: f32 = 0.5;

pub fn keeps_going(ml: f32) -> bool {
    ml >= KEEP_GOING_FROM
}

pub const ROUGH: u8 = 1;
pub const LIVE: u8 = 2;
pub const FULL: u8 = 3;

/// No write closer to the playhead than this behind it and this ahead of it (seconds): key lock
/// reads ahead, and a jump or a loop may land anywhere, but most writes are well clear.
const GUARD_BEHIND: f64 = 0.25;
const GUARD_AHEAD: f64 = 1.5;
/// The cross-fade at each end of a write, frames.
const FADE: usize = 512;
/// The rough split works in chunks of this many seconds.
const CHUNK_S: f64 = 8.0;

// ---------------------------------------------------------------- level 1: the instant split

const N: usize = 2048;
const HOP: usize = 512;
/// Smoothing spans of the harmonic / percussive estimate, frames and bins either side.
const TS: usize = 8;
const FS: usize = 8;

fn hann() -> Vec<f32> {
    (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect()
}

fn ramp(f: f32, a: f32, b: f32) -> f32 {
    // 0 below a, 1 above b, a raised cosine between
    if f <= a {
        0.0
    } else if f >= b {
        1.0
    } else {
        0.5 - 0.5 * (std::f32::consts::PI * (f - a) / (b - a)).cos()
    }
}

/// Rough drums, bass and vocals (interleaved stereo) of frames `a..b` of `song` (interleaved
/// stereo at `sr`), in an instant: a harmonic / percussive split of the spectrum (the percussive
/// part is smooth across frequency, the harmonic smooth in time), the harmonic lows as the bass,
/// and the harmonic middle that sits in the centre of the stereo image as the vocals. Rough, as
/// the user expects at first; "other" is the rest.
pub fn instant(song: &[f32], sr: u32, a: usize, b: usize) -> [Vec<f32>; 3] {
    let frames = song.len() / 2;
    let b = b.min(frames);
    let n = b.saturating_sub(a);
    if n == 0 {
        return Default::default();
    }
    // the stretch with room around it for the transforms and the smoothing
    let room = N + TS * HOP;
    let s0 = a as isize - room as isize;
    let len = n + 2 * room;
    let t_count = (len + N) / HOP + 1;
    let first = s0 - N as isize; // the first frame of transform 0
    let at = |i: isize, c: usize| -> f32 { if i >= 0 && (i as usize) < frames { song[2 * i as usize + c] } else { 0.0 } };
    let w = hann();
    let bins = N / 2 + 1;
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(N);
    let ifft = planner.plan_fft_inverse(N);
    let mut spec: [Vec<Complex<f32>>; 2] = [vec![Complex::default(); t_count * bins], vec![Complex::default(); t_count * bins]];
    let mut buf = vec![Complex::default(); N];
    for t in 0..t_count {
        let p = first + (t * HOP) as isize;
        for (c, sp) in spec.iter_mut().enumerate() {
            for (j, z) in buf.iter_mut().enumerate() {
                *z = Complex::new(at(p + j as isize, c) * w[j], 0.0);
            }
            fft.process(&mut buf);
            sp[t * bins..(t + 1) * bins].copy_from_slice(&buf[..bins]);
        }
    }
    let mag: Vec<f32> = (0..t_count * bins).map(|i| spec[0][i].norm() + spec[1][i].norm()).collect();
    // harmonic: the mean over time; percussive: the mean over frequency (running sums)
    let mut harm = vec![0.0f32; t_count * bins];
    for k in 0..bins {
        let mut sum = 0.0f32;
        let (mut lo, mut hi) = (0usize, 0usize); // window [lo, hi)
        for t in 0..t_count {
            let (want_lo, want_hi) = (t.saturating_sub(TS), (t + TS + 1).min(t_count));
            while hi < want_hi {
                sum += mag[hi * bins + k];
                hi += 1;
            }
            while lo < want_lo {
                sum -= mag[lo * bins + k];
                lo += 1;
            }
            harm[t * bins + k] = sum.max(0.0) / (hi - lo) as f32;
        }
    }
    let mut perc = vec![0.0f32; t_count * bins];
    for t in 0..t_count {
        let row = &mag[t * bins..(t + 1) * bins];
        let mut sum = 0.0f32;
        let (mut lo, mut hi) = (0usize, 0usize);
        for k in 0..bins {
            let (want_lo, want_hi) = (k.saturating_sub(FS), (k + FS + 1).min(bins));
            while hi < want_hi {
                sum += row[hi];
                hi += 1;
            }
            while lo < want_lo {
                sum -= row[lo];
                lo += 1;
            }
            perc[t * bins + k] = sum.max(0.0) / (hi - lo) as f32;
        }
    }
    let hz = sr as f32 / N as f32;
    let low: Vec<f32> = (0..bins).map(|k| 1.0 - ramp(k as f32 * hz, 110.0, 220.0)).collect();
    let band: Vec<f32> = (0..bins).map(|k| ramp(k as f32 * hz, 150.0, 300.0) * (1.0 - ramp(k as f32 * hz, 5000.0, 8000.0))).collect();
    // the three stems' transforms, overlap-added back
    let mut acc: [[Vec<f32>; 2]; 3] = std::array::from_fn(|_| [vec![0.0f32; len + 2 * N], vec![0.0f32; len + 2 * N]]);
    let mut norm = vec![0.0f32; len + 2 * N];
    for t in 0..t_count {
        let o = t * HOP; // into acc: frame first + o
        for j in 0..N {
            norm[o + j] += w[j] * w[j];
        }
        let mut masks = [vec![0.0f32; bins], vec![0.0f32; bins], vec![0.0f32; bins]];
        for k in 0..bins {
            let i = t * bins + k;
            let (h, p) = (harm[i], perc[i]);
            let pm = p * p / (p * p + h * h + 1e-12);
            let hm = 1.0 - pm;
            let (l, r) = (spec[0][i], spec[1][i]);
            let centre = 1.0 - (l - r).norm() / (l.norm() + r.norm() + 1e-12);
            masks[0][k] = pm;
            masks[1][k] = hm * low[k];
            masks[2][k] = hm * (1.0 - low[k]) * band[k] * centre.powi(4);
        }
        for (s, m) in masks.iter().enumerate() {
            for c in 0..2 {
                let row = &spec[c][t * bins..(t + 1) * bins];
                for k in 0..bins {
                    buf[k] = row[k] * m[k];
                }
                for k in 1..N / 2 {
                    buf[N - k] = buf[k].conj();
                }
                ifft.process(&mut buf);
                let out = &mut acc[s][c];
                for j in 0..N {
                    out[o + j] += buf[j].re / N as f32 * w[j];
                }
            }
        }
    }
    // frames a..b sit at (a - first) in acc
    let off = (a as isize - first) as usize;
    acc.map(|st| (0..n).flat_map(|i| [0, 1].map(|c| st[c][off + i] / norm[off + i].max(1e-9))).collect())
}

// ---------------------------------------------------------------- writing into the deck

/// The deck's stems and each block's level; writes go around the playhead.
struct Writer {
    stems: Stems,
    song: Arc<Track>,
    levels: Vec<u8>,
    pos: Arc<AtomicU64>,
}

impl Writer {
    fn guard(&self) -> (usize, usize) {
        let p = f64::from_bits(self.pos.load(Relaxed)).max(0.0);
        let sr = self.song.sr as f64;
        (((p - GUARD_BEHIND * sr).max(0.0) as usize) / LIVE_BLOCK, ((p + GUARD_AHEAD * sr) as usize).div_ceil(LIVE_BLOCK))
    }

    /// Level `lvl` stems (drums, bass, vocals, interleaved stereo) for frames `at..` (`at` a
    /// whole block): written where the blocks are lower and clear of the playhead. Returns
    /// whether any lower block was left out because the playhead was near.
    fn put(&mut self, lvl: u8, at: usize, dbv: &[Vec<f32>; 3]) -> bool {
        let n = (dbv[0].len() / 2).min(self.song.frames.saturating_sub(at));
        let (g0, g1) = self.guard();
        let (b0, b1) = (at / LIVE_BLOCK, (at + n).div_ceil(LIVE_BLOCK));
        let mut held = false;
        let mut b = b0;
        while b < b1 {
            let ok = |b: usize| self.levels[b] < lvl && !(g0..g1).contains(&b);
            if !ok(b) {
                held |= self.levels[b] < lvl;
                b += 1;
                continue;
            }
            let start = b;
            while b < b1 && ok(b) {
                b += 1;
            }
            // frames of blocks start..b
            let (f0, f1) = ((start * LIVE_BLOCK).max(at), (b * LIVE_BLOCK).min(at + n));
            let (i0, i1) = (2 * (f0 - at), 2 * (f1 - at));
            self.stems[0].write(f0, &dbv[0][i0..i1], FADE);
            self.stems[1].write(f0, &dbv[1][i0..i1], FADE);
            self.stems[3].write(f0, &dbv[2][i0..i1], FADE);
            // "other" is the song less the three (stems_blank): only its waveform to update
            if self.stems[2].is_remainder() {
                self.stems[2].refresh_env(f0, f1);
            } else {
                let song = &self.song.data[2 * f0..2 * f1];
                let other: Vec<f32> = (0..i1 - i0).map(|i| song[i] - dbv[0][i0 + i] - dbv[1][i0 + i] - dbv[2][i0 + i]).collect();
                self.stems[2].write(f0, &other, FADE);
            }
            for l in &mut self.levels[start..b] {
                *l = lvl;
            }
        }
        held
    }

    fn share(&self, lvl: u8) -> f32 {
        self.levels.iter().filter(|&&l| l >= lvl).count() as f32 / self.levels.len().max(1) as f32
    }
}

// ---------------------------------------------------------------- the job

/// What a live job has done so far (the status line).
#[derive(Clone, Debug, Default)]
pub struct LiveState {
    /// Shares of the song at the rough level or better, and at HT-Demucs' level or better.
    pub rough: f32,
    pub ml: f32,
    pub full: bool,
    /// Why there is no HT-Demucs pass, or what went wrong.
    pub note: String,
    pub finished: bool,
    /// Bar-aligned lookahead coverage ahead of the playhead (bars) and ready horizon frame.
    pub lookahead_bars: f32,
    pub lookahead_ready_frame: usize,
    pub is_live_photon: bool,
}

/// What the HT-Demucs pass needs: the song's file, the mode, the models and the store.
#[derive(Clone, Debug)]
pub struct MlPlan {
    pub file: PathBuf,
    pub mode: crate::stems::Mode,
    pub models: PathBuf,
    pub store: PathBuf,
    /// The finished stems go into the store compact (HV-084 phase C).
    pub compact: bool,
}

/// One deck's live stems, made on a thread of their own. Dropping it stops them.
pub struct LiveJob {
    pub song: Arc<Track>,
    pub stems: Stems,
    pos: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    state: Arc<Mutex<LiveState>>,
    /// The song left the deck: the pass goes on to its end and the finished stems go into the store
    /// (nothing is written into the deck's buffers any more).
    detached: Arc<AtomicBool>,
    /// The pass runs at about half its pace (the decks are busy: HV-094).
    slow: Arc<AtomicBool>,
    started: Instant,
}

impl LiveJob {
    /// Starts on `stems` (the deck's, from `stems_blank`), with `ml` for the HT-Demucs pass
    /// (None: the rough level only).
    pub fn start(song: Arc<Track>, stems: Stems, pos: f64, ml: Option<MlPlan>) -> LiveJob {
        LiveJob::spawn(song, stems, pos, Source::Live(ml, true))
    }

    /// `start`, with or without the rough first pass (without: the full song plays until
    /// HT-Demucs' stems come in).
    pub fn start_with(song: Arc<Track>, stems: Stems, pos: f64, ml: Option<MlPlan>, rough: bool) -> LiveJob {
        LiveJob::spawn(song, stems, pos, Source::Live(ml, rough))
    }

    /// HV-084 phase C: compact stems from the store, made from the song by their masks, from the
    /// playhead outwards (the deck plays at once and the stems fill in within seconds).
    pub fn start_masks(song: Arc<Track>, stems: Stems, pos: f64, masks: crate::stemmask::Masks) -> LiveJob {
        LiveJob::spawn(song, stems, pos, Source::Masks(Arc::new(masks)))
    }

    /// Wave 2: Start rolling bar-chunk lookahead separation ahead of the playhead using
    /// `RollingLookaheadBarScheduler`, `PhotonStreamSession::connect_or_loopback`, and
    /// `LookaheadStemRtQueue` (with 5-part `DrumSep` mapped cleanly onto 4 lanes).
    pub fn start_lookahead(
        song: Arc<Track>,
        stems: Stems,
        pos: f64,
        algorithm: StemAlgorithm,
        bpm: f64,
        rough_first: bool,
    ) -> LiveJob {
        LiveJob::spawn(
            song,
            stems,
            pos,
            Source::Lookahead {
                algorithm,
                bpm,
                rough_first,
            },
        )
    }

    fn spawn(song: Arc<Track>, stems: Stems, pos: f64, source: Source) -> LiveJob {
        let job = LiveJob { song: song.clone(), stems: stems.clone(), pos: Arc::new(AtomicU64::new(pos.to_bits())), cancel: Arc::new(AtomicBool::new(false)), state: Default::default(), detached: Default::default(), slow: Default::default(), started: Instant::now() };
        let (p, c, st, det, slow) = (job.pos.clone(), job.cancel.clone(), job.state.clone(), job.detached.clone(), job.slow.clone());
        let spawned = std::thread::Builder::new().name("live stems".into()).spawn(move || {
            crate::sys::load_thread_priority();
            // HV-145 / HV-178: this pass (the rough split of an Instant song especially) stays off the processors the audio
            // callback uses; only what the system reads back is logged
            if let Some(line) = pin_live_thread(crate::sys::non_audio_cpus_now(), &song.title) {
                crate::health::event("live_stems", &line);
            }
            let blocks = song.frames.div_ceil(LIVE_BLOCK);
            let mut w = Writer { stems, song, levels: vec![0; blocks], pos: p };
            run(&mut w, source, &c, &st, &det, &slow);
            if let Ok(mut s) = st.lock() {
                s.finished = true;
            }
        });
        if spawned.is_err() {
            if let Ok(mut s) = job.state.lock() {
                s.note = "the live stems thread could not start".into();
                s.finished = true;
            }
        }
        job
    }

    /// The deck's playhead, track frames (once per user interface frame).
    pub fn set_pos(&self, frames: f64) {
        self.pos.store(frames.to_bits(), Relaxed);
    }

    pub fn state(&self) -> LiveState {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// The song left the deck with the pass well on: it goes on in the background and its stems
    /// are stored for the song (HV-098: a pass of minutes is not thrown away).
    pub fn detach(&self) {
        self.detached.store(true, Relaxed);
    }

    pub fn is_detached(&self) -> bool {
        self.detached.load(Relaxed)
    }

    /// Pace the pass at about half speed (three or more Stem Decks playing with key lock), or not.
    pub fn set_slow(&self, slow: bool) {
        self.slow.store(slow, Relaxed);
    }

    /// Seconds since the job started.
    pub fn elapsed_secs(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn stop(&self) {
        self.cancel.store(true, Relaxed);
    }
}

impl Drop for LiveJob {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The rough chunks in the order they are made: the one at the playhead, then on ahead, then the
/// ones behind it going back.
fn rough_order(frames: usize, chunk: usize, pos: f64) -> VecDeque<usize> {
    let count = frames.div_ceil(chunk.max(1));
    let here = ((pos.max(0.0) as usize) / chunk.max(1)).min(count.saturating_sub(1));
    (here..count).chain((0..here).rev()).collect()
}

/// A child's line, read off its output.
enum Said {
    Region(usize, usize, PathBuf),
    Progress(f32),
    Done(PathBuf),
    Ended(String),
}

fn parse(line: &str) -> Option<Said> {
    if let Some(r) = line.strip_prefix("region ") {
        let mut it = r.splitn(3, ' ');
        let a = it.next()?.parse().ok()?;
        let b = it.next()?.parse().ok()?;
        return Some(Said::Region(a, b, PathBuf::from(it.next()?)));
    }
    if let Some(p) = line.strip_prefix("progress ") {
        return p.trim().parse().ok().map(Said::Progress);
    }
    if let Some(d) = line.strip_prefix("done ") {
        return Some(Said::Done(PathBuf::from(d)));
    }
    if let Some(e) = line.strip_prefix("error ") {
        return Some(Said::Ended(e.to_string()));
    }
    (line == "cancelled").then(|| Said::Ended("cancelled".into()))
}

/// A region file: drums, bass and vocals of `frames` frames, interleaved stereo f32.
fn read_region(path: &std::path::Path, frames: usize) -> Option<[Vec<f32>; 3]> {
    let bytes = std::fs::read(path).ok()?;
    let _ = std::fs::remove_file(path);
    if bytes.len() != 3 * frames * 8 {
        return None;
    }
    let all: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    Some([all[..2 * frames].to_vec(), all[2 * frames..4 * frames].to_vec(), all[4 * frames..].to_vec()])
}

/// HV-145 / HV-178: puts this thread on the processors in `mask` (the ones the audio callback does not use); the log line
/// is made only when the system reads the same mask back.
fn pin_live_thread(mask: Option<usize>, title: &str) -> Option<String> {
    let m = mask?;
    (crate::sys::pin_this_thread(m) == Some(m)).then(|| format!("{title}: the live pass runs on processors 0x{m:x} (read back), off the audio's"))
}

/// Where a job's stems come from.
enum Source {
    /// The rough split (when asked), then HT-Demucs when there is a plan for it.
    Live(Option<MlPlan>, bool),
    /// Compact stems from the store.
    Masks(Arc<crate::stemmask::Masks>),
    /// Rolling bar-chunk lookahead via `PhotonStreamSession::connect_or_loopback`.
    Lookahead {
        algorithm: StemAlgorithm,
        bpm: f64,
        rough_first: bool,
    },
}

fn run(w: &mut Writer, source: Source, cancel: &AtomicBool, state: &Mutex<LiveState>, detached: &AtomicBool, slow: &AtomicBool) {
    if let Source::Lookahead {
        algorithm,
        bpm,
        rough_first,
    } = source
    {
        run_lookahead(w, algorithm, bpm, rough_first, cancel, state, slow);
        return;
    }
    let sr = w.song.sr;
    let chunk = ((CHUNK_S * sr as f64) as usize).div_ceil(LIVE_BLOCK) * LIVE_BLOCK;
    let mut rough = rough_order(w.song.frames, chunk, f64::from_bits(w.pos.load(Relaxed)));
    let (ml, masks, rough_pass) = match source {
        Source::Live(ml, r) => (ml, None, r),
        Source::Masks(m) => (None, Some(m), true),
        Source::Lookahead { .. } => unreachable!(),
    };
    if !rough_pass {
        rough.clear();
    }
    // compact stems are the finished ones: the first pass is the last
    let first_level = if masks.is_some() { FULL } else { ROUGH };
    if masks.is_some() {
        note_quiet(state, "compact stems".into());
    }
    let mut child = ml.and_then(|p| match Child::start(&p) {
        Ok(c) => Some(c),
        Err(e) => {
            if let Ok(mut s) = state.lock() {
                s.note = e;
            }
            None
        }
    });
    if child.is_none() && masks.is_none() && rough_pass && state.lock().is_ok_and(|s| s.note.is_empty()) {
        if let Ok(mut s) = state.lock() {
            s.note = "rough stems only (no stems models here)".into();
        }
    }
    // stretches the playhead held back: (level, first frame, stems)
    let mut held: Vec<(u8, usize, [Vec<f32>; 3])> = Vec::new();
    let mut full: Option<([Vec<f32>; 4], Vec<usize>)> = None;
    let mut retry_at = Instant::now();
    let t0 = Instant::now();
    loop {
        if cancel.load(Relaxed) {
            break;
        }
        let mut worked = false;
        if let Some(c) = child.as_mut() {
            c.tell(f64::from_bits(w.pos.load(Relaxed)));
            c.pace(slow.load(Relaxed));
            while let Some(line) = c.line() {
                worked = true;
                if let Some(rt) = line.strip_prefix("runtime ") {
                    crate::health::event("stems_runtime", &format!("{}: {rt}", w.song.title));
                    continue;
                }
                match parse(&line) {
                    Some(Said::Region(a, b, path)) => {
                        if let Some(dbv) = read_region(&path, b.saturating_sub(a)) {
                            if w.put(LIVE, a, &dbv) {
                                held.push((LIVE, a, dbv));
                            }
                        }
                    }
                    Some(Said::Progress(_)) => {}
                    Some(Said::Done(dir)) => {
                        if detached.load(Relaxed) {
                            // the song is off the deck: the stems are in the store, that is all
                            // there is to do (they are not read back into the deck's buffers)
                            if let Ok(mut s) = state.lock() {
                                s.full = true;
                            }
                        } else {
                            match crate::stems::read_cache(&dir).and_then(|st| st.stems_for(&w.song.data, sr)) {
                                Ok(data) => full = Some((data, (0..w.song.frames).step_by(chunk).collect())),
                                Err(e) => note(state, format!("the finished stems: {e}")),
                            }
                        }
                        c.ended = true;
                    }
                    Some(Said::Ended(e)) => {
                        note(state, format!("HT-Demucs pass: {e}"));
                        c.ended = true;
                    }
                    None => {}
                }
            }
            if !c.ended && c.exited() {
                note(state, "HT-Demucs pass ended without a word (a crash? see the crash reports)".into());
                c.ended = true;
            }
        }
        // the finished stems, whole: written in chunks around the playhead
        if let Some((f, todo)) = full.as_mut() {
            if Instant::now() >= retry_at {
                let chunks = std::mem::take(todo);
                for a in chunks {
                    let e = (a + chunk).min(w.song.frames);
                    let dbv = [f[0][2 * a..2 * e].to_vec(), f[1][2 * a..2 * e].to_vec(), f[3][2 * a..2 * e].to_vec()];
                    if w.put(FULL, a, &dbv) {
                        todo.push(a);
                    }
                }
                retry_at = Instant::now() + Duration::from_millis(200);
            }
            if todo.is_empty() {
                full = None;
                if let Ok(mut s) = state.lock() {
                    s.full = true;
                }
            }
        }
        if let Some(c) = rough.pop_front() {
            let a = c * chunk;
            let dbv = match masks.as_ref() {
                Some(m) => m.region(&w.song.data, a, a + chunk),
                None => instant(&w.song.data, sr, a, a + chunk),
            };
            if w.put(first_level, a, &dbv) {
                rough.push_back(c);
            }
            worked = true;
            if rough.iter().all(|&k| k == c) && rough.len() == 1 {
                // only the chunk at the playhead is left: let it move on
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        if !held.is_empty() && Instant::now() >= retry_at {
            let stretches = std::mem::take(&mut held);
            for (lvl, a, dbv) in stretches {
                if w.put(lvl, a, &dbv) {
                    held.push((lvl, a, dbv));
                }
            }
            retry_at = Instant::now() + Duration::from_millis(200);
        }
        if let Ok(mut s) = state.lock() {
            s.rough = w.share(ROUGH);
            s.ml = w.share(LIVE);
            s.full |= w.share(FULL) >= 1.0;
        }
        let child_running = child.as_ref().is_some_and(|c| !c.ended);
        if rough.is_empty() && held.is_empty() && full.is_none() && !child_running {
            break;
        }
        if !worked {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if let Some(mut c) = child {
        c.stop();
    }
    crate::health::event("live_stems", &format!("{}: rough {:.0} %, HT-Demucs {:.0} %, full {} after {:.0} s{}", w.song.title, 100.0 * w.share(ROUGH), 100.0 * w.share(LIVE), w.share(FULL) >= 1.0, t0.elapsed().as_secs_f64(), if cancel.load(Relaxed) { " (stopped)" } else { "" }));
}

fn run_lookahead(
    w: &mut Writer,
    algorithm: StemAlgorithm,
    bpm: f64,
    rough_first: bool,
    cancel: &AtomicBool,
    state: &Mutex<LiveState>,
    slow: &AtomicBool,
) {
    let sr = w.song.sr.max(8_000);
    let algo = if algorithm.photon_id().is_some() {
        algorithm
    } else {
        StemAlgorithm::Music4Stems
    };
    let install = PhotonInstall::discover();
    if install.is_none() && !cfg!(test) {
        note(state, "Photon is not installed; skipping Photon lookahead loopback".to_string());
        return;
    }
    let cfg = PhotonStreamConfig::new(algo, sr, 2).with_collapse_to_four(true);
    let mut session = match PhotonStreamSession::connect_or_loopback(
        install.as_ref(),
        cfg,
        Duration::from_millis(250),
    ) {
        Ok(s) => s,
        Err(e) => {
            note(state, format!("lookahead session failed: {e}"));
            return;
        }
    };

    let sched_cfg = BarChunkSchedulerConfig {
        background_fill_all: true,
        ..BarChunkSchedulerConfig::new(
            sr,
            bpm.clamp(40.0, 220.0),
            w.song.frames,
            session.max_input_chunk_frames().max(256),
        )
    };
    let mut scheduler = RollingLookaheadBarScheduler::new(sched_cfg);
    let mode = if algo == StemAlgorithm::DrumSep {
        StemMode::FivePartDrumSep
    } else {
        StemMode::FourStemMusic
    };
    let (mut rt_q, mut worker_q) =
        lookahead_stem_channel(LookaheadStemConfig::default_for_deck(DeckId::A, mode, sr));
    let track_key = format!("live:{}:{}", w.song.title, w.song.frames);

    let chunk_rough = ((CHUNK_S * sr as f64) as usize).div_ceil(LIVE_BLOCK) * LIVE_BLOCK;
    let mut rough = if rough_first {
        rough_order(w.song.frames, chunk_rough, f64::from_bits(w.pos.load(Relaxed)))
    } else {
        VecDeque::new()
    };
    let mut held: Vec<(u8, usize, [Vec<f32>; 3])> = Vec::new();
    let mut retry_at = Instant::now();

    if let Ok(mut s) = state.lock() {
        s.is_live_photon = session.is_live_daemon();
        s.note = if session.is_live_daemon() {
            "Photon lookahead active".into()
        } else {
            "Photon loopback lookahead active".into()
        };
    }

    loop {
        if cancel.load(Relaxed) {
            break;
        }
        let playhead = f64::from_bits(w.pos.load(Relaxed))
            .max(0.0)
            .min(w.song.frames.saturating_sub(1) as f64) as usize;
        rt_q.seek_to(playhead as u64);

        if let Some(c) = rough.pop_front() {
            let a = c * chunk_rough;
            let dbv = instant(&w.song.data, sr, a, a + chunk_rough);
            if w.put(ROUGH, a, &dbv) {
                rough.push_back(c);
            }
        }

        let produced = match scheduler.advance_lookahead(
            &mut session,
            None,
            &track_key,
            &w.song.data,
            2,
            playhead,
            1,
            cancel,
            |_| {},
        ) {
            Ok(chunks) => chunks,
            Err(e) => {
                if !e.contains("cancelled") {
                    note(state, format!("lookahead chunk error: {e}"));
                }
                break;
            }
        };

        for ch in &produced {
            let len = ch.frame_count * 2;
            if algo == StemAlgorithm::DrumSep {
                let z = vec![0.0f32; len];
                let slice = |name: &str| -> &[f32] {
                    ch.stems
                        .get(name)
                        .filter(|v| v.len() >= len)
                        .map(|v| &v[..len])
                        .unwrap_or(&z[..len])
                };
                let four = collapse_drum_sep_to_four_lanes([
                    slice("kick"),
                    slice("snare"),
                    slice("cymbals"),
                    slice("toms"),
                    slice("other"),
                ]);
                // Map Kick->[D](0), Snare->[B](1), Cymbals->[O](2), Toms+Other->[V](3)
                let dbv = [four[0].clone(), four[1].clone(), four[3].clone()];
                if w.put(LIVE, ch.start_frame, &dbv) {
                    held.push((LIVE, ch.start_frame, dbv));
                }
                if !w.stems[2].is_remainder() {
                    w.stems[2].write(ch.start_frame, &four[2], FADE);
                }
            } else {
                let z = vec![0.0f32; len];
                let take = |names: &[&str]| -> Vec<f32> {
                    for &n in names {
                        if let Some(v) = ch.stems.get(n)
                            && v.len() >= len
                        {
                            return v[..len].to_vec();
                        }
                    }
                    z.clone()
                };
                let dbv = [
                    take(&["drums", "effects"]),
                    take(&["bass", "music"]),
                    take(&["vocals", "voice", "dialogue"]),
                ];
                if w.put(LIVE, ch.start_frame, &dbv) {
                    held.push((LIVE, ch.start_frame, dbv));
                }
            }
            if let Some(req) = worker_q.try_pop_request() {
                let _ = worker_q.process_request_with(req, |_, pkt| {
                    let frames = pkt.descriptor.frame_count as usize;
                    for (idx, name) in algo.stem_names().iter().enumerate().take(mode.stem_count()) {
                        if let Some(src) = ch.stems.get(*name) {
                            let dst = pkt.stem_slice_mut(idx, frames, 2);
                            let n = dst.len().min(src.len());
                            dst[..n].copy_from_slice(&src[..n]);
                        }
                    }
                });
                rt_q.pump_lookahead();
            }
        }

        if !held.is_empty() && Instant::now() >= retry_at {
            let stretches = std::mem::take(&mut held);
            for (lvl, a, dbv) in stretches {
                if w.put(lvl, a, &dbv) {
                    held.push((lvl, a, dbv));
                }
            }
            retry_at = Instant::now() + Duration::from_millis(120);
        }

        let stats = scheduler.stats(playhead);
        let total = stats.total_chunks.max(1);
        let done_frac = stats.completed_chunks as f32 / total as f32;
        if let Ok(mut s) = state.lock() {
            s.rough = w.share(ROUGH);
            s.ml = done_frac;
            s.lookahead_bars = stats.lookahead_coverage_bars as f32;
            s.lookahead_ready_frame = stats.ready_horizon_frame;
            s.full = stats.completed_chunks >= total && held.is_empty();
        }
        if stats.completed_chunks >= total && rough.is_empty() && held.is_empty() {
            break;
        }
        if slow.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(25));
        } else if produced.is_empty() {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}

fn note_quiet(state: &Mutex<LiveState>, m: String) {
    if let Ok(mut s) = state.lock() {
        s.note = m;
    }
}

fn note(state: &Mutex<LiveState>, m: String) {
    crate::health::event("live_stems", &m);
    if let Ok(mut s) = state.lock() {
        s.note = m;
    }
}

// ---------------------------------------------------------------- the HT-Demucs child

struct Child {
    child: std::process::Child,
    input: std::process::ChildStdin,
    lines: std::sync::mpsc::Receiver<String>,
    told: f64,
    told_slow: bool,
    outdir: PathBuf,
    ended: bool,
    #[cfg(windows)]
    _job: crate::stemjobs::JobObject,
}

impl Child {
    fn start(p: &MlPlan) -> Result<Child, String> {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        #[cfg(test)]
        let exe = std::env::var_os("HARVESTA_STEMS_EXE").map(PathBuf::from).unwrap_or(exe);
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let outdir = p.store.join(format!("live-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        let _ = std::fs::create_dir_all(&p.store);
        let mut cmd = Command::new(exe);
        cmd.arg("--separate-live").arg(&p.file).arg(p.mode.name()).arg(&p.models).arg(&p.store).arg(&outdir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if p.compact {
            cmd.arg(crate::stems::ARG_COMPACT);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let job = {
            match crate::stemjobs::JobObject::new() {
                Some(j) if j.assign(&child) => j,
                _ => {
                    // not in a job object it could outlive a crash of the app: not started
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("the live separation could not be tied to DECKS (job object)".into());
                }
            }
        };
        let input = child.stdin.take().ok_or("no input to the child")?;
        let out = child.stdout.take().ok_or("no output from the child")?;
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("live stems child".into())
            .spawn(move || {
                for l in std::io::BufReader::new(out).lines() {
                    let Ok(l) = l else { break };
                    if tx.send(l).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        crate::health::event("live_stems", &format!("{}: HT-Demucs pass started (pid {})", p.file.display(), child.id()));
        Ok(Child { child, input, lines, told: -1e18, told_slow: false, outdir, ended: false, #[cfg(windows)] _job: job })
    }

    /// The playhead, when it moved a second or more since it was last told.
    fn tell(&mut self, pos: f64) {
        use std::io::Write;
        if (pos - self.told).abs() >= 44_100.0 {
            self.told = pos;
            let _ = writeln!(self.input, "at {}", pos.max(0.0) as u64);
            let _ = self.input.flush();
        }
    }

    /// Tell the child to pace itself (`slow`) or run flat out (`full`), when that changed.
    fn pace(&mut self, slow: bool) {
        use std::io::Write;
        if slow != self.told_slow {
            self.told_slow = slow;
            let _ = writeln!(self.input, "{}", if slow { "slow" } else { "full" });
            let _ = self.input.flush();
        }
    }

    fn line(&mut self) -> Option<String> {
        self.lines.try_recv().ok()
    }

    fn exited(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }

    /// Stop it politely (it writes nothing more and exits; the job object ends one that does
    /// not), and clear its region files away.
    fn stop(&mut self) {
        use std::io::Write;
        let _ = writeln!(self.input, "stop");
        let _ = self.input.flush();
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) && !self.exited() {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&self.outdir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HV-145 / HV-178: the live thread takes the non-audio mask, and says so only when the system reads it back.
    #[cfg(windows)]
    #[test]
    fn the_live_thread_takes_the_non_audio_mask_and_logs_only_what_is_read_back() {
        let (process, _) = crate::sys::process_affinity();
        if process.count_ones() < 2 {
            return;
        }
        // the audio on every processor but the lowest one: the live pass gets that one
        let lowest = process & process.wrapping_neg();
        let want = crate::sys::non_audio_mask(process, process & !lowest).expect("a processor is left over");
        assert_eq!(want, lowest);
        let line = std::thread::spawn(move || {
            let line = pin_live_thread(Some(want), "Song");
            (line, crate::sys::thread_mask_read(crate::sys::current_thread_id()))
        })
        .join()
        .unwrap();
        assert_eq!(line.1, Some(want), "the thread really is on the non-audio processors");
        assert!(line.0.as_deref().is_some_and(|l| l.contains(&format!("0x{want:x}")) && l.contains("read back")), "{:?}", line.0);
        // nothing chosen (no audio processors set): not pinned, nothing said
        assert_eq!(pin_live_thread(None, "Song"), None);
    }

    fn tone(frames: usize, sr: u32, f: impl Fn(f32) -> (f32, f32)) -> Vec<f32> {
        (0..frames).flat_map(|i| {
            let (l, r) = f(i as f32 / sr as f32);
            [l, r]
        }).collect()
    }

    fn energy(x: &[f32]) -> f64 {
        x.iter().map(|v| (*v as f64).powi(2)).sum()
    }

    #[test]
    fn the_instant_split_puts_a_kick_in_the_drums_a_low_note_in_the_bass_and_a_centred_voice_in_the_vocals() {
        let sr = 44_100;
        let frames = 4 * sr as usize;
        let tau = std::f32::consts::TAU;
        // clicks four to the bar at 120 BPM
        let kick = tone(frames, sr, |t| {
            let ph = (t * 2.0).fract();
            let v = if ph < 0.004 { 0.8 } else { 0.0 };
            (v, v)
        });
        let bass = tone(frames, sr, |t| (0.4 * (tau * 55.0 * t).sin(), 0.4 * (tau * 55.0 * t).sin()));
        // a held, centred 600 Hz note
        let voice = tone(frames, sr, |t| (0.3 * (tau * 600.0 * t).sin(), 0.3 * (tau * 600.0 * t).sin()));
        let (a, b) = (sr as usize, 3 * sr as usize);
        for (src, want) in [(&kick, 0usize), (&bass, 1), (&voice, 2)] {
            let out = instant(src, sr, a, b);
            let e: Vec<f64> = out.iter().map(|x| energy(x)).collect();
            let total = energy(&src[2 * a..2 * b]);
            assert!(e[want] > 0.5 * total, "source {want}: {:?} of {total}", e);
            for k in 0..3 {
                if k != want {
                    assert!(e[k] < 0.25 * e[want], "source {want} leaks into {k}: {e:?}");
                }
            }
        }
    }

    #[test]
    fn the_rough_chunks_start_at_the_playhead_and_reach_every_part_of_the_song() {
        let order: Vec<usize> = rough_order(100, 10, 45.0).into_iter().collect();
        assert_eq!(order, vec![4, 5, 6, 7, 8, 9, 3, 2, 1, 0]);
        assert_eq!(rough_order(95, 10, 1e9).len(), 10);
    }

    #[test]
    fn the_htdemucs_windows_go_from_the_playhead_on_and_then_back_for_the_rest() {
        let plan = crate::stems::windows(100_000, 10_000);
        let mut done = vec![false; plan.len()];
        let mut order = Vec::new();
        while let Some(k) = crate::stems::live_next(&plan, &done, 50_000, 1000) {
            done[k] = true;
            order.push(k);
        }
        assert_eq!(order.len(), plan.len(), "every window once");
        let first = order[0];
        assert!(plan[first].1.0 <= 51_000 && plan[first].1.1 > 51_000, "the window at the playhead first: {:?}", plan[first]);
        assert!(order.windows(2).take_while(|p| p[1] > p[0]).count() >= 3, "then on ahead: {order:?}");
        // the windows' own stretches tile the song
        assert_eq!(plan[0].1.0, 0);
        assert_eq!(plan.last().unwrap().1.1, 100_000);
        for p in plan.windows(2) {
            assert_eq!(p[0].1.1, p[1].1.0);
        }
    }

    fn song(frames: usize) -> Arc<Track> {
        let sr = 44_100;
        let tau = std::f32::consts::TAU;
        let data = tone(frames, sr, |t| {
            let kick = if (t * 2.0).fract() < 0.004 { 0.4 } else { 0.0 };
            let v = 0.3 * (tau * 55.0 * t).sin() + 0.2 * (tau * 600.0 * t).sin() + kick;
            (v, 0.9 * v)
        });
        let frames = data.len() / 2;
        Arc::new(Track { title: "s".into(), artist: String::new(), sr, data, frames, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: Vec::new(), key: None })
    }

    #[test]
    fn rough_live_stems_fill_the_song_around_the_playhead_and_always_add_up_to_it() {
        let s = song(44_100 * 20);
        let stems = crate::stemdeck::stems_blank(&s);
        // level 0: the song, all in "other"
        assert!(stems[2].read(1000, 10).iter().zip(&s.data[2000..2020]).all(|(a, b)| (a - b).abs() <= 1.0 / 32767.0));
        assert!(stems[0].read(1000, 10).iter().all(|v| *v == 0.0));
        let pos = 44_100.0 * 10.0;
        let job = LiveJob::start(s.clone(), stems.clone(), pos, None);
        let t0 = Instant::now();
        // with the playhead parked at 10 s, everything but the guard around it fills
        let (g0, g1) = ((pos - GUARD_BEHIND * 44_100.0) as usize, (pos + GUARD_AHEAD * 44_100.0) as usize);
        while job.state().rough < 0.85 && t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let st = job.state();
        assert!(st.rough > 0.85 && st.rough < 1.0, "{st:?}");
        assert!(!st.finished, "the stretch at the playhead is still waiting");
        // nothing written at the playhead yet: drums silent there, the song in "other"
        let mid = (g0 + g1) / 2;
        assert!(stems[0].read(mid, 100).iter().all(|v| *v == 0.0), "no write at the playhead");
        // the playhead moves on: the rest fills and the job ends
        job.set_pos(44_100.0 * 19.5);
        while !job.state().finished && t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let st = job.state();
        assert!(st.finished && st.rough >= 1.0, "the rest filled (the new playhead's stretch was done before): {st:?}");
        // the four add up to the song everywhere (16-bit steps aside)
        let n = s.frames;
        let mut worst = 0.0f32;
        for i in (0..n).step_by(7) {
            let (l, _) = (0..4).fold((0.0, 0.0), |acc, k| {
                let f = stems[k].frame(i);
                (acc.0 + f.0, acc.1 + f.1)
            });
            worst = worst.max((l - s.data[2 * i]).abs());
        }
        assert!(worst < 4.0 / 32767.0 + 1e-6, "the stems add up to the song: {worst}");
        // and the kick went to the drums somewhere
        assert!(energy(&stems[0].read(0, 44_100 * 8)) > 1.0, "drums were written");
    }

    #[test]
    fn a_write_crossfades_at_its_ends_and_leaves_the_rest_alone() {
        let a = crate::stemdeck::StemAudio::new(44_100, &vec![0.5f32; 2 * 10_000]);
        a.write(2000, &vec![-0.5f32; 2 * 4000], 100);
        let x = a.read(0, 10_000);
        assert!((x[2 * 1999] - 0.5).abs() < 1e-4, "before: untouched");
        assert!((x[2 * 2050]).abs() < 0.05, "half way through the fade in");
        assert!((x[2 * 3000] + 0.5).abs() < 1e-4, "inside: the new samples");
        assert!((x[2 * 5950]).abs() < 0.05, "half way through the fade out");
        assert!((x[2 * 6000] - 0.5).abs() < 1e-4, "after: untouched");
        // the waveform follows
        assert!(a.env_peak(3000.0, 3100.0).unwrap() > 0.5);
    }

    /// HV-084 phase D on a real song with the real models: HARVESTA_FILE plays from 30 s on in
    /// real time while live stems are made (HARVESTA_STEMS_EXE: a Harvesta built with stems, the
    /// child; HARVESTA_COMPACT=1: the finished stems go into the store compact). Prints when each
    /// level started, and how far HT-Demucs kept ahead of the playhead.
    #[test]
    #[ignore = "env: requires HARVESTA_FILE and ORT stems model"]
    fn live_stems_on_a_real_song() {
        let file = PathBuf::from(std::env::var("HARVESTA_FILE").expect("HARVESTA_FILE"));
        let t = Arc::new(crate::track::load_file_quiet(&file, "t".into(), String::new()).expect("load"));
        let store = std::env::temp_dir().join(format!("hv084-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        let stems = crate::stemdeck::stems_blank(&t);
        let compact = std::env::var("HARVESTA_COMPACT").is_ok_and(|v| v == "1");
        let plan = MlPlan { file: file.clone(), mode: crate::stems::Mode::Standard, models: crate::stems::models_dir(), store: store.clone(), compact };
        let start = 30.0 * t.sr as f64;
        // HARVESTA_NO_ROUGH=1: the user's flow (15 Nov): the full song first, HT-Demucs' stems as they come
        let rough = !std::env::var("HARVESTA_NO_ROUGH").is_ok_and(|v| v == "1");
        let job = LiveJob::start_with(t.clone(), stems.clone(), start, Some(plan), rough);
        let t0 = Instant::now();
        let secs = t.frames as f64 / t.sr as f64;
        let (mut first_rough, mut first_ml, mut worst_lead) = (None, None, f64::MAX);
        loop {
            let el = t0.elapsed().as_secs_f64();
            let pos = (start + el * t.sr as f64).min(t.frames as f64 - 1.0);
            job.set_pos(pos);
            let st = job.state();
            if first_rough.is_none() && st.rough > 0.0 {
                first_rough = Some(el);
            }
            if first_ml.is_none() && st.ml > 0.0 {
                first_ml = Some(el);
            }
            // HT-Demucs' reach ahead of the playhead: its share of the song (made from 30 s on)
            // less what has played since
            if first_ml.is_some() && pos < t.frames as f64 - 10.0 * t.sr as f64 {
                worst_lead = worst_lead.min(st.ml as f64 * secs - (pos - start) / t.sr as f64);
            }
            if st.finished || el > 3.0 * secs + 120.0 {
                println!("{}: {secs:.0} s of song; rough from {first_rough:?} s, HT-Demucs from {first_ml:?} s; finished at {el:.0} s: rough {:.0} %, HT-Demucs {:.0} %, full {}; note '{}'; HT-Demucs ahead of the playhead by at worst {worst_lead:.0} s", file.display(), 100.0 * st.rough, 100.0 * st.ml, st.full, st.note);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let entry = crate::stems::cached(&store, &file, crate::stems::Mode::Standard);
        let size: u64 = entry.as_ref().map_or(0, |d| std::fs::read_dir(d).unwrap().flatten().map(|e| e.metadata().map_or(0, |m| m.len())).sum());
        println!("store entry {entry:?}: {:.1} MB", size as f64 / 1e6);
        assert!(job.state().full, "the finished stems reached the deck");
        let _ = std::fs::remove_dir_all(&store);
    }

    #[test]
    fn only_one_separation_runs_at_a_time() {
        assert!(may_start_live(false, false));
        assert!(!may_start_live(true, false), "another deck's live stems are being made");
        assert!(!may_start_live(false, true), "a queued song is being made or waits");
        assert!(!may_start_live(true, true));
    }

    #[test]
    fn a_child_s_lines_are_read() {
        assert!(matches!(parse("region 512 1024 C:\\x\\r512.f32"), Some(Said::Region(512, 1024, p)) if p == std::path::Path::new("C:\\x\\r512.f32")));
        assert!(matches!(parse("progress 0.25"), Some(Said::Progress(p)) if (p - 0.25).abs() < 1e-6));
        assert!(matches!(parse("done C:\\s"), Some(Said::Done(_))));
        assert!(matches!(parse("cancelled"), Some(Said::Ended(_))));
        assert!(parse("bench threads 2").is_none());
    }

    /// HV-098: a pass 50 % done or more goes on when its song leaves the deck; under that it is dropped
    /// (and the song queued again). A deck's song starts at once whatever library work is waiting.
    #[test]
    fn a_pass_past_half_goes_on_and_one_under_it_is_dropped() {
        assert!(keeps_going(0.5) && keeps_going(0.91) && keeps_going(1.0));
        assert!(!keeps_going(0.49) && !keeps_going(0.0));
        // library work in the queue does not hold a user's song back; another deck's pass or a user's song does
        assert!(may_start_live(false, false));
        assert!(!may_start_live(true, false));
        assert!(!may_start_live(false, true));
        // a detached job reports it and a finished rough-only job ends
        let song = song(44_100 * 6);
        let job = LiveJob::start_with(song.clone(), crate::stemdeck::stems_blank(&song), 0.0, None, true);
        assert!(!job.is_detached());
        job.detach();
        assert!(job.is_detached());
        // it ends when it is stopped
        job.stop();
        let t0 = Instant::now();
        while !job.state().finished && t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(job.state().finished);
    }

    #[test]
    fn lookahead_stem_job_schedules_bar_chunks_ahead_via_photon_loopback_and_drum_sep() {
        let s = song(44_100 * 6);
        let stems = crate::stemdeck::stems_blank_drum_sep(&s);
        assert!(crate::stemdeck::is_drum_sep_set(&stems));

        let (mut rt_stream, mut worker_q) = crate::stemdeck::LookaheadStemDeckStream::new(
            0,
            combine_api::stems::StemMode::FourStemMusic,
            s.sr,
        );
        rt_stream.seek_to(44_100);
        rt_stream.pump();
        let _ = worker_q.try_pop_request();

        let job = LiveJob::start_lookahead(
            s,
            stems,
            44_100.0,
            StemAlgorithm::DrumSep,
            120.0,
            true,
        );
        let t0 = Instant::now();
        while !job.state().finished && job.state().lookahead_bars <= 0.0 && t0.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let st = job.state();
        assert!(
            st.lookahead_bars > 0.0 || st.full || st.finished,
            "lookahead scheduler should advance bar chunks ahead of playhead: {st:?}"
        );
        job.stop();
    }
}
