//! Key lock: tempo change without pitch change, with Signalsmith Stretch (MIT) doing the
//! stretching (third_party/signalsmith, built by build.rs behind a tiny C interface).
//!
//! `Stretcher` is the safe wrapper around one stretch instance. `Keylock` is what a deck keeps:
//! the stretcher, its work buffers and the bookkeeping that keeps what is heard on the deck's
//! playhead. Everything that allocates (`Stretcher::new`, `Keylock::new`) runs off the audio
//! thread (rt::pair, Engine::set_rate); `Keylock::render` and the calls it makes do not
//! allocate, lock or touch files.
//!
//! How the sound lines up with the playhead
//! ----------------------------------------
//! A time stretcher delays what goes through it: the sound that comes out now was analysed from
//! input that reached the stretcher `latency` ago. The old key lock simply played that delay
//! (and had to guess it). Here the whole track is in memory, so the deck reads *ahead*: the
//! stretcher is fed from `lead` frames in front of the playhead, chosen so that what comes out is
//! exactly the sound at the playhead. The playhead, the beat phase, the waveform and Sync can then
//! all use the deck's `pos` with no correction.
//!
//! Anything that makes the read-ahead stream differ from the playhead's stream (a jump, a loop
//! being set or released, reverse, tempo going in or out of key lock) starts the stretcher over
//! (`prime`): it is given the audio around the new place as history, and for the short time its
//! output needs to fill up, the sound is the plain resampled signal, cross-faded into the
//! stretched one.

use std::os::raw::{c_double, c_float, c_int};
use std::os::raw::c_ulonglong;
#[cfg(test)]
use std::os::raw::c_ulong;

use crate::track::Track;

#[repr(C)]
struct Raw {
    _private: [u8; 0],
}
#[repr(C)]
struct RbRaw {
    _private: [u8; 0],
}

/// HV-103: the time-stretch engine key lock uses (Preferences > Key lock engine). Process wide;
/// a deck's key lock takes the engine that is set when it is made (Link::rebuild_keylocks makes
/// them again when the preference changes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyEngine {
    Signalsmith,
    RubberBand,
}
static ENGINE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Developer switch (HV-103 ruling): `HARVESTA_KEYLOCK_ENGINE=rubberband` makes Rubber Band R3 the
/// engine; the app has no setting for it (Signalsmith is the engine).
fn env_engine() -> Option<KeyEngine> {
    static E: std::sync::OnceLock<Option<KeyEngine>> = std::sync::OnceLock::new();
    *E.get_or_init(|| match std::env::var("HARVESTA_KEYLOCK_ENGINE").ok().as_deref() {
        Some("rubberband") => Some(KeyEngine::RubberBand),
        _ => None,
    })
}
pub fn key_engine() -> KeyEngine {
    #[cfg(test)]
    if let Some(e) = TEST_ENGINE.with(|t| t.get()) {
        return e;
    }
    if let Some(e) = env_engine() {
        return e;
    }
    if ENGINE.load(std::sync::atomic::Ordering::Relaxed) == 1 { KeyEngine::RubberBand } else { KeyEngine::Signalsmith }
}
#[cfg(test)]
thread_local! {
    static TEST_ENGINE: std::cell::Cell<Option<KeyEngine>> = const { std::cell::Cell::new(None) };
}
/// Run `f` with key locks made on this thread using engine `e` (the tests; other threads are not affected).
#[cfg(test)]
pub fn with_engine<R>(e: KeyEngine, f: impl FnOnce() -> R) -> R {
    let old = TEST_ENGINE.with(|t| t.replace(Some(e)));
    let r = f();
    TEST_ENGINE.with(|t| t.set(old));
    r
}
pub fn set_key_engine(e: KeyEngine) {
    ENGINE.store(e as u8, std::sync::atomic::Ordering::Relaxed);
}
impl KeyEngine {
    pub fn name(self) -> &'static str {
        match self {
            KeyEngine::Signalsmith => "Signalsmith Stretch",
            KeyEngine::RubberBand => "Rubber Band R3",
        }
    }
}

unsafe extern "C" {
    fn hv_stretch_new(channels: c_int, block: c_int, interval: c_int, split: c_int) -> *mut Raw;
    fn hv_stretch_free(h: *mut Raw);
    fn hv_stretch_reset(h: *mut Raw);
    fn hv_stretch_input_latency(h: *mut Raw) -> c_int;
    fn hv_stretch_output_latency(h: *mut Raw) -> c_int;
    fn hv_stretch_block(h: *mut Raw) -> c_int;
    fn hv_stretch_interval(h: *mut Raw) -> c_int;
    fn hv_stretch_set_transpose(h: *mut Raw, factor: c_float);
    fn hv_stretch_seek(h: *mut Raw, input: *const c_float, frames: c_int, rate: c_double);
    fn hv_stretch_process(h: *mut Raw, input: *const c_float, in_frames: c_int, out: *mut c_float, out_frames: c_int);
    // HV-103: Rubber Band R3 (third_party/rubberband/hv_rb.cpp)
    fn hv_rb_new(sr: c_int, channels: c_int) -> *mut RbRaw;
    fn hv_rb_free(h: *mut RbRaw);
    fn hv_rb_reset(h: *mut RbRaw);
    fn hv_rb_set_pitch(h: *mut RbRaw, factor: c_float);
    fn hv_rb_prefill(h: *mut RbRaw, input: *const c_float, frames: c_int);
    fn hv_rb_process(h: *mut RbRaw, input: *const c_float, in_frames: c_int, out: *mut c_float, out_frames: c_int);
    fn hv_rb_underruns(h: *mut RbRaw) -> c_ulonglong;
    #[cfg(test)]
    fn hv_alloc_watch(thread_id: c_ulong);
    #[cfg(test)]
    fn hv_alloc_count() -> c_ulonglong;
    #[cfg(test)]
    fn hv_current_thread() -> c_ulong;
}

/// Frames of history a Rubber Band start is given.
const RB_HISTORY: usize = 4096;

/// One time stretcher, stereo: Signalsmith Stretch or Rubber Band R3 (`KeyEngine`).
pub struct Stretcher {
    raw: *mut Raw,
    /// Rubber Band instead of Signalsmith when set (`raw` is then null).
    rb: *mut RbRaw,
    block: usize,
    interval: usize,
    in_lat: usize,
    out_lat: usize,
}

// SAFETY: the instance is only used from one thread at a time (the deck that owns it); it holds
// no thread-local state and does not share anything.
unsafe impl Send for Stretcher {}

impl Stretcher {
    /// FFT block and hop for a sample rate: about 90 ms and 22 ms. A long block keeps bass notes
    /// clean at -8 %, which a DJ hears first; the read-ahead hides the delay it costs.
    pub fn new(sr: f32) -> Stretcher {
        Stretcher::new_split(sr, false)
    }
    /// HV-231 (fix B): `split` is Signalsmith's splitComputation: the spectral work of a hop is spread over the hop's blocks (flatter callbacks,
    /// one hop more output latency, which `latencies()` reports and the read-ahead absorbs). Only the Loop Decks' stretchers ask for it.
    pub fn new_split(sr: f32, split: bool) -> Stretcher {
        if key_engine() == KeyEngine::RubberBand {
            return Stretcher::new_rb(sr);
        }
        let block = (sr as f64 * 0.09).round() as usize;
        let interval = (sr as f64 * 0.0225).round() as usize;
        // SAFETY: plain construction; the pointer is checked and freed in Drop.
        let raw = unsafe { hv_stretch_new(2, block as c_int, interval as c_int, split as c_int) };
        assert!(!raw.is_null());
        // SAFETY: raw is a live instance.
        unsafe {
            Stretcher {
                raw,
                rb: std::ptr::null_mut(),
                block: hv_stretch_block(raw) as usize,
                interval: hv_stretch_interval(raw) as usize,
                in_lat: hv_stretch_input_latency(raw) as usize,
                out_lat: hv_stretch_output_latency(raw) as usize,
            }
        }
    }
    /// A Rubber Band R3 instance, its latencies measured once per sample rate with an impulse.
    fn new_rb(sr: f32) -> Stretcher {
        // SAFETY: plain construction; checked and freed in Drop.
        let rb = unsafe { hv_rb_new(sr as c_int, 2) };
        assert!(!rb.is_null());
        let mut s = Stretcher { raw: std::ptr::null_mut(), rb, block: RB_HISTORY, interval: 512, in_lat: 0, out_lat: 0 };
        static CAL: std::sync::Mutex<Vec<(i32, (usize, usize))>> = std::sync::Mutex::new(Vec::new());
        let key = sr as i32;
        let known = CAL.lock().ok().and_then(|c| c.iter().find(|e| e.0 == key).map(|e| e.1));
        let (a, b) = known.unwrap_or_else(|| {
            let v = s.calibrate();
            if let Ok(mut c) = CAL.lock() {
                c.push((key, v));
            }
            v
        });
        s.in_lat = a;
        s.out_lat = b;
        s.reset();
        s
    }

    /// The read-ahead model `lead = in_lat + out_lat * speed` (track frames the stretcher must be
    /// fed ahead of the playhead) for an engine that does not report it: an impulse is run through
    /// at speed 1 and 2 and its energy centre read off. Allocates; only off the audio thread.
    fn calibrate(&mut self) -> (usize, usize) {
        let lead = |st: &mut Stretcher, speed: usize| -> f64 {
            st.reset();
            let (out_total, m) = (24576usize, 512usize);
            let p = 8192usize; // the impulse's input frame
            let mut fed = 0usize;
            let mut input = vec![0.0f32; 2 * m * speed];
            let mut out = vec![0.0f32; 2 * m];
            let (mut num, mut den) = (0.0f64, 0.0f64);
            let mut t = 0usize;
            while t < out_total {
                for (k, v) in input.iter_mut().enumerate() {
                    *v = if k % 2 == 0 && fed + k / 2 == p { 1.0 } else { 0.0 };
                }
                st.process(&input, &mut out);
                fed += m * speed;
                for i in 0..m {
                    let e = (out[2 * i] as f64).powi(2);
                    num += e * (t + i) as f64;
                    den += e;
                }
                t += m;
            }
            // the energy centre came out after `centre` output frames, when `centre * speed` input frames had gone in
            let centre = if den > 0.0 { num / den } else { 0.0 };
            centre * speed as f64 - p as f64
        };
        let (l1, l2) = (lead(self, 1), lead(self, 2));
        let b = (l2 - l1).max(0.0);
        let a = (l1 - b).max(0.0);
        (a.round() as usize, b.round() as usize)
    }
    /// Frames of history `prime` should be given (one block and one hop).
    pub fn history(&self) -> usize {
        if !self.rb.is_null() { self.block } else { self.block + self.interval }
    }
    /// Output frames Rubber Band could not give for lack of ready sound (0 for Signalsmith).
    pub fn underruns(&self) -> u64 {
        if self.rb.is_null() {
            0
        } else {
            // SAFETY: rb is live.
            unsafe { hv_rb_underruns(self.rb) as u64 }
        }
    }
    /// Input latency in input frames and output latency in output frames: sound that went in
    /// `in_lat` input frames ago is at the centre of the effect, and the effect's centre comes
    /// out `out_lat` output frames later.
    pub fn latencies(&self) -> (usize, usize) {
        (self.in_lat, self.out_lat)
    }
    pub fn interval(&self) -> usize {
        self.interval
    }
    /// Forget everything. Does not allocate.
    pub fn reset(&mut self) {
        // SAFETY: raw (or rb) is live and exclusively ours.
        unsafe {
            if self.rb.is_null() { hv_stretch_reset(self.raw) } else { hv_rb_reset(self.rb) }
        }
    }
    /// Pitch multiplier of the output (1 = the pitch the input has).
    pub fn set_transpose(&mut self, factor: f32) {
        // SAFETY: as above.
        unsafe {
            if self.rb.is_null() { hv_stretch_set_transpose(self.raw, factor) } else { hv_rb_set_pitch(self.rb, factor) }
        }
    }
    /// Give the stretcher the sound before the point it starts at (interleaved stereo), without
    /// producing output.
    pub fn seek(&mut self, history: &[f32], rate: f64) {
        debug_assert!(history.len() % 2 == 0);
        // SAFETY: the pointer and frame count describe `history`.
        unsafe {
            if self.rb.is_null() {
                hv_stretch_seek(self.raw, history.as_ptr(), (history.len() / 2) as c_int, rate)
            } else {
                hv_rb_prefill(self.rb, history.as_ptr(), (history.len() / 2) as c_int)
            }
        }
    }
    /// Take `input` (interleaved stereo) and fill `out`; the ratio of their lengths is the tempo.
    pub fn process(&mut self, input: &[f32], out: &mut [f32]) {
        debug_assert!(input.len() % 2 == 0 && out.len() % 2 == 0);
        // SAFETY: the pointers and frame counts describe the two slices.
        unsafe {
            if self.rb.is_null() {
                hv_stretch_process(self.raw, input.as_ptr(), (input.len() / 2) as c_int, out.as_mut_ptr(), (out.len() / 2) as c_int)
            } else {
                hv_rb_process(self.rb, input.as_ptr(), (input.len() / 2) as c_int, out.as_mut_ptr(), (out.len() / 2) as c_int)
            }
        }
    }
}

impl Drop for Stretcher {
    fn drop(&mut self) {
        // SAFETY: raw (or rb) came from its constructor and is freed once.
        unsafe {
            if self.rb.is_null() { hv_stretch_free(self.raw) } else { hv_rb_free(self.rb) }
        }
    }
}

#[cfg(test)]
/// Counting C++ allocations on one thread, for the allocation tests.
pub mod cpp_allocs {
    use super::*;
    /// OS id of the calling thread (0 where counting is not available).
    pub fn this_thread() -> u32 {
        // SAFETY: no arguments.
        unsafe { hv_current_thread() as u32 }
    }
    pub fn watch(thread: u32) {
        // SAFETY: just stores the id and clears the count.
        unsafe { hv_alloc_watch(thread as c_ulong) }
    }
    pub fn count() -> u64 {
        // SAFETY: reads a counter.
        unsafe { hv_alloc_count() as u64 }
    }
    /// Stop watching; returns what was counted.
    pub fn finish() -> u64 {
        let n = count();
        watch(0);
        n
    }
}

// ---- the deck's key lock ---------------------------------------------------------------------

/// Cross-fade between the plain and the stretched sound when key lock comes in or goes out
/// without a jump of the playhead (frames, about 10 ms).
const XFADE: usize = 480;
/// Output frames run through the stretcher to fill it before a jump's first frame is heard.
const SETTLE_FRAMES: usize = 2600;
/// The most input frames one block reads (8192 output frames at up to 3 x speed).
const MAX_FEED: usize = 8192 * 3 + 64;
/// Scratch room for priming: history, then the settling frames, handled in chunks.
const CHUNK: usize = 1024;

/// A loop as the stretcher's read-ahead sees it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LoopSpan {
    pub on: bool,
    pub start: f64,
    pub end: f64,
}

/// What a key lock reads from: a song, or one of its stems (HV-081, kept as 16-bit).
pub trait Source {
    fn rate(&self) -> u32;
    fn len(&self) -> usize;
    /// One stereo frame; silence past the end.
    fn frame(&self, i: usize) -> (f32, f32);
    /// Tells two sources apart (the stretcher starts over on another one).
    fn id(&self) -> usize;
    /// HV-231: one input frame at a fractional position (after the loop fold). The default is the cubic read of `frame`; a source that is a
    /// SUM of loops (`loopdeck::LaneMix`) reads each of its loops itself.
    #[inline]
    fn read_at(&self, x: f64) -> [f32; 2] {
        read_cubic(self, x)
    }
}

impl Source for Track {
    fn rate(&self) -> u32 {
        self.sr
    }
    fn len(&self) -> usize {
        self.frames
    }
    #[inline]
    fn frame(&self, i: usize) -> (f32, f32) {
        Track::frame(self, i)
    }
    fn id(&self) -> usize {
        self as *const Track as usize
    }
}

/// What a deck tells its key lock about the block it has just played.
pub struct Block<'a> {
    pub track: &'a dyn Source,
    pub out_sr: f64,
    /// Playhead at the start and the end of the block, in track frames.
    pub pos0: f64,
    pub pos1: f64,
    /// Playhead speed in the block (1 = the track's own tempo).
    pub speed: f64,
    /// Semitones the key is moved (the Key Lock arrows and the Key knob).
    pub key: f64,
    /// Key lock is to be heard in this block.
    pub want: bool,
    pub lp: LoopSpan,
}

/// The key lock of one deck.
pub struct Keylock {
    st: Stretcher,
    in_lat: f64,
    out_lat: f64,
    /// Interleaved stereo input for one call of the stretcher, and its output.
    feed: Vec<f32>,
    wet: Vec<f32>,
    /// The stretcher follows the playhead (it has been primed and nothing broke the stream).
    warm: bool,
    /// Where the stretcher's input has been read up to (track frames, along the unfolded
    /// stream: a loop is folded back when a frame is read), and how far that is ahead of the
    /// playhead.
    head: f64,
    lead: f64,
    /// Input frames not yet handed over because a block takes whole frames.
    carry: f64,
    /// Where the playhead should be at the start of the next block, if nothing moved it.
    exp_pos: f64,
    lp: LoopSpan,
    track_id: usize,
    transpose: f32,
    /// Share of the stretched sound in the output, 0..1.
    w: f32,
    /// How many times the stretcher was started over, for the tests.
    pub primes: u64,
}

impl Keylock {
    pub fn new(out_sr: f32) -> Keylock {
        Keylock::new_split(out_sr, false)
    }
    /// HV-231: a Loop Deck's group key lock; `split` = fix B.
    pub fn new_split(out_sr: f32, split: bool) -> Keylock {
        let st = Stretcher::new_split(out_sr, split);
        let (i, o) = st.latencies();
        Keylock {
            st,
            in_lat: i as f64,
            out_lat: o as f64,
            feed: Vec::with_capacity(2 * (MAX_FEED + CHUNK)),
            wet: vec![0.0; 2 * crate::engine::MAX_BLOCK],
            warm: false,
            head: 0.0,
            lead: 0.0,
            carry: 0.0,
            exp_pos: f64::NAN,
            lp: LoopSpan { on: false, start: 0.0, end: 0.0 },
            track_id: 0,
            transpose: 1.0,
            w: 0.0,
            primes: 0,
        }
    }

    #[cfg(test)]
    pub fn latencies_for_test(&self) -> (usize, usize) {
        (self.in_lat as usize, self.out_lat as usize)
    }

    /// The stretcher has to be primed before it is heard (a cold start or a break in the stream);
    /// a prime costs about as much as a jump, so a stem deck lets one stem do it per block.
    pub fn needs_prime(&self) -> bool {
        !self.warm
    }

    /// Output frames the engine could not give for lack of ready sound since it was made.
    pub fn underruns(&self) -> u64 {
        self.st.underruns()
    }

    /// The stretched sound is (becoming) the sound of the deck.
    pub fn engaged(&self) -> bool {
        self.warm && self.w > 0.0
    }

    /// HV-230 stage 2: the stretcher has been primed and is running (a cold one costs a burst to start).
    pub fn is_warm(&self) -> bool {
        self.warm
    }

    /// HV-231: the reference the playhead is counted in moved by `d` (a group's leader changed): the stretcher's stream carries on.
    pub fn rebase(&mut self, d: f64) {
        self.head += d;
        if self.exp_pos.is_finite() {
            self.exp_pos += d;
        }
    }

    /// The deck is not playing: the next block starts from scratch.
    pub fn stop(&mut self) {
        self.warm = false;
        self.w = 0.0;
        self.exp_pos = f64::NAN;
    }

    /// Frames the read-ahead keeps in front of the playhead at `speed`, in track frames.
    pub fn lead_for(&self, speed: f64, ratio: f64) -> f64 {
        (self.in_lat + self.out_lat * speed) * ratio
    }

    #[inline]
    fn fold(lp: &LoopSpan, x: f64) -> f64 {
        let len = lp.end - lp.start;
        if lp.on && len > 0.0 && x >= lp.end { lp.start + (x - lp.start) % len } else { x }
    }

    /// Append `n` input frames read along the stream from `cursor`, `ratio` track frames apart.
    fn fill(feed: &mut Vec<f32>, t: &dyn Source, cursor: &mut f64, n: usize, ratio: f64, lp: &LoopSpan) {
        for _ in 0..n {
            let [l, r] = t.read_at(Self::fold(lp, *cursor));
            feed.push(l);
            feed.push(r);
            *cursor += ratio;
        }
    }

    /// Start the stretcher over at the playhead: history before the read-ahead point, then enough
    /// frames to fill it, whose output is thrown away.
    fn prime(&mut self, b: &Block) {
        self.primes += 1;
        let ratio = b.track.rate() as f64 / b.out_sr;
        self.st.reset();
        self.set_key(b.key);
        let lead = self.lead_for(b.speed, ratio);
        let head0 = b.pos0 + lead;
        let hist = self.st.history();
        let settle_in = (SETTLE_FRAMES as f64 * b.speed).round() as usize;
        let mut cursor = head0 - (hist + settle_in) as f64 * ratio;
        self.feed.clear();
        Self::fill(&mut self.feed, b.track, &mut cursor, hist, ratio, &b.lp);
        self.st.seek(&self.feed, b.speed);
        let mut left = SETTLE_FRAMES;
        let mut carry = 0.0;
        while left > 0 {
            let m = left.min(CHUNK);
            let want = m as f64 * b.speed + carry;
            let n = want.floor() as usize;
            carry = want - n as f64;
            self.feed.clear();
            Self::fill(&mut self.feed, b.track, &mut cursor, n, ratio, &b.lp);
            self.st.process(&self.feed, &mut self.wet[..2 * m]);
            left -= m;
        }
        self.head = cursor;
        self.lead = cursor - b.pos0;
        self.carry = 0.0;
        self.lp = b.lp;
        self.track_id = b.track.id();
        self.warm = true;
    }

    fn set_key(&mut self, key: f64) {
        let f = 2f64.powf(key / 12.0) as f32;
        if f != self.transpose {
            self.transpose = f;
            self.st.set_transpose(f);
        }
    }

    /// Mix the stretched sound into the block `buf` (the deck's plain, resampled sound for these
    /// frames, played from `pos0` to `pos1`). Does not allocate.
    pub fn process(&mut self, b: &Block, buf: &mut [[f32; 2]]) {
        let m = buf.len();
        // a playhead that is not where the last block left it (or a first block) jumped
        let jumped = !(b.pos0 - self.exp_pos).abs().le(&2.0);
        self.exp_pos = b.pos1;
        let same = self.track_id == b.track.id() && self.lp == b.lp;
        if self.warm && (jumped || !same) {
            // the stream broke: what the stretcher holds is from somewhere else
            self.warm = false;
            self.w = 0.0;
        }
        if !b.want {
            if !self.warm {
                self.w = 0.0;
                return;
            }
        } else if !self.warm {
            // a jump is a cut anyway; coming in without one is cross-faded
            self.prime(b);
            self.w = if jumped { 1.0 } else { 0.0 };
        }
        self.set_key(b.key);
        // how many input frames this block takes: the playhead's own travel, plus whatever puts
        // the read-ahead back to where it should be after a change of tempo
        let ratio = b.track.rate() as f64 / b.out_sr;
        let step = b.speed * ratio;
        let lead_t = self.lead_for(b.speed, ratio);
        let err = lead_t - self.lead;
        let want = m as f64 * b.speed + err / ratio + self.carry;
        let n = want.floor().max(0.0) as usize;
        if n > MAX_FEED || err.abs() > 16.0 * self.st.interval() as f64 * ratio {
            // something is badly off: start over at the next block
            self.warm = false;
            self.w = 0.0;
            return;
        }
        self.carry = want - n as f64;
        self.feed.clear();
        let mut cursor = self.head;
        Self::fill(&mut self.feed, b.track, &mut cursor, n, ratio, &b.lp);
        self.head = cursor;
        self.lead += n as f64 * ratio - m as f64 * step;
        self.st.process(&self.feed, &mut self.wet[..2 * m]);
        let target = if b.want { 1.0f32 } else { 0.0 };
        let dw = 1.0 / XFADE as f32;
        for (k, y) in buf.iter_mut().enumerate() {
            if self.w < target {
                self.w = (self.w + dw).min(target);
            } else if self.w > target {
                self.w = (self.w - dw).max(target);
            }
            let (wl, wr) = (self.wet[2 * k], self.wet[2 * k + 1]);
            y[0] += (wl - y[0]) * self.w;
            y[1] += (wr - y[1]) * self.w;
        }
        if !b.want && self.w <= 0.0 {
            self.warm = false;
        }
    }
}

/// Catmull-Rom interpolation of a stereo frame at a fractional position (zero outside the track).
#[inline]
pub(crate) fn read_cubic<T: Source + ?Sized>(t: &T, x: f64) -> [f32; 2] {
    if x < -1.0 || x >= t.len() as f64 {
        return [0.0; 2];
    }
    let i = x.floor();
    let f = (x - i) as f32;
    let i = i as isize;
    let at = |k: isize| -> (f32, f32) { if k < 0 { (0.0, 0.0) } else { t.frame(k as usize) } };
    let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    let q = |p0: f32, p1: f32, p2: f32, p3: f32| p1 + 0.5 * f * (p2 - p0 + f * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + f * (3.0 * (p1 - p2) + p3 - p0)));
    [q(a.0, b.0, c.0, d.0), q(a.1, b.1, c.1, d.1)]
}

