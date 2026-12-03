//! HV-144(b) spike: a long song played from disk, a window of it in memory.
//!
//! A song over `STREAM_OVER_SECS` is not decoded whole. `StreamBuf` holds it as 5.9 s chunks; the audio thread reads
//! frames through `Cursor::frame` (a table lookup and a copy: no lock, no allocation, no file access, never waiting),
//! and a reader thread decodes the chunks the playhead is going to need into the table and lets the ones it has left
//! go. What the reader keeps: a window round the playhead (longer ahead in the direction it moves, in proportion to
//! its speed), and every "hot" position (the start, the cue, the hotcues, a loop's two ends) with the chunks either side of it,
//! so a jump to one never misses.
//!
//! A jump to a place that is not hot and not resident is DEFERRED: `ready(frame)` is false until the reader has it
//! (and asks the reader for it); the deck goes on playing where it is until then. A missing chunk read by the audio
//! thread anyway is the last resort: silence and a counter (`underruns`), expected to stay at 0.
//!
//! A chunk the reader lets go is not freed at once: the audio thread may be reading it. It is put in the graveyard
//! and freed when the audio thread has finished two blocks since (`epoch`, counted at the end of each block).

use std::sync::atomic::{AtomicI64, AtomicPtr, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A song longer than this is streamed (10 minutes); shorter ones keep the whole-song path unchanged.
pub const STREAM_OVER_SECS: f64 = 600.0;

/// A song that stems may be made for (20 minutes or less, HV-098) and that stems are wanted on (a Stem Deck load, or live stems) loads
/// whole whatever its length: the stems path stays whole-song. Over 20 minutes there are no stems, so it streams.
pub fn keep_whole_for_stems(stems_wanted: bool, secs: f64) -> bool {
    stems_wanted && !crate::stems::too_long(secs)
}

/// Whether a song of `frames` at `sr` is streamed.
pub fn use_streaming(frames: u64, sr: u32) -> bool {
    frames as f64 / sr.max(1) as f64 > STREAM_OVER_SECS
}

/// Frames in a chunk (about 5.9 s at 44.1 kHz).
pub const CHUNK_FRAMES: u64 = 1 << 18;
const CHUNK_BYTES: u64 = CHUNK_FRAMES * 8;

/// The window kept round the playhead, in seconds: at least this either side, more ahead of a fast move.
const WINDOW_MIN_SECS: f64 = 45.0;
/// How many seconds of playing the reader keeps decoded ahead in the direction of a move (speed × this), and the most.
const LEAD_SECS: f64 = 4.0;
/// How long a chunk that was asked about is kept without being asked again.
const ASK_KEPT_SECS: f64 = 3.0;
const WINDOW_MAX_SECS: f64 = 120.0;

/// Where chunks come from: a file through a decoder, or a generator in the tests.
pub trait ChunkSource: Send + 'static {
    /// The whole song's frames and rate.
    fn frames(&self) -> u64;
    fn sr(&self) -> u32;
    /// Chunk `idx` as interleaved stereo; the last one is shorter.
    fn read(&mut self, idx: u64) -> Vec<f32>;
}

struct Chunk {
    data: Box<[f32]>,
}

struct Shared {
    frames: u64,
    sr: u32,
    table: Vec<AtomicPtr<Chunk>>,
    /// The audio thread's block counter (end of each block) and where its last block began and was going.
    epoch: AtomicU64,
    playhead: AtomicU64,
    /// Frames per second of the playhead's move (signed), as the audio thread last saw it.
    velocity: AtomicI64,
    underruns: AtomicU64,
    resident: AtomicU64,
    peak_resident: AtomicU64,
    /// Hot positions (frames) and chunks asked for by a deferred seek.
    pins: Mutex<Vec<u64>>,
    /// Chunks a deferred seek asked for, kept for a few seconds so that the jump finds them still there.
    wanted_now: Mutex<Vec<(u64, Instant)>>,
    stop: std::sync::atomic::AtomicBool,
}

/// A streamed song. The audio thread reads through its own `Cursor`.
pub struct StreamBuf {
    sh: Arc<Shared>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl StreamBuf {
    pub fn start(source: impl ChunkSource) -> StreamBuf {
        let frames = source.frames();
        let n = frames.div_ceil(CHUNK_FRAMES) as usize;
        let sh = Arc::new(Shared {
            frames,
            sr: source.sr(),
            table: (0..n).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect(),
            epoch: AtomicU64::new(0),
            playhead: AtomicU64::new(0),
            velocity: AtomicI64::new(0),
            underruns: AtomicU64::new(0),
            resident: AtomicU64::new(0),
            peak_resident: AtomicU64::new(0),
            pins: Mutex::new(vec![0]),
            wanted_now: Mutex::new(Vec::new()),
            stop: std::sync::atomic::AtomicBool::new(false),
        });
        let rsh = sh.clone();
        let reader = std::thread::Builder::new().name("stream reader".into()).spawn(move || reader_loop(rsh, source)).ok();
        StreamBuf { sh, reader }
    }

    pub fn frames(&self) -> u64 {
        self.sh.frames
    }

    /// The audio thread's reader of this song.
    pub fn cursor(&self) -> Cursor {
        Cursor { sh: self.sh.clone(), idx: u64::MAX, ptr: std::ptr::null() }
    }

    /// Hot positions: the start, the cue, the hotcues, a loop's ends. Called from the user interface when they change.
    pub fn set_pins(&self, frames: &[u64]) {
        if let Ok(mut p) = self.sh.pins.lock() {
            p.clear();
            p.push(0);
            p.extend(frames.iter().map(|f| (*f).min(self.sh.frames.saturating_sub(1))));
        }
    }

    /// Is `frame` (and the one after it) there to be read? When not, the reader is asked for it (a deferred seek): the
    /// caller goes on playing where it is and asks again.
    pub fn ready(&self, frame: u64) -> bool {
        // (a position asked about is kept for a few seconds, ready or not, so that the jump that follows finds it)
        let c = (frame.min(self.sh.frames.saturating_sub(1)) / CHUNK_FRAMES) as usize;
        let have = |i: usize| i >= self.sh.table.len() || !self.sh.table[i].load(Acquire).is_null();
        // the chunk before it too: the playhead may start backwards (a scratch, a reverse)
        let ok = have(c) && have(c + 1) && (c == 0 || have(c - 1));
        if !ok {
        }
        if let Ok(mut w) = self.sh.wanted_now.try_lock() {
            let now = Instant::now();
            w.retain(|x| now.duration_since(x.1).as_secs_f64() < ASK_KEPT_SECS);
            match w.iter_mut().find(|x| x.0 == c as u64) {
                Some(x) => x.1 = now,
                None => w.push((c as u64, now)),
            }
        }
        ok
    }

    pub fn underruns(&self) -> u64 {
        self.sh.underruns.load(Relaxed)
    }
    pub fn resident_bytes(&self) -> u64 {
        self.sh.resident.load(Relaxed)
    }
    pub fn peak_resident_bytes(&self) -> u64 {
        self.sh.peak_resident.load(Relaxed)
    }
}

impl Drop for StreamBuf {
    fn drop(&mut self) {
        self.sh.stop.store(true, SeqCst);
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
        // nothing reads any more: free what the table holds
        for slot in &self.sh.table {
            let p = slot.swap(std::ptr::null_mut(), AcqRel);
            if !p.is_null() {
                // SAFETY: made by Box::into_raw in the reader; the reader and every cursor are done.
                drop(unsafe { Box::from_raw(p) });
            }
        }
    }
}

impl StreamBuf {
    /// Frame `i` as (left, right); (0, 0) past the end. A chunk that is not there is silence and an underrun (expected 0).
    /// The audio thread's read: a table lookup and a copy.
    #[inline]
    pub fn frame(&self, i: u64) -> (f32, f32) {
        if i >= self.sh.frames {
            return (0.0, 0.0);
        }
        let p = self.sh.table[(i / CHUNK_FRAMES) as usize].load(Acquire);
        if p.is_null() {
            self.sh.underruns.fetch_add(1, Relaxed);
            return (0.0, 0.0);
        }
        // SAFETY: the reader frees a chunk only after the audio thread has ended a block since it left the table (`end_block`).
        let d = unsafe { &(*p).data };
        let o = ((i % CHUNK_FRAMES) * 2) as usize;
        (d[o], d[o + 1])
    }

    /// Start of a block on the audio thread: where the playhead is and how fast it moves (frames per second, signed).
    pub fn begin_block(&self, playhead: u64, velocity: i64) {
        self.sh.playhead.store(playhead, Relaxed);
        self.sh.velocity.store(velocity, Relaxed);
    }

    /// End of a block: nothing read in it is used after this.
    pub fn end_block(&self) {
        self.sh.epoch.fetch_add(1, Release);
    }
}

/// The audio thread's side: reads frames, counts blocks. Holds nothing to free.
pub struct Cursor {
    sh: Arc<Shared>,
    idx: u64,
    ptr: *const Chunk,
}

// SAFETY: the pointer is only read, and only while the block that loaded it is running (see the graveyard).
unsafe impl Send for Cursor {}

impl Cursor {
    /// Frame `i` as (left, right); (0, 0) past the end. A chunk that is not there is silence and an underrun.
    #[inline]
    pub fn frame(&mut self, i: u64) -> (f32, f32) {
        if i >= self.sh.frames {
            return (0.0, 0.0);
        }
        let c = i / CHUNK_FRAMES;
        if c != self.idx || self.ptr.is_null() {
            self.idx = c;
            self.ptr = self.sh.table[c as usize].load(Acquire);
        }
        if self.ptr.is_null() {
            self.sh.underruns.fetch_add(1, Relaxed);
            self.idx = u64::MAX;
            return (0.0, 0.0);
        }
        // SAFETY: the reader frees a chunk only after the audio thread has ended two blocks since it was taken out of the
        // table; `end_block` is called at the end of each block and the cursor is dropped to a new lookup there.
        let d = unsafe { &(*self.ptr).data };
        let o = ((i % CHUNK_FRAMES) * 2) as usize;
        (d[o], d[o + 1])
    }

    /// Called at the start of a block: where the playhead is and how fast it moves (frames per second, signed).
    pub fn begin_block(&mut self, playhead: u64, velocity: i64) {
        self.sh.playhead.store(playhead, Relaxed);
        self.sh.velocity.store(velocity, Relaxed);
    }

    /// Called at the end of each block: nothing read in it is used after this.
    pub fn end_block(&mut self) {
        self.idx = u64::MAX;
        self.ptr = std::ptr::null();
        self.sh.epoch.fetch_add(1, Release);
    }
}

// ---- the reader ---------------------------------------------------------------------------------------------------

fn chunk_secs(sr: u32) -> f64 {
    CHUNK_FRAMES as f64 / sr.max(1) as f64
}

/// The chunks to hold now, nearest the playhead first.
fn wanted(sh: &Shared) -> Vec<u64> {
    let n = sh.table.len() as u64;
    let cs = chunk_secs(sh.sr);
    let head = (sh.playhead.load(Relaxed).min(sh.frames.saturating_sub(1))) / CHUNK_FRAMES;
    let v = sh.velocity.load(Relaxed) as f64 / sh.sr.max(1) as f64; // seconds of song per second
    let lead = (v.abs() * LEAD_SECS).clamp(WINDOW_MIN_SECS, WINDOW_MAX_SECS);
    let (ahead, behind) = if v >= 0.0 { (lead, WINDOW_MIN_SECS) } else { (WINDOW_MIN_SECS, lead) };
    let (a, b) = ((ahead / cs).ceil() as u64, (behind / cs).ceil() as u64);
    let mut out: Vec<(u64, u64)> = Vec::new();
    let mut add = |c: u64, rank: u64| {
        if c < n && !out.iter().any(|x| x.0 == c) {
            out.push((c, rank));
        }
    };
    // the window, the direction of the move first
    for k in 0..=a.max(b) {
        if k <= a {
            add(head + k, k * 2);
        }
        if k <= b && head >= k {
            add(head - k, k * 2 + 1);
        }
    }
    // the hot positions and the chunk after each: they come after the nearest ones but before the far window
    if let Ok(pins) = sh.pins.lock() {
        for p in pins.iter() {
            let c = p / CHUNK_FRAMES;
            add(c, 8);
            add(c + 1, 9);
            add(c.saturating_sub(1), 9);
        }
    }
    if let Ok(w) = sh.wanted_now.lock() {
        let now = Instant::now();
        for (c, t) in w.iter() {
            if now.duration_since(*t).as_secs_f64() < ASK_KEPT_SECS {
                add(*c, 0);
                add(*c + 1, 0);
                add(c.saturating_sub(1), 0);
            }
        }
    }
    out.sort_by_key(|x| x.1);
    out.into_iter().map(|x| x.0).collect()
}

/// HV-144(b) probe (test builds, HARVESTA_STREAM_PROBE=1): what the reader did each second: chunks read (and the time decoding them), chunks
/// freed, and the process's page faults. Counted always (a relaxed add each), logged only when asked for.
static READS: AtomicU64 = AtomicU64::new(0);
static READ_NS: AtomicU64 = AtomicU64::new(0);
static FREES: AtomicU64 = AtomicU64::new(0);

fn probe_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("HARVESTA_STREAM_PROBE").ok().is_some_and(|v| v.trim() == "1") && crate::build_info::test_build())
}

/// Heavy background work (a stems job, a whole-song analysis, live stems) is running: the reader then drops to normal priority so
/// that it never competes with the audio callback's cores (the stream-2 busy load's late callbacks came with a stems store).
static HEAVY_BACKGROUND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// HARVESTA_STREAM_PRIO_DROP=0 (test builds) keeps the reader above normal even while heavy background work runs (for the A/B runs).
fn prio_drop_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let off = std::env::var("HARVESTA_STREAM_PRIO_DROP").ok().is_some_and(|v| v.trim() == "0") && crate::build_info::test_build();
        if off {
            crate::health::event("stream_reader_priority", "HARVESTA_STREAM_PRIO_DROP=0: the reader stays above normal while stems or analysis run (test build)");
        }
        !off
    })
}

pub fn set_heavy_background(on: bool) {
    HEAVY_BACKGROUND.store(on, Relaxed);
}

/// The reader's thread priority (Windows values): above normal (1) normally, normal (0) while heavy background work runs.
pub fn reader_priority(heavy: bool) -> i32 {
    if heavy { 0 } else { 1 }
}

fn reader_loop(sh: Arc<Shared>, mut source: impl ChunkSource) {
    // above normal: it competes with key lock for the cores during a set, and the audio thread must never wait for it; normal while
    // a stems job or an analysis runs (`set_heavy_background`)
    #[cfg(windows)]
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(h: isize, p: i32) -> i32;
    }
    #[cfg(windows)]
    let mut prio = i32::MIN;
    let mut graveyard: Vec<(u64, *mut Chunk)> = Vec::new();
    let mut probe = (Instant::now(), 0u64, 0u64, 0u64, 0u64);
    while !sh.stop.load(Relaxed) {
        if probe_on() && probe.0.elapsed() >= Duration::from_secs(1) {
            let (r, ns, f, pf) = (READS.load(Relaxed), READ_NS.load(Relaxed), FREES.load(Relaxed), crate::sys::process_page_faults().unwrap_or(0));
            let (dr, dns, df, dpf) = (r - probe.1, ns - probe.2, f - probe.3, pf.saturating_sub(probe.4));
            if dr > 0 || df > 0 || dpf > 2000 {
                crate::health::event("stream_probe", &format!("last second, all streamed songs: {dr} chunks read ({} MB, {:.0} ms decoding), {df} freed ({} MB), {dpf} page faults", dr * CHUNK_BYTES >> 20, dns as f64 / 1e6, df * CHUNK_BYTES >> 20));
            }
            probe = (Instant::now(), r, ns, f, pf);
        }
        #[cfg(windows)]
        {
            let want = reader_priority(HEAVY_BACKGROUND.load(Relaxed) && prio_drop_on());
            if want != prio {
                // SAFETY: the pseudo handle of this thread and a documented priority (THREAD_PRIORITY_NORMAL 0, ABOVE_NORMAL 1).
                unsafe {
                    SetThreadPriority(GetCurrentThread(), want);
                }
                crate::health::event("stream_reader_priority", &format!("the reader of a streamed song runs at {} priority{}", if want == 0 { "normal" } else { "above normal" }, if want == 0 { " (stems or analysis running)" } else { "" }));
                prio = want;
            }
        }
        let want = wanted(&sh);
        let keep: std::collections::HashSet<u64> = want.iter().copied().collect();
        let epoch = sh.epoch.load(Acquire);
        // let go of what is not wanted: out of the table now, freed when the audio thread has ended a block since
        for (i, slot) in sh.table.iter().enumerate() {
            if !keep.contains(&(i as u64)) {
                let p = slot.swap(std::ptr::null_mut(), AcqRel);
                if !p.is_null() {
                    sh.resident.fetch_sub(CHUNK_BYTES, Relaxed);
                    graveyard.push((epoch, p));
                }
            }
        }
        let now = sh.epoch.load(Acquire);
        graveyard.retain(|(e, p)| {
            // freed once the audio thread has ended a block (or none can be reading: it has stopped for a second)
            if now > *e {
                // SAFETY: taken out of the table at epoch `e`; a block that could have it ended since.
                drop(unsafe { Box::from_raw(*p) });
                FREES.fetch_add(1, Relaxed);
                false
            } else {
                true
            }
        });
        // load the nearest missing chunk
        let missing = want.iter().find(|c| sh.table[**c as usize].load(Acquire).is_null()).copied();
        match missing {
            Some(c) => {
                let t0 = Instant::now();
                let data = source.read(c);
                READS.fetch_add(1, Relaxed);
                READ_NS.fetch_add(t0.elapsed().as_nanos() as u64, Relaxed);
                let mut data = data;
                data.resize((CHUNK_FRAMES * 2) as usize, 0.0);
                let p = Box::into_raw(Box::new(Chunk { data: data.into_boxed_slice() }));
                sh.table[c as usize].store(p, Release);
                let r = sh.resident.fetch_add(CHUNK_BYTES, Relaxed) + CHUNK_BYTES;
                sh.peak_resident.fetch_max(r + graveyard.len() as u64 * CHUNK_BYTES, Relaxed);
            }
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    for (_, p) in graveyard {
        // SAFETY: as above, and the song is being dropped.
        drop(unsafe { Box::from_raw(p) });
    }
    let _ = Instant::now();
}

// ---- sources ------------------------------------------------------------------------------------------------------

/// A generated song for the tests: a tone whose frequency follows the frame number (so a wrong chunk is heard in the
/// numbers), with a model of a decoder's cost: `decode_x` times real time (0 = no cost).
pub struct SynthSource {
    pub frames: u64,
    pub sr: u32,
    pub decode_x: f64,
    pub decoded: Arc<AtomicU64>,
}

/// What `SynthSource` puts at frame `i`.
pub fn synth_value(i: u64) -> (f32, f32) {
    let l = ((i % 4096) as f32 / 4096.0 * 2.0 - 1.0) * 0.5;
    let r = (((i / 7) % 1000) as f32 / 1000.0 * 2.0 - 1.0) * 0.5;
    (l, r)
}

impl ChunkSource for SynthSource {
    fn frames(&self) -> u64 {
        self.frames
    }
    fn sr(&self) -> u32 {
        self.sr
    }
    fn read(&mut self, idx: u64) -> Vec<f32> {
        let start = idx * CHUNK_FRAMES;
        let n = CHUNK_FRAMES.min(self.frames - start.min(self.frames));
        let t0 = Instant::now();
        let mut v = Vec::with_capacity((n * 2) as usize);
        for i in start..start + n {
            let (l, r) = synth_value(i);
            v.push(l);
            v.push(r);
        }
        if self.decode_x > 0.0 {
            let cost = Duration::from_secs_f64(chunk_secs(self.sr) / self.decode_x);
            if let Some(rest) = cost.checked_sub(t0.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        self.decoded.fetch_add(1, Relaxed);
        v
    }
}

// ---- a file as a source of chunks -----------------------------------------------------------------------------------

use std::path::{Path, PathBuf};

use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::units::Timestamp;

use crate::track::Timeline;

/// Frames decoded and thrown away before a chunk, so that a decoder started in the middle of a file is exact (an MP3 frame
/// takes bits from the frames before it; the existing parallel decode warms up 8 packets for the same reason).
const WARM_FRAMES: u64 = 16384;

/// A song opened for random access: any span of frames can be decoded without reading what comes before it.
pub struct FileSource {
    format: Box<dyn FormatReader>,
    params: AudioCodecParameters,
    track_id: u32,
    frames: u64,
    sr: u32,
    gapless: bool,
    /// Silent frames in front of the decode (an MP3's tag frame in Traktor's timeline), and what is cut from the front of
    /// an AAC decode: the same as `track::decode_file` does, so a streamed song is the whole song's frames.
    lead: u64,
    skip: u64,
    /// An MP3 decoded without trimming (the app's timeline) has the encoder and decoder delay in front, which the seek
    /// timestamps leave out: a frame at timestamp T is frame T + delay of the whole decode (1105 for LAME files).
    delay: u64,
}

/// Why a song is not streamed: a kind of file the reader has not been proven bit for bit on (it takes the whole-song path
/// instead, and the log says why), so an untried kind can never put a cue in the wrong place. None: proven.
pub fn unproven_mp3(after_id3: &[u8], sr: u32) -> Option<&'static str> {
    if after_id3.windows(4).any(|w| w == b"VBRI") {
        return Some("an MP3 with a VBRI header (not tried yet)");
    }
    // MPEG 1 Layer III runs at 32, 44.1 and 48 kHz; the low rates (MPEG 2 and 2.5) have not been tried
    if !matches!(sr, 32000 | 44100 | 48000) {
        return Some("an MP3 at a low sample rate (not tried yet)");
    }
    None
}

/// The sample rate in the first MPEG audio frame header of `buf` (a frame sync, then version and rate bits), if there is one.
fn mp3_header_rate(buf: &[u8]) -> Option<u32> {
    for i in 0..buf.len().saturating_sub(4) {
        let b = &buf[i..];
        if b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
            continue;
        }
        let (ver, layer) = ((b[1] >> 3) & 3, (b[1] >> 1) & 3);
        let idx = (b[2] >> 2) & 3;
        if ver == 1 || layer != 1 || idx == 3 || b[2] >> 4 == 15 {
            continue;
        }
        let base = [44100u32, 48000, 32000][idx as usize];
        return Some(match ver {
            3 => base,     // MPEG 1
            2 => base / 2, // MPEG 2
            _ => base / 4, // MPEG 2.5
        });
    }
    None
}

/// Is there an ID3v2 tag (or its footer) at the END of the file and none at the start: a kind not tried yet.
fn id3_only_at_end(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut head = [0u8; 3];
    if f.read_exact(&mut head).is_ok() && &head == b"ID3" {
        return false;
    }
    let Ok(len) = f.seek(SeekFrom::End(0)) else { return false };
    let from = len.saturating_sub(262144);
    let _ = f.seek(SeekFrom::Start(from));
    let mut tail = Vec::new();
    let _ = f.read_to_end(&mut tail);
    tail.windows(3).any(|w| w == b"3DI") || (tail.len() > 10 && tail.windows(10).any(|w| &w[..3] == b"ID3" && w[3] < 5 && w[6..10].iter().all(|b| *b < 0x80)))
}

/// Why this file is not streamed (None: it is a kind the reader has been proven on), decided from a few bytes of the file
/// and its name, before anything is opened for decoding.
pub fn unproven(path: &Path) -> Option<String> {
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "mp3" => {
            let after = mp3_after_id3(path);
            let sr = mp3_header_rate(&after).unwrap_or(44100);
            if let Some(why) = unproven_mp3(&after, sr) {
                return Some(why.to_string());
            }
            if id3_only_at_end(path) {
                return Some("an MP3 with its ID3v2 tag only at the end (not tried yet)".to_string());
            }
            None
        }
        "m4a" | "mp4" | "flac" | "wav" => None,
        _ => Some("this kind of audio file (not tried yet)".to_string()),
    }
}

/// How a song is loaded.
#[derive(Clone, Debug, PartialEq)]
pub enum LoadPlan {
    /// The whole song in memory, as before; with the reason when the song was long enough to be streamed but is a kind the
    /// reader has not been proven on (the log says it).
    Whole(Option<String>),
    Streamed,
}

/// The way to load the song at `path` of `secs` seconds: 10 minutes or less keeps the whole-song path unchanged.
pub fn plan(path: &Path, secs: f64) -> LoadPlan {
    if secs <= STREAM_OVER_SECS {
        return LoadPlan::Whole(None);
    }
    match unproven(path) {
        Some(why) => LoadPlan::Whole(Some(why)),
        None => LoadPlan::Streamed,
    }
}

/// The bytes after an MP3's ID3v2 tag (the first 4 KB of them), for `unproven_mp3`.
fn mp3_after_id3(path: &Path) -> Vec<u8> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return Vec::new() };
    let mut h = [0u8; 10];
    let mut start = 0u64;
    if f.read_exact(&mut h).is_ok() && &h[..3] == b"ID3" {
        let size = ((h[6] & 0x7f) as u64) << 21 | ((h[7] & 0x7f) as u64) << 14 | ((h[8] & 0x7f) as u64) << 7 | (h[9] & 0x7f) as u64;
        start = 10 + size + if h[5] & 0x10 != 0 { 10 } else { 0 };
    }
    let _ = f.seek(SeekFrom::Start(start));
    let mut buf = vec![0u8; 4096];
    let n = f.read(&mut buf).unwrap_or(0);
    buf.truncate(n);
    buf
}

impl FileSource {
    pub fn open(path: &Path, timeline: Timeline) -> Result<FileSource, String> {
        if let Some(why) = unproven(path) {
            return Err(format!("not proven for streaming: {why}"));
        }
        let mut format = crate::track::open(path)?;
        let track = format.default_track(TrackType::Audio).ok_or("no audio in this file")?;
        let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("unsupported audio")?.clone();
        let is_mp3 = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;
        let gapless = match timeline {
            Timeline::Gapless => true,
            Timeline::Raw => false,
            Timeline::Traktor => !is_mp3,
        };
        let sr = params.sample_rate.unwrap_or(44100);
        // only the kinds proven bit for bit are streamed: MP3 (MPEG 1), AAC in an MP4 file, FLAC, PCM
        use symphonia::core::codecs::audio::well_known as wk;
        let codec_ok = is_mp3 || params.codec == wk::CODEC_ID_AAC || params.codec == wk::CODEC_ID_FLAC || [wk::CODEC_ID_PCM_S16LE, wk::CODEC_ID_PCM_S24LE, wk::CODEC_ID_PCM_S32LE, wk::CODEC_ID_PCM_F32LE, wk::CODEC_ID_PCM_U8].contains(&params.codec);
        if !codec_ok {
            return Err("not proven for streaming: this kind of audio file".into());
        }
        if params.codec == wk::CODEC_ID_AAC && !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("m4a") || e.eq_ignore_ascii_case("mp4")) {
            return Err("not proven for streaming: AAC outside an MP4 file".into());
        }
        if is_mp3 {
            if let Some(why) = unproven_mp3(&mp3_after_id3(path), sr) {
                return Err(format!("not proven for streaming: {why}"));
            }
        }
        let num = track.num_frames.ok_or("the file does not say how long it is")?;
        let track_id = track.id;
        let is_aac = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
        let lead = if timeline == Timeline::Traktor && is_mp3 { crate::track::mp3_tag_frame(path).unwrap_or(0) as u64 } else { 0 };
        let (skip, total) = if is_aac { crate::track::aac_trim_for(path, timeline, sr).map_or((0, None), |(s, t)| (s as u64, t.map(|t| t as u64))) } else { (0, None) };
        let mut frames = lead + total.unwrap_or(num.saturating_sub(skip));
        if is_mp3 && !gapless {
            // the container's frame count is not what decodes (the files tested: 2 to 6 s more than they hold): the length is
            // the packets' own, counted by reading the file's packet headers, with nothing decoded
            let mut n = 0u64;
            while let Ok(Some(p)) = format.next_packet() {
                if p.track_id == track_id {
                    n += p.dur.get();
                }
            }
            frames = lead + n;
        }
        let delay = if is_mp3 && !gapless { format.default_track(TrackType::Audio).and_then(|t| t.delay).unwrap_or(0) as u64 } else { 0 };
        Ok(FileSource { track_id, params, frames, sr, gapless, lead, skip, delay, format })
    }

    /// `frames` stereo frames from `start`, interleaved (shorter at the end of the song; empty when a seek fails).
    pub fn read_span(&mut self, start: u64, frames: u64) -> Vec<f32> {
        // what lies before the decode (the silent tag frame) is silence; the rest is the decoder's frames from `skip` on
        let zeros = self.lead.saturating_sub(start).min(frames);
        let mut head = vec![0.0f32; (zeros * 2) as usize];
        if zeros == frames {
            return head;
        }
        let rest = self.decode_span(start + zeros - self.lead + self.skip, frames - zeros);
        head.extend_from_slice(&rest);
        head
    }

    /// `frames` frames from decoder position `start`.
    fn decode_span(&mut self, start: u64, frames: u64) -> Vec<f32> {
        let from = start.saturating_sub(WARM_FRAMES + self.delay);
        let Ok(seeked) = self.format.seek(SeekMode::Accurate, SeekTo::Timestamp { ts: Timestamp::new(from as i64), track_id: self.track_id }) else { return Vec::new() };
        let Ok(mut decoder) = symphonia::default::get_codecs().make_audio_decoder(&self.params, &AudioDecoderOptions::default().gapless(self.gapless)) else { return Vec::new() };
        // (a seek near the start can land before frame 0 of the whole decode: the delay frames, which a packet decodes to)
        let mut pos = seeked.actual_ts.get() + self.delay as i64;
        let (start, end) = (start as i64, (start + frames) as i64);
        let mut out: Vec<f32> = Vec::with_capacity((frames * 2) as usize);
        let mut tmp: Vec<f32> = Vec::new();
        while pos < end {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                _ => break,
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let Ok(buf) = decoder.decode(&packet) else { continue };
            let ch = buf.spec().channels().count().max(1);
            tmp.resize(buf.samples_interleaved(), 0.0);
            buf.copy_to_slice_interleaved(&mut tmp);
            for f in tmp.chunks_exact(ch) {
                if pos >= start && pos < end {
                    out.push(f[0]);
                    out.push(if ch > 1 { f[1] } else { f[0] });
                }
                pos += 1;
            }
        }
        out
    }
}

impl ChunkSource for FileSource {
    fn frames(&self) -> u64 {
        self.frames
    }
    fn sr(&self) -> u32 {
        self.sr
    }
    fn read(&mut self, idx: u64) -> Vec<f32> {
        self.read_span(idx * CHUNK_FRAMES, CHUNK_FRAMES)
    }
}

// ---- the decode-speed measurement ---------------------------------------------------------------------------------

fn bench_files(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 4 {
                bench_files(&p, depth + 1, out);
            }
        } else if let Some(ext) = p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()) {
            let kind = match ext.as_str() {
                "mp3" => "MP3",
                "m4a" | "aac" | "mp4" => "AAC",
                "flac" => "FLAC",
                "wav" => "WAV",
                _ => continue,
            };
            out.push((kind.to_string(), p));
        }
    }
}

/// `--decode-bench <folder>`: how fast songs decode here, per format, for the streaming design. Reads the files and
/// changes nothing. For each of up to 4 songs of each format (2 minutes or longer): the speed of one decode of the whole
/// song on one thread, and the speed of decoding a 5.9 s chunk at 5 places in the song by a seek (the way a scratch or a
/// jump reads it), both in times real time. The streamed reader keeps up with a scratch of speed S when the chunk speed is
/// at least 6 x S. The table is also written to `decode-bench.txt` in the folder the program runs in.
pub fn decode_bench(args: &[String]) -> i32 {
    let Some(dir) = args.get(1).map(PathBuf::from) else {
        eprintln!("usage: harvesta --decode-bench <folder with songs>  (run it with DJ power mode on, as in a set)");
        return 2;
    };
    let mut files = Vec::new();
    bench_files(&dir, 0, &mut files);
    files.sort();
    let mut report = String::new();
    let mut say = |s: String| {
        println!("{s}");
        report.push_str(&s);
        report.push('\n');
    };
    say(format!("decode bench, folder {}  ({} logical processors)", dir.display(), std::thread::available_parallelism().map_or(0, |n| n.get())));
    say("format  song                                          secs   whole x   chunk x min / median   scratch the format sustains with 6x margin   open (length scan)".into());
    let mut per: std::collections::BTreeMap<String, (Vec<f64>, Vec<f64>)> = Default::default();
    let mut taken: std::collections::HashMap<String, usize> = Default::default();
    for (kind, path) in files {
        if taken.get(&kind).copied().unwrap_or(0) >= 4 {
            continue;
        }
        let Some(secs) = crate::track::probe_seconds(&path).filter(|s| *s >= 120.0) else { continue };
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // opening a song for streaming (for an MP3 this includes reading its packet headers to count its length): the time a
        // load would wait for it, and what that comes to for a 60-minute song of the same kind
        let t_open = Instant::now();
        let Ok(mut src) = FileSource::open(&path, Timeline::Traktor) else { continue };
        let open_ms = t_open.elapsed().as_secs_f64() * 1000.0;
        let t0 = Instant::now();
        let whole = crate::track::decode_file_on(&path, Timeline::Raw, 1);
        let whole_x = match &whole {
            Ok(d) => (d.data.len() as f64 / 2.0 / d.sr.max(1) as f64) / t0.elapsed().as_secs_f64().max(1e-6),
            Err(_) => continue,
        };
        drop(whole);
        let mut xs: Vec<f64> = Vec::new();
        for frac in [0.0, 0.2, 0.5, 0.8, 0.95] {
            let start = ((src.frames() as f64 * frac) as u64 / CHUNK_FRAMES) * CHUNK_FRAMES;
            let t = Instant::now();
            let got = src.read_span(start, CHUNK_FRAMES);
            if got.len() as u64 >= CHUNK_FRAMES {
                xs.push(chunk_secs(src.sr()) / t.elapsed().as_secs_f64().max(1e-6));
            }
        }
        if xs.is_empty() {
            continue;
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        let (min, med) = (xs[0], xs[xs.len() / 2]);
        let short: String = name.chars().take(44).collect();
        say(format!("{kind:<6}  {short:<44} {secs:6.0}  {whole_x:7.0}x  {min:8.0}x / {med:6.0}x   {:.1}x real time   open {open_ms:.0} ms (= {:.0} ms for 60 min)", min / 6.0, open_ms * 3600.0 / secs));
        let e = per.entry(kind.clone()).or_default();
        e.0.push(whole_x);
        e.1.push(min);
        *taken.entry(kind).or_default() += 1;
    }
    say(String::new());
    say("summary (the worst song of each format):".into());
    for (kind, (whole, chunk)) in &per {
        let w = whole.iter().cloned().fold(f64::INFINITY, f64::min);
        let c = chunk.iter().cloned().fold(f64::INFINITY, f64::min);
        say(format!("{kind:<6} whole decode {w:6.0}x real time, chunk by seek {c:6.0}x  ->  a scratch up to {:.1}x real time is kept up with at 6x margin ({} songs)", c / 6.0, whole.len()));
    }
    let _ = std::fs::write("decode-bench.txt", &report);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 44100;
    const BLOCK: u64 = 512;

    fn song(mins: f64, decode_x: f64) -> (StreamBuf, Arc<AtomicU64>) {
        let decoded = Arc::new(AtomicU64::new(0));
        let s = StreamBuf::start(SynthSource { frames: (mins * 60.0 * SR as f64) as u64, sr: SR, decode_x, decoded: decoded.clone() });
        (s, decoded)
    }

    fn wait_ready(s: &StreamBuf, frame: u64, secs: f64) -> Option<f64> {
        let t0 = Instant::now();
        while !s.ready(frame) {
            if t0.elapsed().as_secs_f64() > secs {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Some(t0.elapsed().as_secs_f64())
    }

    /// The audio thread, in real time: `blocks` blocks of 512 frames from `from`, the playhead moving `speed` frames per
    /// frame (negative: backwards), reading every frame and checking it against the generator.
    fn play(s: &StreamBuf, cur: &mut Cursor, from: u64, speed: f64, blocks: usize) -> (u64, f64) {
        let mut pos = from as f64;
        let mut wrong = 0u64;
        let period = Duration::from_secs_f64(BLOCK as f64 / SR as f64);
        let mut next = Instant::now();
        for _ in 0..blocks {
            cur.begin_block(pos.max(0.0) as u64, (speed * SR as f64) as i64);
            for _ in 0..BLOCK {
                let i = pos.max(0.0) as u64;
                if i < s.frames() && cur.frame(i) != synth_value(i) && s.underruns() == 0 {
                    wrong += 1;
                }
                pos += speed;
            }
            cur.end_block();
            next += period;
            if let Some(w) = next.checked_duration_since(Instant::now()) {
                std::thread::sleep(w);
            }
        }
        (wrong, pos)
    }

    #[test]
    fn a_song_over_ten_minutes_streams_and_one_of_ten_or_less_keeps_the_whole_song_path() {
        assert!(!use_streaming(600 * SR as u64, SR), "exactly 10 min is not streamed");
        assert!(!use_streaming(3 * 60 * SR as u64, SR));
        assert!(use_streaming(601 * SR as u64, SR));
        assert!(use_streaming(50 * 60 * SR as u64, SR));
    }

    #[test]
    fn playing_forward_reads_what_the_generator_made_with_no_underrun() {
        let (s, _) = song(20.0, 100.0);
        let mut cur = s.cursor();
        assert!(wait_ready(&s, 0, 5.0).is_some());
        let (wrong, _) = play(&s, &mut cur, 0, 1.0, 1500); // ~17 s, crossing three chunks
        assert_eq!(wrong, 0, "every frame is the generator's");
        assert_eq!(s.underruns(), 0);
    }

    #[test]
    fn fast_backward_scratching_never_runs_out_of_chunks() {
        // a decoder 100 times real time; the playhead moves backwards at 16 times
        let (s, _) = song(30.0, 100.0);
        let mut cur = s.cursor();
        let from = 25 * 60 * SR as u64;
        assert!(wait_ready(&s, from, 20.0).is_some(), "the start of the scratch is there (a deferred seek)");
        let (wrong, end) = play(&s, &mut cur, from, -16.0, 1500);
        assert_eq!(wrong, 0);
        assert_eq!(s.underruns(), 0, "scratching back 16x from {} to {}", from, end);
    }

    #[test]
    fn a_decoder_too_slow_for_the_scratch_does_underrun_and_the_counter_says_so() {
        // the same scratch against a decoder only 6 times real time cannot be kept up with: the counter is honest
        let (s, _) = song(30.0, 6.0);
        let mut cur = s.cursor();
        let from = 25 * 60 * SR as u64;
        assert!(wait_ready(&s, from, 20.0).is_some());
        let _ = play(&s, &mut cur, from, -16.0, 1500);
        assert!(s.underruns() > 0, "the test would not catch a reader that cannot keep up");
    }

    #[test]
    fn a_hotcue_to_a_cold_place_is_deferred_and_the_deck_plays_on_meanwhile_without_a_glitch() {
        let (s, _) = song(40.0, 100.0);
        let mut cur = s.cursor();
        assert!(wait_ready(&s, 0, 5.0).is_some());
        let target = 33 * 60 * SR as u64;
        assert!(!s.ready(target), "a cold place is not ready at once");
        // the deck plays on from where it is while the reader fetches the target
        let mut pos = 0f64;
        let mut waited = None;
        let t0 = Instant::now();
        let period = Duration::from_secs_f64(BLOCK as f64 / SR as f64);
        let mut wrong = 0;
        while waited.is_none() && t0.elapsed().as_secs() < 10 {
            cur.begin_block(pos as u64, SR as i64);
            for _ in 0..BLOCK {
                if cur.frame(pos as u64) != synth_value(pos as u64) {
                    wrong += 1;
                }
                pos += 1.0;
            }
            cur.end_block();
            if s.ready(target) {
                waited = Some(t0.elapsed().as_secs_f64());
            }
            std::thread::sleep(period);
        }
        let waited = waited.expect("the target arrived");
        assert!(waited < 1.0, "a cold seek took {waited:.3} s");
        assert_eq!(wrong, 0, "no glitch while waiting");
        // the jump itself: now everything from the target reads right
        let (wrong, _) = play(&s, &mut cur, target, 1.0, 300);
        assert_eq!((wrong, s.underruns()), (0, 0));
    }

    #[test]
    fn a_hot_position_is_there_before_it_is_asked_for_and_a_loop_at_the_window_edge_plays_on() {
        let (s, _) = song(30.0, 100.0);
        let mut cur = s.cursor();
        let cue = 20 * 60 * SR as u64 + 12345;
        let (la, lb) = (28 * 60 * SR as u64, 28 * 60 * SR as u64 + 4 * SR as u64);
        s.set_pins(&[cue, la, lb]);
        assert!(wait_ready(&s, 0, 5.0).is_some());
        // the hot positions arrive by themselves
        assert!(wait_ready(&s, cue, 5.0).is_some() && wait_ready(&s, la, 5.0).is_some());
        // a jump to the cue and to the loop (the playhead has not been near them): no underrun
        let (wrong, _) = play(&s, &mut cur, cue, 1.0, 120);
        assert_eq!((wrong, s.underruns()), (0, 0));
        // a 4 s loop at the far end, round and round for 9 s
        let mut pos = la as f64;
        let period = Duration::from_secs_f64(BLOCK as f64 / SR as f64);
        for _ in 0..800 {
            cur.begin_block(pos as u64, SR as i64);
            for _ in 0..BLOCK {
                assert_eq!(cur.frame(pos as u64), synth_value(pos as u64));
                pos += 1.0;
                if pos as u64 >= lb {
                    pos = la as f64;
                }
            }
            cur.end_block();
            std::thread::sleep(period);
        }
        assert_eq!(s.underruns(), 0);
    }

    #[test]
    fn a_fifty_minute_song_stays_inside_the_memory_bound() {
        // a walk through the whole song at 64 times real time, then a scratch: the most held at once
        let (s, decoded) = song(50.0, 0.0);
        let mut cur = s.cursor();
        assert!(wait_ready(&s, 0, 5.0).is_some());
        s.set_pins(&[10 * 60 * SR as u64, 20 * 60 * SR as u64, 30 * 60 * SR as u64, 40 * 60 * SR as u64, 45 * 60 * SR as u64]);
        let mut pos = 0f64;
        let t0 = Instant::now();
        while pos < (50.0 * 60.0 * SR as f64) - 1.0 && t0.elapsed().as_secs() < 90 {
            cur.begin_block(pos as u64, 64 * SR as i64);
            // only the playhead's own frames are read (the reader follows at once: no cost model here)
            for k in 0..8 {
                let _ = cur.frame((pos as u64 + k).min(s.frames() - 1));
            }
            cur.end_block();
            pos += (BLOCK * 64) as f64;
            std::thread::sleep(Duration::from_millis(2));
        }
        let peak = s.peak_resident_bytes() as f64 / 1e6;
        let line = format!("50-min song: peak {peak:.0} MB resident (limit 200), {} chunks decoded, {} underruns", decoded.load(Relaxed), s.underruns());
        println!("{line}");
        let _ = std::fs::write(std::env::temp_dir().join("hv-stream-peak.txt"), &line);
        assert!(peak <= 200.0, "peak resident {peak:.0} MB");
        assert!(s.resident_bytes() as f64 / 1e6 <= 200.0);
    }

    // ---- seek-decoded chunks against the whole decode, per format, on real songs --------------------------------

    fn songs_of(dir: &Path, kind: &str, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                songs_of(&p, kind, out);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case(kind)) && out.len() < 3 {
                if crate::track::probe_seconds(&p).is_some_and(|s| s >= 150.0 && s <= 900.0) {
                    out.push(p);
                }
            }
        }
    }

    /// What kind of MP3 this is, for picking a spread: its header (Xing = VBR, Info = CBR with the header, none) and the size of
    /// its ID3 tag (big = more than 64 KB: art inside).
    fn mp3_kind(path: &Path) -> String {
        use std::io::Read;
        let Ok(mut f) = std::fs::File::open(path) else { return "unreadable".into() };
        let mut buf = vec![0u8; 8192];
        let n = f.read(&mut buf).unwrap_or(0);
        let buf = &buf[..n];
        let id3 = if buf.len() >= 10 && &buf[..3] == b"ID3" { 10 + (((buf[6] & 0x7f) as usize) << 21 | ((buf[7] & 0x7f) as usize) << 14 | ((buf[8] & 0x7f) as usize) << 7 | (buf[9] & 0x7f) as usize) } else { 0 };
        let mut head = vec![0u8; 4096];
        if let Ok(mut f) = std::fs::File::open(path) {
            use std::io::{Seek, SeekFrom};
            let _ = f.seek(SeekFrom::Start(id3 as u64));
            let k = f.read(&mut head).unwrap_or(0);
            head.truncate(k);
        }
        let has = |tag: &[u8]| head.windows(4).any(|w| w == tag);
        let header = if has(b"Xing") { "VBR with Xing" } else if has(b"Info") { "CBR with Info" } else if has(b"VBRI") { "VBRI" } else { "no header" };
        format!("{header}, {}", if id3 > 65536 { "big ID3 (art)" } else if id3 > 0 { "small ID3" } else { "no ID3" })
    }

    fn mp3_spread(dir: &Path, out: &mut Vec<(String, PathBuf)>, seen: &mut std::collections::HashMap<String, usize>, scanned: &mut usize) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if *scanned > 400 {
                return;
            }
            if p.is_dir() {
                mp3_spread(&p, out, seen, scanned);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("mp3")) {
                *scanned += 1;
                if !crate::track::probe_seconds(&p).is_some_and(|s| (60.0..=900.0).contains(&s)) {
                    continue;
                }
                let k = mp3_kind(&p);
                let c = seen.entry(k.clone()).or_default();
                if *c < 2 {
                    *c += 1;
                    out.push((k, p));
                }
            }
        }
    }

    /// The streamed reader must give exactly the frames the whole-song decode has: positions in a streamed song's cues,
    /// grids and loops are the same numbers. Real songs of each format from the music copy (skipped where there is none).
    /// Writes what it found (including a fixed offset, when there is one) to the temp folder.
    #[test]
    fn a_seek_decoded_chunk_is_the_same_frames_as_the_whole_decode_for_each_format() {
        let stage = Path::new(r"C:\HvCapture\carbon-music-stage");
        if !stage.exists() {
            eprintln!("no music copy here: skipped");
            return;
        }
        let mut report = String::new();
        let mut bad = Vec::new();
        for ext in ["mp3", "m4a", "flac", "wav"] {
            let mut files = Vec::new();
            let mut kinds: Vec<String> = Vec::new();
            if ext == "mp3" {
                // a spread of MP3s: every kind of header and tag the copies hold, two of each
                let (mut picked, mut seen, mut scanned) = (Vec::new(), std::collections::HashMap::new(), 0usize);
                mp3_spread(stage, &mut picked, &mut seen, &mut scanned);
                report.push_str(&format!("mp3 kinds found in {scanned} files: {:?}\n", seen));
                for (k, p) in picked {
                    kinds.push(k);
                    files.push(p);
                }
            } else {
                songs_of(stage, ext, &mut files);
            }
            for (fi, path) in files.into_iter().enumerate() {
                let whole = crate::track::decode_file_on(&path, Timeline::Traktor, 1).expect("whole decode");
                let mut src = FileSource::open(&path, Timeline::Traktor).expect("open");
                let total = whole.data.len() as u64 / 2;
                let mut worst = 0usize;
                // the length the streamed song reports is the whole decode's
                if src.frames() != total {
                    worst = 1;
                }
                let kind = kinds.get(fi).cloned().unwrap_or_default();
                let mut line = format!("{ext} [{kind}] {}: whole {} frames, streamed says {}", path.file_name().unwrap().to_string_lossy(), total, src.frames());
                // places: the chunk edges, the middle, the end, and cue-like places an imported collection holds (seconds with
                // thousandths, as a Traktor NML writes them, in the Traktor timeline)
                let sr = src.sr() as f64;
                let cues = [0.0, 0.074, 12.345, 31.8, 64.0125, 100.1, 187.456].map(|s: f64| (s * sr).round() as u64);
                let places = [0u64, 1000, CHUNK_FRAMES - 5, CHUNK_FRAMES * 2 + 777, total / 2, total.saturating_sub(CHUNK_FRAMES + 3)].into_iter().chain(cues.into_iter().filter(|c| *c + 30000 < total));
                for p in places {
                    let n = 30000u64.min(total.saturating_sub(p));
                    if n == 0 {
                        continue;
                    }
                    let got = src.read_span(p, n);
                    let want = &whole.data[(p * 2) as usize..((p + n) * 2) as usize];
                    let diff = got.iter().zip(want).filter(|(a, b)| a != b).count() + got.len().abs_diff(want.len());
                    if diff > 0 {
                        // a fixed offset? try shifting the whole decode under the chunk
                        let mut best = (usize::MAX, 0i64);
                        for sh in -3000i64..=3000 {
                            let q = p as i64 + sh;
                            if q < 0 || ((q as u64 + n) * 2) as usize > whole.data.len() {
                                continue;
                            }
                            let w = &whole.data[(q * 2) as usize..((q as u64 + n) * 2) as usize];
                            let d = got.iter().zip(w).filter(|(a, b)| (**a - **b).abs() > 1e-6).count();
                            if d < best.0 {
                                best = (d, sh);
                            }
                        }
                        line += &format!("\n    at {p}: {diff} of {} samples differ; best shift {} frames ({} still differ)", want.len(), best.1, best.0);
                        worst = worst.max(diff);
                    }
                }
                // more audio past where the whole decode ended?
                let extra = src.read_span(total, 200_000);
                line += &format!("\n    past the whole decode's end ({total}): {} more frames, {} samples not silent", extra.len() / 2, extra.iter().filter(|x| x.abs() > 1e-4).count());
                report.push_str(&line);
                report.push('\n');
                if worst > 0 {
                    bad.push(line);
                }
            }
        }
        let _ = std::fs::write(std::env::temp_dir().join("hv-stream-formats.txt"), &report);
        assert!(bad.is_empty(), "streamed frames differ from the whole decode:\n{report}");
    }

    #[test]
    fn a_kind_of_mp3_not_proven_is_not_streamed() {
        assert!(unproven_mp3(b"....Xing....", 44100).is_none());
        assert!(unproven_mp3(b"....", 48000).is_none());
        assert!(unproven_mp3(b"....VBRI....", 44100).is_some_and(|w| w.contains("VBRI")));
        assert!(unproven_mp3(b"....", 22050).is_some_and(|w| w.contains("low sample rate")));
        assert!(unproven_mp3(b"....", 24000).is_some());
    }

    /// A tiny MP3 made of silent frames: MPEG `ver` bits and rate index, with an optional extra block of bytes in the first
    /// frame (a VBRI tag), an ID3v2 tag in front or at the end. Never a song from the library.
    fn synth_mp3(name: &str, ver_bits: u8, rate_idx: u8, vbri: bool, id3_front: bool, id3_end: bool) -> PathBuf {
        let mut v: Vec<u8> = Vec::new();
        let id3 = |v: &mut Vec<u8>| {
            v.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x20");
            v.extend(std::iter::repeat(0u8).take(32));
        };
        if id3_front {
            id3(&mut v);
        }
        // 128 kbit/s MPEG 1 frames are 417 bytes; the size does not matter for the header checks
        for i in 0..60 {
            let start = v.len();
            v.extend_from_slice(&[0xFF, 0xE0 | (ver_bits << 3) | 0x02 | 0x01, 0x90 | (rate_idx << 2), 0x00]);
            v.extend(std::iter::repeat(0u8).take(413));
            if vbri && i == 0 {
                v[start + 36..start + 40].copy_from_slice(b"VBRI");
            }
        }
        if id3_end {
            id3(&mut v);
            v.extend_from_slice(b"3DI\x04\x00\x00\x00\x00\x00\x20");
        }
        let p = std::env::temp_dir().join(format!("hv-synth-{}-{name}.mp3", std::process::id()));
        std::fs::write(&p, v).unwrap();
        p
    }

    #[test]
    fn each_mp3_kind_not_proven_takes_the_whole_song_path_with_a_reason_and_the_proven_ones_stream() {
        let long = 3600.0;
        // a proven kind: MPEG 1, 44.1 kHz, tag in front: streamed
        let ok = synth_mp3("ok", 3, 0, false, true, false);
        assert_eq!(plan(&ok, long), LoadPlan::Streamed);
        // a VBRI header
        let vbri = synth_mp3("vbri", 3, 0, true, true, false);
        assert!(matches!(plan(&vbri, long), LoadPlan::Whole(Some(w)) if w.contains("VBRI")), "{:?}", plan(&vbri, long));
        // MPEG 2 at 22.05 kHz and MPEG 2.5 at 11.025 kHz
        let low = synth_mp3("mpeg2", 2, 0, false, true, false);
        assert!(matches!(plan(&low, long), LoadPlan::Whole(Some(w)) if w.contains("low sample rate")));
        let low25 = synth_mp3("mpeg25", 0, 0, false, true, false);
        assert!(matches!(plan(&low25, long), LoadPlan::Whole(Some(w)) if w.contains("low sample rate")));
        // an ID3v2 tag only at the end
        let tail = synth_mp3("tail", 3, 0, false, false, true);
        assert!(matches!(plan(&tail, long), LoadPlan::Whole(Some(w)) if w.contains("only at the end")), "{:?}", plan(&tail, long));
        // opening for streaming refuses them too, with the same words (the load path logs them)
        for p in [&vbri, &low, &tail] {
            let e = FileSource::open(p, Timeline::Traktor).err().expect("refused");
            assert!(e.starts_with("not proven for streaming:"), "{e}");
        }
        // a song of ten minutes or less keeps the whole-song path unchanged, whatever the kind
        for p in [&ok, &vbri, &low, &tail] {
            assert_eq!(plan(p, 600.0), LoadPlan::Whole(None));
            assert_eq!(plan(p, 120.0), LoadPlan::Whole(None));
        }
        // a kind of file never tried (an Ogg, an Opus): whole-song path, with the reason
        assert!(matches!(plan(Path::new("x.ogg"), long), LoadPlan::Whole(Some(_))));
        assert_eq!(plan(Path::new("x.flac"), long), LoadPlan::Streamed);
        for p in [ok, vbri, low, low25, tail] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn a_song_stems_may_be_made_for_loads_whole_when_stems_are_wanted() {
        assert!(keep_whole_for_stems(true, 700.0), "11 min, stems wanted: whole, stems as today");
        assert!(keep_whole_for_stems(true, 1200.0), "exactly 20 min");
        assert!(!keep_whole_for_stems(true, 1201.0), "over 20 min: no stems, so it streams");
        assert!(!keep_whole_for_stems(false, 700.0), "no stems wanted: it streams");
    }


    #[test]
    fn the_reader_drops_to_normal_priority_while_heavy_background_work_runs() {
        assert_eq!(reader_priority(false), 1);
        assert_eq!(reader_priority(true), 0);
    }

}
