//! HV-114: the loops the Loop Recorder captured, kept in Harvesta's own data folder (never a music
//! folder) so a DJ can bring one back. One folder per loop, in the shared versioned file format (P8,
//! specs/protocols-v2.md 7A): `loop.json` (a common header plus the loop's own fields) and `loop.wav`
//! (32-bit float stereo, the samples exactly as recorded).
//!
//! ```text
//! <data folder>\Loops\<id>\loop.json     written last: a folder without it is an unfinished save
//! <data folder>\Loops\<id>\loop.wav
//! ```
//! The API for the Loop Recorder's callers (DEV5's load-back and the Remix Deck drag):
//! `list()`, `load(id)` (the samples and the metadata), `delete(id)`, `delete_all()`, `rename(id, name)`,
//! `keep(NewLoop)` for a synchronous save and `LoopSaver::save(NewLoop)` for a save on a worker thread, so
//! saving never delays the audio thread (the audio side hands over an owned copy and returns).
//! The size limit (default 2 GB, `set_limit`) removes the oldest loops first after each save.
//! Reading follows P8: a newer major format, or a broken folder, is listed with its reason, never read
//! half-way and never deleted by the size limit.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const KIND: &str = "harvesta.loop";
/// The format this build writes and reads (major.minor). A newer major is refused.
pub const FORMAT_MAJOR: u32 = 1;
pub const FORMAT_MINOR: u32 = 0;
pub const MANIFEST: &str = "loop.json";
pub const AUDIO: &str = "loop.wav";
/// The default size limit of the whole folder: 2 GB.
pub const DEFAULT_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// A loop to keep: an owned copy of what the Loop Recorder captured.
#[derive(Clone, Debug, Default)]
pub struct NewLoop {
    pub samples: Vec<[f32; 2]>,
    pub sample_rate: u32,
    pub bpm: f64,
    /// length in beats (the Loop Recorder's size: 1, 2, 4, 8 ...)
    pub beats: u32,
    /// where it was recorded from ("Main", "Cue", "Ext", "Aux")
    pub source: String,
    /// a name; None gives "Loop N"
    pub name: Option<String>,
    /// the key (0-23) when it is known already: a loop made from a deck's own sound inherits the song's key (`keymatch::heard`), no detector
    pub key: Option<u8>,
    /// look for the key on the saver thread when `key` is None (a loop of the main mix or the Ext input; `keyhybrid::detect_loop_key`)
    pub detect_key: bool,
}

/// What the list shows for one loop.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopInfo {
    pub id: String,
    pub name: String,
    /// when it was recorded (milliseconds since 1970, UTC)
    pub created_ms: u64,
    pub beats: u32,
    pub bpm: f64,
    pub source: String,
    pub sample_rate: u32,
    pub frames: u64,
    /// the folder's size on disk
    pub bytes: u64,
    /// the key 0-23 (same numbers as the song list), None = unknown
    pub key: Option<u8>,
    /// how sure the detector was (its best score); None for an inherited key or an unknown one
    pub key_conf: Option<f64>,
    /// why it cannot be used (newer format, broken files); such a loop is shown but never loaded or auto-deleted
    pub error: Option<String>,
}

impl LoopInfo {
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / self.sample_rate.max(1) as f64
    }
}

/// A loop brought back: the metadata and the samples.
#[derive(Debug)]
pub struct LoadedLoop {
    pub info: LoopInfo,
    pub samples: Vec<[f32; 2]>,
}

pub struct LoopStore {
    dir: PathBuf,
    limit: AtomicU64,
    seq: AtomicU64,
    /// serialises writes and removals
    lock: Mutex<()>,
    /// HV-262: set while the loops are being moved to another folder: every change (delete, rename, key, trim, the size limit) is refused,
    /// so nothing deleted or renamed meanwhile can come back from the copy
    frozen: std::sync::atomic::AtomicBool,
}

impl LoopStore {
    /// `dir` is the Loops folder itself (made if missing). Unfinished saves from a crash are cleaned up.
    pub fn open(dir: &Path, limit_bytes: u64) -> std::io::Result<LoopStore> {
        fs::create_dir_all(dir)?;
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(".tmp-") {
                    let _ = fs::remove_dir_all(e.path());
                }
            }
        }
        Ok(LoopStore { dir: dir.to_path_buf(), limit: AtomicU64::new(limit_bytes), seq: AtomicU64::new(0), lock: Mutex::new(()), frozen: std::sync::atomic::AtomicBool::new(false) })
    }

    /// `<Harvesta data folder>\Loops`.
    pub fn default_dir() -> PathBuf {
        crate::library::data_dir().join("Loops")
    }

    /// Refuse every change while a move runs (true), or allow them again (false).
    pub fn freeze(&self, on: bool) {
        self.frozen.store(on, Ordering::SeqCst);
    }

    fn check_open(&self) -> Result<(), String> {
        if self.frozen.load(Ordering::SeqCst) {
            Err("Moving the loops: wait until it is finished.".into())
        } else {
            Ok(())
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn limit(&self) -> u64 {
        self.limit.load(Ordering::Relaxed)
    }
    /// Change the size limit (the setting) and apply it now.
    pub fn set_limit(&self, bytes: u64) {
        self.limit.store(bytes, Ordering::Relaxed);
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if !self.frozen.load(Ordering::SeqCst) {
            self.enforce_limit(None);
        }
    }

    fn new_id(&self) -> String {
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        loop {
            let n = self.seq.fetch_add(1, Ordering::Relaxed) % 1000;
            let id = format!("{ms:013}-{n:03}");
            if !self.dir.join(&id).exists() {
                return id;
            }
        }
    }

    /// Keep a loop (writes now: call it off the audio thread, or use `LoopSaver`). Returns its id.
    /// The size limit is applied afterwards; the loop just kept is never the one removed.
    pub fn keep(&self, l: &NewLoop) -> Result<String, String> {
        if l.samples.is_empty() || l.sample_rate == 0 {
            return Err("nothing to keep: the loop is empty".into());
        }
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let id = self.new_id();
        let created_ms: u64 = id[..13].parse().unwrap_or(0);
        let name = l.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
            let names: Vec<String> = self.list_unlocked().into_iter().map(|i| i.name).collect();
            default_name(crate::library::local_now(), l.bpm, &names)
        });
        // the key: inherited, else (on this saver thread, never the audio thread) the scored detector on loops long enough
        let (key, conf) = match l.key {
            Some(k) if k < 24 => (Some(k), None),
            _ if l.detect_key => {
                let flat: Vec<f32> = l.samples.iter().flat_map(|f| [f[0], f[1]]).collect();
                match crate::keyhybrid::detect_loop_key(&flat, l.sample_rate) {
                    Some((k, c)) => (Some(k), Some(c)),
                    None => (None, None),
                }
            }
            _ => (None, None),
        };
        let tmp = self.dir.join(format!(".tmp-{id}"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| format!("cannot make the loop folder: {e}"))?;
        let r = (|| -> std::io::Result<()> {
            let wav = wav_bytes(&l.samples, l.sample_rate);
            {
                let mut f = fs::File::create(tmp.join(AUDIO))?;
                f.write_all(&wav)?;
                f.sync_all()?;
            }
            let json = manifest_text(&id, &name, created_ms, l, key, conf, wav.len() as u64);
            {
                // written last, and closed before the folder is renamed (Windows refuses to rename a folder with open files)
                let mut f = fs::File::create(tmp.join(MANIFEST))?;
                f.write_all(json.as_bytes())?;
                f.sync_all()?;
            }
            fs::rename(&tmp, self.dir.join(&id))
        })();
        if let Err(e) = r {
            let _ = fs::remove_dir_all(&tmp);
            return Err(format!("cannot save the loop: {e}"));
        }
        self.enforce_limit(Some(&id));
        Ok(id)
    }

    /// Set a loop's key (and how sure it is) in its manifest; a rename keeps it because it only sets "name". Used by "Find keys".
    pub fn set_key(&self, id: &str, key: Option<u8>, conf: Option<f64>) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.check_open()?;
        let path = self.path_of(id)?;
        let text = fs::read_to_string(path.join(MANIFEST)).map_err(|e| e.to_string())?;
        let mut j = Json::parse(&text)?;
        match key {
            Some(k) if k < 24 => {
                j.set("key", Json::Num(k as f64));
                if let Some(c) = conf {
                    j.set("key_conf", Json::Num((c * 1000.0).round() / 1000.0));
                }
            }
            _ => return Err("not a key".into()),
        }
        let tmp = path.join(".manifest.tmp");
        fs::write(&tmp, j.to_text()).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path.join(MANIFEST)).map_err(|e| e.to_string())
    }

    /// Every loop, newest first (loops that cannot be used are included, with `error` set).
    pub fn list(&self) -> Vec<LoopInfo> {
        self.list_unlocked()
    }

    fn list_unlocked(&self) -> Vec<LoopInfo> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(&self.dir) else { return out };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.path().is_dir() {
                continue;
            }
            out.push(read_info(&e.path(), &name));
        }
        out.sort_by(|a, b| b.id.cmp(&a.id));
        out
    }

    /// Bring a loop back: the samples and the metadata.
    pub fn load(&self, id: &str) -> Result<LoadedLoop, String> {
        let path = self.path_of(id)?;
        let info = read_info(&path, id);
        if let Some(e) = &info.error {
            return Err(e.clone());
        }
        let data = fs::read(path.join(AUDIO)).map_err(|e| format!("loop '{}': the audio file cannot be read ({e})", info.name))?;
        let (samples, sr) = parse_wav(&data).map_err(|e| format!("loop '{}': {e}", info.name))?;
        if sr != info.sample_rate || samples.len() as u64 != info.frames {
            return Err(format!("loop '{}': the audio does not match its description", info.name));
        }
        Ok(LoadedLoop { info, samples })
    }

    /// Change a loop's name.
    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.check_open()?;
        let path = self.path_of(id)?;
        let text = fs::read_to_string(path.join(MANIFEST)).map_err(|e| e.to_string())?;
        let mut j = Json::parse(&text)?;
        let name = name.trim();
        if name.is_empty() {
            return Err("the name cannot be empty".into());
        }
        j.set("name", Json::Str(name.chars().take(80).collect()));
        let tmp = path.join(".manifest.tmp");
        fs::write(&tmp, j.to_text()).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path.join(MANIFEST)).map_err(|e| e.to_string())
    }

    /// Delete one loop (its folder).
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.check_open()?;
        let path = self.path_of(id)?;
        fs::remove_dir_all(&path).map_err(|e| format!("cannot delete: {e}"))
    }

    /// Delete every loop. Returns how many folders were removed.
    pub fn delete_all(&self) -> usize {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.check_open().is_err() {
            return 0;
        }
        let mut n = 0;
        for i in self.list_unlocked() {
            if fs::remove_dir_all(self.dir.join(&i.id)).is_ok() {
                n += 1;
            }
        }
        n
    }

    /// The size of the whole folder in bytes.
    pub fn total_bytes(&self) -> u64 {
        self.list_unlocked().iter().map(|i| i.bytes).sum()
    }

    fn path_of(&self, id: &str) -> Result<PathBuf, String> {
        if id.is_empty() || id.starts_with('.') || id.contains(['/', '\\', ':']) {
            return Err(format!("'{id}' is not a loop"));
        }
        let p = self.dir.join(id);
        if p.is_dir() {
            Ok(p)
        } else {
            Err(format!("loop '{id}' is gone"))
        }
    }

    /// Oldest first, until the folder fits the limit. `keep_id` and loops that cannot be read are never removed.
    fn enforce_limit(&self, keep_id: Option<&str>) {
        let limit = self.limit();
        let mut all = self.list_unlocked(); // newest first
        let mut total: u64 = all.iter().map(|i| i.bytes).sum();
        while total > limit {
            let Some(pos) = all.iter().rposition(|i| i.error.is_none() && Some(i.id.as_str()) != keep_id) else { break };
            let old = all.remove(pos);
            if fs::remove_dir_all(self.dir.join(&old.id)).is_ok() {
                total = total.saturating_sub(old.bytes);
            }
        }
    }
}

/// Saves on a worker thread: `save` copies nothing and blocks nothing, it only queues the owned loop.
pub struct LoopSaver {
    tx: Sender<Job>,
    pub last_error: Arc<Mutex<Option<String>>>,
    /// ids of the loops written (the user interface reads them to know which stored loop the recorder holds)
    pub saved: Arc<Mutex<Vec<String>>>,
}
enum Job {
    Save(NewLoop),
    Flush(Sender<()>),
}
impl LoopSaver {
    pub fn start(store: Arc<LoopStore>) -> LoopSaver {
        let (tx, rx) = channel::<Job>();
        let last_error = Arc::new(Mutex::new(None));
        let err = last_error.clone();
        let saved = Arc::new(Mutex::new(Vec::new()));
        let saved_w = saved.clone();
        std::thread::Builder::new()
            .name("loop-saver".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    match job {
                        Job::Save(l) => {
                            match store.keep(&l) {
                                Ok(id) => saved_w.lock().unwrap_or_else(|x| x.into_inner()).push(id),
                                Err(e) => *err.lock().unwrap_or_else(|x| x.into_inner()) = Some(e),
                            }
                        }
                        Job::Flush(ack) => {
                            let _ = ack.send(());
                        }
                    }
                }
            })
            .ok();
        LoopSaver { tx, last_error, saved }
    }
    /// Queue a loop to be kept. Never waits for the disk.
    pub fn save(&self, l: NewLoop) {
        let _ = self.tx.send(Job::Save(l));
    }
    /// Wait until everything queued so far is written (tests, shutdown).
    pub fn flush(&self) {
        let (a, b) = channel();
        if self.tx.send(Job::Flush(a)).is_ok() {
            let _ = b.recv_timeout(std::time::Duration::from_secs(30));
        }
    }
}

// ---- the files ---------------------------------------------------------------------------------------

/// The default name of a loop: "Loop 23 Nov 22:14 125 BPM" (local date and time, tempo rounded), "Loop 23 Nov 22:14" when the tempo is unknown;
/// a " (2)", " (3)" ... suffix when a loop with that name (the same minute and tempo) is stored already. Names stored before stay as they were.
pub fn default_name(now: (u16, u16, u16, u16, u16, u16), bpm: f64, existing: &[String]) -> String {
    const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, mo, d, h, mi, _) = now;
    let mon = MON[(mo.clamp(1, 12) - 1) as usize];
    let base = if bpm.is_finite() && bpm >= 1.0 { format!("Loop {d} {mon} {h:02}:{mi:02} {} BPM", bpm.round() as u32) } else { format!("Loop {d} {mon} {h:02}:{mi:02}") };
    if !existing.iter().any(|n| *n == base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|c| !existing.iter().any(|n| n == c))
        .unwrap_or(base)
}

fn manifest_text(id: &str, name: &str, created_ms: u64, l: &NewLoop, key: Option<u8>, conf: Option<f64>, audio_bytes: u64) -> String {
    let mut j = Json::Obj(Vec::new());
    j.set("kind", Json::Str(KIND.into()));
    j.set("format_version", Json::Str(format!("{FORMAT_MAJOR}.{FORMAT_MINOR}")));
    j.set("min_reader", Json::Str(format!("{FORMAT_MAJOR}.0")));
    j.set("written_by", Json::Str(format!("DECKS {}", crate::version())));
    j.set("id", Json::Str(id.into()));
    j.set("content_version", Json::Str("1".into()));
    j.set("name", Json::Str(name.chars().take(80).collect()));
    j.set("created_ms", Json::Num(created_ms as f64));
    j.set("beats", Json::Num(l.beats as f64));
    j.set("bpm", Json::Num(l.bpm));
    j.set("source", Json::Str(l.source.clone()));
    j.set("sample_rate", Json::Num(l.sample_rate as f64));
    j.set("frames", Json::Num(l.samples.len() as f64));
    if let Some(k) = key {
        j.set("key", Json::Num(k as f64));
        if let Some(c) = conf {
            j.set("key_conf", Json::Num((c * 1000.0).round() / 1000.0));
        }
    }
    j.set("audio", Json::Str(AUDIO.into()));
    j.set("audio_bytes", Json::Num(audio_bytes as f64));
    j.to_text()
}

fn dir_size(p: &Path) -> u64 {
    fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.metadata().map(|m| m.len()).unwrap_or(0)).sum()).unwrap_or(0)
}

/// Read one loop folder's description; a problem gives an `error`, never a panic.
fn read_info(path: &Path, folder: &str) -> LoopInfo {
    let mut info = LoopInfo { id: folder.to_string(), name: folder.to_string(), created_ms: 0, beats: 0, bpm: 0.0, source: String::new(), sample_rate: 0, frames: 0, bytes: dir_size(path), key: None, key_conf: None, error: None };
    let fail = |mut i: LoopInfo, e: String| {
        i.error = Some(e);
        i
    };
    let text = match fs::read_to_string(path.join(MANIFEST)) {
        Ok(t) => t,
        Err(e) => return fail(info, format!("no loop.json ({e}): an unfinished or damaged loop")),
    };
    let j = match Json::parse(&text) {
        Ok(j) => j,
        Err(e) => return fail(info, format!("loop.json is damaged: {e}")),
    };
    let s = |k: &str| match j.get(k) {
        Some(Json::Str(t)) => Some(t.clone()),
        _ => None,
    };
    let n = |k: &str| match j.get(k) {
        Some(Json::Num(v)) => Some(*v),
        _ => None,
    };
    if !matches!(s("kind").as_deref(), Some(KIND) | Some("decks.loop")) {
        return fail(info, "not a DECKS loop file".into());
    }
    let major: u32 = s("format_version").and_then(|v| v.split('.').next().and_then(|m| m.parse().ok())).unwrap_or(0);
    let min_reader: u32 = s("min_reader").and_then(|v| v.split('.').next().and_then(|m| m.parse().ok())).unwrap_or(major);
    if major == 0 {
        return fail(info, "loop.json has no format version".into());
    }
    if major > FORMAT_MAJOR || min_reader > FORMAT_MAJOR {
        return fail(info, "made by a newer DECKS than this one reads".into());
    }
    info.name = s("name").unwrap_or_else(|| folder.to_string());
    info.created_ms = n("created_ms").unwrap_or(0.0) as u64;
    info.beats = n("beats").unwrap_or(0.0) as u32;
    info.bpm = n("bpm").unwrap_or(0.0);
    info.source = s("source").unwrap_or_default();
    info.sample_rate = n("sample_rate").unwrap_or(0.0) as u32;
    info.frames = n("frames").unwrap_or(0.0) as u64;
    info.key = n("key").filter(|k| k.fract() == 0.0 && (0.0..24.0).contains(k)).map(|k| k as u8);
    info.key_conf = n("key_conf").filter(|c| c.is_finite());
    if info.sample_rate == 0 || info.frames == 0 {
        return fail(info, "loop.json is missing the sample rate or length".into());
    }
    if !path.join(AUDIO).is_file() {
        return fail(info, "the audio file is missing".into());
    }
    info
}

/// 32-bit float stereo WAV (format 3).
fn wav_bytes(samples: &[[f32; 2]], sr: u32) -> Vec<u8> {
    let data = samples.len() * 8;
    let mut f = Vec::with_capacity(44 + data);
    f.extend_from_slice(b"RIFF");
    f.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    f.extend_from_slice(b"WAVEfmt ");
    f.extend_from_slice(&16u32.to_le_bytes());
    f.extend_from_slice(&3u16.to_le_bytes());
    f.extend_from_slice(&2u16.to_le_bytes());
    f.extend_from_slice(&sr.to_le_bytes());
    f.extend_from_slice(&(sr * 8).to_le_bytes());
    f.extend_from_slice(&8u16.to_le_bytes());
    f.extend_from_slice(&32u16.to_le_bytes());
    f.extend_from_slice(b"data");
    f.extend_from_slice(&(data as u32).to_le_bytes());
    for s in samples {
        f.extend_from_slice(&s[0].to_le_bytes());
        f.extend_from_slice(&s[1].to_le_bytes());
    }
    f
}

fn parse_wav(d: &[u8]) -> Result<(Vec<[f32; 2]>, u32), String> {
    if d.len() < 44 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err("the audio is not a WAV file".into());
    }
    let (mut sr, mut ok_fmt, mut i) = (0u32, false, 12usize);
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let n = u32::from_le_bytes([d[i + 4], d[i + 5], d[i + 6], d[i + 7]]) as usize;
        let body = i + 8;
        if id == b"fmt " && body + 16 <= d.len() {
            let tag = u16::from_le_bytes([d[body], d[body + 1]]);
            let ch = u16::from_le_bytes([d[body + 2], d[body + 3]]);
            sr = u32::from_le_bytes([d[body + 4], d[body + 5], d[body + 6], d[body + 7]]);
            let bits = u16::from_le_bytes([d[body + 14], d[body + 15]]);
            ok_fmt = tag == 3 && ch == 2 && bits == 32;
        } else if id == b"data" {
            if !ok_fmt {
                return Err("the audio is not 32-bit float stereo".into());
            }
            let end = (body + n).min(d.len());
            let v: Vec<[f32; 2]> = d[body..end].chunks_exact(8).map(|c| [f32::from_le_bytes([c[0], c[1], c[2], c[3]]), f32::from_le_bytes([c[4], c[5], c[6], c[7]])]).collect();
            return Ok((v, sr));
        }
        i = body + n + (n & 1);
    }
    Err("the audio has no data".into())
}

// ---- a small JSON reader and writer (the app has no JSON dependency) -------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(o) => o.iter().find(|(a, _)| a == k).map(|(_, v)| v),
            _ => None,
        }
    }
    fn set(&mut self, k: &str, v: Json) {
        if let Json::Obj(o) = self {
            match o.iter_mut().find(|(a, _)| a == k) {
                Some(e) => e.1 = v,
                None => o.push((k.to_string(), v)),
            }
        }
    }
    fn to_text(&self) -> String {
        let mut s = String::new();
        self.write(&mut s, 0);
        s.push('\n');
        s
    }
    fn write(&self, s: &mut String, ind: usize) {
        match self {
            Json::Null => s.push_str("null"),
            Json::Bool(b) => s.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    s.push_str(&format!("{}", *n as i64));
                } else {
                    s.push_str(&format!("{n}"));
                }
            }
            Json::Str(t) => {
                s.push('"');
                for c in t.chars() {
                    match c {
                        '"' => s.push_str("\\\""),
                        '\\' => s.push_str("\\\\"),
                        '\n' => s.push_str("\\n"),
                        '\r' => s.push_str("\\r"),
                        '\t' => s.push_str("\\t"),
                        c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
                        c => s.push(c),
                    }
                }
                s.push('"');
            }
            Json::Arr(a) => {
                s.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    v.write(s, ind);
                }
                s.push(']');
            }
            Json::Obj(o) => {
                s.push_str("{\n");
                for (i, (k, v)) in o.iter().enumerate() {
                    s.push_str(&"  ".repeat(ind + 1));
                    Json::Str(k.clone()).write(s, ind + 1);
                    s.push_str(": ");
                    v.write(s, ind + 1);
                    if i + 1 < o.len() {
                        s.push(',');
                    }
                    s.push('\n');
                }
                s.push_str(&"  ".repeat(ind));
                s.push('}');
            }
        }
    }
    fn parse(text: &str) -> Result<Json, String> {
        let b = text.trim_start_matches('\u{feff}').as_bytes();
        let mut p = 0;
        let v = Self::value(b, &mut p, 0)?;
        Self::ws(b, &mut p);
        if p != b.len() {
            return Err(format!("unexpected text at byte {p}"));
        }
        Ok(v)
    }
    fn ws(b: &[u8], p: &mut usize) {
        while *p < b.len() && matches!(b[*p], b' ' | b'\t' | b'\n' | b'\r') {
            *p += 1;
        }
    }
    fn value(b: &[u8], p: &mut usize, depth: u32) -> Result<Json, String> {
        if depth > 16 {
            return Err("nested too deeply".into());
        }
        Self::ws(b, p);
        let c = *b.get(*p).ok_or("unexpected end")?;
        match c {
            b'{' => {
                *p += 1;
                let mut o = Vec::new();
                loop {
                    Self::ws(b, p);
                    if b.get(*p) == Some(&b'}') {
                        *p += 1;
                        return Ok(Json::Obj(o));
                    }
                    if !o.is_empty() {
                        if b.get(*p) != Some(&b',') {
                            return Err(format!("expected ',' at byte {}", *p));
                        }
                        *p += 1;
                    }
                    let k = match Self::value(b, p, depth + 1)? {
                        Json::Str(s) => s,
                        _ => return Err(format!("object key must be text at byte {}", *p)),
                    };
                    Self::ws(b, p);
                    if b.get(*p) != Some(&b':') {
                        return Err(format!("expected ':' at byte {}", *p));
                    }
                    *p += 1;
                    o.push((k, Self::value(b, p, depth + 1)?));
                }
            }
            b'[' => {
                *p += 1;
                let mut a = Vec::new();
                loop {
                    Self::ws(b, p);
                    if b.get(*p) == Some(&b']') {
                        *p += 1;
                        return Ok(Json::Arr(a));
                    }
                    if !a.is_empty() {
                        if b.get(*p) != Some(&b',') {
                            return Err(format!("expected ',' at byte {}", *p));
                        }
                        *p += 1;
                    }
                    a.push(Self::value(b, p, depth + 1)?);
                }
            }
            b'"' => {
                *p += 1;
                let mut s = Vec::new();
                loop {
                    let c = *b.get(*p).ok_or("text not closed")?;
                    *p += 1;
                    match c {
                        b'"' => return String::from_utf8(s).map(Json::Str).map_err(|_| "text is not UTF-8".to_string()),
                        b'\\' => {
                            let e = *b.get(*p).ok_or("text not closed")?;
                            *p += 1;
                            match e {
                                b'"' | b'\\' | b'/' => s.push(e),
                                b'n' => s.push(b'\n'),
                                b't' => s.push(b'\t'),
                                b'r' => s.push(b'\r'),
                                b'b' => s.push(8),
                                b'f' => s.push(12),
                                b'u' => {
                                    let h = b.get(*p..*p + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or("bad \\u escape")?;
                                    *p += 4;
                                    s.extend_from_slice(char::from_u32(h).unwrap_or('\u{fffd}').to_string().as_bytes());
                                }
                                _ => return Err("bad escape in text".into()),
                            }
                        }
                        _ => s.push(c),
                    }
                }
            }
            b't' if b[*p..].starts_with(b"true") => {
                *p += 4;
                Ok(Json::Bool(true))
            }
            b'f' if b[*p..].starts_with(b"false") => {
                *p += 5;
                Ok(Json::Bool(false))
            }
            b'n' if b[*p..].starts_with(b"null") => {
                *p += 4;
                Ok(Json::Null)
            }
            b'-' | b'0'..=b'9' => {
                let st = *p;
                while *p < b.len() && matches!(b[*p], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    *p += 1;
                }
                std::str::from_utf8(&b[st..*p]).ok().and_then(|t| t.parse::<f64>().ok()).filter(|v| v.is_finite()).map(Json::Num).ok_or_else(|| format!("bad number at byte {st}"))
            }
            _ => Err(format!("unexpected '{}' at byte {}", c as char, *p)),
        }
    }
}

/// HV-156 (trim): a loop's start and end trims (sixteenths of a beat) kept in its manifest as two optional fields; a manifest without them reads as no trim.
impl LoopStore {
    pub fn trim_of(&self, id: &str) -> (u16, u16) {
        let Ok(path) = self.path_of(id) else { return (0, 0) };
        let Ok(text) = fs::read_to_string(path.join(MANIFEST)) else { return (0, 0) };
        let Ok(j) = Json::parse(&text) else { return (0, 0) };
        let get = |k: &str| match j.get(k) {
            Some(Json::Num(n)) if *n >= 0.0 && *n <= u16::MAX as f64 => *n as u16,
            _ => 0,
        };
        (get("trim_start"), get("trim_end"))
    }
    pub fn set_trim(&self, id: &str, start: u16, end: u16) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.check_open()?;
        let path = self.path_of(id)?;
        let text = fs::read_to_string(path.join(MANIFEST)).map_err(|e| e.to_string())?;
        let mut j = Json::parse(&text)?;
        j.set("trim_start", Json::Num(start as f64));
        j.set("trim_end", Json::Num(end as f64));
        let tmp = path.join(".manifest.tmp");
        fs::write(&tmp, j.to_text()).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path.join(MANIFEST)).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv_loops_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }
    /// A loop of `frames` frames whose samples are recognisable (a ramp, left and right differ).
    fn make(frames: usize, tag: f32, name: Option<&str>) -> NewLoop {
        NewLoop {
            samples: (0..frames).map(|i| [tag + i as f32 * 1e-4, -tag - i as f32 * 1e-4]).collect(),
            sample_rate: 44100,
            bpm: 125.0,
            beats: 4,
            source: "Main".into(),
            name: name.map(|s| s.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn a_loop_is_kept_listed_newest_first_and_comes_back_sample_for_sample() {
        let d = tmp("keep");
        let s = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        assert!(s.list().is_empty());
        let a = s.keep(&make(1000, 0.1, None)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        let b = s.keep(&make(2000, 0.2, Some("The big one"))).unwrap();
        let l = s.list();
        assert_eq!(l.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), [b.as_str(), a.as_str()], "newest first");
        assert_eq!(l[0].name.as_str(), "The big one");
        assert!(l[1].name.starts_with("Loop ") && l[1].name.ends_with(" 125 BPM"), "{}", l[1].name);
        assert_eq!((l[0].beats, l[0].bpm, l[0].source.as_str(), l[0].sample_rate, l[0].frames), (4, 125.0, "Main", 44100, 2000));
        assert!(l[0].created_ms > 1_700_000_000_000 && l[0].created_ms >= l[1].created_ms);
        assert!(l.iter().all(|i| i.error.is_none() && i.bytes > i.frames * 8));
        // back sample for sample
        let back = s.load(&a).unwrap();
        assert_eq!(back.samples, make(1000, 0.1, None).samples);
        assert_eq!(back.info.name, l[1].name);
        // the files are where P8 says and carry the common header
        let m = fs::read_to_string(d.join(&a).join(MANIFEST)).unwrap();
        for k in ["\"kind\": \"harvesta.loop\"", "\"format_version\": \"1.0\"", "\"min_reader\": \"1.0\"", "\"written_by\": \"DECKS ", "\"content_version\""] {
            assert!(m.contains(k), "{k} in {m}");
        }
        assert!(d.join(&a).join(AUDIO).is_file());
        // a new store on the same folder sees them (kept across restarts)
        assert_eq!(LoopStore::open(&d, DEFAULT_LIMIT).unwrap().list().len(), 2);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_name_can_be_edited_and_a_loop_deleted_one_by_one_or_all() {
        let d = tmp("edit");
        let s = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        let ids: Vec<String> = (0..4)
            .map(|i| {
                std::thread::sleep(std::time::Duration::from_millis(2));
                s.keep(&make(100, i as f32, None)).unwrap()
            })
            .collect();
        let names: Vec<String> = s.list().iter().map(|i| i.name.clone()).collect();
        assert_eq!(names.len(), 4);
        assert!(names.iter().all(|n| n.starts_with("Loop ")) && (1..4).all(|i| !names[..i].contains(&names[i])), "four unique default names: {names:?}");
        s.rename(&ids[1], "  Kick bar \"A\"  ").unwrap();
        assert_eq!(s.list()[2].name, "Kick bar \"A\"");
        assert!(s.rename(&ids[1], "   ").is_err());
        assert_eq!(s.load(&ids[1]).unwrap().samples.len(), 100, "renaming keeps the audio");
        s.delete(&ids[0]).unwrap();
        assert_eq!(s.list().len(), 3);
        assert!(s.load(&ids[0]).is_err() && s.delete(&ids[0]).is_err());
        assert!(s.delete("..").is_err() && s.load("a/b").is_err());
        assert_eq!(s.delete_all(), 3);
        assert!(s.list().is_empty() && s.total_bytes() == 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_size_limit_removes_the_oldest_first_and_keeps_the_new_loop() {
        let d = tmp("limit");
        // each 10,000-frame loop is about 80 KB; room for three
        let one = make(10_000, 0.5, None);
        let per = wav_bytes(&one.samples, 44100).len() as u64 + 400;
        let s = LoopStore::open(&d, per * 3 + per / 2).unwrap();
        let mut ids = Vec::new();
        for i in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            ids.push(s.keep(&make(10_000, i as f32 * 0.01, None)).unwrap());
        }
        let left: Vec<String> = s.list().into_iter().map(|i| i.id).collect();
        assert_eq!(left, [ids[4].clone(), ids[3].clone(), ids[2].clone()], "the two oldest went, newest first");
        assert!(s.total_bytes() <= s.limit());
        // lowering the limit (the setting) applies at once
        s.set_limit(per + per / 2);
        assert_eq!(s.list().into_iter().map(|i| i.id).collect::<Vec<_>>(), [ids[4].clone()]);
        // a single loop bigger than the limit is still kept (the newest is never the one removed)
        s.set_limit(10);
        let big = s.keep(&make(10_000, 0.9, None)).unwrap();
        assert!(s.list().iter().any(|i| i.id == big));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn unfinished_newer_and_broken_loops_are_shown_with_a_reason_and_never_auto_deleted() {
        let d = tmp("bad");
        let s = LoopStore::open(&d, 1).unwrap(); // a limit so small that every readable loop would go
        let good = s.keep(&make(500, 0.3, None)).unwrap();
        assert_eq!(s.list().len(), 1, "the newest loop is kept even over the limit");
        // a loop from a newer Harvesta
        let newer = d.join("0000000000001-000");
        fs::create_dir_all(&newer).unwrap();
        fs::write(newer.join(MANIFEST), r#"{"kind": "harvesta.loop", "format_version": "2.0", "min_reader": "2.0", "id": "x", "sample_rate": 44100, "frames": 10}"#).unwrap();
        fs::write(newer.join(AUDIO), b"x").unwrap();
        // a damaged manifest, a missing manifest, a missing audio file
        let broken = d.join("0000000000002-000");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join(MANIFEST), "{ nope").unwrap();
        let nomanifest = d.join("0000000000003-000");
        fs::create_dir_all(&nomanifest).unwrap();
        fs::write(nomanifest.join(AUDIO), b"x").unwrap();
        let noaudio = d.join("0000000000004-000");
        fs::create_dir_all(&noaudio).unwrap();
        fs::write(noaudio.join(MANIFEST), r#"{"kind": "harvesta.loop", "format_version": "1.0", "sample_rate": 44100, "frames": 10}"#).unwrap();
        let l = s.list();
        assert_eq!(l.len(), 5);
        let why = |id: &str| l.iter().find(|i| i.id == id).unwrap().error.clone().unwrap_or_default();
        assert!(why("0000000000001-000").contains("newer DECKS"), "{}", why("0000000000001-000"));
        assert!(why("0000000000002-000").contains("damaged"));
        assert!(why("0000000000003-000").contains("loop.json"));
        assert!(why("0000000000004-000").contains("audio file is missing"));
        assert!(l.iter().find(|i| i.id == good).unwrap().error.is_none());
        assert!(s.load("0000000000001-000").is_err());
        // another save applies the limit: only readable loops are removed, the unreadable ones stay
        let again = s.keep(&make(500, 0.4, None)).unwrap();
        let ids: Vec<String> = s.list().into_iter().map(|i| i.id).collect();
        assert!(ids.contains(&again) && !ids.contains(&good), "{ids:?}");
        for k in ["0000000000001-000", "0000000000002-000", "0000000000003-000", "0000000000004-000"] {
            assert!(ids.iter().any(|i| i == k), "{k} must survive");
        }
        // an unfinished save left by a crash is cleaned up when the store opens
        fs::create_dir_all(d.join(".tmp-crash")).unwrap();
        let _ = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        assert!(!d.join(".tmp-crash").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn saving_on_the_worker_thread_everything_arrives() {
        let d = tmp("saver");
        let s = Arc::new(LoopStore::open(&d, DEFAULT_LIMIT).unwrap());
        let saver = LoopSaver::start(s.clone());
        // a 2-minute stereo loop at 44.1 kHz is 42 MB: queueing it must not wait for the disk
        // (HV-227: how fast the queueing is, is an upper wall bound: the ignored gate below; here only that everything arrives)
        let big = NewLoop { samples: vec![[0.25, -0.25]; 44100 * 120], ..make(1, 0.0, Some("big")) };
        saver.save(big);
        for i in 0..3 {
            saver.save(make(2000, i as f32, None));
        }
        saver.flush();
        assert_eq!(s.list().len(), 4);
        assert!(saver.last_error.lock().unwrap().is_none());
        assert!(s.list().iter().any(|i| i.name == "big" && i.frames == 44100 * 120));
        // an empty loop is refused with a message, not stored
        assert!(s.keep(&NewLoop { samples: vec![], ..make(1, 0.0, None) }).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored saving_on_the_worker_thread_queues_a_42_mb_loop_speed --test-threads=1`.
    /// Queueing a 42 MB loop does not wait for the disk: the median of 3 is under 250 ms.
    #[test]
    #[ignore = "perf-gate: 42 MB loop save median-of-3 under 250ms"]
    fn saving_on_the_worker_thread_queues_a_42_mb_loop_speed_median_of_three_under_250_ms() {
        let mut ms: Vec<u128> = (0..3)
            .map(|k| {
                let d = tmp(&format!("saver-gate-{k}"));
                let s = Arc::new(LoopStore::open(&d, DEFAULT_LIMIT).unwrap());
                let saver = LoopSaver::start(s.clone());
                let big = NewLoop { samples: vec![[0.25, -0.25]; 44100 * 120], ..make(1, 0.0, Some("big")) };
                let t = std::time::Instant::now();
                saver.save(big);
                let queued = t.elapsed().as_millis();
                saver.flush();
                let _ = fs::remove_dir_all(&d);
                queued
            })
            .collect();
        ms.sort();
        eprintln!("GATE saver_queue_42mb_ms sorted: {:?} median {:?}", ms, ms[1]);
        assert!(ms[1] < 250, "queueing took a median of {} ms of {ms:?}", ms[1]);
    }

    #[test]
    fn the_default_name_has_the_date_time_and_tempo_and_stays_unique() {
        let now = (2026, 11, 23, 22, 14, 5);
        assert_eq!(default_name(now, 124.6, &[]), "Loop 23 Nov 22:14 125 BPM");
        assert_eq!(default_name(now, 0.0, &[]), "Loop 23 Nov 22:14", "no tempo");
        assert_eq!(default_name((2026, 1, 5, 9, 3, 0), f64::NAN, &[]), "Loop 5 Jan 09:03");
        let mut ex = vec!["Loop 23 Nov 22:14 125 BPM".to_string(), "Loop 7".to_string()];
        assert_eq!(default_name(now, 125.0, &ex), "Loop 23 Nov 22:14 125 BPM (2)");
        ex.push("Loop 23 Nov 22:14 125 BPM (2)".into());
        assert_eq!(default_name(now, 125.0, &ex), "Loop 23 Nov 22:14 125 BPM (3)");
        assert_eq!(default_name(now, 126.0, &ex), "Loop 23 Nov 22:14 126 BPM", "another tempo is another name");
    }

    #[test]
    fn a_key_is_stored_survives_a_rename_and_an_old_manifest_reads_as_unknown_and_still_loads() {
        let d = tmp("key");
        let s = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        let a = s.keep(&NewLoop { key: Some(7), ..make(500, 0.1, Some("keyed")) }).unwrap();
        let b = s.keep(&make(500, 0.2, Some("plain"))).unwrap();
        let l = s.list();
        assert_eq!(l.iter().find(|i| i.id == a).unwrap().key, Some(7));
        assert_eq!(l.iter().find(|i| i.id == b).unwrap().key, None, "a short loop with no detector asked for has no key");
        s.rename(&a, "renamed").unwrap();
        assert_eq!(s.list().iter().find(|i| i.id == a).unwrap().key, Some(7), "a rename keeps the key");
        s.set_key(&b, Some(13), Some(0.9)).unwrap();
        let i = s.list().into_iter().find(|i| i.id == b).unwrap();
        assert_eq!((i.key, i.key_conf), (Some(13), Some(0.9)));
        assert!(s.set_key(&b, Some(24), None).is_err());
        // an old manifest: no key fields at all
        let m = d.join(&b).join(MANIFEST);
        let mut j = Json::parse(&fs::read_to_string(&m).unwrap()).unwrap();
        if let Json::Obj(v) = &mut j {
            v.retain(|(k, _)| !k.starts_with("key"));
        }
        fs::write(&m, j.to_text()).unwrap();
        assert!(!fs::read_to_string(&m).unwrap().contains("\"key"));
        let back = s.load(&b).unwrap();
        assert_eq!(back.info.key, None);
        assert_eq!(back.samples.len(), 500);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_scored_rule_gives_no_key_to_a_loop_under_twelve_seconds_or_to_silence() {
        let sr = 44100u32;
        let short: Vec<f32> = (0..(sr as usize * 8 * 2)).map(|i| ((i / 2) as f32 * 0.05).sin() * 0.3).collect();
        assert_eq!(crate::keyhybrid::detect_loop_key(&short, sr), None, "8 s is under the 12 s minimum");
        let silent = vec![0.0f32; sr as usize * 14 * 2];
        assert_eq!(crate::keyhybrid::detect_loop_key(&silent, sr), None);
        // saved with the detector on, a silent loop gets no key and the save still works
        let d = tmp("keysilent");
        let s = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        let id = s.keep(&NewLoop { samples: vec![[0.0, 0.0]; sr as usize * 14], sample_rate: sr, bpm: 120.0, beats: 16, source: "Main".into(), detect_key: true, ..Default::default() }).unwrap();
        assert_eq!(s.list().iter().find(|i| i.id == id).unwrap().key, None);
        let _ = fs::remove_dir_all(&d);
    }
    #[test]
    fn the_json_reader_and_writer_round_trip() {
        let mut j = Json::Obj(vec![]);
        j.set("a", Json::Str("x\"y\\z\n\u{e9}".into()));
        j.set("n", Json::Num(125.5));
        j.set("i", Json::Num(44100.0));
        j.set("b", Json::Arr(vec![Json::Bool(true), Json::Null]));
        assert_eq!(Json::parse(&j.to_text()).unwrap(), j);
        assert!(Json::parse("{\"a\": 1,}").is_err() && Json::parse("[1 2]").is_err() && Json::parse(&"[".repeat(40)).is_err());
    }

    #[test]
    fn trims_round_trip_through_the_manifest_and_an_old_manifest_reads_as_none() {
        let d = tmp("trim");
        let s = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        let id = s.keep(&make(1000, 0.1, None)).unwrap();
        assert_eq!(s.trim_of(&id), (0, 0), "a manifest written without trims reads as none");
        s.set_trim(&id, 16, 8).unwrap();
        assert_eq!(s.trim_of(&id), (16, 8));
        let l = s.load(&id).unwrap();
        assert_eq!(l.samples, make(1000, 0.1, None).samples, "the audio is untouched");
        assert!(!l.info.name.is_empty());
        s.set_trim(&id, 0, 0).unwrap();
        assert_eq!(s.trim_of(&id), (0, 0));
        assert_eq!(s.trim_of("nothing"), (0, 0));
    }

    #[test]
    fn a_deck_loop_keeps_the_key_it_inherited_without_a_detector_run_and_the_highlight_follows() {
        let d = tmp("inherit");
        let s = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        let sr = 8000u32;
        let big = |key| NewLoop { samples: vec![[0.0, 0.0]; sr as usize * 14], sample_rate: sr, bpm: 116.0, beats: 32, source: "Main".into(), key, detect_key: true, ..Default::default() };
        let a = s.keep(&big(Some(3))).unwrap(); // a deck's loop: the song's key, silence would give the detector nothing
        let n = s.keep(&big(None)).unwrap(); // main mix, a deck with no known key: the detector finds none in silence
        s.rename(&a, "renamed").unwrap();
        let l = s.list();
        let ia = l.iter().find(|i| i.id == a).unwrap();
        assert_eq!((ia.key, ia.key_conf), (Some(3), None), "inherited, kept through a rename, no detector score");
        assert_eq!(l.iter().find(|i| i.id == n).unwrap().key, None);
        for mode in 0..4u8 {
            assert_eq!(crate::ui_loops_view::key_lit(mode, ia.key, Some(3)), crate::collection::key_highlighted(mode, 3, Some(3)));
        }
        let _ = fs::remove_dir_all(&d);
    }
}
