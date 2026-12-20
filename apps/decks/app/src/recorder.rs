//! Mix recorder (AUDIO RECORDER): writes the record bus to 16-bit stereo WAV files. CUT closes the
//! file and goes on seamlessly in a new one, and a file is split the same way when it reaches
//! Preferences > Mix Recorder > Split File at Size (manual 920-929, 4745-4757, 7307-7309).
//!
//! Where the files go (HV-050): never inside a music folder (the user's Music folder, the chosen
//! music folders and every folder holding a collection track); the default is
//! Documents\Harvesta\Recordings.
//!
//! Source (Preferences > Mix Recorder > Source, manual 7294-7301): Internal records Harvesta's
//! record bus; External records an input pair of the sound card (External Input), e.g. the
//! Xone:DB2's own mix returned over USB in External mixing mode (HV-031). The audio supervisor
//! opens that input with the output, on the same ASIO driver (audio.rs); its callback only copies
//! samples into a lock-free ring (`capture_block`), and a pump thread here moves them on to the
//! writer.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Split File at Size: the largest (and default) size in MB (Recording.Splitsize = 2048,
/// sub_140c04fe0; manual 7309).
pub const MAX_SPLIT_MB: u32 = 2048;
const HEADER: u64 = 44;

pub enum RecMsg {
    /// Interleaved stereo samples.
    Data(Vec<f32>),
    /// Finish this file and go on in a new one.
    Cut,
}

/// What the user interface sees of a running recording.
#[derive(Clone)]
pub struct RecInfo {
    /// The file being written now.
    pub path: Arc<Mutex<PathBuf>>,
    /// Bytes in that file (header included).
    pub bytes: Arc<AtomicU64>,
    /// Files finished so far.
    pub done: Arc<Mutex<Vec<PathBuf>>>,
    /// HV-126: the length of each finished file in frames, in the same order (for the .cue sheets).
    pub frames: Arc<Mutex<Vec<u64>>>,
    /// The writer has finished its last file (header written) and stopped, however it ended.
    pub finished: Arc<std::sync::atomic::AtomicBool>,
    /// First write/header/split error encountered by the writer thread, if any.
    pub error: Arc<Mutex<Option<String>>>,
}

/// Sets the writer's `finished` flag when the writer thread ends, on every way out of it.
struct FinishedOnDrop(Arc<std::sync::atomic::AtomicBool>);
impl Drop for FinishedOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn clean_name(prefix: &str) -> String {
    let clean: String = prefix.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect();
    if clean.trim().is_empty() { "Mix".to_string() } else { clean.trim().to_string() }
}

/// A file name not used yet: "Mix 2026-11-04 18-04-05.wav", then "... (2).wav".
fn new_path(dir: &Path, name: &str) -> PathBuf {
    let base = format!("{name} {}", timestamp());
    let mut p = dir.join(format!("{base}.wav"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{base} ({n}).wav"));
        n += 1;
    }
    p
}

// ---- the folder (HV-050) ---------------------------------------------------------------------

/// The default folder for mix recordings: `Documents\Harvesta\Recordings`, outside Music.
pub fn default_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    PathBuf::from(home).join("Documents").join("Harvesta").join("Recordings")
}

/// The music folders: the user's Music folder, the folders chosen as music folders, and every
/// folder holding a track of the collection (each once).
pub fn music_folders(entries: &[crate::library::Entry], chosen: &[PathBuf]) -> Vec<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let mut v: Vec<PathBuf> = home.map(|h| PathBuf::from(h).join("Music")).into_iter().collect();
    v.extend(chosen.iter().cloned());
    let mut seen: std::collections::HashSet<String> = v.iter().map(|p| path_key(p)).collect();
    // rc.33 (rc.32 review item 11): Harvesta's own mix recordings in the collection (a recording
    // loaded on a deck joins it) do not make their folder a music folder; else the Recordings
    // folder refused itself
    for e in entries.iter().filter(|e| e.in_collection && !e.path.as_deref().is_some_and(is_recording_file)) {
        if let Some(d) = e.path.as_ref().and_then(|p| p.parent()) {
            if !d.as_os_str().is_empty() && seen.insert(path_key(d)) {
                v.push(d.to_path_buf());
            }
        }
    }
    v
}

/// A file the Mix Recorder wrote: "<name> YYYY-MM-DD HH-MM-SS.wav", or with " (n)" after it
/// (`new_path`).
pub fn is_recording_file(p: &Path) -> bool {
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        return false;
    }
    let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { return false };
    // drop a " (n)" ending
    let stem = match stem.rfind(" (") {
        Some(i) if stem.ends_with(')') && stem[i + 2..stem.len() - 1].chars().all(|c| c.is_ascii_digit()) => stem[..i].to_string(),
        _ => stem,
    };
    // the last 19 characters: "YYYY-MM-DD HH-MM-SS", after a name and a space
    let b = stem.as_bytes();
    if b.len() < 21 || b[b.len() - 20] != b' ' {
        return false;
    }
    let t = &b[b.len() - 19..];
    [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18].iter().all(|&i| t[i].is_ascii_digit()) && t[4] == b'-' && t[7] == b'-' && t[10] == b' ' && t[13] == b'-' && t[16] == b'-'
}

/// A path as Windows compares it: its components without case, `.` and `..` resolved.
fn path_key(p: &Path) -> String {
    use std::path::Component;
    let mut parts: Vec<String> = Vec::new();
    for c in p.components() {
        match c {
            Component::CurDir | Component::RootDir => {}
            Component::ParentDir => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            other => parts.push(other.as_os_str().to_string_lossy().to_lowercase()),
        }
    }
    parts.join("/")
}

/// The music folder `dir` is in (or is), if any. The paths are compared as Windows resolves them
/// (`library::inside_music_folder`: junctions, symlinks, 8.3 short names, verbatim and UNC forms,
/// relative paths and case), not as the text happens to be written.
pub fn inside_music<'a>(dir: &Path, music: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let found = crate::library::inside_music_folder(dir, music)?;
    music.iter().find(|m| **m == found)
}

/// The plain reason recordings may not go in `dir`, or None when they may.
pub fn refusal(dir: &Path, music: &[PathBuf]) -> Option<String> {
    inside_music(dir, music).map(|m| {
        format!(
            "Recordings can't go in {}: it is inside your music folder {}, which DECKS never changes. Choose another folder in Preferences > Mix Recorder > Directory (for example {}).",
            dir.to_string_lossy(),
            m.to_string_lossy(),
            default_folder().to_string_lossy()
        )
    })
}

// ---- the writer ------------------------------------------------------------------------------

/// Start a writer thread. `split_bytes` is the largest file size (0 = 2048 MB). Dropping the
/// returned sender (and its clone in the engine) finishes the last file.
pub fn start(dir: &Path, prefix: &str, sr: u32, split_bytes: u64) -> Result<(Sender<RecMsg>, RecInfo), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = clean_name(prefix);
    let first = new_path(dir, &name);
    let file = File::create(&first).map_err(|e| e.to_string())?;
    let limit = if split_bytes == 0 { MAX_SPLIT_MB as u64 * 1024 * 1024 } else { split_bytes.max(HEADER + 4) }.min(MAX_SPLIT_MB as u64 * 1024 * 1024);
    let (tx, rx): (Sender<RecMsg>, Receiver<RecMsg>) = channel();
    let info = RecInfo { path: Arc::new(Mutex::new(first)), bytes: Arc::new(AtomicU64::new(HEADER)), done: Arc::new(Mutex::new(Vec::new())), frames: Arc::new(Mutex::new(Vec::new())), finished: Arc::new(std::sync::atomic::AtomicBool::new(false)), error: Arc::new(Mutex::new(None)) };
    let inf = info.clone();
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        let _finished = FinishedOnDrop(inf.finished.clone());
        let set_err = |msg: String| {
            crate::health::event("recorder", &msg);
            if let Ok(mut e) = inf.error.lock() {
                if e.is_none() {
                    *e = Some(msg);
                }
            }
        };
        let mut w = BufWriter::new(file);
        if let Err(e) = write_header(&mut w, sr, 0) {
            let p = inf.path.lock().unwrap().to_string_lossy().into_owned();
            set_err(format!("Recording WAV header write failed for {p}: {e}"));
            return;
        }
        let mut data: u64 = 0;
        let finish = |w: BufWriter<File>, data: u64| -> Result<(), String> {
            let mut w = w;
            w.flush().map_err(|e| format!("flush failed: {e}"))?;
            let mut f = w.into_inner().map_err(|e| format!("flush failed: {}", e.error()))?;
            f.seek(SeekFrom::Start(0)).map_err(|e| format!("seek failed: {e}"))?;
            write_header(&mut f, sr, data.min(u32::MAX as u64 - 64) as u32).map_err(|e| format!("header finalize failed: {e}"))?;
            f.flush().map_err(|e| format!("flush failed: {e}"))?;
            Ok(())
        };
        // close the file and open the next one, without losing a sample
        // the health log: each file as it is finished, with its length
        let logged = |p: &Path, data: u64| {
            let frames = data / 4;
            crate::health::event("recorder", &format!("file {}: {frames} frames ({:.1} s)", p.to_string_lossy(), frames as f64 / sr.max(1) as f64));
        };
        let next = |w: BufWriter<File>, data: u64| -> Result<BufWriter<File>, String> {
            let old = inf.path.lock().unwrap().clone();
            if let Err(e) = finish(w, data) {
                return Err(format!("Could not finish {}: {e}", old.to_string_lossy()));
            }
            logged(&old, data);
            inf.frames.lock().unwrap().push(data / 4);
            inf.done.lock().unwrap().push(old);
            let p = new_path(&dir, &name);
            let f = File::create(&p).map_err(|e| format!("Could not create {}: {e}", p.to_string_lossy()))?;
            *inf.path.lock().unwrap() = p.clone();
            inf.bytes.store(HEADER, Ordering::Relaxed);
            let mut w = BufWriter::new(f);
            write_header(&mut w, sr, 0).map_err(|e| format!("WAV header write failed for {}: {e}", p.to_string_lossy()))?;
            Ok(w)
        };
        while let Ok(msg) = rx.recv() {
            match msg {
                RecMsg::Cut => {
                    match next(w, data) {
                        Ok(nw) => {
                            w = nw;
                            data = 0;
                        }
                        Err(e) => {
                            set_err(e);
                            return;
                        }
                    }
                }
                RecMsg::Data(block) => {
                    // whole frames (4 bytes) go into the current file until it is full
                    let mut i = 0;
                    while i < block.len() {
                        let room = (limit.saturating_sub(HEADER + data) / 4) as usize * 2;
                        if room == 0 {
                            match next(w, data) {
                                Ok(nw) => {
                                    w = nw;
                                    data = 0;
                                }
                                Err(e) => {
                                    set_err(e);
                                    return;
                                }
                            }
                            continue;
                        }
                        let end = (i + room).min(block.len());
                        let mut bytes = Vec::with_capacity((end - i) * 2);
                        for x in &block[i..end] {
                            let v = (x.clamp(-1.0, 1.0) * 32767.0) as i16;
                            bytes.extend_from_slice(&v.to_le_bytes());
                        }
                        if let Err(e) = w.write_all(&bytes) {
                            let p = inf.path.lock().unwrap().to_string_lossy().into_owned();
                            set_err(format!("Recording write failed for {p}: {e}"));
                            return;
                        }
                        data += bytes.len() as u64;
                        inf.bytes.store(HEADER + data, Ordering::Relaxed);
                        i = end;
                    }
                }
            }
        }
        let last = inf.path.lock().unwrap().clone();
        if let Err(e) = finish(w, data) {
            set_err(format!("Could not finalize {}: {e}", last.to_string_lossy()));
            return;
        }
        logged(&last, data);
        inf.frames.lock().unwrap().push(data / 4);
        inf.done.lock().unwrap().push(last);
    });
    Ok((tx, info))
}

/// The audio thread's end of a recording: a lock-free ring the engine writes the record bus into
/// (Engine::rec_feed). A pump thread moves it on to the writer `tx`; once the engine's end is
/// dropped and everything is passed on, the pump ends, which lets the writer finish the file.
pub fn feed(tx: Sender<RecMsg>, sr: u32) -> rtrb::Producer<f32> {
    // two seconds of stereo: room for a moment of slow disk
    let (p, mut c) = rtrb::RingBuffer::<f32>::new(sr.max(8000) as usize * 4);
    std::thread::spawn(move || {
        loop {
            let done = c.is_abandoned();
            let n = c.slots();
            if n > 0 {
                if let Ok(chunk) = c.read_chunk(n) {
                    let block: Vec<f32> = chunk.into_iter().collect();
                    if tx.send(RecMsg::Data(block)).is_err() {
                        return;
                    }
                }
            } else if done {
                // the engine let go before this look, so nothing more can come
                return;
            } else {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    });
    p
}

// ---- Source External: an input pair of the sound card (HV-031) ----------------------------------

/// Mix Recorder > Source External with its External Input pair: the pair's first channel + 1
/// (0 = Source Internal). The audio supervisor reads it when it opens the device (audio.rs).
static CAPTURE_INPUT: AtomicU32 = AtomicU32::new(0);
/// The input callback copies into the ring only while a recording takes it.
static CAPTURE_ON: AtomicBool = AtomicBool::new(false);
/// Frames copied and frames lost to a full ring, since the recording started.
static CAPTURE_FRAMES: AtomicU64 = AtomicU64::new(0);
static CAPTURE_OVERRUN: AtomicU64 = AtomicU64::new(0);
/// The loudest sample since the meter last looked (f32 bits: non-negative floats order as their
/// bits).
static CAPTURE_PEAK: AtomicU32 = AtomicU32::new(0);
/// HV-126: the same input peak, read by the recording's set (its own swap, so the meter keeps its readings).
static CAPTURE_SET_PEAK: AtomicU32 = AtomicU32::new(0);
/// The AUDIO RECORDER's GAIN, applied by the pump (f32 bits; 1.0 = 0 dB).
static CAPTURE_GAIN: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// The ring's reading end, kept here between an open and a recording (never touched by the audio
/// callback).
static CAPTURE_RX: Mutex<Option<rtrb::Consumer<f32>>> = Mutex::new(None);
/// What the last open of the device said about the input, for Preferences > Mix Recorder.
static CAPTURE_STATUS: Mutex<String> = Mutex::new(String::new());

/// Source External with this input pair (its first channel, 0-based), or Internal (None).
pub fn set_capture_input(first: Option<u8>) {
    CAPTURE_INPUT.store(first.map(|c| c as u32 + 1).unwrap_or(0), Ordering::Relaxed);
}
/// The input pair to open with the device (its first channel), None for Source Internal.
pub fn capture_input() -> Option<usize> {
    match CAPTURE_INPUT.load(Ordering::Relaxed) {
        0 => None,
        n => Some(n as usize - 1),
    }
}
pub fn set_capture_status(s: String) {
    *CAPTURE_STATUS.lock().unwrap_or_else(|e| e.into_inner()) = s;
}
pub fn capture_status() -> String {
    CAPTURE_STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn set_capture_gain(g: f32) {
    CAPTURE_GAIN.store(g.max(0.0).to_bits(), Ordering::Relaxed);
}
/// The input's loudest sample since the recording's set last looked (HV-126).
pub fn capture_set_peak() -> f32 {
    f32::from_bits(CAPTURE_SET_PEAK.swap(0, Ordering::Relaxed))
}
/// The input's loudest sample since the last look (the AUDIO RECORDER's meter).
pub fn capture_peak() -> f32 {
    f32::from_bits(CAPTURE_PEAK.swap(0, Ordering::Relaxed))
}

/// A new ring for an input that is being opened (two seconds of stereo; made off the audio
/// thread). The returned end goes into the input callback; the other waits here for a recording.
pub fn capture_ring(rate: u32) -> rtrb::Producer<f32> {
    let (p, c) = rtrb::RingBuffer::<f32>::new(rate.max(8000) as usize * 4);
    *CAPTURE_RX.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
    p
}

/// The input callback's work: the pair at `first` of each frame (`ch` channels, interleaved)
/// into the ring, while a recording takes it. Never waits, locks or allocates: a block that does
/// not fit a full ring is counted as lost.
#[inline]
pub fn capture_block<T: Copy>(ring: &mut rtrb::Producer<f32>, data: &[T], ch: usize, first: usize, conv: impl Fn(T) -> f32) {
    if !CAPTURE_ON.load(Ordering::Relaxed) || ch < first + 2 {
        return;
    }
    let frames = data.len() / ch;
    if ring.slots() < frames * 2 {
        CAPTURE_OVERRUN.fetch_add(frames as u64, Ordering::Relaxed);
        return;
    }
    let mut peak = 0.0f32;
    for f in data.chunks_exact(ch) {
        let (l, r) = (conv(f[first]), conv(f[first + 1]));
        peak = peak.max(l.abs()).max(r.abs());
        let _ = ring.push(l);
        let _ = ring.push(r);
    }
    CAPTURE_FRAMES.fetch_add(frames as u64, Ordering::Relaxed);
    CAPTURE_PEAK.fetch_max(peak.to_bits(), Ordering::Relaxed);
    CAPTURE_SET_PEAK.fetch_max(peak.to_bits(), Ordering::Relaxed);
}

/// HV-079: the Loop Recorder's External source. Set by the engine while the Loop Recorder's source
/// is Ext in External mixing; the input callback then copies the same pair into a ring of its own
/// (the Audio Recorder's ring stays as it is).
static LR_ON: AtomicBool = AtomicBool::new(false);
pub fn set_lr_on(on: bool) {
    LR_ON.store(on, Ordering::Relaxed);
}
/// The ring for the Loop Recorder's input (a second of stereo; made off the audio thread).
pub fn lr_ring(rate: u32) -> (rtrb::Producer<f32>, rtrb::Consumer<f32>) {
    rtrb::RingBuffer::<f32>::new(rate.max(8000) as usize * 2)
}
/// The input callback's second job: the pair into the Loop Recorder's ring while it asks for it.
/// A block that does not fit is dropped whole (the engine skips ahead when it is behind).
#[inline]
pub fn lr_block<T: Copy>(ring: &mut rtrb::Producer<f32>, data: &[T], ch: usize, first: usize, conv: impl Fn(T) -> f32) {
    if !LR_ON.load(Ordering::Relaxed) || ch < first + 2 {
        return;
    }
    let frames = data.len() / ch;
    if ring.slots() < frames * 2 {
        return;
    }
    for f in data.chunks_exact(ch) {
        let _ = ring.push(conv(f[first]));
        let _ = ring.push(conv(f[first + 1]));
    }
}

/// Can a recording from the input start now? (Checked before the file is made.)
pub fn capture_ready() -> Result<(), String> {
    let rx = CAPTURE_RX.lock().unwrap_or_else(|e| e.into_inner());
    if rx.as_ref().is_some_and(|c| !c.is_abandoned()) {
        return Ok(());
    }
    drop(rx);
    let s = capture_status();
    Err(if s.is_empty() || s.starts_with("inputs ") { "the sound card is not open with Source External yet".to_string() } else { s })
}

/// A recording from the input: the pump thread that moves the ring on to the writer.
pub struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Start taking the input into `tx`. Refused when no input is open (the reason is the device's
/// own: Source External needs the input opened with the device).
pub fn capture_feed(tx: Sender<RecMsg>) -> Result<Capture, String> {
    let taken = {
        let mut rx = CAPTURE_RX.lock().unwrap_or_else(|e| e.into_inner());
        // a ring whose input has been closed is of no use
        if rx.as_ref().is_some_and(|c| c.is_abandoned()) {
            *rx = None;
        }
        rx.take()
    };
    let Some(mut c) = taken else { return Err(capture_ready().err().unwrap_or_default()) };
    // what came in before the recording is not part of it
    let n = c.slots();
    if let Ok(chunk) = c.read_chunk(n) {
        chunk.commit_all();
    }
    CAPTURE_FRAMES.store(0, Ordering::Relaxed);
    CAPTURE_OVERRUN.store(0, Ordering::Relaxed);
    CAPTURE_ON.store(true, Ordering::Release);
    let stop = Arc::new(AtomicBool::new(false));
    let st = stop.clone();
    let thread = std::thread::Builder::new()
        .name("recorder input".into())
        .spawn(move || {
            loop {
                // the device was opened again: its new ring
                if let Some(newer) = CAPTURE_RX.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    c = newer;
                }
                let n = c.slots();
                if n > 0 {
                    if let Ok(chunk) = c.read_chunk(n) {
                        let g = f32::from_bits(CAPTURE_GAIN.load(Ordering::Relaxed));
                        let block: Vec<f32> = chunk.into_iter().map(|x| x * g).collect();
                        if tx.send(RecMsg::Data(block)).is_err() {
                            break;
                        }
                    }
                } else if st.load(Ordering::Acquire) {
                    break;
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            // the ring stays for the next recording, unless the device has a newer one
            let mut rx = CAPTURE_RX.lock().unwrap_or_else(|e| e.into_inner());
            if rx.is_none() && !c.is_abandoned() {
                *rx = Some(c);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Capture { stop, thread: Some(thread) })
}

impl Capture {
    /// Stop: what has come in is passed on, then the pump lets go of the writer. Returns the
    /// frames recorded and the frames lost to a full ring.
    pub fn finish(mut self) -> (u64, u64) {
        self.end();
        (CAPTURE_FRAMES.load(Ordering::Relaxed), CAPTURE_OVERRUN.load(Ordering::Relaxed))
    }
    fn end(&mut self) {
        CAPTURE_ON.store(false, Ordering::Release);
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.end();
    }
}

fn write_header<W: Write>(w: &mut W, sr: u32, data_bytes: u32) -> std::io::Result<()> {
    let ch: u16 = 2;
    let bits: u16 = 16;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data_bytes).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&ch.to_le_bytes())?;
    w.write_all(&sr.to_le_bytes())?;
    w.write_all(&(sr * ch as u32 * bits as u32 / 8).to_le_bytes())?;
    w.write_all(&(ch * bits / 8).to_le_bytes())?;
    w.write_all(&bits.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_bytes.to_le_bytes())?;
    Ok(())
}

/// "2026-11-03 18-04-05" (local time).
pub fn timestamp() -> String {
    let (y, m, d, h, mi, s) = crate::library::local_now();
    format!("{y:04}-{m:02}-{d:02} {h:02}-{mi:02}-{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_stopped_at_close_is_a_whole_wav_file() {
        // HV-080 (rc.33): closing (also when Windows ends the session) stops the recorder and
        // waits until the writer has written the header with the real length
        let dir = std::env::temp_dir().join(format!("hv080-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tx, info) = start(&dir, "Close", 48000, 0).unwrap();
        tx.send(RecMsg::Data(vec![0.25f32; 48000 * 2])).unwrap();
        assert!(!info.finished.load(Ordering::SeqCst));
        drop(tx);
        let t0 = std::time::Instant::now();
        while !info.finished.load(Ordering::SeqCst) && t0.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(info.finished.load(Ordering::SeqCst), "the writer says when it is done");
        let path = info.done.lock().unwrap()[0].clone();
        let b = std::fs::read(&path).unwrap();
        let data = u32::from_le_bytes([b[40], b[41], b[42], b[43]]) as usize;
        let riff = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
        assert_eq!(data, 48000 * 4, "the header has the real length");
        assert_eq!(riff, b.len() - 8);
        assert_eq!(b.len(), 44 + data);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_recordings_folder_does_not_refuse_itself_when_a_recording_is_in_the_collection() {
        // rc.32 review item 11: a recording loaded on a deck joined the collection, and its
        // folder then counted as a music folder: every RECORD press was refused
        assert!(is_recording_file(Path::new(r"C:\R\Mix 2026-11-12 10-11-30.wav")));
        assert!(is_recording_file(Path::new(r"C:\R\My Set 2026-11-12 10-11-30 (2).wav")));
        assert!(!is_recording_file(Path::new(r"C:\M\Song 2026-11-12 10-11-30.mp3")));
        assert!(!is_recording_file(Path::new(r"C:\M\Song.wav")));
        assert!(!is_recording_file(Path::new(r"C:\M\2026-11-12 10-11-30.wav")), "a name comes first");
        let base = std::env::temp_dir().join(format!("hv-rec11-{}", std::process::id()));
        let (rec, music) = (base.join("Recordings"), base.join("Songs"));
        let entry = |p: std::path::PathBuf| {
            let mut e = crate::library::Entry::default();
            e.in_collection = true;
            e.path = Some(p);
            e
        };
        let folders = music_folders(&[entry(rec.join("Mix 2026-11-12 10-11-30.wav")), entry(music.join("Track.mp3"))], &[]);
        assert!(refusal(&rec, &folders).is_none(), "the Recordings folder records again");
        assert!(refusal(&music, &folders).is_some(), "a folder of songs is still refused");
        // a real music folder that also holds a recording stays protected (its songs count)
        let both = music_folders(&[entry(music.join("Track.mp3")), entry(music.join("Mix 2026-11-12 10-11-30.wav"))], &[]);
        assert!(refusal(&music, &both).is_some());
    }

    fn data_len(p: &Path) -> (u32, u64) {
        let b = std::fs::read(p).unwrap();
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(&b[8..16], b"WAVEfmt ");
        (u32::from_le_bytes([b[40], b[41], b[42], b[43]]), b.len() as u64)
    }

    #[test]
    fn splits_at_size_and_cuts_seamlessly() {
        let dir = std::env::temp_dir().join(format!("harvesta_rec_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // 4000 bytes per file: 989 frames of audio each
        let (tx, info) = start(&dir, "T", 44100, 4000).unwrap();
        let frames = 2500usize;
        tx.send(RecMsg::Data(vec![0.25; frames * 2])).unwrap();
        tx.send(RecMsg::Cut).unwrap();
        tx.send(RecMsg::Data(vec![0.5; 100 * 2])).unwrap();
        drop(tx);
        // wait for the writer to finish
        for _ in 0..200 {
            if info.done.lock().unwrap().len() >= 4 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let done = info.done.lock().unwrap().clone();
        assert_eq!(done.len(), 4, "{done:?}");
        let mut total = 0u64;
        for (i, p) in done.iter().enumerate() {
            let (data, len) = data_len(p);
            assert_eq!(data as u64 + 44, len, "header size of file {i}");
            assert!(len <= 4000);
            total += data as u64;
        }
        // nothing lost or doubled: 2500 + 100 frames of 4 bytes
        assert_eq!(total, (frames as u64 + 100) * 4);
        assert_eq!(data_len(&done[3]).0, 400, "the file after CUT starts with the new audio");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_default_folder_is_outside_music() {
        let d = default_folder();
        assert!(d.ends_with(Path::new("Documents").join("Harvesta").join("Recordings")), "{d:?}");
        let music = music_folders(&[], &[]);
        assert!(refusal(&d, &music).is_none(), "the default is never refused");
    }

    #[test]
    fn a_folder_inside_a_music_folder_is_refused() {
        use crate::library::Entry;
        let track = |p: &str, coll: bool| Entry { path: Some(PathBuf::from(p)), in_collection: coll, ..Default::default() };
        let entries = [track(r"D:\DJ\House\a.mp3", true), track(r"D:\DJ\House\b.mp3", true), track(r"E:\Loose\c.mp3", false)];
        let music = music_folders(&entries, &[PathBuf::from(r"F:\Library")]);
        // the user's Music, the chosen folder and the collection track's folder, each once
        assert_eq!(music.iter().filter(|m| m.ends_with("House")).count(), 1);
        assert!(music.iter().any(|m| m.ends_with("Music")));
        assert!(!music.iter().any(|m| m.ends_with("Loose")), "a track not in the collection does not count");
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap();
        for bad in [
            home.join("Music").join("Harvesta").join("Recordings"),
            home.join("Music").join("Harvesta PRO Recordings"),
            home.join("Music"),
            PathBuf::from(r"d:\dj\house"),
            PathBuf::from(r"D:\DJ\House\Mixes\..\Mixes"),
            PathBuf::from(r"F:\Library\sub"),
        ] {
            let why = refusal(&bad, &music);
            assert!(why.as_deref().is_some_and(|w| w.contains("music folder") && w.contains("Mix Recorder")), "{bad:?}: {why:?}");
        }
        for ok in [PathBuf::from(r"D:\DJ"), PathBuf::from(r"D:\DJ\HouseMixes"), PathBuf::from(r"E:\Loose"), default_folder()] {
            assert_eq!(refusal(&ok, &music), None, "{ok:?}");
        }
    }

    /// HV-050: the check compares paths as Windows resolves them, not as written.
    #[cfg(windows)]
    #[test]
    fn a_folder_reached_by_another_spelling_of_a_music_folder_is_refused() {
        let root = std::env::temp_dir().join(format!("harvesta_rec_music_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let music = root.join("Music");
        std::fs::create_dir_all(music.join("sub")).unwrap();
        let folders = vec![music.clone()];
        let canon = std::fs::canonicalize(&music).unwrap();
        // the verbatim form of the same folder (what a canonical path, or a pasted one, looks like)
        let verbatim = canon.join("sub").join("mixes");
        assert!(verbatim.to_string_lossy().starts_with(r"\\?\"), "{verbatim:?}");
        assert!(refusal(&verbatim, &folders).is_some(), "the verbatim form of a music folder got through");
        // upper case, forward slashes, and `..` out of another folder
        let odd = PathBuf::from(music.join("SUB").to_string_lossy().replace('\\', "/").to_uppercase());
        assert!(refusal(&odd, &folders).is_some(), "{odd:?}");
        let up = root.join("other").join("..").join("Music").join("sub");
        assert!(refusal(&up, &folders).is_some());
        // a junction that points into the music folder
        let link = root.join("link");
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "mklink", "/J"]).arg(&link).arg(&music);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let made = cmd.output().map(|o| o.status.success()).unwrap_or(false);
        if made {
            assert!(refusal(&link.join("mixes"), &folders).is_some(), "a junction into a music folder got through");
        } else {
            eprintln!("mklink /J not possible here; the junction case was skipped");
        }
        // a sibling is still fine
        let sibling = root.join("Music2");
        std::fs::create_dir_all(&sibling).unwrap();
        assert!(refusal(&sibling, &folders).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_input_pair_reaches_the_file_and_overruns_are_counted() {
        let dir = std::env::temp_dir().join(format!("harvesta_capture_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        set_capture_input(Some(2));
        assert_eq!(capture_input(), Some(2));
        // the device opens: a ring for the input callback
        let mut p = capture_ring(8000);
        // before a recording, the callback copies nothing
        let block: Vec<i32> = (0..4 * 64).map(|i| (i % 4) as i32 * 1000).collect();
        capture_block(&mut p, &block, 4, 2, |s| s as f32 / 4000.0);
        assert_eq!(p.slots(), 8000 * 4);
        let (tx, info) = start(&dir, "C", 8000, 0).unwrap();
        let cap = capture_feed(tx).unwrap();
        // 4-channel frames: channels 3/4 (index 2, 3) are the pair
        for _ in 0..100 {
            capture_block(&mut p, &block, 4, 2, |s| s as f32 / 4000.0);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(capture_peak() > 0.7);
        // HV-031: the meter follows the pair that is written: a nearly silent input reads nearly nothing
        let quiet: Vec<i32> = (0..4 * 64).map(|i| if i % 4 >= 2 { 4 } else { 3000 }).collect();
        capture_block(&mut p, &quiet, 4, 2, |s| s as f32 / 4000.0);
        assert!(capture_peak() < 0.01, "other channels do not reach the meter");
        let (frames, lost) = cap.finish();
        assert_eq!(frames, 101 * 64); // the loud blocks and the quiet one
        assert_eq!(lost, 0);
        set_capture_input(None);
        for _ in 0..300 {
            if !info.done.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let done = info.done.lock().unwrap().clone();
        assert_eq!(done.len(), 1);
        assert_eq!(data_len(&done[0]).0, 101 * 64 * 4);
        let b = std::fs::read(&done[0]).unwrap();
        // first frame: channel 3 = 2000/4000, channel 4 = 3000/4000
        let s = |i: usize| i16::from_le_bytes([b[44 + 2 * i], b[45 + 2 * i]]);
        assert_eq!((s(0), s(1)), ((0.5 * 32767.0) as i16, (0.75 * 32767.0) as i16));
        // overrun: a block that does not fit is dropped whole
        let (mut small, _c) = rtrb::RingBuffer::<f32>::new(10);
        CAPTURE_ON.store(true, Ordering::Relaxed);
        capture_block(&mut small, &block, 4, 2, |s| s as f32);
        CAPTURE_ON.store(false, Ordering::Relaxed);
        assert_eq!(small.slots(), 10, "nothing half-written");
        assert_eq!(CAPTURE_OVERRUN.load(Ordering::Relaxed), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_feed_ring_reaches_the_file() {
        let dir = std::env::temp_dir().join(format!("harvesta_feed_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tx, info) = start(&dir, "F", 44100, 0).unwrap();
        let mut p = feed(tx, 44100);
        // what the audio thread does: samples into the ring, then the ring is let go
        for i in 0..30000 {
            while p.push(if i % 2 == 0 { 0.5 } else { -0.5 }).is_err() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        drop(p);
        for _ in 0..300 {
            if !info.done.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let done = info.done.lock().unwrap().clone();
        assert_eq!(done.len(), 1);
        assert_eq!(data_len(&done[0]).0, 30000 * 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-126: each finished file's length in frames is kept, for the .cue sheets of a set that split.
    #[test]
    fn each_finished_file_keeps_its_length_in_frames() {
        let dir = std::env::temp_dir().join(format!("hv-rec-frames-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos())));
        let (tx, info) = start(&dir, "T", 48000, 0).unwrap();
        tx.send(RecMsg::Data(vec![0.1; 2 * 1000])).unwrap();
        tx.send(RecMsg::Cut).unwrap();
        tx.send(RecMsg::Data(vec![0.1; 2 * 500])).unwrap();
        drop(tx);
        for _ in 0..300 {
            if info.finished.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(*info.frames.lock().unwrap(), vec![1000, 500]);
        assert_eq!(info.done.lock().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writer_split_failure_sets_rec_info_error() {
        let dir = std::env::temp_dir().join(format!("hv-rec-err-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos())));
        let (tx, info) = start(&dir, "E", 48000, 0).unwrap();
        // Remove the directory while the writer is running so a Cut's File::create fails cleanly.
        let _ = std::fs::remove_dir_all(&dir);
        tx.send(RecMsg::Data(vec![0.1; 2 * 128])).unwrap();
        let _ = tx.send(RecMsg::Cut);
        for _ in 0..300 {
            if info.finished.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(info.finished.load(std::sync::atomic::Ordering::SeqCst));
        let err = info.error.lock().unwrap().clone();
        assert!(err.is_some(), "expected writer split failure to populate RecInfo.error");
    }
}
