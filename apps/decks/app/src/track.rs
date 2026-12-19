//! Loading music files, analysing them (tempo, beat grid, coloured waveform)
//! and making the built-in demo tracks.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Frames per waveform column.
pub const WAVE_HOP: usize = 256;
/// Frames per step of the onset envelope the tempo detection starts from.
const OH: usize = 512;
/// Tempo detection ranges the user can pick from (Preferences > Analyze Options).
/// The original's default is an automatic AI mode (Browser.BPMRange.Mode = 9); the person asked
/// for simple presets instead. Each range spans one octave (max = 2 x min), so every song gets
/// exactly one answer: a song outside the range is reported at half or double speed.
pub const BPM_PRESETS: [(&str, f64, f64); 5] = [
    ("Standard  85-170", 85.0, 170.0),
    ("70-140", 70.0, 140.0),
    ("Slow & chill  60-120", 60.0, 120.0),
    ("Pop & dance  88-176", 88.0, 176.0),
    ("Up-tempo  100-200", 100.0, 200.0),
];
static BPM_PRESET: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// rc.40 (the user's "Build Automatic"): Traktor's default BPM Range, Automatic (manual
/// 7549-7556: "uses artificial intelligence techniques ... Drum and Bass tracks will have tempos in
/// the 170BPM range instead of 85BPM"). Harvesta's own method, not Traktor's: the beat is
/// found in `AUTO_BASE` as with Standard, then its octave is chosen among half, the same and
/// double tempo within `AUTO_RANGE`: each scored by the tempo comb and weighed by a soft
/// preference for tempos near `AUTO_CENTRE` (a log-normal of width `AUTO_WIDTH` octaves). Where
/// half and double are as likely the one nearer 125 BPM wins (174 over 87, 90 over 180); strong
/// evidence for another octave wins too. Checked on the user's Traktor 3.11.1 collection, which
/// was analysed with Automatic: 207 of 216 tracks at Traktor's tempo, the same as Standard 85-170
/// and the same tracks (a soft preference over all tempos reached 208 but turned a 174 BPM click
/// track into 116); reference/parity/bpm-automatic.md.
pub const BPM_AUTOMATIC: usize = BPM_PRESETS.len() + 1;
pub const AUTO_RANGE: (f64, f64) = (55.0, 240.0);
/// Where Automatic first looks for the beat (Standard's range), before choosing its octave.
const AUTO_BASE: (f64, f64) = (85.0, 170.0);
const AUTO_CENTRE: f64 = 125.0;
const AUTO_WIDTH: f64 = 0.45;

/// The Automatic preference for tempo `bpm` (1 at the centre).
pub fn auto_weight(bpm: f64) -> f64 {
    let o = (bpm / AUTO_CENTRE).log2() / AUTO_WIDTH;
    (-0.5 * o * o).exp()
}

/// The search runs with the Automatic preference (Preferences > Analyze Options > BPM Range
/// Automatic, and no Analyze dialog range on this thread).
pub fn bpm_automatic() -> bool {
    AUTO_HERE.with(|c| c.get()) || (RANGE_OVERRIDE.with(|c| c.get()).is_none() && bpm_preset() == BPM_AUTOMATIC)
}

thread_local! {
    /// Automatic for the analysis running on this thread (tests and measurements; the setting
    /// itself is for the whole program).
    static AUTO_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Run `f` with BPM Range Automatic on this thread.
#[cfg(test)]
pub fn with_automatic<R>(f: impl FnOnce() -> R) -> R {
    AUTO_HERE.with(|c| c.set(true));
    let r = with_bpm_range(Some(AUTO_BASE), f);
    AUTO_HERE.with(|c| c.set(false));
    r
}

/// Choose the tempo detection range for songs analysed from now on.
/// Index BPM_PRESETS.len() means the custom Min / Max range, BPM_AUTOMATIC Automatic
/// (Preferences > Analyze Options).
pub fn set_bpm_preset(i: usize) {
    BPM_PRESET.store(i.min(BPM_AUTOMATIC), std::sync::atomic::Ordering::Relaxed);
}
pub fn bpm_preset() -> usize {
    BPM_PRESET.load(std::sync::atomic::Ordering::Relaxed)
}
/// HV-045: the name the 70-140 preset had before, as written and as it was stored mis-encoded.
const LEGACY_PRESET_NAMES: [&str; 2] = ["Bakery & caf\u{e9}  70-140", "Bakery & caf\u{c3}\u{a9}  70-140"];
/// The preset a saved `bpm_range` value means: its index (what the settings file holds), or a
/// preset's name, new or old; anything else is the first preset.
pub fn bpm_preset_from(v: &str) -> usize {
    let v = v.trim();
    if let Ok(i) = v.parse::<usize>() {
        return i.min(BPM_AUTOMATIC);
    }
    if v.eq_ignore_ascii_case("Automatic") {
        return BPM_AUTOMATIC;
    }
    if let Some(i) = BPM_PRESETS.iter().position(|p| p.0.trim() == v) {
        return i;
    }
    if LEGACY_PRESET_NAMES.contains(&v) {
        return 1;
    }
    0
}
/// Custom BPM range (min, max) stored as f32 bits.
static BPM_CUSTOM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(((85.0f32.to_bits() as u64) << 32) | 170.0f32.to_bits() as u64);
pub fn set_bpm_custom(min: f64, max: f64) {
    let (lo, hi) = (min.clamp(40.0, 250.0), max.clamp(41.0, 300.0));
    let (lo, hi) = if hi <= lo { (lo, lo + 1.0) } else { (lo, hi) };
    BPM_CUSTOM.store(((lo as f32).to_bits() as u64) << 32 | (hi as f32).to_bits() as u64, std::sync::atomic::Ordering::Relaxed);
}
pub fn bpm_custom() -> (f64, f64) {
    let v = BPM_CUSTOM.load(std::sync::atomic::Ordering::Relaxed);
    (f32::from_bits((v >> 32) as u32) as f64, f32::from_bits(v as u32) as f64)
}
thread_local! {
    /// Range for the analysis running on this thread (Analyze dialog > Special > BPM).
    static RANGE_OVERRIDE: std::cell::Cell<Option<(f64, f64)>> = const { std::cell::Cell::new(None) };
}
/// Run `f` with another tempo range on this thread.
pub fn with_bpm_range<R>(range: Option<(f64, f64)>, f: impl FnOnce() -> R) -> R {
    RANGE_OVERRIDE.with(|c| c.set(range));
    let r = f();
    RANGE_OVERRIDE.with(|c| c.set(None));
    r
}
pub fn bpm_range() -> (f64, f64) {
    if let Some(r) = RANGE_OVERRIDE.with(|c| c.get()) {
        return r;
    }
    match BPM_PRESETS.get(bpm_preset()) {
        Some(p) => (p.1, p.2),
        None if bpm_preset() == BPM_AUTOMATIC => AUTO_BASE,
        None => bpm_custom(),
    }
}

/// The range a saved analysis is stored with: Automatic is told apart from a custom range of
/// the same span (its maximum is stored negative).
fn saved_range() -> (f64, f64) {
    let r = bpm_range();
    if bpm_automatic() { (r.0, -r.1) } else { r }
}

pub struct Track {
    pub title: String,
    pub artist: String,
    /// Sample rate of the decoded audio.
    pub sr: u32,
    /// Interleaved stereo samples.
    pub data: Vec<f32>,
    pub frames: usize,
    pub bpm: f64,
    /// Position of the first beat-grid line, in frames.
    pub grid_offset: f64,
    /// Tempo and first beat as detected by the analysis (Reset BPM / Reset GRID go back to these).
    pub auto_bpm: f64,
    pub auto_grid: f64,
    /// Per WAVE_HOP frames: mean envelope of the low, mid and high band (HV-077), highest sample, lowest sample, RMS.
    pub wave: Vec<[f32; 6]>,
    /// Musical key, 0..11 = C..B major, 12..23 = C..B minor (the original's key order).
    pub key: Option<u8>,
    /// HV-144(b): a song longer than 10 minutes is read from its file through this (a window of it in memory); `data` is
    /// then empty and `frames` is its length. None: the whole song is in `data`, as always.
    pub stream: Option<std::sync::Arc<crate::stream::StreamBuf>>,
}

impl Track {
    /// Bytes of samples this track holds in memory: the whole song, or the window a streamed song keeps (HV-144(b)).
    pub fn sample_bytes(&self) -> u64 {
        match &self.stream {
            Some(sb) => sb.resident_bytes().max(sb.peak_resident_bytes() / 2),
            None => self.data.capacity() as u64 * 4,
        }
    }

    /// HV-166: the first frame where the song is really audible: a 10 ms window whose peak is above -40 dBFS, twice
    /// in a row (a click or a dither floor alone does not count). None for a silent song.
    pub fn first_sound_frame(&self) -> Option<usize> {
        let win = ((self.sr as usize) / 100).max(1);
        let mut run = 0;
        let mut start = 0;
        let mut f = 0;
        // HV-144(b): a streamed song has no whole buffer: the first sound is looked for in its first chunk, the one part always in
        // memory (a song that is silent for longer than that is placed as a silent one)
        let limit = if self.stream.is_some() { self.frames.min(crate::stream::CHUNK_FRAMES as usize) } else { self.frames };
        while f < limit {
            let end = (f + win).min(limit);
            let peak = if self.stream.is_some() {
                (f..end).fold(0.0f32, |m, i| {
                    let (l, r) = self.frame(i);
                    m.max(l.abs()).max(r.abs())
                })
            } else {
                self.data[f * 2..end * 2].iter().fold(0.0f32, |m, v| m.max(v.abs()))
            };
            if peak >= 0.01 {
                if run == 0 {
                    start = f;
                }
                run += 1;
                if run >= 2 {
                    return Some(start);
                }
            } else {
                run = 0;
            }
            f = end;
        }
        None
    }
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / self.sr as f64
    }
    /// Length of one beat in frames.
    pub fn beat_frames(&self) -> f64 {
        60.0 * self.sr as f64 / self.bpm.max(1.0)
    }
    #[inline]
    pub fn frame(&self, i: usize) -> (f32, f32) {
        if let Some(s) = &self.stream {
            return s.frame(i as u64);
        }
        if i < self.frames {
            (self.data[i * 2], self.data[i * 2 + 1])
        } else {
            (0.0, 0.0)
        }
    }
}

/// HV-085: the length in seconds from the file's header (nothing is decoded; the file is only
/// read). None when the header does not say.
pub fn probe_seconds(path: &Path) -> Option<f64> {
    let format = open(path).ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let n = track.num_frames?;
    let sr = track.codec_params.as_ref().and_then(|c| c.audio()).and_then(|a| a.sample_rate)?;
    (sr > 0).then(|| n as f64 / sr as f64)
}

pub(crate) fn open(path: &Path) -> Result<Box<dyn symphonia::core::formats::FormatReader>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| e.to_string())
}

/// Where sample 0 of a decoded MP3 lies. Positions saved by Traktor (grid markers, cues, loops)
/// count from Traktor's own start of the file, which is not where a gapless decoder starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)] // Gapless and Raw are what the measurements compare Traktor with (grid_verify.rs)
pub enum Timeline {
    /// Cut the encoder delay and padding the file's tag reports (what the decoder does by default).
    Gapless,
    /// The decoder's output as it comes: the encoder and decoder delay (1105 samples for LAME) stay in.
    Raw,
    /// Traktor's: `Raw`, with the file's Xing/Info tag frame in front as one frame of silence, as a
    /// decoder that does not know the tag frame plays it (1152 samples at 44.1 kHz). Only MP3s
    /// that carry such a tag differ from `Raw`; every other format is decoded gapless as before.
    /// Measured against the user's Traktor collection in reference/parity/grid-sync-verify.md.
    Traktor,
}

/// A decoded file: interleaved stereo samples and what the container said about its start.
#[allow(dead_code)] // delay and padding are read by the measurements
pub struct Decoded {
    pub sr: u32,
    pub data: Vec<f32>,
    /// Encoder delay and padding the container reports (MP3: LAME tag, plus the decoder's 529).
    pub delay: Option<u32>,
    pub padding: Option<u32>,
    /// Frames of silence put in front of the decode (`Timeline::Traktor`, MP3 with a tag frame).
    pub lead: usize,
}

/// Load a song onto a deck (or the preview player): decode the whole file into memory and
/// analyse it, then log how long that took (health event `track_load`). Meant for the loading
/// thread; the audio thread never calls it.
pub fn load_file(path: &Path, title: String, artist: String) -> Result<Track, String> {
    load_logged(&analysis_dir(), path, title, artist)
}

/// `load_file`, always the whole song in memory (the preview player, which has no playhead the stream could follow).
pub fn load_file_whole(path: &Path, title: String, artist: String) -> Result<Track, String> {
    let label = load_label(path, &title, &artist);
    let (t, took) = load_file_opts(&analysis_dir(), path, title, artist, false)?;
    crate::health::event("track_load", &took.describe(&label));
    Ok(t)
}

/// `load_file` with the saved analyses in `dir`.
fn load_logged(dir: &Path, path: &Path, title: String, artist: String) -> Result<Track, String> {
    let label = load_label(path, &title, &artist);
    let (t, took) = load_file_in(dir, path, title, artist)?;
    crate::health::event("track_load", &took.describe(&label));
    Ok(t)
}

/// `load_file` for the background analysis (Analyze dialog), which loads thousands of songs and
/// must not fill the health log with one line each.
pub fn load_file_quiet(path: &Path, title: String, artist: String) -> Result<Track, String> {
    // always the whole song: the Analyze dialog and the stems make their work from the samples (HV-144(b): only a deck load streams)
    load_file_opts(&analysis_dir(), path, title, artist, false).map(|(t, _)| t)
}

/// "Artist - Title" for the log; the file name when the entry has neither.
fn load_label(path: &Path, title: &str, artist: &str) -> String {
    match (artist.trim(), title.trim()) {
        ("", "") => path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        ("", t) => t.to_string(),
        (a, "") => a.to_string(),
        (a, t) => format!("{a} - {t}"),
    }
}

/// Where a load spent its time.
#[derive(Clone, Copy, Debug)]
pub struct LoadTook {
    pub decode: Duration,
    /// Waveform, and tempo / grid / key unless they were reused.
    pub analysis: Duration,
    /// The tempo, grid and key of an earlier analysis were taken over (see `ANALYSIS_VERSION`).
    pub reused: bool,
}

impl LoadTook {
    /// "Artist - Title: 412 ms (decode 250 ms, analysis 162 ms), stored analysis reused".
    pub fn describe(&self, label: &str) -> String {
        format!(
            "{label}: {} ms (decode {} ms, analysis {} ms), {}",
            (self.decode + self.analysis).as_millis(),
            self.decode.as_millis(),
            self.analysis.as_millis(),
            if self.reused { "stored analysis reused" } else { "analysed in full" }
        )
    }
}

/// Decode a whole file into memory and analyse it. When the file is the one an earlier load
/// analysed (same size and modified time, same tempo range, same analysis version) the tempo, grid
/// and key found then are reused; the waveform is built from the decoded audio every time. After
/// an analysis in full they are saved in `dir` for the next load.
///
/// What the user changes on a song (edited beat grid, BPM lock, typed BPM) is applied on top of
/// the loaded track by the collection (`prepare_loaded`), not here, so it wins in both cases; and
/// `auto_bpm` / `auto_grid` (Reset BPM / Reset GRID) stay what the detection found.
pub fn load_file_in(dir: &Path, path: &Path, title: String, artist: String) -> Result<(Track, LoadTook), String> {
    load_file_opts(dir, path, title, artist, true)
}

fn load_file_opts(dir: &Path, path: &Path, title: String, artist: String, allow_stream: bool) -> Result<(Track, LoadTook), String> {
    // the stamp is taken before the file is read: a file that changes while it is decoded
    // then does not match what is saved for it
    let stamp = FileStamp::of(path);
    // HV-144(b): over 10 minutes (a kind the reader has been proven on) the song is streamed; the rest is as it was
    if let Some(secs) = probe_seconds(path).filter(|_| allow_stream) {
        match crate::stream::plan(path, secs) {
            crate::stream::LoadPlan::Streamed => match load_streamed(dir, path, title.clone(), artist.clone(), stamp) {
                Ok(r) => return Ok(r),
                Err(e) => crate::health::event("stream_fallback", &format!("{}: {e}", path.display())),
            },
            crate::stream::LoadPlan::Whole(Some(why)) => crate::health::event("stream_fallback", &format!("{}: {why}", path.display())),
            crate::stream::LoadPlan::Whole(None) => {}
        }
    }
    let t0 = Instant::now();
    let d = decode_file(path, Timeline::Traktor)?;
    let decode = t0.elapsed();
    let t1 = Instant::now();
    let want = Saved { stamp, sr: d.sr, frames: d.data.len() / 2, range: saved_range(), version: ANALYSIS_VERSION };
    let known = stamp.and_then(|_| read_saved(dir, path, &want));
    let reused = known.is_some();
    // the waveform of the saved analysis: a load with both does no analysis work at all
    let wave = known.and_then(|_| read_wave(dir, path, &want));
    let had_wave = wave.is_some();
    let t = analyse_with_wave(title, artist, d.sr, d.data, known, wave);
    if !reused && stamp.is_some() {
        write_saved(dir, path, &want, &Detected { bpm: t.auto_bpm, grid_offset: t.auto_grid, key: t.key });
    }
    if !had_wave && stamp.is_some() {
        // once per track: the next load reads it
        write_wave(dir, path, &want, &t.wave);
    }
    Ok((t, LoadTook { decode, analysis: t1.elapsed(), reused }))
}

/// HV-144(b): a song over 10 minutes, read through a `StreamBuf` instead of decoded whole. The waveform is built by a
/// pass over the file in spans (the same columns the whole-song pass makes) unless a saved one is there; the tempo,
/// grid and key are found on a few minutes from the middle of the song (the search needs a whole buffer, and a long
/// mix is not one tempo anyway) unless saved; the grid is carried back to the start of the song at that tempo.
fn load_streamed(dir: &Path, path: &Path, title: String, artist: String, stamp: Option<FileStamp>) -> Result<(Track, LoadTook), String> {
    use crate::stream::{ChunkSource, FileSource, StreamBuf};
    let t0 = Instant::now();
    let src = FileSource::open(path, Timeline::Traktor)?;
    let (sr, frames) = (src.sr(), src.frames() as usize);
    let decode = t0.elapsed();
    let t1 = Instant::now();
    let want = Saved { stamp, sr, frames, range: saved_range(), version: ANALYSIS_VERSION };
    let known = stamp.and_then(|_| read_saved(dir, path, &want));
    let reused = known.is_some();
    let cached = known.and_then(|_| read_wave(dir, path, &want));
    let had_wave = cached.is_some();
    // no saved waveform: the song loads at once with a blank one; the background analysis makes it and `upgraded_streamed` puts it in
    let wave = match cached {
        Some(w) => w,
        None => vec![[0.0; 6]; frames / WAVE_HOP + 1],
    };
    let d = match known {
        Some(d) => d,
        // held: tempo/grid/key for a streamed song wait for V1+ REQ's choice (excerpt, background whole decode or streaming detect);
        // until then a neutral 120 BPM grid, not saved
        None => Detected { bpm: 120.0, grid_offset: 0.0, key: None },
    };
    let _ = had_wave;
    let sb = StreamBuf::start(src);
    // the start of the song is in memory before the deck gets it (the reader reads the first chunks first)
    let wait = Instant::now();
    while !sb.ready(0) && wait.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let t = Track { title, artist, sr, data: Vec::new(), frames, bpm: d.bpm, grid_offset: d.grid_offset, auto_bpm: d.bpm, auto_grid: d.grid_offset, stream: Some(std::sync::Arc::new(sb)), wave, key: d.key };
    Ok((t, LoadTook { decode, analysis: t1.elapsed(), reused }))
}

/// A streamed song's `Track` again, with the saved analysis's waveform and key (the background analysis made them): the same
/// stream, title and grid. None when there is nothing saved for the file now.
pub fn upgraded_streamed(t: &Track, path: &Path) -> Option<Track> {
    let dir = analysis_dir();
    let stamp = FileStamp::of(path);
    stamp?;
    let want = Saved { stamp, sr: t.sr, frames: t.frames, range: saved_range(), version: ANALYSIS_VERSION };
    let known = read_saved(&dir, path, &want)?;
    let wave = read_wave(&dir, path, &want)?;
    Some(Track { title: t.title.clone(), artist: t.artist.clone(), sr: t.sr, data: Vec::new(), frames: t.frames, bpm: t.bpm, grid_offset: t.grid_offset, auto_bpm: known.bpm, auto_grid: known.grid_offset, stream: t.stream.clone(), wave, key: known.key })
}

/// Does the file have a saved analysis of this version and its waveform (a streamed song then loads complete).
pub fn has_saved_analysis_and_wave(p: &Path) -> bool {
    saved_analysis_version(p) == Some(ANALYSIS_VERSION) && has_saved_wave(p)
}

/// The waveform columns of a whole file read in spans of a chunk: each span is made from a second before it (the followers
/// settle in), as `waveform_and_envelope` does for its threads, so the columns are the whole-song pass's.
pub(crate) fn streamed_wave(src: &mut crate::stream::FileSource, sr: u32, frames: usize) -> Vec<[f32; 6]> {
    let unit = 2 * WAVE_HOP.max(OH);
    let warm = (sr as usize).div_ceil(unit) * unit;
    let span = crate::stream::CHUNK_FRAMES as usize; // a multiple of the unit
    let cols = frames / WAVE_HOP + 1;
    let mut wave: Vec<[f32; 6]> = Vec::with_capacity(cols);
    let mut start = 0usize;
    while start < frames {
        let end = (start + span).min(frames);
        let last = end == frames;
        let from = start.saturating_sub(warm);
        // not the last span: one unit more, so that the part does not close the song's final column
        let upto = if last { end } else { end + unit };
        let buf = src.read_span(from as u64, (upto - from) as u64);
        let have = buf.len() / 2;
        let w = start - from;
        let to = if last { have } else { w + (end - start) };
        if have <= w || to > have {
            break;
        }
        wave.extend(wave_part(&buf, sr, w, to, w).0);
        start = end;
    }
    wave.resize(cols, [0.0; 6]);
    wave
}

/// Seconds of the song the tempo, grid and key are found on.
const STREAM_DETECT_SECS: usize = 180;

/// Tempo, grid and key of a long song, found on `STREAM_DETECT_SECS` from its middle.
#[allow(dead_code)] // held, see load_streamed
pub(crate) fn streamed_detect(src: &mut crate::stream::FileSource, sr: u32, frames: usize) -> Detected {
    let unit = 2 * WAVE_HOP.max(OH);
    let len = (STREAM_DETECT_SECS * sr as usize).min(frames);
    let start = (frames / 2).saturating_sub(len / 2) / unit * unit;
    let data = src.read_span(start as u64, len as u64);
    if data.len() < 2 * 4 * sr as usize {
        return Detected { bpm: 120.0, grid_offset: 0.0, key: None };
    }
    ANALYSES.with(|c| c.set(c.get() + 1));
    let (_, env) = waveform_and_envelope(&data, sr);
    let d = detect(&data, sr, &env);
    let period = 60.0 / d.bpm * sr as f64;
    Detected { grid_offset: (d.grid_offset + start as f64).rem_euclid(period), ..d }
}

// ---------------------------------------------------------------- saved analysis

/// Raise this when `analyse` / `detect` / autogrid.rs find other tempos, grids or keys than
/// before, so that what earlier versions saved is not reused.
const ANALYSIS_VERSION: u32 = 3;

// How many times a full waveform and tempo analysis ran (tests: a load with a stored analysis adds none).
thread_local! {
    pub static ANALYSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// HV-183: the slow tempo and the snare ratio when this thread's last tempo search doubled it (taken by
    /// `analyse_with_wave`, which logs it with the song's name).
    static DOUBLED: std::cell::Cell<Option<(f64, f64)>> = const { std::cell::Cell::new(None) };
}

/// Raise this when the waveform's formulas change (HV-077): the saved waveforms are then made again, once per
/// track, at its next load (the tempo, grid and key are not touched).
const WAVE_VERSION: u32 = 1;

fn wave_file(dir: &Path, path: &Path) -> PathBuf {
    dir.join(format!("{}.wave", crate::library::hash_str(&path.to_string_lossy())))
}

/// The waveform saved with an analysis: `HVWV`, the wave version, the stamp (size, seconds, nanos), the rate and
/// frames, the column count, then 6 f32 per column.
fn wave_header(w: &Saved) -> Option<Vec<u8>> {
    let s = w.stamp?;
    let mut h = b"HVWV".to_vec();
    for v in [WAVE_VERSION as u64, s.size, s.secs, s.nanos as u64, w.sr as u64, w.frames as u64] {
        h.extend(v.to_le_bytes());
    }
    Some(h)
}

fn read_wave(dir: &Path, path: &Path, want: &Saved) -> Option<Vec<[f32; 6]>> {
    let h = wave_header(want)?;
    let b = std::fs::read(wave_file(dir, path)).ok()?;
    if b.len() < h.len() + 8 || b[..h.len()] != h[..] {
        return None;
    }
    let n = u64::from_le_bytes(b[h.len()..h.len() + 8].try_into().ok()?) as usize;
    let body = &b[h.len() + 8..];
    if body.len() != n * 24 || n != want.frames / WAVE_HOP + 1 {
        return None;
    }
    let v: Vec<[f32; 6]> = body.chunks_exact(24).map(|c| std::array::from_fn(|i| f32::from_le_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]]))).collect();
    v.iter().all(|c| c.iter().all(|x| x.is_finite())).then_some(v)
}

fn write_wave(dir: &Path, path: &Path, want: &Saved, wave: &[[f32; 6]]) {
    let Some(mut b) = wave_header(want) else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    b.extend((wave.len() as u64).to_le_bytes());
    for c in wave {
        for x in c {
            b.extend(x.to_le_bytes());
        }
    }
    let f = wave_file(dir, path);
    let tmp = f.with_extension(format!("wtmp{}", std::process::id()));
    if std::fs::write(&tmp, b).is_ok() && std::fs::rename(&tmp, &f).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The analysis version a saved file carries (None for a file that is not one).
fn saved_version(text: &str) -> Option<u32> {
    text.lines().find_map(|l| l.strip_prefix("version=")).and_then(|v| v.parse().ok())
}

/// The analysis version this build makes.
pub const CURRENT_ANALYSIS_VERSION: u32 = ANALYSIS_VERSION;

/// How many saved analyses were made by an older analyser (HV-012). They are used as they are; a user who
/// wants the newer analyser re-analyses on request.
pub fn older_analysis_count() -> usize {
    older_in(&analysis_dir())
}

fn older_in(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "analysis"))
                .filter(|e| std::fs::read_to_string(e.path()).ok().and_then(|t| saved_version(&t)).is_some_and(|v| v < ANALYSIS_VERSION))
                .count()
        })
        .unwrap_or(0)
}

/// Progress of `start_reanalyse_older`.
#[derive(Default)]
pub struct ReanalyseProgress {
    pub total: std::sync::atomic::AtomicUsize,
    pub done: std::sync::atomic::AtomicUsize,
    pub running: std::sync::atomic::AtomicBool,
    /// Set to stop it after the file it is on.
    pub cancel: std::sync::atomic::AtomicBool,
}

/// Re-analyse, in the background and only when asked, the songs whose saved analysis is older. Each finished
/// song is saved with the new version and its waveform, and sent as (file, what was found) for the caller to put in
/// the collection. Songs that are gone or cannot be read are skipped.
pub fn start_reanalyse_older(progress: std::sync::Arc<ReanalyseProgress>) -> std::sync::mpsc::Receiver<(PathBuf, Detected, u32)> {
    use std::sync::atomic::Ordering::Relaxed;
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = analysis_dir();
    let mut todo: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "analysis")) {
            let Ok(t) = std::fs::read_to_string(e.path()) else { continue };
            if saved_version(&t).is_some_and(|v| v < ANALYSIS_VERSION) {
                if let Some(p) = t.lines().find_map(|l| l.strip_prefix("path=")) {
                    todo.push(PathBuf::from(p));
                }
            }
        }
    }
    progress.total.store(todo.len(), Relaxed);
    progress.done.store(0, Relaxed);
    progress.running.store(true, Relaxed);
    std::thread::spawn(move || {
        below_normal_priority();
        for p in todo {
            if progress.cancel.load(Relaxed) {
                break;
            }
            if let Some((found, d_sr)) = reanalyse_file(&p) {
                let _ = tx.send((p, found, d_sr));
            }
            progress.done.fetch_add(1, Relaxed);
        }
        progress.running.store(false, Relaxed);
    });
    rx
}

/// Re-analyse ONE file now (blocking) and save it, with its waveform, at the current version; no other
/// track's saved analysis is touched. None when the file is gone or cannot be read. (`--script`
/// "analyse <path>", and each file of `start_reanalyse_older`.)
pub fn reanalyse_file(p: &Path) -> Option<(Detected, u32)> {
    reanalyse_file_with_gain(p).map(|(d, sr, _)| (d, sr))
}

/// `reanalyse_file`, and the auto gain (dB) of the whole decode too (a streamed song has no buffer to measure it on, so the
/// background analysis of a streamed song brings it).
pub fn reanalyse_file_with_gain(p: &Path) -> Option<(Detected, u32, f32)> {
    let dir = analysis_dir();
    let stamp = FileStamp::of(p);
    stamp?;
    let d = decode_file(p, Timeline::Traktor).ok()?;
    let d_sr = d.sr;
    let gain = crate::library::traktor_loudness(&d.data, d.sr).map_or(0.0, |l| crate::library::gain_for_loudness(l).clamp(-24.0, 24.0));
    let want = Saved { stamp, sr: d.sr, frames: d.data.len() / 2, range: saved_range(), version: ANALYSIS_VERSION };
    let t = analyse_with_wave(String::new(), String::new(), d.sr, d.data, None, None);
    let found = Detected { bpm: t.auto_bpm, grid_offset: t.auto_grid, key: t.key };
    write_saved(&dir, p, &want, &found);
    write_wave(&dir, p, &want, &t.wave);
    Some((found, d_sr, gain))
}

/// The version a file's saved analysis has, None when it has none (tests, `--script`).
pub fn saved_analysis_version(p: &Path) -> Option<u32> {
    std::fs::read_to_string(saved_file(&analysis_dir(), p)).ok().and_then(|t| saved_version(&t))
}

/// Does the file have its saved waveform (tests).
pub fn has_saved_wave(p: &Path) -> bool {
    wave_file(&analysis_dir(), p).is_file()
}

/// Build, in the background and only when asked, the saved waveforms of `paths` that have a saved analysis but no
/// waveform yet (the first load of such a song would have to make it; this is how a collection is made ready
/// before a set). One song at a time; `progress` counts them; set `cancel` to stop.
pub fn start_prepare_waves(paths: Vec<PathBuf>, progress: std::sync::Arc<ReanalyseProgress>) {
    use std::sync::atomic::Ordering::Relaxed;
    let dir = analysis_dir();
    let todo: Vec<PathBuf> = paths
        .into_iter()
        .filter(|p| saved_file(&dir, p).is_file() && !wave_file(&dir, p).is_file())
        .collect();
    progress.total.store(todo.len(), Relaxed);
    progress.done.store(0, Relaxed);
    progress.running.store(true, Relaxed);
    std::thread::spawn(move || {
        below_normal_priority();
        for p in todo {
            if progress.cancel.load(Relaxed) {
                break;
            }
            let stamp = FileStamp::of(&p);
            if let (Some(_), Ok(d)) = (stamp, decode_file(&p, Timeline::Traktor)) {
                let want = Saved { stamp, sr: d.sr, frames: d.data.len() / 2, range: saved_range(), version: ANALYSIS_VERSION };
                // only a song whose saved analysis is for this very file and decode
                if std::fs::read_to_string(saved_file(&dir, &p)).ok().and_then(|t| parse_saved(&t, &p, &want)).is_some() {
                    let (wave, _) = waveform_and_envelope(&d.data, d.sr);
                    write_wave(&dir, &p, &want, &wave);
                }
            }
            progress.done.fetch_add(1, Relaxed);
        }
        progress.running.store(false, Relaxed);
    });
}

/// Where the saved analyses live: `Analysis` in the app's data folder, next to the `Stripes`.
fn analysis_dir() -> PathBuf {
    crate::library::data_dir().join("Analysis")
}

/// Size and modified time of a file: what says it is still the file that was analysed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    size: u64,
    secs: u64,
    nanos: u32,
}

impl FileStamp {
    fn of(path: &Path) -> Option<FileStamp> {
        let m = std::fs::metadata(path).ok()?;
        let since = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(FileStamp { size: m.len(), secs: since.as_secs(), nanos: since.subsec_nanos() })
    }
}

/// What a saved analysis must match to be used: the file, the audio decoded from it and the
/// settings the analysis depends on.
struct Saved {
    stamp: Option<FileStamp>,
    sr: u32,
    frames: usize,
    /// Tempo range the analysis ran with (Preferences > Analyze Options).
    range: (f64, f64),
    version: u32,
}

fn saved_file(dir: &Path, path: &Path) -> PathBuf {
    dir.join(format!("{}.analysis", crate::library::hash_str(&path.to_string_lossy())))
}

/// The text of a saved analysis: one `name=value` per line; decimals as their exact bits.
fn saved_text(path: &Path, w: &Saved, d: &Detected) -> Option<String> {
    let s = w.stamp?;
    Some(format!(
        "#DECKS-ANALYSIS 1\npath={}\nversion={}\nsize={}\nmtime={}.{}\nrate={}\nframes={}\nrange={:016x},{:016x}\nbpm={:016x}\ngrid={:016x}\nkey={}\n#END\n",
        path.to_string_lossy().replace(['\n', '\r'], " "),
        w.version,
        s.size,
        s.secs,
        s.nanos,
        w.sr,
        w.frames,
        w.range.0.to_bits(),
        w.range.1.to_bits(),
        d.bpm.to_bits(),
        d.grid_offset.to_bits(),
        d.key.map(|k| k.to_string()).unwrap_or_default()
    ))
}

/// The analysis saved for `path` when it was made for exactly what `want` says.
fn parse_saved(text: &str, path: &Path, want: &Saved) -> Option<Detected> {
    let mut lines = text.lines();
    // the last line says the file was written to its end
    let first = lines.next()?;
    if (first != "#DECKS-ANALYSIS 1" && first != "#HARVESTA-ANALYSIS 1") || text.lines().last() != Some("#END") {
        return None;
    }
    let v: std::collections::HashMap<&str, &str> = lines.filter_map(|l| l.split_once('=')).collect();
    let bits = |k: &str| u64::from_str_radix(v.get(k)?, 16).ok().map(f64::from_bits);
    let (secs, nanos) = v.get("mtime")?.split_once('.')?;
    let s = want.stamp?;
    let (lo, hi) = v.get("range")?.split_once(',')?;
    let same = *v.get("path")? == path.to_string_lossy().replace(['\n', '\r'], " ")
        // an older analysis is used as it is (never redone on a load: HV-012); a newer one is not ours
        && v.get("version")?.parse::<u32>().ok()? <= want.version
        && v.get("size")?.parse::<u64>().ok()? == s.size
        && secs.parse::<u64>().ok()? == s.secs
        && nanos.parse::<u32>().ok()? == s.nanos
        && v.get("rate")?.parse::<u32>().ok()? == want.sr
        && v.get("frames")?.parse::<usize>().ok()? == want.frames
        && f64::from_bits(u64::from_str_radix(lo, 16).ok()?) == want.range.0
        && f64::from_bits(u64::from_str_radix(hi, 16).ok()?) == want.range.1;
    if !same {
        return None;
    }
    let (bpm, grid_offset) = (bits("bpm")?, bits("grid")?);
    let key = match *v.get("key")? {
        "" => None,
        k => Some(k.parse::<u8>().ok().filter(|&k| k < 24)?),
    };
    // a hand-edited or damaged file must not hand out a tempo or grid that cannot be one
    if !bpm.is_finite() || bpm <= 0.0 || !grid_offset.is_finite() {
        return None;
    }
    Some(Detected { bpm, grid_offset, key })
}

fn read_saved(dir: &Path, path: &Path, want: &Saved) -> Option<Detected> {
    parse_saved(&std::fs::read_to_string(saved_file(dir, path)).ok()?, path, want)
}

/// Save an analysis (to a temporary file first, so that a load running at the same time never
/// reads half a file). Failing to save only means the next load analyses again.
fn write_saved(dir: &Path, path: &Path, want: &Saved, d: &Detected) {
    let Some(text) = saved_text(path, want, d) else { return };
    let f = saved_file(dir, path);
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let tmp = f.with_extension(format!("tmp{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &f).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Samples in the MPEG frame of an MP3 whose first frame is a Xing / Info / VBRI tag instead of
/// music (the frame decoders skip, and Traktor does not); None when the file has no such frame.
pub fn mp3_tag_frame(path: &Path) -> Option<usize> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = File::open(path).ok()?;
    let mut h = [0u8; 10];
    f.read_exact(&mut h).ok()?;
    let mut start = 0u64;
    if &h[..3] == b"ID3" {
        let size = ((h[6] & 0x7f) as u64) << 21 | ((h[7] & 0x7f) as u64) << 14 | ((h[8] & 0x7f) as u64) << 7 | (h[9] & 0x7f) as u64;
        start = 10 + size + if h[5] & 0x10 != 0 { 10 } else { 0 };
    }
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0u8; 4096];
    let n = f.read(&mut buf).ok()?;
    mp3_tag_frame_in(&buf[..n])
}

/// `mp3_tag_frame` on the bytes that follow the ID3v2 tag.
pub fn mp3_tag_frame_in(buf: &[u8]) -> Option<usize> {
    for i in 0..buf.len().saturating_sub(4) {
        let b = &buf[i..];
        if b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
            continue;
        }
        let (ver, layer) = ((b[1] >> 3) & 3, (b[1] >> 1) & 3);
        // MPEG 1 / 2 / 2.5, Layer III, a real bitrate and sample rate
        if ver == 1 || layer != 1 || b[2] >> 4 == 15 || b[2] >> 4 == 0 || (b[2] >> 2) & 3 == 3 {
            continue;
        }
        let mono = b[3] >> 6 == 3;
        let side = match (ver == 3, mono) {
            (true, false) => 32,
            (true, true) => 17,
            (false, false) => 17,
            (false, true) => 9,
        };
        let samples = if ver == 3 { 1152 } else { 576 };
        let at = |o: usize, id: &[u8; 4]| b.get(o..o + 4) == Some(&id[..]);
        let tag = at(4 + side, b"Xing") || at(4 + side, b"Info") || at(4 + 32, b"VBRI");
        return tag.then_some(samples);
    }
    None
}

/// Decode a whole file into memory; `timeline` says where sample 0 of an MP3 is (see `Timeline`).
/// Long files are decoded on up to 4 threads at once (`decode_file_on`): loads were 400-650 ms
/// of decoding for a 6-minute MP3 on the laptop, and 1.3-1.9 s with two decks loading.
pub fn decode_file(path: &Path, timeline: Timeline) -> Result<Decoded, String> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(DECODE_THREADS);
    decode_file_on(path, timeline, threads)
}

/// The most threads one decode uses (the other deck, the analysis and the UI keep the rest).
const DECODE_THREADS: usize = 4;
/// Fewer packets than this are decoded on one thread (a few seconds of audio: not worth it).
const PARALLEL_FROM: usize = 400;
/// Packets each thread decodes before its own share and throws away: an MP3 frame can take its
/// bits from up to 511 bytes of the frames before it (the bit reservoir) and its sound overlaps
/// the frame before (IMDCT, synthesis filter), so a decoder started cold mid-file is exact again
/// after a frame or two. 8 leaves room; a FLAC or WAV packet stands alone anyway.
const WARM_PACKETS: usize = 8;

/// HV-077 day plan item 7 (faster loads): `decode_file` on `threads` threads. The file's packets
/// are read first (no decoding, a few ms), split into `threads` runs in order, and each run is
/// decoded by a decoder of its own that starts `WARM_PACKETS` early; the runs are put together
/// in order. The same samples as one decoder in one pass (`threads` = 1; test
/// `a_parallel_decode_gives_the_same_samples_as_one_pass`).
pub fn decode_file_on(path: &Path, timeline: Timeline, threads: usize) -> Result<Decoded, String> {
    if threads <= 1 {
        return decode_file_seq(path, timeline);
    }
    let mut format = open(path)?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio in this file")?;
    let track_id = track.id;
    let (delay, padding) = (track.delay, track.padding);
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("unsupported audio")?.clone();
    let is_mp3 = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;
    let gapless = match timeline {
        Timeline::Gapless => true,
        Timeline::Raw => false,
        Timeline::Traktor => !is_mp3,
    };
    let mut packets = Vec::new();
    loop {
        match format.next_packet() {
            Ok(Some(p)) if p.track_id == track_id => packets.push(p),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
    drop(format);
    if packets.len() < PARALLEL_FROM {
        return decode_file_seq(path, timeline);
    }
    let lead = if timeline == Timeline::Traktor && is_mp3 { mp3_tag_frame(path).unwrap_or(0) } else { 0 };
    let n = packets.len();
    let per = n.div_ceil(threads);
    let runs: Vec<(usize, usize)> = (0..threads).map(|k| (k * per, ((k + 1) * per).min(n))).filter(|(a, b)| a < b).collect();
    // each run: (rate, samples, whether a fatal decode error ended it)
    let parts: Vec<Result<(u32, Vec<f32>, bool), String>> = std::thread::scope(|s| {
        let handles: Vec<_> = runs
            .iter()
            .map(|&(a, b)| {
                let (params, packets) = (&params, &packets);
                s.spawn(move || {
                    let from = a.saturating_sub(WARM_PACKETS);
                    decode_run(params, gapless, &packets[from..b], a - from)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("a decode thread failed".into()))).collect()
    });
    let mut sr = params.sample_rate.unwrap_or(44100);
    let total: usize = parts.iter().map(|p| p.as_ref().map_or(0, |(_, d, _)| d.len())).sum();
    let mut data: Vec<f32> = Vec::with_capacity(lead * 2 + total);
    data.resize(lead * 2, 0.0);
    for (k, part) in parts.into_iter().enumerate() {
        let (rate, d, broke) = part?;
        if k == 0 {
            sr = rate;
        }
        data.extend_from_slice(&d);
        // as one pass would: a fatal error ends the decode there
        if broke {
            break;
        }
    }
    if data.len() <= lead * 2 {
        return Err("could not decode any audio".into());
    }
    let is_aac = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
    let delay = trim_aac(path, is_aac, timeline, sr, &mut data).map(|n| n as u32).or(delay);
    Ok(Decoded { sr, data, delay, padding, lead })
}

/// Decode `packets` in order with a fresh decoder, keeping the samples from packet `skip` on (as
/// stereo); also the rate and whether a fatal error stopped it.
fn decode_run(params: &symphonia::core::codecs::audio::AudioCodecParameters, gapless: bool, packets: &[symphonia::core::packet::Packet], skip: usize) -> Result<(u32, Vec<f32>, bool), String> {
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default().gapless(gapless)).map_err(|e| e.to_string())?;
    let mut sr = params.sample_rate.unwrap_or(44100);
    let mut data: Vec<f32> = Vec::with_capacity(packets.len() * 1152 * 2);
    let mut tmp: Vec<f32> = Vec::new();
    for (i, packet) in packets.iter().enumerate() {
        match decoder.decode(packet) {
            Ok(buf) => {
                if i < skip {
                    continue;
                }
                let ch = buf.spec().channels().count().max(1);
                sr = buf.spec().rate();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in tmp.chunks_exact(ch) {
                    data.push(f[0]);
                    data.push(if ch > 1 { f[1] } else { f[0] });
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => return Ok((sr, data, true)),
        }
    }
    Ok((sr, data, false))
}

/// Like `decode_run`, but the samples go straight into 16-bit values (`stemdeck::to_i16`) as each packet is
/// decoded: no 32-bit copy of the run exists.
fn decode_run_i16(params: &symphonia::core::codecs::audio::AudioCodecParameters, gapless: bool, packets: &[symphonia::core::packet::Packet], skip: usize) -> Result<(u32, Vec<i16>, bool), String> {
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default().gapless(gapless)).map_err(|e| e.to_string())?;
    let mut sr = params.sample_rate.unwrap_or(44100);
    let per_packet = 4096usize;
    let mut data: Vec<i16> = Vec::with_capacity(packets.len().saturating_sub(skip) * per_packet * 2);
    let mut tmp: Vec<f32> = Vec::new();
    for (i, packet) in packets.iter().enumerate() {
        match decoder.decode(packet) {
            Ok(buf) => {
                if i < skip {
                    continue;
                }
                let ch = buf.spec().channels().count().max(1);
                sr = buf.spec().rate();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in tmp.chunks_exact(ch) {
                    data.push(crate::stemdeck::to_i16(f[0]));
                    data.push(crate::stemdeck::to_i16(if ch > 1 { f[1] } else { f[0] }));
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => return Ok((sr, data, true)),
        }
    }
    data.shrink_to_fit();
    Ok((sr, data, false))
}

/// A stem's FLAC file as 16-bit interleaved stereo and its rate, decoded in chunks straight into 16-bit (the
/// same values as `decode_file` followed by `stemdeck::to_i16`, test
/// `a_chunked_decode_gives_the_same_16_bit_values`) so a load never holds a whole stem in 32-bit: for a 7-minute
/// song that is 150 MB saved per stem and, with the parallel decode, another 150 MB of parts. Runs on up to
/// `DECODE_THREADS` threads like `decode_file_on`.
pub fn decode_file_i16(path: &Path) -> Result<(u32, Vec<i16>), String> {
    I16_DECODES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut format = open(path)?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio in this file")?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("unsupported audio")?.clone();
    let mut packets = Vec::new();
    loop {
        match format.next_packet() {
            Ok(Some(p)) if p.track_id == track_id => packets.push(p),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
    drop(format);
    let threads = if packets.len() < PARALLEL_FROM { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(DECODE_THREADS) };
    let n = packets.len();
    let per = n.div_ceil(threads.max(1)).max(1);
    let runs: Vec<(usize, usize)> = (0..threads.max(1)).map(|k| (k * per, ((k + 1) * per).min(n))).filter(|(a, b)| a < b).collect();
    let parts: Vec<Result<(u32, Vec<i16>, bool), String>> = std::thread::scope(|s| {
        let handles: Vec<_> = runs
            .iter()
            .map(|&(a, b)| {
                let (params, packets) = (&params, &packets);
                s.spawn(move || {
                    let from = a.saturating_sub(WARM_PACKETS);
                    decode_run_i16(params, true, &packets[from..b], a - from)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("a decode thread failed".into()))).collect()
    });
    let total: usize = parts.iter().map(|p| p.as_ref().map_or(0, |(_, d, _)| d.len())).sum();
    let mut sr = params.sample_rate.unwrap_or(44100);
    let mut data: Vec<i16> = Vec::with_capacity(total);
    // each part is freed as soon as it is copied in
    for (k, part) in parts.into_iter().enumerate() {
        let (rate, d, broke) = part?;
        if k == 0 {
            sr = rate;
        }
        data.extend_from_slice(&d);
        drop(d);
        if broke {
            break;
        }
    }
    if data.is_empty() {
        return Err("could not decode any audio".into());
    }
    Ok((sr, data))
}

/// `decode_file` with one decoder in one pass.
fn decode_file_seq(path: &Path, timeline: Timeline) -> Result<Decoded, String> {
    let mut format = open(path)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("no audio in this file")?;
    let track_id = track.id;
    let (delay, padding) = (track.delay, track.padding);
    let params = track
        .codec_params
        .as_ref()
        .and_then(|c| c.audio())
        .ok_or("unsupported audio")?
        .clone();
    let is_mp3 = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;
    let gapless = match timeline {
        Timeline::Gapless => true,
        Timeline::Raw => false,
        Timeline::Traktor => !is_mp3,
    };
    let lead = if timeline == Timeline::Traktor && is_mp3 { mp3_tag_frame(path).unwrap_or(0) } else { 0 };
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(gapless))
        .map_err(|e| e.to_string())?;

    let mut sr = params.sample_rate.unwrap_or(44100);
    // room for the whole track at once when the container says how long it is: a vector grown
    // by doubling holds up to twice the track (a 6-minute track is 127 MB) and copies it each time
    let expected = track.num_frames.map_or(0, |n| n + delay.unwrap_or(0) as u64 + padding.unwrap_or(0) as u64 + 4096);
    let mut data: Vec<f32> = Vec::with_capacity(if expected <= sr as u64 * 3 * 3600 { (lead + expected as usize) * 2 } else { lead * 2 });
    data.resize(lead * 2, 0.0);
    let mut tmp: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let ch = buf.spec().channels().count().max(1);
                sr = buf.spec().rate();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in tmp.chunks_exact(ch) {
                    let l = f[0];
                    let r = if ch > 1 { f[1] } else { f[0] };
                    data.push(l);
                    data.push(r);
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if data.len() <= lead * 2 {
        return Err("could not decode any audio".into());
    }
    // the deck keeps this for as long as the track is loaded
    data.shrink_to_fit();
    let is_aac = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
    let delay = trim_aac(path, is_aac, timeline, sr, &mut data).map(|n| n as u32).or(delay);
    Ok(Decoded { sr, data, delay, padding, lead })
}

/// HV-104: where an AAC/M4A file's music starts, from the file's own metadata. symphonia's MP4
/// reader ignores both the edit list and Apple's iTunSMPB tag, so the decoder's priming (1024
/// frames for most encoders, 2112 for iTunes) would stay in front of the music and every cue
/// and grid position would be late by that much. Returns (frames to cut from the front, the
/// music's length in frames when the tag gives it). iTunSMPB wins over the edit list (iTunes
/// writes both and they agree); neither present: `None`, the decode stays as it comes.
pub fn aac_start(moov: &[u8], sr: u32) -> Option<(usize, Option<usize>)> {
    // iTunSMPB: " 00000000 <delay> <padding> <frames> ..." (hex), in the data box after its name
    if let Some(at) = moov.windows(8).position(|w| w == b"iTunSMPB") {
        let rest = &moov[at + 8..];
        if let Some(d) = rest.windows(4).position(|w| w == b"data") {
            let text: String = rest[d + 4 + 8..].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
            let f: Vec<u64> = text.split_whitespace().filter_map(|x| u64::from_str_radix(x, 16).ok()).collect();
            if f.len() >= 4 {
                let total = (f[3] > 0).then_some(f[3] as usize);
                return Some((f[1] as usize, total));
            }
        }
    }
    // edit list of the first audio track: the first edit that is not an empty one starts the music
    for (kind, trak) in crate::nistem::boxes(moov) {
        if &kind != b"trak" {
            continue;
        }
        let timescale = crate::nistem::child(trak, &[b"mdia", b"mdhd"])
            .and_then(|m| if m.first() == Some(&1) { m.get(20..24) } else { m.get(12..16) })
            .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
            .filter(|&t| t > 0)
            .unwrap_or(sr);
        let Some(e) = crate::nistem::child(trak, &[b"edts", b"elst"]) else { continue };
        let (v, n) = (*e.first()?, u32::from_be_bytes(e.get(4..8)?.try_into().ok()?) as usize);
        let (size, off) = if v == 1 { (20usize, 8usize) } else { (12, 4) };
        for i in 0..n {
            let en = e.get(8 + i * size..8 + (i + 1) * size)?;
            let mt = if v == 1 { i64::from_be_bytes(en[8..16].try_into().ok()?) } else { i32::from_be_bytes(en[4..8].try_into().ok()?) as i64 };
            let _ = off;
            if mt >= 0 {
                return Some(((mt as u64 * sr as u64 / timescale as u64) as usize, None));
            }
        }
    }
    None
}

/// HV-144(b): what `decode_file` cuts from the front of an AAC/M4A decode (and the length it keeps) in this timeline, for
/// the streamed reader to do the same: None for the raw timeline, or when the file says nothing.
pub(crate) fn aac_trim_for(path: &Path, timeline: Timeline, sr: u32) -> Option<(usize, Option<usize>)> {
    if timeline == Timeline::Raw {
        return None;
    }
    let moov = crate::nistem::read_moov(path).ok()?;
    aac_start(&moov, sr)
}

/// Cut an AAC/M4A decode to the music (`aac_start`); the decoded `data` is interleaved stereo.
fn trim_aac(path: &Path, is_aac: bool, timeline: Timeline, sr: u32, data: &mut Vec<f32>) -> Option<usize> {
    if !is_aac || timeline == Timeline::Raw {
        return None;
    }
    let moov = crate::nistem::read_moov(path).ok()?;
    let (skip, total) = aac_start(&moov, sr)?;
    let skip = skip.min(data.len() / 2 - 1);
    data.drain(..skip * 2);
    if let Some(t) = total {
        data.truncate(t.min(data.len() / 2) * 2);
    }
    Some(skip)
}

/// What the analysis finds out about the music of a song: tempo, first beat and key. Unlike the
/// waveform it takes seconds to find, and it only changes when the file does (see `load_file`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detected {
    pub bpm: f64,
    /// Position of the first beat-grid line, in frames.
    pub grid_offset: f64,
    pub key: Option<u8>,
}

/// Waveform band corners (Traktor's WaveformDataGenerator: 150 Hz and 3 kHz; the mid corner is their geometric mean).
pub const WAVE_LOW_HZ: f32 = 150.0;
pub const WAVE_HIGH_HZ: f32 = 3000.0;
/// The middle corner (670.82 Hz = sqrt(150 x 3000)): where the mid band (the 3 kHz stage less the
/// 150 Hz stage) responds most. Not a filter of its own here; the test below pins the peak to it.
#[allow(dead_code)]
pub const WAVE_MID_HZ: f32 = 670.82;
/// Output scale of the low, mid and high band envelopes.
pub const WAVE_BAND_SCALE: [f32; 3] = [0.6, 1.0, 1.2];

/// Build the waveform overview and detect tempo, beat grid and key.
pub fn analyse(title: String, artist: String, sr: u32, data: Vec<f32>) -> Track {
    analyse_with(title, artist, sr, data, None)
}

/// Set by the app every frame: a deck is playing. While it is, analysis keeps off the audio thread's core.
pub static DECKS_PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Threads for the waveform work: up to 4, but at most 2 while a deck plays (the 4-core Yoga must keep a core free).
pub fn wave_threads(cpus: usize, playing: bool) -> usize {
    cpus.clamp(1, if playing { 2 } else { 4 })
}

/// The calling thread runs below normal priority, like the other analysis workers.
pub fn below_normal_priority() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

/// The waveform columns (one per `WAVE_HOP` frames) and the onset envelope for tempo detection (one value per `OH`
/// frames). On a long track the work is split over up to 4 threads: each runs from a second before its part (the
/// envelope followers settle in under a tenth of that) to its end, so the columns are the same as one pass makes
/// them, within what the followers' memory of the last second leaves (nothing visible).
fn waveform_and_envelope(data: &[f32], sr: u32) -> (Vec<[f32; 6]>, Vec<f32>) {
    let frames = data.len() / 2;
    let parts = if frames < 40 * sr as usize { 1 } else { wave_threads(std::thread::available_parallelism().map_or(1, |n| n.get()), DECKS_PLAYING.load(std::sync::atomic::Ordering::Relaxed)) };
    if parts <= 1 {
        return wave_part(data, sr, 0, frames, 0);
    }
    // parts start on a multiple of both hops
    let unit = 2 * WAVE_HOP.max(OH);
    let per = (frames / parts).div_ceil(unit) * unit;
    let warm = sr as usize;
    let results: Vec<(Vec<[f32; 6]>, Vec<f32>)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..parts)
            .filter(|k| k * per < frames)
            .map(|k| {
                let (from, to) = (k * per, ((k + 1) * per).min(frames));
                sc.spawn(move || {
                    below_normal_priority();
                    wave_part(data, sr, from, to, warm)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().expect("waveform part")).collect()
    });
    let (mut wave, mut env) = (Vec::with_capacity(frames / WAVE_HOP + 1), Vec::with_capacity(frames / OH + 1));
    for (w, e) in results {
        wave.extend(w);
        env.extend(e);
    }
    (wave, env)
}

/// The columns and envelope for frames `from..to` (`from` a multiple of both hops), the followers started
/// `warm` frames earlier. The last part also writes the final, partial column.
fn wave_part(data: &[f32], sr: u32, from: usize, to: usize, warm: usize) -> (Vec<[f32; 6]>, Vec<f32>) {
    let frames = data.len() / 2;
    let srf = sr as f32;
    // HV-077: the waveform bands of Traktor's data generator (reference/parity/rea/
    // waveform-recorders.md s3.1): one-pole corners at 150 Hz and 3 kHz, each band rectified and
    // smoothed by an envelope with its own attack and release, scaled 0.6 / 1.0 / 1.2
    let a_lo = 1.0 - (-2.0 * std::f32::consts::PI * WAVE_LOW_HZ / srf).exp();
    let a_hi = 1.0 - (-2.0 * std::f32::consts::PI * WAVE_HIGH_HZ / srf).exp();
    let coef = |t: f32| (-1.0 / (srf * t)).exp();
    let (att, rel) = ([coef(0.01), coef(0.005), coef(0.0025)], [coef(0.1), coef(0.035), coef(0.025)]);
    let mut band_env = [0.0f32; 3];
    let (mut lp1, mut lp2) = (0.0f32, 0.0f32);
    let mut wave = Vec::with_capacity((to - from) / WAVE_HOP + 1);
    // per column: energy of low / mid / high band, highest and lowest sample, energy of the signal
    let mut acc_w = [0.0f32; 4];
    let (mut hi_s, mut lo_s) = (f32::MIN, f32::MAX);
    let mut n_w = 0usize;
    let flush = |acc_w: &mut [f32; 4], hi_s: &mut f32, lo_s: &mut f32, n_w: &mut usize, wave: &mut Vec<[f32; 6]>| {
        let n = (*n_w).max(1) as f32;
        wave.push([
            acc_w[0] / n,
            acc_w[1] / n,
            acc_w[2] / n,
            if *n_w > 0 { *hi_s } else { 0.0 },
            if *n_w > 0 { *lo_s } else { 0.0 },
            (acc_w[3] / n).sqrt(),
        ]);
        *acc_w = [0.0; 4];
        *hi_s = f32::MIN;
        *lo_s = f32::MAX;
        *n_w = 0;
    };
    // onset envelope for tempo detection (hop OH frames)
    let mut env: Vec<f32> = Vec::with_capacity(frames / OH + 1);
    let mut acc = 0.0f32;
    let start = from.saturating_sub(warm);
    for i in start..to {
        if i == from {
            // the followers have settled: the column and the envelope start here
            acc_w = [0.0; 4];
            hi_s = f32::MIN;
            lo_s = f32::MAX;
            n_w = 0;
            acc = 0.0;
        }
        let x = 0.5 * (data[i * 2] + data[i * 2 + 1]);
        lp1 += a_lo * (x - lp1);
        lp2 += a_hi * (x - lp2);
        let lo = lp1;
        let mid = lp2 - lp1;
        let hi = x - lp2;
        for (k, b) in [lo, mid, hi].into_iter().enumerate() {
            let a = b.abs();
            let c = if a > band_env[k] { att[k] } else { rel[k] };
            band_env[k] = (1.0 - c) * a + c * band_env[k];
            acc_w[k] += band_env[k] * WAVE_BAND_SCALE[k];
        }
        acc_w[3] += x * x;
        hi_s = hi_s.max(x);
        lo_s = lo_s.min(x);
        n_w += 1;
        acc += lo * lo + 0.25 * x * x;
        if (i + 1) % WAVE_HOP == 0 && i >= from {
            flush(&mut acc_w, &mut hi_s, &mut lo_s, &mut n_w, &mut wave);
        }
        if (i + 1) % OH == 0 && i >= from {
            env.push(acc.sqrt());
            acc = 0.0;
        }
    }
    if to == frames {
        flush(&mut acc_w, &mut hi_s, &mut lo_s, &mut n_w, &mut wave);
    }
    (wave, env)
}

/// `analyse`, but given the tempo, grid and key an earlier analysis found in the same audio
/// (`known`), they are taken as they are instead of being found again. The waveform is always
/// built from `data`.
pub fn analyse_with(title: String, artist: String, sr: u32, data: Vec<f32>, known: Option<Detected>) -> Track {
    analyse_with_wave(title, artist, sr, data, known, None)
}

/// `analyse_with`, given the waveform an earlier analysis saved (`cached_wave`): with the tempo, grid and
/// key as well, nothing is computed (a load of a song that was analysed before).
pub fn analyse_with_wave(title: String, artist: String, sr: u32, data: Vec<f32>, known: Option<Detected>, cached_wave: Option<Vec<[f32; 6]>>) -> Track {
    let frames = data.len() / 2;
    if let (Some(d), Some(wave)) = (known, cached_wave.as_ref().filter(|w| w.len() == frames / WAVE_HOP + 1)) {
        let wave = wave.clone();
        return Track { title, artist, sr, data, frames, bpm: d.bpm, grid_offset: d.grid_offset, auto_bpm: d.bpm, auto_grid: d.grid_offset, stream: None, wave, key: d.key };
    }
    ANALYSES.with(|c| c.set(c.get() + 1));
    let (wave, env) = waveform_and_envelope(&data, sr);

    DOUBLED.with(|c| c.set(None));
    let d = known.unwrap_or_else(|| detect(&data, sr, &env));
    // HV-183 (V1+ REQ): every song the drum and bass rule doubles gets one line in the log, so a wrong doubling
    // a user reports (half-time with busy hats, say) can be traced
    if let Some((slow, ratio)) = DOUBLED.with(|c| c.take()) {
        crate::health::event("tempo_doubled", &format!("{artist} - {title}: {slow:.2} -> {:.2} BPM (Automatic, HV-183 drum and bass rule, snare ratio {ratio:.3}, above {BACKBEAT_DOUBLE})", d.bpm));
    }
    Track { title, artist, sr, data, frames, bpm: d.bpm, grid_offset: d.grid_offset, auto_bpm: d.bpm, auto_grid: d.grid_offset, stream: None, wave, key: d.key }
}

/// The onset strength the tempo search runs on: the positive change of the envelope, less its mean.
pub(crate) fn tempo_odf(env: &[f32]) -> Vec<f32> {
    let mut odf: Vec<f32> = vec![0.0; env.len()];
    for i in 1..env.len() {
        odf[i] = (env[i] - env[i - 1]).max(0.0);
    }
    let mean = odf.iter().sum::<f32>() / odf.len().max(1) as f32;
    for v in odf.iter_mut() {
        *v -= mean;
    }
    odf
}

/// The onset envelope of `analyse_with` alone (hop 512 frames), for measurements.
#[cfg(test)]
pub(crate) fn tempo_env(data: &[f32], sr: u32) -> Vec<f32> {
    let a_lo = 1.0 - (-2.0 * std::f32::consts::PI * 200.0 / sr as f32).exp();
    let frames = data.len() / 2;
    let mut lp1 = 0.0f32;
    let mut env = Vec::with_capacity(frames / OH + 1);
    let mut acc = 0.0f32;
    for i in 0..frames {
        let x = 0.5 * (data[i * 2] + data[i * 2 + 1]);
        lp1 += a_lo * (x - lp1);
        acc += lp1 * lp1 + 0.25 * x * x;
        if (i + 1) % OH == 0 {
            env.push(acc.sqrt());
            acc = 0.0;
        }
    }
    env
}

/// The tempo search's comb score of `bpm` (the sum of the onset autocorrelation at 1, 2, 4, 8
/// and 16 beats), as `detect` scores it; for measurements.
#[cfg(test)]
pub(crate) fn comb_score(odf: &[f32], fps: f64, bpm: f64) -> f64 {
    let ac = |lag: f64| -> f64 {
        let l0 = lag.floor() as usize;
        let fr = (lag - l0 as f64) as f32;
        if l0 + 1 >= odf.len() {
            return 0.0;
        }
        let mut s = 0.0f64;
        for i in 0..odf.len() - l0 - 1 {
            let b = odf[i + l0] * (1.0 - fr) + odf[i + l0 + 1] * fr;
            s += (odf[i] * b) as f64;
        }
        s
    };
    let lag = 60.0 * fps / bpm;
    ac(lag) + ac(lag * 2.0) + ac(lag * 4.0) + ac(lag * 8.0) + ac(lag * 16.0)
}

/// HV-183: above this `backbeat_ratio` a slow Automatic answer is doubled.
const BACKBEAT_DOUBLE: f64 = 0.7;

/// HV-183: how strongly the snare band (about 1 to 5 kHz, onsets only) repeats every beat at `bpm`
/// compared with every two beats: near 1 for a backbeat on every beat of `bpm` (drum and bass read at half
/// speed), well below 1 for a backbeat every other beat (hip-hop, most music at its own tempo). 0 when the
/// snare band's hits land on the kicks rather than between them (a kick train's own click is no backbeat).
pub(crate) fn backbeat_ratio(data: &[f32], sr: u32, bpm: f64) -> f64 {
    let dt = 1.0 / sr as f64;
    // two high-pass and two low-pass poles: 1-5 kHz, where a snare's noise is and a kick (and a bass) is not
    let hp_a = {
        let rc = 1.0 / (2.0 * std::f64::consts::PI * 1000.0);
        rc / (rc + dt)
    };
    let lp_a = 1.0 - (-2.0 * std::f64::consts::PI * 5000.0 * dt).exp();
    // and the kick band (below about 150 Hz), to see where the snare hits fall against the kicks
    let kick_a = 1.0 - (-2.0 * std::f64::consts::PI * 150.0 * dt).exp();
    let frames = data.len() / 2;
    let (mut hp, mut px, mut hp2, mut ph, mut l1, mut l2, mut acc) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut k1, mut k2, mut kacc) = (0.0f64, 0.0f64, 0.0f64);
    let mut env: Vec<f64> = Vec::with_capacity(frames / OH + 1);
    let mut kenv: Vec<f64> = Vec::with_capacity(frames / OH + 1);
    for i in 0..frames {
        let x = 0.5 * (data[i * 2] + data[i * 2 + 1]) as f64;
        hp = hp_a * (hp + x - px);
        px = x;
        hp2 = hp_a * (hp2 + hp - ph);
        ph = hp;
        l1 += lp_a * (hp2 - l1);
        l2 += lp_a * (l1 - l2);
        acc += l2 * l2;
        k1 += kick_a * (x - k1);
        k2 += kick_a * (k1 - k2);
        kacc += k2 * k2;
        if (i + 1) % OH == 0 {
            env.push(acc.sqrt());
            kenv.push(kacc.sqrt());
            acc = 0.0;
            kacc = 0.0;
        }
    }
    if env.len() < 64 {
        return 0.0;
    }
    let mut rise: Vec<f64> = env.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    // A backbeat falls between the kicks: drum and bass read at half speed has its snare half a slow beat from
    // its kicks. Where the snare band's hits land on the kicks instead (a kick's own click on every beat, a
    // plain kick train at 90), it is no backbeat, and the song keeps its tempo.
    let krise: Vec<f64> = kenv.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    let half = 30.0 * sr as f64 / OH as f64 / bpm;
    let xc = |lag: i64| -> f64 {
        (0..krise.len().min(rise.len()))
            .filter_map(|i| {
                let j = i as i64 + lag;
                (j >= 0 && (j as usize) < rise.len()).then(|| krise[i] * rise[j as usize])
            })
            .sum()
    };
    let near = |c: f64| ((c.round() as i64 - 2)..=(c.round() as i64 + 2)).map(xc).fold(0.0f64, f64::max);
    let on_kick = near(0.0);
    let off_kick = 0.5 * (near(half) + near(-half));
    if off_kick <= on_kick {
        return 0.0;
    }
    let mean = rise.iter().sum::<f64>() / rise.len() as f64;
    rise.iter_mut().for_each(|v| *v -= mean);
    let ac = |lag: f64| -> f64 {
        let l0 = lag.floor() as usize;
        let fr = lag - l0 as f64;
        if l0 + 1 >= rise.len() {
            return 0.0;
        }
        (0..rise.len() - l0 - 1).map(|i| rise[i] * (rise[i + l0] * (1.0 - fr) + rise[i + l0 + 1] * fr)).sum()
    };
    let p = 60.0 * sr as f64 / OH as f64 / bpm;
    // the best point within 2 % of each lag, so a tempo off by a hair still lines up
    let best = |lag: f64| (-8..=8).map(|k| ac(lag * (1.0 + 0.0025 * k as f64))).fold(f64::MIN, f64::max);
    let (one, two) = (best(p), best(2.0 * p));
    if two <= 0.0 {
        return 0.0;
    }
    one.max(0.0) / two
}

/// Tempo, first beat and key of a song; `env` is its onset envelope (hop 512 frames).
/// Raise `ANALYSIS_VERSION` when anything in here (or in autogrid.rs) gives other results.
fn detect(data: &[f32], sr: u32, env: &[f32]) -> Detected {
    let odf = tempo_odf(env);
    let fps = sr as f64 / OH as f64; // envelope frames per second
    let ac = |lag: f64| -> f64 {
        let l0 = lag.floor() as usize;
        let fr = (lag - l0 as f64) as f32;
        if l0 + 1 >= odf.len() {
            return 0.0;
        }
        let mut s = 0.0f64;
        for i in 0..odf.len() - l0 - 1 {
            let b = odf[i + l0] * (1.0 - fr) + odf[i + l0 + 1] * fr;
            s += (odf[i] * b) as f64;
        }
        s
    };
    let mut best_bpm = 120.0;
    let mut best = f64::MIN;
    let (bpm_min, bpm_max) = bpm_range();
    let auto = bpm_automatic();
    let mut bpm = bpm_min;
    while bpm <= bpm_max {
        let lag = 60.0 * fps / bpm;
        let s = ac(lag) + ac(lag * 2.0) + ac(lag * 4.0) + ac(lag * 8.0) + ac(lag * 16.0);
        if s > best {
            best = s;
            best_bpm = bpm;
        }
        bpm += 0.05;
    }
    // rc.40 BPM Range Automatic: the beat found in 85-170 (as Standard), then its octave: half,
    // the same or double tempo within 55-240, each scored by the comb at its own best point
    // (within 1 %) and weighed by the preference for tempos near 125 BPM
    if auto {
        let comb = |b: f64| {
            let lag = 60.0 * fps / b;
            ac(lag) + ac(lag * 2.0) + ac(lag * 4.0) + ac(lag * 8.0) + ac(lag * 16.0)
        };
        let base = best_bpm;
        let mut pick = (base, f64::MIN);
        for m in [0.5, 1.0, 2.0] {
            let c = base * m;
            if c < AUTO_RANGE.0 || c > AUTO_RANGE.1 {
                continue;
            }
            let (mut b, mut top, mut at) = (c * 0.99, f64::MIN, c);
            while b <= c * 1.01 {
                let v = comb(b);
                if v > top {
                    top = v;
                    at = b;
                }
                b += 0.05;
            }
            let w = top.max(0.0) * auto_weight(at);
            if w > pick.1 {
                pick = (at, w);
            }
        }
        best_bpm = pick.0;
        // HV-183: drum and bass. A slow answer (80-96) whose double is 160-192 is doubled when the snare band
        // repeats every slow beat: a backbeat on 2 and 4 of the fast tempo (drum and bass at 174 read as 87),
        // where hip-hop at 90 has its snare every other beat. Traktor 4.4.1 Automatic gives all seven HV-183
        // songs at their own tempo.
        if (80.0..=96.0).contains(&best_bpm) && best_bpm * 2.0 <= 192.0 {
            let ratio = backbeat_ratio(data, sr, best_bpm);
            if ratio > BACKBEAT_DOUBLE {
                DOUBLED.with(|c| c.set(Some((best_bpm, ratio))));
                best_bpm *= 2.0;
            }
        }
    }

    // The exact tempo and the beat grid: a fine onset function that rises where a kick or hit
    // starts, a comb search around the rough tempo and a line fitted through every beat
    // (autogrid.rs). The rough tempo is only the starting point; a tempo like 126.87 or 128.01 stays
    // as it is, and only one within 0.005 of a whole number becomes that number.
    let (best_bpm, mut grid_offset) = crate::autogrid::fit_grid(&crate::autogrid::onset_function(data, sr), sr, best_bpm);
    // HV-012: on the kick side of the beat, as Traktor's transient fold puts it (never moves a grid by less than half a beat)
    {
        let tr = crate::autogrid::tk_transients(data, sr);
        let ph = grid_offset / sr as f64;
        let moved = crate::autogrid::tk_side(&tr, best_bpm, ph);
        if moved != ph {
            grid_offset = (grid_offset + 30.0 / best_bpm * sr as f64).rem_euclid(60.0 / best_bpm * sr as f64);
        }
    }

    let key = detect_key(data, sr);
    Detected { bpm: best_bpm, grid_offset, key }
}

// ---------------------------------------------------------------- musical key

/// Key detection: a chromagram from Goertzel filters on notes C2..B6, matched against the
/// Krumhansl major/minor key profiles. (Method chosen here; the original's analyser is not used.)
pub fn detect_key(data: &[f32], sr: u32) -> Option<u8> {
    // HV-101: the hybrid (keyhybrid.rs) is the detector; HARVESTA_KEY_DETECTOR=inhouse keeps the FFT one
    // that came before it, which also answers for a track too short for the hybrid
    static INHOUSE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let inhouse = *INHOUSE.get_or_init(|| std::env::var("HARVESTA_KEY_DETECTOR").is_ok_and(|v| v.eq_ignore_ascii_case("inhouse")));
    if !inhouse {
        if let Some(k) = crate::keyhybrid::detect(data, sr) {
            return Some(k);
        }
    }
    crate::keydetect::detect(data, sr, &crate::keydetect::KeyOpts::default())
}

/// The detector before HV-101 (Goertzel chromagram, 60 frames of 8192, Krumhansl profiles): kept for the bench.
#[allow(dead_code)]
pub fn detect_key_goertzel(data: &[f32], sr: u32) -> Option<u8> {
    let frames = data.len() / 2;
    const N: usize = 8192;
    if frames < N * 2 {
        return None;
    }
    let count = 60usize.min(frames / N);
    let stride = (frames - N) / count.max(1);
    let mut chroma = [0.0f64; 12];
    let notes: Vec<(usize, f32)> = (36..96)
        .map(|m| (m % 12, 2.0 * (2.0 * std::f32::consts::PI * 440.0 * 2f32.powf((m as f32 - 69.0) / 12.0) / sr as f32).cos()))
        .collect();
    let mut buf = vec![0.0f32; N];
    for k in 0..count {
        let start = k * stride;
        for i in 0..N {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos();
            buf[i] = 0.5 * (data[(start + i) * 2] + data[(start + i) * 2 + 1]) * w;
        }
        let mut frame = [0.0f64; 12];
        for &(pc, coef) in &notes {
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for &x in &buf {
                let s0 = x + coef * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let p = (s1 * s1 + s2 * s2 - coef * s1 * s2).max(0.0) as f64;
            frame[pc] += p.sqrt();
        }
        let tot: f64 = frame.iter().sum();
        if tot > 1e-9 {
            for c in 0..12 {
                chroma[c] += frame[c] / tot;
            }
        }
    }
    if chroma.iter().sum::<f64>() < 1e-9 {
        return None;
    }
    const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let corr = |prof: &[f64; 12], root: usize| -> f64 {
        let mx = chroma.iter().sum::<f64>() / 12.0;
        let my = prof.iter().sum::<f64>() / 12.0;
        let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let x = chroma[(i + root) % 12] - mx;
            let y = prof[i] - my;
            sxy += x * y;
            sxx += x * x;
            syy += y * y;
        }
        sxy / (sxx * syy).sqrt().max(1e-12)
    };
    let mut best = (f64::MIN, 0u8);
    for root in 0..12 {
        let a = corr(&MAJOR, root);
        if a > best.0 {
            best = (a, root as u8);
        }
        let b = corr(&MINOR, root);
        if b > best.0 {
            best = (b, 12 + root as u8);
        }
    }
    Some(best.1)
}

const KEY_NAMES: [&str; 24] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
    "Cm", "C#m", "Dm", "Ebm", "Em", "Fm", "F#m", "Gm", "G#m", "Am", "Bbm", "Bm",
];
/// Open Key numbers for each key (major "d", minor "m").
const OPEN_KEY: [&str; 24] = [
    "1d", "8d", "3d", "10d", "5d", "12d", "7d", "2d", "9d", "4d", "11d", "6d",
    "10m", "5m", "12m", "7m", "2m", "9m", "4m", "11m", "6m", "1m", "8m", "3m",
];
/// Preferences > Analyze Options > Musical Key > Displayed: Open Key (true) or musical names.
static KEY_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub fn set_key_open(open: bool) {
    KEY_OPEN.store(open, std::sync::atomic::Ordering::Relaxed);
}
pub fn key_open() -> bool {
    KEY_OPEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Musical key names with sharps only (Displayed in: "Musical (all sharps)").
const KEY_SHARPS: [&str; 24] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    "Cm", "C#m", "Dm", "D#m", "Em", "Fm", "F#m", "Gm", "G#m", "Am", "A#m", "Bm",
];
/// 0 = Open Key, 1 = Musical, 2 = Musical (all sharps). Kept in step with KEY_OPEN.
static KEY_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub const KEY_MODES: [&str; 4] = ["Open Key", "Musical", "Musical (all sharps)", "Key Text"];
/// HV-101: where the keys leave Harvesta (the rekordbox export): its own setting, the same four notations.
static KEY_EXPORT_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
pub fn set_key_export_mode(m: u8) {
    KEY_EXPORT_MODE.store(m.min(3), std::sync::atomic::Ordering::Relaxed);
}
pub fn key_export_mode() -> u8 {
    KEY_EXPORT_MODE.load(std::sync::atomic::Ordering::Relaxed)
}
/// A key (Traktor's 0-23 index) in notation `mode` (index into `KEY_MODES`). "Key Text" (export
/// only) is shown Camelot-style, Open Key turned by 7 on the wheel: 1d (C) is 8B, 1m (Am) is 8A
/// (**estimated**: V2.0 REQ is confirming the form from Traktor's code).
pub fn key_label_in(mode: u8, k: u8) -> String {
    let k = (k as usize).min(23);
    match mode {
        0 => OPEN_KEY[k].to_string(),
        2 => KEY_SHARPS[k].to_string(),
        3 => {
            let (n, minor) = open_key_number(k as u8);
            format!("{}{}", (n as u32 + 6) % 12 + 1, if minor { "A" } else { "B" })
        }
        _ => KEY_NAMES[k].to_string(),
    }
}
/// The key as it leaves Harvesta in an export (no original text to hand: Key Text falls back to Camelot).
pub fn key_export_label(k: u8) -> String {
    key_export_text(k, "")
}
/// The key as it leaves Harvesta in an export, with the track's own key text from the file or the
/// collection (`original`), which the Key Text choice writes as it is.
pub fn key_export_text(k: u8, original: &str) -> String {
    key_label_traktor(traktor_export_value(key_export_mode()), k, original)
}
/// Traktor's `Browser.KeyNotation.Exported` value for Harvesta's export choice (an index into `KEY_MODES`):
/// Traktor's tables are 0 Musical (all sharps), 1 Musical (flats), 2 Open Key, 3 Camelot and 5 the file's
/// original text ("Key Text").
pub fn traktor_export_value(mode: u8) -> u8 {
    match mode {
        0 => 2, // Open Key
        2 => 0, // Musical (all sharps)
        3 => 5, // Key Text
        _ => 1, // Musical
    }
}
/// The choice (an index into `KEY_MODES`) for a Traktor export value; Camelot (3), which Traktor's table
/// has but its list does not offer, is read as Key Text.
pub fn export_mode_of_traktor(v: u8) -> u8 {
    match v {
        0 => 2,
        2 => 0,
        3 | 5 => 3,
        _ => 1,
    }
}
/// A key (Traktor's 0-23 index) written the way Traktor's export value `v` says: 0 all sharps, 1 flats, 2 Open
/// Key, 3 Camelot (Open Key turned by 7 on the wheel: 1d is 8B, 1m is 8A), 5 the file's `original` text
/// (Camelot when there is none).
pub fn key_label_traktor(v: u8, k: u8, original: &str) -> String {
    let i = (k as usize).min(23);
    let camelot = || {
        let (n, minor) = open_key_number(i as u8);
        format!("{}{}", (n as u32 + 6) % 12 + 1, if minor { "A" } else { "B" })
    };
    match v {
        0 => KEY_SHARPS[i].to_string(),
        2 => OPEN_KEY[i].to_string(),
        3 => camelot(),
        5 if !original.trim().is_empty() => original.trim().to_string(),
        5 => camelot(),
        _ => KEY_NAMES[i].to_string(),
    }
}
pub fn set_key_mode(m: u8) {
    // the displayed notation has three choices (Musical, Musical all sharps, Open Key); a saved
    // 3 (Key Text, an export-only notation) becomes Musical
    let m = if m >= 3 { 1 } else { m };
    KEY_MODE.store(m, std::sync::atomic::Ordering::Relaxed);
    set_key_open(m == 0);
}
pub fn key_mode() -> u8 {
    let m = KEY_MODE.load(std::sync::atomic::Ordering::Relaxed);
    // a plain set_key_open() call (older settings, reset) wins over the mode
    match (key_open(), m) {
        (true, _) => 0,
        (false, 0) => 1,
        (false, m) => m,
    }
}

/// Open Key number (1..12) and whether the key is minor.
pub fn open_key_number(k: u8) -> (u8, bool) {
    let s = OPEN_KEY[(k as usize).min(23)];
    (s[..s.len() - 1].parse().unwrap_or(1), s.ends_with('m'))
}

pub fn key_label(k: u8) -> String {
    key_label_in(key_mode(), k)
}

pub fn key_name_musical(k: u8) -> &'static str {
    KEY_NAMES[(k as usize).min(23)]
}
pub fn key_name_sharps(k: u8) -> &'static str {
    KEY_SHARPS[(k as usize).min(23)]
}

/// Musical key from a key name or Open Key text ("Am", "A#m", "8d", "1m", "Ebm" ...).
pub fn parse_key(s: &str) -> Option<u8> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    for k in 0..24u8 {
        let i = k as usize;
        if t.eq_ignore_ascii_case(OPEN_KEY[i]) || t == KEY_NAMES[i] || t == KEY_SHARPS[i] {
            return Some(k);
        }
    }
    // "A minor", "Amin", "A maj"
    let low = t.to_lowercase();
    let minor = low.ends_with("min") || low.ends_with("minor") || low.ends_with('m');
    let root: String = t.chars().take_while(|c| !c.is_whitespace() && *c != 'm' && *c != 'M').collect();
    for k in 0..12u8 {
        if root == KEY_NAMES[k as usize] || root == KEY_SHARPS[k as usize] {
            return Some(if minor { k + 12 } else { k });
        }
    }
    None
}

// ---------------------------------------------------------------- demo tracks

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.0 >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0
    }
}

fn midi_hz(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

/// A small synthesised groove so the app has something to play out of the box.
/// `style` 0 = warm house, 1 = shuffle with claps.
pub fn demo_track(title: &str, bpm: f64, bars: usize, root: f32, style: u8) -> Track {
    let sr = 44100u32;
    let beat = 60.0 / bpm as f32;
    let total_beats = bars * 4;
    let frames = (total_beats as f32 * beat * sr as f32) as usize;
    let mut data = vec![0.0f32; frames * 2];
    let mut nz = Noise(12345 + style as u32);
    // chord progression (semitone offsets from root), one chord per bar
    let prog: [[f32; 3]; 4] = [[0., 4., 7.], [-3., 0., 4.], [5., 9., 12.], [7., 11., 14.]];
    let bass_pat: [f32; 8] = [0., 0., 12., 0., 0., 7., 12., 10.];
    let mut lp = 0.0f32;
    let mut hp_prev = 0.0f32;
    let mut hp_out = 0.0f32;
    for i in 0..frames {
        let t = i as f32 / sr as f32;
        let bpos = t / beat; // position in beats
        let b = bpos.floor() as usize;
        let ph = bpos - b as f32; // phase inside the beat
        let bar = b / 4;
        let section = (bar / 8) % 4; // simple arrangement
        let mut l = 0.0f32;
        let mut r = 0.0f32;
        // kick on every beat (not in the breakdown)
        if section != 2 || ph > 2.0 {
            let kt = ph * beat;
            let f = 45.0 + 90.0 * (-kt * 30.0).exp();
            let k = (2.0 * std::f32::consts::PI * f * kt).sin() * (-kt * 7.0).exp() * 0.75;
            l += k;
            r += k;
        }
        // off-beat hat
        let n = nz.next();
        hp_out = 0.6 * (hp_out + n - hp_prev);
        hp_prev = n;
        let hph = (ph + 0.5).fract();
        let hat_len = if style == 1 { 0.05 } else { 0.03 };
        if hph * beat < hat_len * 4.0 {
            let h = hp_out * (-(hph * beat) / hat_len).exp() * 0.22;
            l += h * 0.8;
            r += h;
        }
        // clap on 2 and 4 for style 1
        if style == 1 && b % 2 == 1 {
            let ct = ph * beat;
            let c = n * (-ct * 18.0).exp() * 0.25;
            l += c;
            r += c * 0.9;
        }
        // bass on eighth notes
        let eighth = (bpos * 2.0).floor() as usize;
        let ep = bpos * 2.0 - eighth as f32;
        let chord = prog[bar % 4];
        if section != 2 {
            let note = root - 24.0 + chord[0] + bass_pat[eighth % 8];
            let f = midi_hz(note);
            let saw = 2.0 * (t * f).fract() - 1.0;
            let env = (-(ep * beat * 2.0) * 4.0).exp();
            lp += 0.08 * (saw - lp);
            let bs = lp * env * 0.5;
            l += bs;
            r += bs;
        }
        // soft chord pad
        let mut pad = 0.0f32;
        for (k, s) in chord.iter().enumerate() {
            let f = midi_hz(root + s);
            pad += (2.0 * std::f32::consts::PI * f * t).sin() * (0.9 + 0.1 * (t * 0.5 + k as f32).sin());
        }
        let swell = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * bpos / 8.0).sin();
        let pad_amp = if section == 2 { 0.09 } else { 0.05 } * (0.6 + 0.4 * swell);
        l += pad * pad_amp;
        r += pad * pad_amp * 0.95;
        // fade in/out at the edges
        let edge = (t / 0.05).min(((frames - i) as f32 / sr as f32) / 0.05).min(1.0);
        data[i * 2] = (l * edge * 0.8).clamp(-1.0, 1.0);
        data[i * 2 + 1] = (r * edge * 0.8).clamp(-1.0, 1.0);
    }
    analyse(title.to_string(), "DECKS demo".to_string(), sr, data)
}

#[cfg(test)]
mod tests {
    #[test]
    fn waveform_threads_are_capped_at_two_while_a_deck_plays() {
        assert_eq!(super::wave_threads(4, true), 2);
        assert_eq!(super::wave_threads(8, true), 2);
        assert_eq!(super::wave_threads(4, false), 4);
        assert_eq!(super::wave_threads(8, false), 4);
        assert_eq!(super::wave_threads(1, true), 1);
    }

    /// HV-077: the mid band of the waveform responds most near the middle corner, 670.82 Hz (the
    /// geometric mean of 150 Hz and 3 kHz), and the low band near the bottom, the high at the top.
    #[test]
    fn the_waveform_bands_peak_at_their_corners() {
        let sr = 44100u32;
        let level = |hz: f32, band: usize| -> f32 {
            let n = sr as usize;
            let data: Vec<f32> = (0..n).flat_map(|i| { let v = 0.5 * (2.0 * std::f32::consts::PI * hz * i as f32 / sr as f32).sin(); [v, v] }).collect();
            let t = super::analyse("t".into(), String::new(), sr, data);
            let w = &t.wave[t.wave.len() / 2..];
            w.iter().map(|c| c[band]).sum::<f32>() / w.len() as f32
        };
        let freqs: Vec<f32> = (0..40).map(|k| 40.0 * (8000.0f32 / 40.0).powf(k as f32 / 39.0)).collect();
        let peak = |band: usize| freqs.iter().copied().max_by(|a, b| level(*a, band).total_cmp(&level(*b, band))).unwrap();
        let mid = peak(1);
        assert!((560.0..=820.0).contains(&mid), "mid band peaks at {mid} Hz");
        assert!(peak(0) < 200.0, "low band peaks at {} Hz", peak(0));
        assert!(peak(2) > 3000.0, "high band peaks at {} Hz", peak(2));
    }
    #[test]
    fn hv101_keys_have_four_notations_for_display_and_for_export() {
        use super::*;
        // Traktor's 0-23 index: 21 = Am, 17 = Fm, 6 = F# major
        assert_eq!([0u8, 1, 2, 3].map(|m| key_label_in(m, 21)), ["1m", "Am", "Am", "8A"]);
        assert_eq!([0u8, 1, 2, 3].map(|m| key_label_in(m, 1)), ["8d", "Db", "C#", "3B"]);
        assert_eq!(key_label_in(2, 6), "F#");
        // the settings are separate statics (not changed here: tests run in parallel)
        assert_eq!(KEY_MODES.len(), 4);
        // Traktor's export values: 0 sharps, 1 flats, 2 Open Key, 3 Camelot, 5 the file's own text
        assert_eq!([0u8, 1, 2, 3, 5].map(|v| key_label_traktor(v, 1, "Dbm?")), ["C#", "Db", "8d", "3B", "Dbm?"]);
        assert_eq!([0u8, 1, 2, 3, 5].map(|v| key_label_traktor(v, 21, "")), ["Am", "Am", "1m", "8A", "8A"], "no original text: Camelot");
        assert_eq!(key_label_traktor(1, 3, ""), "Eb");
        assert_eq!(key_label_traktor(0, 3, ""), "D#");
        // Harvesta's four export choices (indices into KEY_MODES) map to Traktor's values and back
        assert_eq!((0..4).map(traktor_export_value).collect::<Vec<_>>(), [2, 1, 0, 5]);
        assert_eq!([0u8, 1, 2, 3, 5].map(export_mode_of_traktor), [2, 1, 0, 3, 3]);
        for m in 0..4u8 {
            assert_eq!(export_mode_of_traktor(traktor_export_value(m)), m);
        }
        // a saved display value of Key Text becomes Musical
        let before = key_mode();
        set_key_mode(3);
        assert_eq!(key_mode(), 1);
        set_key_mode(before);
    }

    #[test]
    fn old_preset_names_map_to_the_70_140_preset() {
        assert_eq!(super::BPM_PRESETS[1], ("70-140", 70.0, 140.0));
        // the old name read as UTF-8, and its UTF-8 bytes read one by one as Latin-1 (how it was stored)
        let old = super::LEGACY_PRESET_NAMES[0];
        let mis: String = old.bytes().map(|b| b as char).collect();
        assert_ne!(old, mis);
        for v in ["1", "70-140", old, &mis] {
            assert_eq!(super::bpm_preset_from(v), 1, "{v}");
        }
        assert_eq!(super::bpm_preset_from("Slow & chill  60-120"), 2);
        assert_eq!(super::bpm_preset_from("5"), 5, "the custom range");
        assert_eq!(super::bpm_preset_from("nonsense"), 0);
        // and through the settings file
        let s = crate::app::Settings::from_text(&format!("defaults_v=2\nbpm_range={mis}\n"));
        assert_eq!(s.bpm_preset, 1);
    }

    #[test]
    fn decodes_a_wav_file() {
        let p = std::path::Path::new(r"C:\Windows\Media\Windows Notify System Generic.wav");
        if !p.exists() {
            return;
        }
        let dir = scratch("decodes-a-wav");
        let (t, _) = super::load_file_in(&dir, p, "t".into(), "a".into()).expect("decode");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(t.frames > 1000 && t.sr > 8000);
        // HV-013: a loaded track holds no spare room
        assert_eq!(t.data.capacity(), t.data.len());
        let tags = crate::tags::read(p);
        assert!(tags.seconds.unwrap_or(0.0) > 0.1);
    }

    #[test]
    fn a_parallel_decode_gives_the_same_samples_as_one_pass() {
        // day plan item 7: the runs put together are the one-pass decode, sample for sample, at
        // both MP3 timelines; a generated WAV always, NI's factory MP3 where Traktor is installed
        let dir = scratch("parallel-decode");
        let wav = dir.join("tone.wav");
        {
            let sr = 44100u32;
            let n = sr as usize * 60;
            let mut bytes = Vec::with_capacity(44 + n * 4);
            let push32 = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
            bytes.extend_from_slice(b"RIFF");
            push32(&mut bytes, 36 + n as u32 * 4);
            bytes.extend_from_slice(b"WAVEfmt ");
            push32(&mut bytes, 16);
            bytes.extend_from_slice(&1u16.to_le_bytes());
            bytes.extend_from_slice(&2u16.to_le_bytes());
            push32(&mut bytes, sr);
            push32(&mut bytes, sr * 4);
            bytes.extend_from_slice(&4u16.to_le_bytes());
            bytes.extend_from_slice(&16u16.to_le_bytes());
            bytes.extend_from_slice(b"data");
            push32(&mut bytes, n as u32 * 4);
            for i in 0..n {
                let v = ((i as f32 * 0.031).sin() * 12000.0) as i16;
                bytes.extend_from_slice(&v.to_le_bytes());
                bytes.extend_from_slice(&(v / 2).to_le_bytes());
            }
            std::fs::write(&wav, bytes).unwrap();
        }
        let mp3 = std::path::PathBuf::from(r"C:\ProgramData\Native Instruments\Traktor Pro 4\Factory Sounds\Bumpin Flava - Bumpy.mp3");
        let mut files = vec![wav.clone()];
        if mp3.exists() {
            files.push(mp3);
        }
        for f in &files {
            for tl in [super::Timeline::Traktor, super::Timeline::Gapless] {
                let one = super::decode_file_on(f, tl, 1).unwrap();
                for threads in [2, 4] {
                    let par = super::decode_file_on(f, tl, threads).unwrap();
                    assert_eq!((par.sr, par.lead, par.data.len()), (one.sr, one.lead, one.data.len()), "{} {tl:?} on {threads}", f.display());
                    let diff = par.data.iter().zip(&one.data).position(|(a, b)| a != b);
                    assert_eq!(diff, None, "{} {tl:?} on {threads}: first differing sample", f.display());
                    assert_eq!(par.data.capacity(), par.data.len(), "no spare room (HV-013)");
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Day plan item 7's check: up to HARVESTA_LOADS (200) tracks of the collection copy
    /// HV_GAIN_NML loaded through the app's own loader (its analysis store, so a stored analysis
    /// is reused as at a gig), one at a time and then two at once (two decks); the load times'
    /// median, 90th percentile and worst. Files are only read.
    #[test]
    #[ignore = "env: requires HV_GAIN_NML"]
    fn load_timing() {
        let nml = std::fs::read_to_string(std::env::var("HV_GAIN_NML").expect("HV_GAIN_NML")).unwrap();
        let max: usize = std::env::var("HARVESTA_LOADS").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
        let paths: Vec<std::path::PathBuf> = crate::collection::parse_nml_collection(&nml).tracks.into_iter().filter_map(|e| e.path).filter(|p| p.exists()).take(max).collect();
        let dir = super::analysis_dir();
        let load = |p: &std::path::Path| {
            let t0 = std::time::Instant::now();
            let r = super::load_file_in(&dir, p, "t".into(), String::new());
            (t0.elapsed().as_secs_f64() * 1000.0, r.map(|(_, took)| took.reused).unwrap_or(false))
        };
        let report = |name: &str, mut ms: Vec<f64>, reused: usize| {
            ms.sort_by(f64::total_cmp);
            let at = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
            println!("{name}: {} loads ({reused} with the stored analysis): median {:.0} ms, p90 {:.0} ms, worst {:.0} ms", ms.len(), at(0.5), at(0.9), at(1.0));
        };
        let one: Vec<(f64, bool)> = paths.iter().map(|p| load(p)).collect();
        report("one at a time", one.iter().map(|x| x.0).collect(), one.iter().filter(|x| x.1).count());
        let mut two = Vec::new();
        for pair in paths.chunks(2) {
            let r: Vec<(f64, bool)> = std::thread::scope(|s| pair.iter().map(|p| s.spawn(move || load(p))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
            two.extend(r);
        }
        report("two at once", two.iter().map(|x| x.0).collect(), two.iter().filter(|x| x.1).count());
    }

    /// HARVESTA_FILE: decode time on 1, 2 and 4 threads (best of 5 each).
    #[test]
    #[ignore = "env: requires HARVESTA_FILE"]
    fn decode_speed() {
        let p = std::path::PathBuf::from(std::env::var("HARVESTA_FILE").expect("HARVESTA_FILE"));
        for threads in [1, 2, 4] {
            let best = (0..5)
                .map(|_| {
                    let t0 = std::time::Instant::now();
                    super::decode_file_on(&p, super::Timeline::Traktor, threads).unwrap();
                    t0.elapsed().as_secs_f64() * 1000.0
                })
                .fold(f64::MAX, f64::min);
            println!("{threads} thread(s): {best:.0} ms");
        }
    }

    /// HARVESTA_FILE: what decoding that file costs (the process's working set before and after).
    #[test]
    #[ignore = "env: requires HARVESTA_FILE"]
    fn decode_memory() {
        let p = std::path::PathBuf::from(std::env::var("HARVESTA_FILE").expect("HARVESTA_FILE"));
        let before = crate::sys::process_rss_bytes().unwrap_or(0) as f64 / 1e6;
        let t0 = std::time::Instant::now();
        let t = super::load_file(&p, "t".into(), "a".into()).expect("decode");
        println!(
            "{}: {:.1} min, samples {:.1} MB (room for {:.1} MB), working set {:.1} -> {:.1} MB, {} ms",
            p.display(),
            t.seconds() / 60.0,
            t.data.len() as f64 * 4.0 / 1e6,
            t.data.capacity() as f64 * 4.0 / 1e6,
            before,
            crate::sys::process_rss_bytes().unwrap_or(0) as f64 / 1e6,
            t0.elapsed().as_millis()
        );
    }

    fn mp4box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    /// HV-104: the start of AAC/M4A music is read from iTunSMPB (first) or the edit list.
    #[test]
    fn aac_start_comes_from_itunsmpb_or_the_edit_list() {
        // iTunSMPB: delay 0x840 = 2112, padding 0x1CA, 100000 frames
        let text = b" 00000000 00000840 000001CA 00000000000186A0 00000000 00000000";
        let mut data = vec![0u8; 8];
        data.extend_from_slice(text);
        let ilst = mp4box(b"----", &[mp4box(b"mean", b"    com.apple.iTunes"), mp4box(b"name", b"    iTunSMPB"), mp4box(b"data", &data)].concat());
        let moov = mp4box(b"udta", &mp4box(b"meta", &[vec![0u8; 4], mp4box(b"ilst", &ilst)].concat()));
        assert_eq!(super::aac_start(&moov, 44100), Some((2112, Some(100000))));
        // an edit list: an empty edit (media time -1), then one starting at 1024
        let mut elst = vec![0u8, 0, 0, 0, 0, 0, 0, 2];
        for (dur, mt) in [(100u32, -1i32), (44100, 1024)] {
            elst.extend_from_slice(&dur.to_be_bytes());
            elst.extend_from_slice(&mt.to_be_bytes());
            elst.extend_from_slice(&[0, 1, 0, 0]);
        }
        let mut mdhd = vec![0u8; 12];
        mdhd.extend_from_slice(&44100u32.to_be_bytes());
        let trak = mp4box(b"trak", &[mp4box(b"edts", &mp4box(b"elst", &elst)), mp4box(b"mdia", &mp4box(b"mdhd", &mdhd))].concat());
        assert_eq!(super::aac_start(&trak, 44100), Some((1024, None)));
        assert_eq!(super::aac_start(&mp4box(b"udta", b"nothing"), 44100), None);
    }

    /// HV-104 (15 Nov 2026, the Traktor sitting): a 12 s M4A click track whose WAV original has clicks at 1, 2, 3 and 5 s
    /// decodes with its clicks on those frames (Traktor lines it up the same way), and the beat grid
    /// Harvesta finds for it is on the first click. Traktor's tempo for the sparse clicks (160.64 for the
    /// M4A, 160.00 for the WAV) is the analysis's guess on 4 clicks and is not something to match.
    #[test]
    fn an_m4a_click_track_keeps_its_clicks_on_the_wav_frames() {
        let p = std::env::temp_dir().join(format!("hv104-click-{}.m4a", std::process::id()));
        std::fs::write(&p, include_bytes!("../testdata/click_aac.m4a")).unwrap();
        let t = super::load_file_quiet(&p, "click".into(), String::new()).unwrap();
        let _ = std::fs::remove_file(&p);
        let hop = 441;
        let env: Vec<f32> = (0..t.frames / hop).map(|i| (i * hop..(i + 1) * hop).map(|f| t.frame(f).0.abs()).fold(0.0, f32::max)).collect();
        let onsets: Vec<usize> = (1..env.len()).filter(|&i| env[i] > 0.2 && env[i - 1] <= 0.2).map(|i| i * hop).collect();
        assert_eq!(onsets.len(), 4, "{onsets:?}");
        for (got, want) in onsets.iter().zip([44100usize, 88200, 132300, 220500]) {
            assert!((*got as i64 - want as i64).abs() <= hop as i64, "click at {got}, want {want}");
        }
        // within one 10 ms hop of the WAV's length (the AAC's padding is cut)
        assert!((t.frames as i64 - 529200).abs() < 1024, "{} frames", t.frames);
        // the grid sits on the first click (within a few ms), as the WAV's does
        let beat = t.beat_frames();
        let ph = ((44100.0 - t.grid_offset) / beat).rem_euclid(1.0);
        assert!(ph.min(1.0 - ph) * beat < 0.01 * t.sr as f64, "grid {} beat {beat}", t.grid_offset);
    }

    /// HV-104: a real M4A (ffmpeg's AAC encoder; 0.5 s of silence, then a 1 kHz tone; made for
    /// this test) starts its music at 22050 frames, not 1024 frames later.
    #[test]
    fn an_m4a_decodes_with_its_music_at_the_right_frame() {
        let p = std::env::temp_dir().join(format!("hv104-{}.m4a", std::process::id()));
        std::fs::write(&p, include_bytes!("../testdata/aac_onset_500ms.m4a")).unwrap();
        let onset = |tl| {
            let d = super::decode_file(&p, tl).unwrap();
            d.data.chunks_exact(2).position(|f| f[0].abs() > 0.15).unwrap()
        };
        let (traktor, gapless, raw) = (onset(super::Timeline::Traktor), onset(super::Timeline::Gapless), onset(super::Timeline::Raw));
        assert!((traktor as i64 - 22050).abs() < 64, "Traktor timeline onset {traktor}");
        assert_eq!(traktor, gapless);
        assert!(raw > traktor + 900, "raw keeps the priming: {raw} against {traktor}");
        let _ = std::fs::remove_file(&p);
    }

    /// An MPEG-1 Layer III 44.1 kHz stereo 128 kbit file made of `n` silent music frames, with a
    /// tag frame in front when `tag` is "Info" (with a LAME extension: delay 576, padding 1000) or
    /// "Xing" (no LAME extension).
    fn silent_mp3(tag: &str, n: usize) -> Vec<u8> {
        const FRAME: usize = 417; // 144 * 128000 / 44100, no padding bit
        let header = [0xFF, 0xFB, 0x90, 0x00];
        let mut out = Vec::new();
        if tag != "none" {
            let mut f = vec![0u8; FRAME];
            f[..4].copy_from_slice(&header);
            f[36..40].copy_from_slice(tag.as_bytes());
            f[40..44].copy_from_slice(&1u32.to_be_bytes()); // flags: frame count only
            f[44..48].copy_from_slice(&(n as u32 + 1).to_be_bytes());
            if tag == "Info" {
                let l = &mut f[48..];
                l[..9].copy_from_slice(b"LAME3.100");
                l[9] = 1; // revision
                let trim = (576u32 << 12) | 1000;
                l[21..24].copy_from_slice(&trim.to_be_bytes()[1..]);
                // the rest of the 36-byte extension and the tag CRC stay 0 (CRC 0 = not checked)
            }
            out.extend_from_slice(&f);
        }
        for _ in 0..n {
            let mut f = vec![0u8; FRAME];
            f[..4].copy_from_slice(&header);
            out.extend_from_slice(&f);
        }
        out
    }

    #[test]
    fn finds_the_tag_frame_of_an_mp3() {
        // MPEG 1 stereo: tag after the 32 byte side info; MPEG 2 stereo: after 17
        assert_eq!(super::mp3_tag_frame_in(&silent_mp3("Info", 3)), Some(1152));
        assert_eq!(super::mp3_tag_frame_in(&silent_mp3("Xing", 3)), Some(1152));
        assert_eq!(super::mp3_tag_frame_in(&silent_mp3("none", 3)), None);
        let mut m2 = vec![0u8; 200];
        m2[..4].copy_from_slice(&[0xFF, 0xF3, 0x90, 0x00]);
        m2[21..25].copy_from_slice(b"Xing");
        assert_eq!(super::mp3_tag_frame_in(&m2), Some(576));
        // junk before the first frame is skipped; a frame header that is not Layer III is not one
        let mut j = vec![0u8; 7];
        j.extend_from_slice(&silent_mp3("Info", 1));
        assert_eq!(super::mp3_tag_frame_in(&j), Some(1152));
        assert_eq!(super::mp3_tag_frame_in(&[0xFF, 0xFD, 0x90, 0x00, 0, 0, 0, 0]), None);
    }

    /// The Traktor timeline of an MP3 with a tag frame: the codec delay stays in (the gapless
    /// decode would cut it) and the tag frame comes first as silence. Measured on the user's
    /// collection (85 tagged MP3s that open with a kick): Traktor's first marker lies 51.7 ms after
    /// the first sound of the gapless decode, 0.5 ms after it in this timeline; for files with no tag
    /// frame the same difference is 0.4-1.5 ms either way. 1105 + 1152 samples are 51.2 ms.
    #[test]
    fn traktor_timeline_of_an_mp3_with_a_tag_frame() {
        use super::{Timeline, decode_file};
        let dir = std::env::temp_dir().join(format!("harvesta-mp3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 40;
        for (tag, lead) in [("Info", 1152), ("Xing", 1152), ("none", 0)] {
            let p = dir.join(format!("{tag}.mp3"));
            std::fs::write(&p, silent_mp3(tag, n)).unwrap();
            let raw = decode_file(&p, Timeline::Raw).unwrap();
            let gap = decode_file(&p, Timeline::Gapless).unwrap();
            let trk = decode_file(&p, Timeline::Traktor).unwrap();
            assert_eq!(raw.data.len() / 2, n * 1152, "{tag}: raw decode is every music frame");
            assert_eq!(trk.lead, lead, "{tag}");
            assert_eq!(trk.data.len() / 2, lead + n * 1152, "{tag}: Traktor timeline = tag frame + raw decode");
            if tag == "Info" {
                assert_eq!(gap.delay, Some(576 + 529));
                assert!(gap.data.len() / 2 <= n * 1152 - 1105, "gapless cuts the codec delay");
            } else {
                assert_eq!(gap.data.len(), raw.data.len(), "{tag}: no LAME tag, nothing to cut");
            }
            assert!(trk.data[..lead * 2].iter().all(|&v| v == 0.0));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decodes_file_from_env() {
        let Ok(p) = std::env::var("HARVESTA_TEST_FILE") else { return };
        let t0 = std::time::Instant::now();
        let dir = scratch("decodes-from-env");
        let (t, _) = super::load_file_in(&dir, std::path::Path::new(&p), "t".into(), "a".into()).expect("decode");
        let _ = std::fs::remove_dir_all(&dir);
        let tags = crate::tags::read(std::path::Path::new(&p));
        eprintln!("decoded {:.1}s of audio at {} Hz in {:?}; bpm {:.2}; title {:?} artist {:?}", t.seconds(), t.sr, t0.elapsed(), t.bpm, tags.title, tags.artist);
    }

    // ------------------------------------------------------------ saved analysis

    /// A folder of its own for one test, empty.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("harvesta-track-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A 16 bit stereo WAV file of interleaved samples.
    fn write_wav(p: &std::path::Path, sr: u32, data: &[f32]) {
        let pcm: Vec<u8> = data.iter().flat_map(|&v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        let mut o = Vec::new();
        o.extend_from_slice(b"RIFF");
        o.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        o.extend_from_slice(b"WAVEfmt ");
        o.extend_from_slice(&16u32.to_le_bytes());
        o.extend_from_slice(&1u16.to_le_bytes()); // PCM
        o.extend_from_slice(&2u16.to_le_bytes());
        o.extend_from_slice(&sr.to_le_bytes());
        o.extend_from_slice(&(sr * 4).to_le_bytes());
        o.extend_from_slice(&4u16.to_le_bytes());
        o.extend_from_slice(&16u16.to_le_bytes());
        o.extend_from_slice(b"data");
        o.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        o.extend_from_slice(&pcm);
        std::fs::write(p, o).unwrap();
    }

    #[test]
    fn automatic_finds_174_where_standard_halves_it_and_keeps_90() {
        // rc.40 BPM Range Automatic (manual 7549-7556: Drum and Bass at 170, not 85)
        let kicks = |bpm: f64| crate::autogrid::test_kicks(bpm, 0.31, 0.01, 40.0, 44100);
        let std_ = |bpm: f64| super::with_bpm_range(Some((85.0, 170.0)), || super::analyse("t".into(), "a".into(), 44100, kicks(bpm)).bpm);
        let auto = |bpm: f64| super::with_automatic(|| super::analyse("t".into(), "a".into(), 44100, kicks(bpm)).bpm);
        assert!((std_(174.0) - 87.0).abs() < 0.05, "standard {}", std_(174.0));
        assert!((auto(174.0) - 174.0).abs() < 0.05, "automatic {}", auto(174.0));
        for b in [90.0, 124.0, 128.0, 140.0, 160.0] {
            let got = auto(b);
            assert!((got - b).abs() < 0.05, "automatic at {b}: {got}");
        }
        // a bare click on every beat at 62 is as much 124 with every other beat silent: the
        // preference takes the octave nearer 125 (Standard gives 124 too)
        assert!((auto(62.0) - 124.0).abs() < 0.05, "automatic at 62: {}", auto(62.0));
        assert!((std_(62.0) - 124.0).abs() < 0.05);
        // the preference itself: 1 at 125, symmetric in octaves
        assert!((super::auto_weight(125.0) - 1.0).abs() < 1e-12);
        assert!((super::auto_weight(250.0) - super::auto_weight(62.5)).abs() < 1e-12);
    }

    #[test]
    fn the_bpm_range_setting_reads_automatic() {
        assert_eq!(super::bpm_preset_from("Automatic"), super::BPM_AUTOMATIC);
        assert_eq!(super::bpm_preset_from(&super::BPM_AUTOMATIC.to_string()), super::BPM_AUTOMATIC);
        assert_eq!(super::bpm_preset_from("2"), 2);
        assert_eq!(super::bpm_preset_from("99"), super::BPM_AUTOMATIC);
    }

    /// A WAV file of kicks at `bpm`, `secs` long.
    fn song(dir: &std::path::Path, name: &str, bpm: f64, secs: f64) -> std::path::PathBuf {
        let p = dir.join(name);
        write_wav(&p, 44100, &crate::autogrid::test_kicks(bpm, 0.31, 0.01, secs, 44100));
        p
    }

    /// Move a file's modified time on, as an edit in another program would.
    fn touch(p: &std::path::Path) {
        let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
        f.set_modified(std::fs::metadata(p).unwrap().modified().unwrap() + std::time::Duration::from_secs(10)).unwrap();
    }

    /// Everything a deck gets from a loaded track is the same, to the last bit.
    fn assert_same_track(a: &Track, b: &Track) {
        assert_eq!((&a.title, &a.artist, a.sr, a.frames), (&b.title, &b.artist, b.sr, b.frames));
        assert_eq!(a.bpm.to_bits(), b.bpm.to_bits(), "bpm");
        assert_eq!(a.grid_offset.to_bits(), b.grid_offset.to_bits(), "grid");
        assert_eq!(a.auto_bpm.to_bits(), b.auto_bpm.to_bits(), "auto bpm");
        assert_eq!(a.auto_grid.to_bits(), b.auto_grid.to_bits(), "auto grid");
        assert_eq!(a.key, b.key, "key");
        assert!(a.data == b.data, "samples");
        assert!(a.wave == b.wave, "waveform");
    }

    use super::{LoadTook, Track, load_file_in, load_label, load_logged};

    #[test]
    fn a_reused_analysis_gives_the_same_track_as_a_full_one() {
        let dir = scratch("same-track");
        let p = song(&dir, "a.wav", 126.5, 24.0);
        let (full, f) = load_file_in(&dir, &p, "T".into(), "A".into()).unwrap();
        assert!(!f.reused, "nothing was saved for this file yet");
        assert!((full.bpm - 126.5).abs() < 0.5, "the test song is found at {}", full.bpm);
        let (fast, r) = load_file_in(&dir, &p, "T".into(), "A".into()).unwrap();
        assert!(r.reused, "the saved analysis is used the second time");
        assert_same_track(&full, &fast);
        // what the collection stores from the track (tempo, grid, key, gain, overview stripe)
        // is the same as well
        let (a, b) = (crate::library::result_of(&full), crate::library::result_of(&fast));
        assert_eq!((a.bpm.to_bits(), a.grid_secs.to_bits(), a.key, a.gain_db.to_bits()), (b.bpm.to_bits(), b.grid_secs.to_bits(), b.key, b.gain_db.to_bits()));
        assert!(a.stripe == b.stripe);
        // and a song's own copy of the analysis is not mixed up with another song's
        let q = song(&dir, "b.wav", 110.0, 24.0);
        let (other, o) = load_file_in(&dir, &q, "T".into(), "A".into()).unwrap();
        assert!(!o.reused);
        assert!((other.bpm - 110.0).abs() < 0.5, "found {}", other.bpm);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_changed_is_analysed_again() {
        let dir = scratch("changed");
        let p = song(&dir, "a.wav", 126.5, 24.0);
        let load = |p: &std::path::Path| load_file_in(&dir, p, "T".into(), "A".into()).unwrap();
        assert!(!load(&p).1.reused);
        assert!(load(&p).1.reused);
        // the same size, other music: only the modified time says so
        std::fs::write(&p, std::fs::read(song(&dir, "b.wav", 110.0, 24.0)).unwrap()).unwrap();
        touch(&p);
        let (t, took) = load(&p);
        assert!(!took.reused, "modified time changed");
        assert!((t.bpm - 110.0).abs() < 0.5, "the new music is analysed, not the old tempo: {}", t.bpm);
        assert!(load(&p).1.reused);
        // a longer file
        std::fs::write(&p, std::fs::read(song(&dir, "c.wav", 110.0, 30.0)).unwrap()).unwrap();
        assert!(!load(&p).1.reused, "size changed");
        // only the modified time moved
        assert!(load(&p).1.reused);
        touch(&p);
        assert!(!load(&p).1.reused);
        // a file that is gone
        std::fs::remove_file(&p).unwrap();
        assert!(load_file_in(&dir, &p, "T".into(), "A".into()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-012: a load with a stored analysis does no analysis work, of any version; the older ones are counted.
    #[test]
    fn a_load_with_a_stored_analysis_runs_no_analyser_whatever_its_version() {
        let count = || super::ANALYSES.with(|c| c.get());
        let dir = std::env::temp_dir().join(format!("harvesta-loadfix-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sr = 44100u32;
        let n = sr as usize * 20;
        let mut pcm = Vec::with_capacity(n * 4);
        for i in 0..n {
            let s = if i % (sr as usize / 2) < 400 { ((i as f32 * 0.3).sin() * 20000.0) as i16 } else { 0 };
            pcm.extend_from_slice(&s.to_le_bytes());
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        for v in [1u16, 2] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 4).to_le_bytes());
        for v in [4u16, 16] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        let song = dir.join("clicks.wav");
        std::fs::write(&song, wav).unwrap();
        let cache = dir.join("Analysis");
        let before = count();
        let (first, took) = super::load_file_in(&cache, &song, "T".into(), "A".into()).unwrap();
        assert!(!took.reused);
        assert_eq!(count(), before + 1, "the first load analyses once");
        // the second load: stored tempo, grid, key and waveform; nothing is computed
        let (second, took) = super::load_file_in(&cache, &song, "T".into(), "A".into()).unwrap();
        assert!(took.reused);
        assert_eq!(count(), before + 1, "a load with a stored analysis analyses nothing");
        assert_eq!((first.bpm, first.grid_offset, first.key, first.wave.len()), (second.bpm, second.grid_offset, second.key, second.wave.len()));
        assert_eq!(first.wave, second.wave, "the stored waveform is the one computed");
        // an older analysis (and an older waveform file missing) is used as it is, and counted
        let f = super::saved_file(&cache, &song);
        let text = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, text.replace(&format!("version={}
", super::ANALYSIS_VERSION), "version=1
")).unwrap();
        assert_eq!(super::older_in(&cache), 1);
        let (third, took) = super::load_file_in(&cache, &song, "T".into(), "A".into()).unwrap();
        assert!(took.reused, "an older analysis is reused");
        assert_eq!(count(), before + 1);
        assert_eq!(third.bpm, first.bpm);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-113: the waveform made on several threads is the one a single pass makes (same columns, same envelope),
    /// to what the followers' memory of the last second leaves.
    #[test]
    fn the_waveform_made_in_parts_equals_the_one_pass() {
        let sr = 44100u32;
        let frames = sr as usize * 90;
        let mut rng = 7u32;
        let data: Vec<f32> = (0..frames * 2)
            .map(|i| {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = (rng >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
                let t = (i / 2) as f32 / sr as f32;
                // a beat every half second, a bass line and noise: loud and quiet parts
                let kick = (-((t * 2.0).fract() * 14.0)).exp() * (t * 2.0 * std::f32::consts::PI * 55.0).sin();
                0.5 * kick + 0.05 * n + 0.2 * (t * 0.5).sin() * n
            })
            .collect();
        let (w1, e1) = super::wave_part(&data, sr, 0, frames, 0);
        let (w2, e2) = super::waveform_and_envelope(&data, sr);
        assert_eq!((w1.len(), e1.len()), (w2.len(), e2.len()));
        let mut worst = 0.0f32;
        for (a, b) in w1.iter().zip(&w2) {
            for k in 0..6 {
                worst = worst.max((a[k] - b[k]).abs() / a[k].abs().max(1e-3));
            }
        }
        assert!(worst < 0.01, "the columns differ by up to {worst}");
        for (a, b) in e1.iter().zip(&e2) {
            assert!((a - b).abs() <= 0.01 * a.abs().max(1e-3), "{a} {b}");
        }
    }

    #[test]
    fn another_tempo_range_or_analysis_version_is_analysed_again() {
        let dir = scratch("range");
        let p = song(&dir, "a.wav", 126.5, 24.0);
        let load = || load_file_in(&dir, &p, "T".into(), "A".into()).unwrap();
        let (std_range, _) = load();
        assert!(load().1.reused);
        // the Analyze dialog can ask for another range: the answer is a different one (half time)
        let (slow, took) = super::with_bpm_range(Some((60.0, 120.0)), load);
        assert!(!took.reused);
        assert!((slow.bpm * 2.0 - std_range.bpm).abs() < 1.0, "{} against {}", slow.bpm, std_range.bpm);
        assert!(super::with_bpm_range(Some((60.0, 120.0)), load).1.reused);
        // an analysis saved by another version of the analysis
        let (again, _) = load();
        assert_same_track(&std_range, &again);
        let f = super::saved_file(&dir, &p);
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains(&format!("version={}\n", super::ANALYSIS_VERSION)));
        std::fs::write(&f, text.replace(&format!("version={}\n", super::ANALYSIS_VERSION), &format!("version={}\n", super::ANALYSIS_VERSION + 1))).unwrap();
        assert!(!load().1.reused);
        assert!(load().1.reused, "and the new analysis is saved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_saved_analysis_is_not_used() {
        let dir = scratch("damaged");
        let p = song(&dir, "a.wav", 126.5, 24.0);
        let load = || load_file_in(&dir, &p, "T".into(), "A".into()).unwrap();
        let (full, _) = load();
        let f = super::saved_file(&dir, &p);
        let good = std::fs::read_to_string(&f).unwrap();
        let bits = |line: &str| good.lines().find(|l| l.starts_with(line)).unwrap().to_string();
        let bad = [
            String::new(),
            "rubbish".to_string(),
            good[..good.len() / 2].to_string(),
            good.replace("#END\n", ""),
            good.replace(&bits("bpm="), "bpm=7ff8000000000000"), // NaN
            good.replace(&bits("bpm="), "bpm=0000000000000000"),
            good.replace(&bits("key="), "key=99"),
            good.replace(&bits("key="), "key=x"),
            good.replace(&bits("grid="), "grid=zz"),
            good.replace("frames=", "frames=1"),
            good.replace("#DECKS-ANALYSIS 1", "#DECKS-ANALYSIS 2"),
        ];
        for (i, text) in bad.iter().enumerate() {
            std::fs::write(&f, text).unwrap();
            let (t, took) = load();
            assert!(!took.reused, "damaged copy {i} was used");
            assert_same_track(&full, &t);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_song_without_a_key_keeps_none_when_reused() {
        let dir = scratch("nokey");
        // too short for a key (under two 8192 frame windows) but long enough to decode
        let p = dir.join("short.wav");
        write_wav(&p, 44100, &vec![0.0; 2 * 10000]);
        let (a, _) = load_file_in(&dir, &p, "T".into(), "A".into()).unwrap();
        let (b, took) = load_file_in(&dir, &p, "T".into(), "A".into()).unwrap();
        assert!(took.reused && a.key.is_none());
        assert_same_track(&a, &b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_load_is_logged_with_its_time_and_whether_the_analysis_was_reused() {
        let dir = scratch("logged");
        let p = song(&dir, "a.wav", 126.5, 24.0);
        let _ = crate::health::take_events();
        load_logged(&dir, &p, "Song".into(), "Band".into()).unwrap();
        load_logged(&dir, &p, "Song".into(), "Band".into()).unwrap();
        let ev = crate::health::take_events();
        assert_eq!(ev.len(), 2, "{ev:?}");
        assert!(ev.iter().all(|e| e.0 == "track_load" && e.1.starts_with("Band - Song: ") && e.1.contains(" ms (decode ")), "{ev:?}");
        assert!(ev[0].1.ends_with("analysed in full"), "{}", ev[0].1);
        assert!(ev[1].1.ends_with("stored analysis reused"), "{}", ev[1].1);
        // the background analysis stays out of the health log
        load_file_in(&dir, &p, String::new(), String::new()).unwrap();
        assert!(crate::health::take_events().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_log_line_reads_like_a_sentence() {
        let took = LoadTook { decode: std::time::Duration::from_millis(250), analysis: std::time::Duration::from_millis(162), reused: true };
        assert_eq!(took.describe("Artist - Title"), "Artist - Title: 412 ms (decode 250 ms, analysis 162 ms), stored analysis reused");
        let p = std::path::Path::new(r"C:\Music\Some Song.mp3");
        assert_eq!(load_label(p, "Title", "Artist"), "Artist - Title");
        assert_eq!(load_label(p, "Title", " "), "Title");
        assert_eq!(load_label(p, "", "Artist"), "Artist");
        assert_eq!(load_label(p, "", ""), "Some Song.mp3");
    }

    /// What reusing the saved analysis saves, in numbers: loads one song in full and then again
    /// with its analysis saved, and prints both times. Run it with
    /// `cargo test --release load_time -- --ignored --nocapture`; `HARVESTA_TEST_FILE` names the song
    /// (a ten minute synthetic one otherwise).
    #[test]
    #[ignore = "perf-gate: cache reuse timing benchmark"]
    fn load_time_full_vs_reused() {
        let dir = scratch("timing");
        let p = match std::env::var("HARVESTA_TEST_FILE") {
            Ok(p) => std::path::PathBuf::from(p),
            Err(_) => song(&dir, "ten-minutes.wav", 126.5, 600.0),
        };
        eprintln!("file: {}", p.display());
        let mut full = Vec::new();
        let mut reused = Vec::new();
        for _ in 0..3 {
            let _ = std::fs::remove_dir_all(&dir.join("cache"));
            let (a, f) = load_file_in(&dir.join("cache"), &p, "T".into(), "A".into()).unwrap();
            let (b, r) = load_file_in(&dir.join("cache"), &p, "T".into(), "A".into()).unwrap();
            assert!(!f.reused && r.reused);
            assert_same_track(&a, &b);
            eprintln!("  {:.0} s of audio, bpm {:.2}, key {:?}", a.seconds(), a.bpm, a.key);
            eprintln!("  full:   {}", f.describe("load"));
            eprintln!("  reused: {}", r.describe("load"));
            full.push(f.decode + f.analysis);
            reused.push(r.decode + r.analysis);
        }
        full.sort();
        reused.sort();
        eprintln!("median of 3: full {} ms, reused {} ms", full[1].as_millis(), reused[1].as_millis());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
pub(crate) fn write_test_wav(path: &Path, secs: usize, hz: f32) {

    let sr = 44100u32;
    let n = secs * sr as usize;
    let mut b = Vec::with_capacity(44 + n * 2);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&((36 + n * 2) as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&[1, 0, 1, 0]);
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 2).to_le_bytes());
    b.extend_from_slice(&[2, 0, 16, 0]);
    b.extend_from_slice(b"data");
    b.extend_from_slice(&((n * 2) as u32).to_le_bytes());
    for i in 0..n {
        // a click on every half second over a quiet tone: something for the tempo search
        let click = if i % (sr as usize / 2) < 200 { 0.8 } else { 0.0 };
        let v = (0.1 * (hz * i as f32 * std::f32::consts::TAU / sr as f32).sin() + click).clamp(-1.0, 1.0);
        b.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

#[cfg(test)]
mod reanalyse_one_tests {
    use super::*;

    /// `--script` "analyse <path>": the file is saved (analysis and waveform) at the current version
    /// and a second file's saved analysis is left as it was; "preparewaves" makes a missing waveform.
    #[test]
    fn analysing_one_file_saves_it_and_touches_no_other() {
        // a folder no earlier run can have used: a process id comes round again, and the saved analysis of a file in a
        // reused folder would still be there (the analysis folder is not the test's own)
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
        let d = std::env::temp_dir().join(format!("hv-reanalyse-one-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        write_test_wav(&a, 8, 220.0);
        write_test_wav(&b, 8, 330.0);
        assert_eq!(saved_analysis_version(&a), None);
        assert!(reanalyse_file(&a).is_some());
        assert_eq!(saved_analysis_version(&a), Some(CURRENT_ANALYSIS_VERSION));
        assert!(has_saved_wave(&a));
        assert_eq!(saved_analysis_version(&b), None, "no other track is touched");
        assert!(!has_saved_wave(&b));
        std::fs::remove_file(wave_file(&analysis_dir(), &a)).unwrap();
        let p = std::sync::Arc::new(ReanalyseProgress::default());
        start_prepare_waves(vec![a.clone(), b.clone()], p.clone());
        let t0 = std::time::Instant::now();
        while (p.running.load(std::sync::atomic::Ordering::Relaxed) || t0.elapsed().as_millis() < 50) && t0.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(p.total.load(std::sync::atomic::Ordering::Relaxed), 1, "only a (b has no analysis)");
        assert!(has_saved_wave(&a) && !has_saved_wave(&b));
        assert!(reanalyse_file(&d.join("gone.wav")).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// HV-144(b), with a long song of the user's (`HV_STREAM_FILE`): with nothing saved the load takes the streamed path and is quick
    /// (a blank waveform, no analysis); the streamed waveform pass makes the whole decode's columns; the whole-song analysis the
    /// background job runs finds what a whole load finds; and the upgraded track has them. Not run by default.
    #[test]
    #[ignore = "env: requires HV_STREAM_FILE"]
    fn a_long_song_loads_streamed_at_once_and_its_analysis_equals_the_whole_songs() {
        let Ok(p) = std::env::var("HV_STREAM_FILE") else { return };
        let path = Path::new(&p);
        let dir = std::env::temp_dir().join(format!("hv-stream-an-{}", std::process::id()));
        let t0 = Instant::now();
        let (st, _) = load_file_in(&dir, path, "t".into(), "a".into()).unwrap();
        let took = t0.elapsed();
        eprintln!("streamed load with nothing saved: {took:?}");
        assert!(st.stream.is_some() && st.data.is_empty());
        assert!(took < Duration::from_secs(1), "plays within 1 s of the load: {took:?}");
        let whole = decode_file(path, Timeline::Traktor).unwrap();
        assert_eq!(st.frames, whole.data.len() / 2);
        // the streamed waveform pass: the whole decode's columns
        let mut src = crate::stream::FileSource::open(path, Timeline::Traktor).unwrap();
        let sw = streamed_wave(&mut src, st.sr, st.frames);
        let (w, _) = waveform_and_envelope(&whole.data, whole.sr);
        assert_eq!(sw.len(), w.len());
        let worst = sw.iter().zip(&w).map(|(a, b)| (0..6).map(|k| (a[k] - b[k]).abs()).fold(0.0f32, f32::max)).fold(0.0f32, f32::max);
        eprintln!("worst column difference {worst}");
        assert!(worst < 1e-3, "{worst}");
        // the analysis the background job makes (reanalyse_file, saving into the real analysis folder is avoided: same maths on the whole decode)
        let whole_t = analyse_with_wave(String::new(), String::new(), whole.sr, whole.data, None, None);
        let again = load_file_quiet(path, "t".into(), "a".into()).unwrap();
        assert_eq!((whole_t.auto_bpm, whole_t.auto_grid, whole_t.key), (again.auto_bpm, again.auto_grid, again.key), "the whole-song analysis is the one a whole load makes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-144(b): a song of 10 minutes or less takes the whole-song path unchanged: all of it in `data`, no stream.
    #[test]
    fn a_short_song_loads_whole_with_no_stream() {
        let sr = 44100u32;
        let n = sr as usize * 20;
        let mut b: Vec<u8> = Vec::new();
        b.extend(b"RIFF");
        b.extend(((36 + n * 4) as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(sr.to_le_bytes());
        b.extend((sr * 4).to_le_bytes());
        b.extend(4u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(((n * 4) as u32).to_le_bytes());
        for i in 0..n {
            let v = ((i as f32 * 0.05).sin() * 8000.0) as i16;
            b.extend(v.to_le_bytes());
            b.extend(v.to_le_bytes());
        }
        let dir = std::env::temp_dir().join(format!("hv-short-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("short.wav");
        std::fs::write(&p, &b).unwrap();
        let (t, _) = load_file_in(&dir.join("an"), &p, "t".into(), "a".into()).unwrap();
        assert!(t.stream.is_none());
        assert_eq!(t.data.len(), n * 2);
        assert_eq!(t.frames, n);
        let _ = std::fs::remove_dir_all(&dir);
    }


    /// HV-144(b)/HV-142, with a long song (`HV_STREAM_FILE`): the memory the whole-song analysis job takes (process peak commit
    /// before and after `reanalyse_file`, which saves into the real analysis folder). Not run by default.
    #[test]
    #[ignore = "env: requires HV_STREAM_FILE"]
    fn the_whole_song_analysis_of_a_long_song_memory_peak() {
        let Ok(p) = std::env::var("HV_STREAM_FILE") else { return };
        let before = crate::sys::process_peak_commit_bytes().unwrap_or(0);
        let t0 = Instant::now();
        let r = reanalyse_file(Path::new(&p)).expect("analysed");
        let after = crate::sys::process_peak_commit_bytes().unwrap_or(0);
        eprintln!("whole-song analysis: {:.1} s, bpm {:.2}, peak commit {:.2} -> {:.2} GB", t0.elapsed().as_secs_f64(), r.0.bpm, before as f64 / 1e9, after as f64 / 1e9);
    }


    /// HV-144(b) identity test for the "mono at half the rate" analysis shortcut: for the songs in `HV_SONG_DIR` (up to 12, the first
    /// found), the tempo, grid and key of the whole decode against those of the same song made mono and decimated by 2. The
    /// shortcut is taken only if every song agrees (bpm to 0.01, grid to 2 ms, the same key). Not run by default.
    #[test]
    #[ignore = "env: requires HV_SONG_DIR"]
    fn mono_at_half_rate_analysis_identity() {
        let Ok(dir) = std::env::var("HV_SONG_DIR") else { return };
        let mut files = Vec::new();
        fn walk(d: &Path, out: &mut Vec<PathBuf>, n: usize) {
            if let Ok(rd) = std::fs::read_dir(d) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out, n);
                    } else if out.len() < n && p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("mp3") || x.eq_ignore_ascii_case("m4a") || x.eq_ignore_ascii_case("flac")) && std::fs::metadata(&p).is_ok_and(|m| (3_000_000..15_000_000).contains(&m.len())) {
                        out.push(p);
                    }
                }
            }
        }
        walk(Path::new(&dir), &mut files, 12);
        let mut bad = 0;
        for f in &files {
            let Ok(d) = decode_file(f, Timeline::Traktor) else { continue };
            let full = analyse_with_wave(String::new(), String::new(), d.sr, d.data.clone(), None, None);
            // mono, decimated by 2 (the mean of each pair, which is a crude low-pass), kept as stereo with equal channels
            let half: Vec<f32> = d.data.chunks_exact(4).flat_map(|c| { let m = 0.25 * (c[0] + c[1] + c[2] + c[3]); [m, m] }).collect();
            let low = analyse_with_wave(String::new(), String::new(), d.sr / 2, half, None, None);
            let (gf, gl) = (full.auto_grid / d.sr as f64, low.auto_grid / (d.sr / 2) as f64);
            let period = 60.0 / full.auto_bpm;
            let dg = ((gf - gl) + period / 2.0).rem_euclid(period) - period / 2.0;
            let ok = (full.auto_bpm - low.auto_bpm).abs() < 0.01 && dg.abs() < 0.002 && full.key == low.key;
            eprintln!("{}: bpm {:.3} vs {:.3}, grid diff {:.1} ms, key {:?} vs {:?}: {}", f.file_name().unwrap().to_string_lossy(), full.auto_bpm, low.auto_bpm, dg * 1000.0, full.key, low.key, if ok { "same" } else { "DIFFERENT" });
            if !ok {
                bad += 1;
            }
        }
        eprintln!("{} songs, {bad} different", files.len());
    }


    /// Prints the length a long file is given by the container (`probe_seconds`), by the streamed reader and by the whole decode.
    #[test]
    #[ignore = "env: requires HV_STREAM_FILE"]
    fn long_file_lengths() {
        let Ok(p) = std::env::var("HV_STREAM_FILE") else { return };
        let path = Path::new(&p);
        let probe = probe_seconds(path);
        let src = crate::stream::FileSource::open(path, Timeline::Traktor).unwrap();
        use crate::stream::ChunkSource;
        let whole = decode_file(path, Timeline::Traktor).unwrap();
        eprintln!("probe {probe:?} s; stream {} frames at {} = {:.1} s; whole {} frames at {} = {:.1} s", src.frames(), src.sr(), src.frames() as f64 / src.sr() as f64, whole.data.len() / 2, whole.sr, whole.data.len() as f64 / 2.0 / whole.sr as f64);
    }

}
/// How many stems were decoded straight to 16-bit (decode_file_i16) in this run: the Stem Deck load own path.
pub static I16_DECODES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
