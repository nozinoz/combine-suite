//! The Track Collection: every song the app knows, with its tags and analysis, the collection
//! file it is saved in, scanning music folders, background analysis, sorting and searching.
//! (Manual: "Managing Your Track Collection", lines 4141-4510.)

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;

pub const AUDIO_EXT: [&str; 8] = ["mp3", "wav", "flac", "ogg", "m4a", "aac", "aif", "aiff"];

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Source {
    Demo(usize),
    #[default]
    File,
}

/// The 7 colour tags of the Color Picker plus "None" (manual lines 3746-3765).
pub const COLORS: [(&str, (u8, u8, u8)); 7] = [
    ("Red", (226, 58, 52)),
    ("Orange", (240, 140, 30)),
    ("Yellow", (240, 214, 40)),
    ("Green", (60, 190, 70)),
    ("Blue", (50, 120, 230)),
    ("Violet", (150, 80, 220)),
    ("Magenta", (220, 60, 170)),
];

pub fn color_name(c: u8) -> &'static str {
    if c == 0 { "" } else { COLORS[(c as usize - 1).min(6)].0 }
}
pub fn color32(c: u8) -> egui::Color32 {
    let (r, g, b) = COLORS[(c.max(1) as usize - 1).min(6)].1;
    egui::Color32::from_rgb(r, g, b)
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub source: Source,
    pub path: Option<PathBuf>,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub seconds: Option<f64>,
    pub key: Option<u8>,
    /// Check mark: the song has been played (kept until Reset Played State).
    pub played: bool,
    /// Could not be opened; Cruise skips it.
    pub failed: bool,
    // ---- tags
    pub album: String,
    pub label: String,
    pub genre: String,
    pub comment: String,
    pub comment2: String,
    pub remixer: String,
    pub producer: String,
    pub mix: String,
    pub catalog_no: String,
    pub release_date: String,
    pub lyrics: String,
    pub key_text: String,
    pub track_no: u32,
    /// kbps, 0 = unknown
    pub bitrate: u32,
    /// 0..5 stars
    pub rating: u8,
    /// 0 = none, 1..7 = COLORS
    pub color: u8,
    // ---- collection data
    pub play_count: u32,
    pub last_played: String,
    pub import_date: String,
    /// BPM Lock: analysis keeps BPM, grid, key and gain (lock icon).
    pub bpm_locked: bool,
    /// HV-169: the beatgrid was edited by hand (Set Downbeat, moved, tapped, a marker added or
    /// deleted, a new tempo). Analysis and re-analysis never replace it; Reset GRID on a deck clears it.
    pub grid_user: bool,
    /// Grid marker position in seconds.
    pub grid_secs: Option<f64>,
    /// All grid markers (seconds, BPM) when the beatgrid has tempo zones or was edited on a deck.
    pub grid_markers: Vec<(f64, f64)>,
    /// Stored cue points and hotcues (positions in seconds, grid.rs).
    pub cues: Vec<crate::grid::CuePoint>,
    /// Auto-gain value from analysis, dB.
    pub gain_db: Option<f32>,
    pub analyzed: bool,
    /// The file is not at its location (exclamation mark).
    pub missing: bool,
    /// The file has embedded artwork.
    pub has_cover: bool,
    /// Cover imported with Import Cover, kept with the collection.
    pub cover_file: Option<PathBuf>,
    /// Delete Cover: the embedded artwork is hidden.
    pub cover_removed: bool,
    /// Part of the Track Collection (Explorer, iTunes and recordings rows are not, until used).
    pub in_collection: bool,
    pub played_session: bool,
    pub has_stripe: bool,
}

impl Entry {
    pub fn file_name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    }
    pub fn new_file(p: &Path) -> Entry {
        let (artist, title) = names_from_file(p);
        Entry { source: Source::File, path: Some(p.to_path_buf()), title, artist, import_date: today(), ..Default::default() }
    }
}

pub struct Demo {
    pub title: &'static str,
    pub bpm: f64,
    pub bars: usize,
    pub root: f32,
    pub style: u8,
}

/// Built-in demo grooves (made by this app, not taken from the original).
pub const DEMOS: [Demo; 4] = [
    Demo { title: "Demo Groove 1 (112 BPM)", bpm: 112.0, bars: 48, root: 60.0, style: 0 },
    Demo { title: "Demo Groove 2 (120 BPM)", bpm: 120.0, bars: 48, root: 57.0, style: 1 },
    Demo { title: "Demo Groove 3 (116 BPM)", bpm: 116.0, bars: 48, root: 62.0, style: 0 },
    Demo { title: "Demo Groove 4 (124 BPM)", bpm: 124.0, bars: 48, root: 55.0, style: 1 },
];

/// HV-074: the demos' names before 0.5 (in saved collections; renamed when read).
pub const LEGACY_DEMO_TITLES: [&str; 4] = ["Morning Croissant", "Sourdough Shuffle", "Cinnamon Swirl", "Baguette Boogie"];

/// 1.1.1: the demo songs' artist before the rename to Harvesta; a saved collection that still has
/// it takes the new one when it is read (the collection row is Harvesta's own, never a music file).
pub fn renamed_demo_artist(saved: &str) -> Option<&'static str> {
    (saved == crate::old_names::DEMO_ARTIST || saved == "Harvesta demo").then_some("DECKS demo")
}

/// 1.1.1: the same for a mix recorded before the rename (display only; the recording file is not touched).
pub fn renamed_recording_artist(saved: &str) -> Option<&'static str> {
    (saved == crate::old_names::RECORDING_ARTIST).then_some("DECKS recording")
}

pub enum ScanMsg {
    Found(Vec<Entry>),
    Tags { path: PathBuf, tags: Box<crate::tags::TagData> },
    Done,
}

pub fn demo_entries() -> Vec<Entry> {
    DEMOS
        .iter()
        .enumerate()
        .map(|(i, d)| Entry {
            source: Source::Demo(i),
            title: d.title.to_string(),
            artist: "DECKS demo".to_string(),
            genre: "Demo".to_string(),
            bpm: Some(d.bpm),
            seconds: Some(d.bars as f64 * 4.0 * 60.0 / d.bpm),
            in_collection: true,
            analyzed: true,
            ..Default::default()
        })
        .collect()
}

/// Turn "Artist - Title.mp3" into (artist, title).
pub fn names_from_file(p: &Path) -> (String, String) {
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Unknown").to_string();
    if let Some((a, t)) = stem.split_once(" - ") {
        (a.trim().to_string(), t.trim().to_string())
    } else {
        (String::new(), stem)
    }
}

pub fn is_audio(p: &Path) -> bool {
    is_stem_file(p) || p.extension().and_then(|e| e.to_str()).map(|e| AUDIO_EXT.contains(&e.to_ascii_lowercase().as_str())).unwrap_or(false)
}

/// A Stems file (`name.stem.mp4` / `.stem.m4a`): it plays and lists as one track (its mixed-down
/// first stream); the browser shows the stems mark for it. rc.40: loaded as stem, its four stems
/// play on a Stem Deck (nistem.rs; read only, the file is never written).
pub fn is_stem_file(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    n.ends_with(".stem.mp4") || n.ends_with(".stem.m4a")
}

/// Does this entry's file carry stems? (for the stem icon)
pub fn entry_is_stem(e: &Entry) -> bool {
    e.path.as_deref().map(is_stem_file).unwrap_or(false)
}

pub fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 12 || out.len() > 50000 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            walk(&p, out, depth + 1);
        } else if is_audio(&p) {
            out.push(p);
        }
    }
}

/// Import music folders in the background: files not in `known` are reported, then their tags.
/// `read_time`: File Management > Determine track-time automatically (before analysis).
pub fn scan(dirs: Vec<PathBuf>, known: HashSet<String>, ctx: egui::Context) -> Receiver<ScanMsg> {
    let (tx, rx): (Sender<ScanMsg>, Receiver<ScanMsg>) = channel();
    std::thread::spawn(move || {
        let mut files = Vec::new();
        for d in &dirs {
            if d.is_dir() {
                walk(d, &mut files, 0);
            } else if is_audio(d) {
                files.push(d.clone());
            }
        }
        files.retain(|p| !known.contains(&*p.to_string_lossy()));
        files.dedup();
        let entries: Vec<Entry> = files.iter().map(|p| Entry { in_collection: true, ..Entry::new_file(p) }).collect();
        let _ = tx.send(ScanMsg::Found(entries));
        ctx.request_repaint();
        for p in files {
            let tags = Box::new(crate::tags::read(&p));
            if tx.send(ScanMsg::Tags { path: p, tags }).is_err() {
                return;
            }
        }
        let _ = tx.send(ScanMsg::Done);
        ctx.request_repaint();
    });
    rx
}

/// Copy the tags read from a file into an entry (empty values keep what the entry has).
pub fn apply_tags(e: &mut Entry, t: &crate::tags::TagData, read_time: bool) {
    let set = |dst: &mut String, v: &Option<String>| {
        if let Some(v) = v {
            if !v.trim().is_empty() {
                *dst = v.trim().to_string();
            }
        }
    };
    set(&mut e.title, &t.title);
    set(&mut e.artist, &t.artist);
    set(&mut e.album, &t.album);
    set(&mut e.label, &t.label);
    set(&mut e.genre, &t.genre);
    set(&mut e.comment, &t.comment);
    set(&mut e.remixer, &t.remixer);
    set(&mut e.producer, &t.producer);
    set(&mut e.mix, &t.mix);
    set(&mut e.catalog_no, &t.catalog_no);
    set(&mut e.release_date, &t.release_date);
    set(&mut e.lyrics, &t.lyrics);
    set(&mut e.key_text, &t.key_text);
    if let Some(n) = t.track_no {
        e.track_no = n;
    }
    if let Some(b) = t.bitrate {
        e.bitrate = b;
    }
    if read_time && e.seconds.is_none() {
        e.seconds = t.seconds;
    }
    if e.bpm.is_none() {
        e.bpm = t.bpm;
    }
    if e.rating == 0 {
        e.rating = t.rating.unwrap_or(0);
    }
    e.has_cover = t.has_cover;
    if let Some(c) = &t.custom {
        // our own tag written by an earlier "write tags" (bpm, key, colour, rating, lock, comment2)
        for part in c.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            match k {
                "color" => e.color = v.parse().unwrap_or(e.color),
                "rating" => e.rating = v.parse().unwrap_or(e.rating),
                "lock" => e.bpm_locked = v == "1",
                "comment2" if e.comment2.is_empty() => e.comment2 = unescape(v),
                "bpm" if e.bpm.is_none() => e.bpm = v.parse().ok(),
                "key" if e.key.is_none() => e.key = v.parse().ok(),
                _ => {}
            }
        }
    }
}

/// The user's Music folder, if there is one.
pub fn default_music_folder() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let p = PathBuf::from(home).join("Music");
    p.is_dir().then_some(p)
}

// ---------------------------------------------------------------- data files

/// `%APPDATA%\Harvesta` (or, until the move from the old folder name has finished, the old
/// folder: datafolder.rs).
pub fn data_dir() -> PathBuf {
    crate::datafolder::current()
}

pub fn data_file(name: &str) -> PathBuf {
    data_dir().join(name)
}

pub fn write_data(name: &str, text: &str) {
    // atomic (temp file + rename): a crash never leaves half a data file (HV-052)
    let _ = crate::safe_write::write_atomic(&data_file(name), text.as_bytes(), false);
}

/// The single music folder saved by earlier versions.
pub fn load_saved_folder() -> Option<PathBuf> {
    let s = std::fs::read_to_string(data_file("music_folder.txt")).ok()?;
    let p = PathBuf::from(s.trim());
    p.is_dir().then_some(p)
}

/// The one playlist of earlier versions (`playlist.txt`, one track per line).
pub fn load_old_playlist() -> Vec<String> {
    read_old_playlist(&data_file("playlist.txt"))
}
pub fn read_old_playlist(f: &Path) -> Vec<String> {
    std::fs::read_to_string(f)
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect())
        .unwrap_or_default()
}

/// Analysis results saved by earlier versions: path -> (bpm, key, seconds).
pub fn load_old_analysis() -> HashMap<String, (f64, Option<u8>, f64)> {
    let mut m = HashMap::new();
    if let Ok(s) = std::fs::read_to_string(data_file("analysis.tsv")) {
        for line in s.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() == 4 {
                if let (Ok(b), Ok(sec)) = (parts[1].parse::<f64>(), parts[3].parse::<f64>()) {
                    m.insert(parts[0].to_string(), (b, parts[2].parse::<u8>().ok(), sec));
                }
            }
        }
    }
    m
}

/// How a library entry is referred to in playlists and the collection file.
pub fn entry_ref(e: &Entry) -> String {
    match e.source {
        Source::Demo(i) => format!("demo:{i}"),
        Source::File => e.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
    }
}

/// Where mix recordings go: `Music\Harvesta\Recordings`, like Traktor's `Music\Traktor\Recordings`.
pub fn recordings_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    PathBuf::from(home).join("Music").join("Harvesta").join("Recordings")
}
/// The folder before that (settings saved by an earlier build that never chose one keep it).
pub fn legacy_recordings_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    PathBuf::from(home).join("Music").join(crate::old_names::RECORDINGS_FOLDER)
}

/// The folder 1.1.2 renames the leftover one to (once, `migrate_recordings_folder`).
pub fn renamed_recordings_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    PathBuf::from(home).join("Music").join("Harvesta Recordings")
}

/// `hay` with every `needle` (ASCII case-insensitive) replaced, or None when there is none.
fn replace_ci(hay: &str, needle: &str, with: &str) -> Option<String> {
    let (h, n) = (hay.to_ascii_lowercase(), needle.to_ascii_lowercase());
    if n.is_empty() || !h.contains(&n) {
        return None;
    }
    let (mut out, mut at) = (String::with_capacity(hay.len()), 0);
    while let Some(i) = h[at..].find(&n) {
        out.push_str(&hay[at..at + i]);
        out.push_str(with);
        at += i + n.len();
    }
    out.push_str(&hay[at..]);
    Some(out)
}

/// The text data files (collection, settings, history, playlists, caches; not the Backup folders, which stay as they were)
/// in `data` that name a path in `old`, with `old` replaced by `new` (both with `\` and with `/`).
fn rewrites_for(data: &Path, old: &Path, new: &Path) -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() && depth < 3 && !e.file_name().to_string_lossy().eq_ignore_ascii_case("Backup") {
                walk(&p, depth + 1, out);
            } else if ft.is_file() && p.extension().is_some_and(|x| ["txt", "tsv", "json", "csv"].iter().any(|k| x.eq_ignore_ascii_case(k))) {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(data, 0, &mut files);
    let (o, n) = (old.to_string_lossy().into_owned(), new.to_string_lossy().into_owned());
    let (os, ns) = (o.replace('\\', "/"), n.replace('\\', "/"));
    let mut v = Vec::new();
    for f in files {
        if std::fs::metadata(&f).map_or(true, |m| m.len() > 256 << 20) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let a = replace_ci(&text, &o, &n);
        let b = replace_ci(a.as_deref().unwrap_or(&text), &os, &ns);
        if let Some(s) = b.or(a) {
            v.push((f, s));
        }
    }
    v
}

/// 1.1.2, once: the leftover `Music\Harvesta Recordings` becomes `Music\Harvesta Recordings` and the paths Harvesta
/// stored into it follow. Only the folder is renamed (the files inside keep their names and contents). If the new name
/// exists or the rename fails, nothing changes and the old folder keeps being used. The new files are staged in memory
/// before the rename, and written only after it worked. Returns what to log, None when there was nothing to do.
pub fn migrate_recordings_folder(music: &Path, data: &Path) -> Option<String> {
    let (old, new) = (music.join(crate::old_names::RECORDINGS_FOLDER), music.join("Harvesta Recordings"));
    if !old.is_dir() {
        return None;
    }
    if new.exists() {
        return Some(format!("kept: {} already exists, so {} was not renamed", new.display(), old.display()));
    }
    let staged = rewrites_for(data, &old, &new);
    if let Err(e) = std::fs::rename(&old, &new) {
        return Some(format!("kept: could not rename {} ({e})", old.display()));
    }
    let failed = staged.iter().filter(|(f, s)| crate::safe_write::write_atomic(f, s.as_bytes(), false).is_err()).count();
    Some(format!("renamed {} to {}; stored paths rewritten in {} files, {failed} failed", old.display(), new.display(), staged.len()))
}

// ---------------------------------------------------------------- music folders (HV-050)

/// The user's Music folder (`%USERPROFILE%\Music`).
pub fn user_music_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    PathBuf::from(home).join("Music")
}

/// A path as one comparable string: `.` and `..` resolved, separators unified, lower case
/// (Windows paths do not care about case), the verbatim prefix of canonical paths dropped.
fn path_key(p: &Path) -> String {
    let base = std::fs::canonicalize(p).unwrap_or_else(|_| {
        // not there yet: resolve the deepest folder that exists, keep the rest as written
        let mut rest = Vec::new();
        let mut cur = p.to_path_buf();
        while !cur.exists() {
            match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(|d| d.to_path_buf())) {
                (Some(n), Some(d)) => {
                    rest.push(n);
                    cur = d;
                }
                _ => break,
            }
        }
        let mut out = std::fs::canonicalize(&cur).unwrap_or(cur);
        for n in rest.into_iter().rev() {
            out.push(n);
        }
        out
    });
    let s = base.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    // the verbatim form of a share (`\\?\UNC\server\share`) is the plain one (`\\server\share`)
    let s = match s.get(..4) {
        Some(h) if h.eq_ignore_ascii_case("unc/") => s[4..].to_string(),
        _ => s,
    };
    let mut parts: Vec<&str> = Vec::new();
    for c in s.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    parts.join("/").to_lowercase()
}

/// The music folders: the user's Music folder and every folder holding a file track of the
/// collection (which includes the tracks of an imported Traktor collection).
pub fn music_folders(entries: &[Entry], user_music: &Path) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = vec![user_music.to_path_buf()];
    seen.insert(path_key(user_music));
    for e in entries {
        if e.source != Source::File {
            continue;
        }
        if let Some(d) = e.path.as_ref().and_then(|p| p.parent()) {
            if !d.as_os_str().is_empty() && seen.insert(path_key(d)) {
                out.push(d.to_path_buf());
            }
        }
    }
    out
}

/// Is `dest` one of the folders or inside one of them? Returns that folder.
pub fn inside_music_folder(dest: &Path, folders: &[PathBuf]) -> Option<PathBuf> {
    let d = path_key(dest);
    if d.is_empty() {
        return None;
    }
    folders
        .iter()
        .find(|f| {
            let k = path_key(f);
            !k.is_empty() && (d == k || d.starts_with(&format!("{k}/")))
        })
        .cloned()
}

/// `Ok` when `dest` is outside every music folder, else the plain refusal message.
pub fn check_outside(dest: &Path, folders: &[PathBuf]) -> Result<(), String> {
    match inside_music_folder(dest, folders) {
        Some(f) => Err(format!(
            "Harvesta never writes into your music folders. {} is inside {}. Choose a folder outside your music library, for example in Documents.",
            dest.to_string_lossy(),
            f.to_string_lossy()
        )),
        None => Ok(()),
    }
}

/// `check_outside` against the user's Music folder and every folder holding a collection track.
pub fn check_outside_music(dest: &Path, entries: &[Entry]) -> Result<(), String> {
    check_outside(dest, &music_folders(entries, &user_music_folder()))
}

// ---------------------------------------------------------------- text escaping and time

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\t' => o.push_str("\\t"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            ';' => o.push_str("\\s"),
            _ => o.push(c),
        }
    }
    o
}

pub fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => o.push('\t'),
                Some('n') => o.push('\n'),
                Some('r') => o.push('\r'),
                Some('s') => o.push(';'),
                Some(x) => o.push(x),
                None => {}
            }
        } else {
            o.push(c);
        }
    }
    o
}

/// Render tests only (HV-305): the hour and minute the header clock shows, frozen so that two renders of the same picture are identical
/// (the real clock moves on between two renders and shifts the clock's text).
#[cfg(test)]
pub static FROZEN_CLOCK: std::sync::Mutex<Option<(u16, u16)>> = std::sync::Mutex::new(None);

/// The hour and minute the header clock shows: the local time (a render test freezes it).
pub fn header_clock() -> (u16, u16) {
    #[cfg(test)]
    if let Some(t) = *FROZEN_CLOCK.lock().unwrap_or_else(|e| e.into_inner()) {
        return t;
    }
    let (_, _, _, h, mi, _) = local_now();
    (h, mi)
}

/// Local date and time (year, month, day, hour, minute, second).
pub fn local_now() -> (u16, u16, u16, u16, u16, u16) {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            year: u16,
            month: u16,
            dow: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            ms: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
        let mut t = SystemTime::default();
        // SAFETY: GetLocalTime fills the struct it is given and nothing else.
        unsafe { GetLocalTime(&mut t) };
        (t.year, t.month, t.day, t.hour, t.minute, t.second)
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let days = (secs / 86400) as i64;
        let rem = secs % 86400;
        // civil-from-days (H. Hinnant)
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        (y as u16, m as u16, d as u16, (rem / 3600) as u16, (rem % 3600 / 60) as u16, (rem % 60) as u16)
    }
}

pub fn today() -> String {
    let (y, m, d, ..) = local_now();
    format!("{y:04}-{m:02}-{d:02}")
}
/// "2026-11-03_20-15-07", used for History and backup file names.
pub fn stamp_now() -> String {
    let (y, m, d, h, mi, s) = local_now();
    format!("{y:04}-{m:02}-{d:02}_{h:02}-{mi:02}-{s:02}")
}

/// Short stable hash (stripe and cover file names).
pub fn hash_str(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

// ---------------------------------------------------------------- collection file

fn put(out: &mut String, k: &str, v: &str) {
    if !v.is_empty() {
        out.push('\t');
        out.push_str(k);
        out.push('=');
        out.push_str(&escape(v));
    }
}

/// One line of the collection file for an entry.
pub fn entry_line(e: &Entry) -> String {
    let mut o = String::from("T");
    put(&mut o, "ref", &entry_ref(e));
    put(&mut o, "title", &e.title);
    put(&mut o, "artist", &e.artist);
    put(&mut o, "album", &e.album);
    put(&mut o, "label", &e.label);
    put(&mut o, "genre", &e.genre);
    put(&mut o, "comment", &e.comment);
    put(&mut o, "comment2", &e.comment2);
    put(&mut o, "remixer", &e.remixer);
    put(&mut o, "producer", &e.producer);
    put(&mut o, "mix", &e.mix);
    put(&mut o, "catno", &e.catalog_no);
    put(&mut o, "date", &e.release_date);
    put(&mut o, "lyrics", &e.lyrics);
    put(&mut o, "keytext", &e.key_text);
    put(&mut o, "imported", &e.import_date);
    put(&mut o, "lastplayed", &e.last_played);
    let num = |o: &mut String, k: &str, v: u32| {
        if v != 0 {
            put(o, k, &v.to_string())
        }
    };
    num(&mut o, "trackno", e.track_no);
    num(&mut o, "bitrate", e.bitrate);
    num(&mut o, "rating", e.rating as u32);
    num(&mut o, "color", e.color as u32);
    num(&mut o, "plays", e.play_count);
    if let Some(b) = e.bpm {
        put(&mut o, "bpm", &format!("{b:.4}"));
    }
    if let Some(s) = e.seconds {
        put(&mut o, "secs", &format!("{s:.3}"));
    }
    if let Some(k) = e.key {
        put(&mut o, "key", &k.to_string());
    }
    if let Some(g) = e.grid_secs {
        put(&mut o, "grid", &format!("{g:.6}"));
    }
    if let Some(g) = e.gain_db {
        put(&mut o, "gain", &format!("{g:.2}"));
    }
    if !e.grid_markers.is_empty() {
        let g: Vec<String> = e.grid_markers.iter().map(|(s, b)| format!("{s:.6}@{b:.6}")).collect();
        put(&mut o, "gridm", &g.join(";"));
    }
    if !e.cues.is_empty() {
        put(&mut o, "cues", &crate::grid::cues_text(&e.cues));
    }
    if let Some(c) = &e.cover_file {
        put(&mut o, "cover", &c.to_string_lossy());
    }
    let flags: String = [
        (e.played, 'p'),
        (e.bpm_locked, 'l'),
        (e.grid_user, 'g'),
        (e.analyzed, 'a'),
        (e.has_cover, 'c'),
        (e.cover_removed, 'x'),
        (e.failed, 'f'),
    ]
    .iter()
    .filter(|(b, _)| *b)
    .map(|(_, c)| *c)
    .collect();
    put(&mut o, "flags", &flags);
    o
}

/// Read an entry line written by `entry_line`.
pub fn parse_entry_line(line: &str) -> Option<Entry> {
    let mut it = line.split('\t');
    if it.next()? != "T" {
        return None;
    }
    let mut e = Entry { in_collection: true, ..Default::default() };
    for f in it {
        let Some((k, v)) = f.split_once('=') else { continue };
        let v = unescape(v);
        match k {
            "ref" => {
                if let Some(i) = v.strip_prefix("demo:") {
                    e.source = Source::Demo(i.parse().ok()?);
                } else {
                    e.source = Source::File;
                    e.path = Some(PathBuf::from(v));
                }
            }
            "title" => e.title = v,
            "artist" => e.artist = v,
            "album" => e.album = v,
            "label" => e.label = v,
            "genre" => e.genre = v,
            "comment" => e.comment = v,
            "comment2" => e.comment2 = v,
            "remixer" => e.remixer = v,
            "producer" => e.producer = v,
            "mix" => e.mix = v,
            "catno" => e.catalog_no = v,
            "date" => e.release_date = v,
            "lyrics" => e.lyrics = v,
            "keytext" => e.key_text = v,
            "imported" => e.import_date = v,
            "lastplayed" => e.last_played = v,
            "trackno" => e.track_no = v.parse().unwrap_or(0),
            "bitrate" => e.bitrate = v.parse().unwrap_or(0),
            "rating" => e.rating = v.parse().unwrap_or(0),
            "color" => e.color = v.parse().unwrap_or(0),
            "plays" => e.play_count = v.parse().unwrap_or(0),
            "bpm" => e.bpm = v.parse().ok(),
            "secs" => e.seconds = v.parse().ok(),
            "key" => e.key = v.parse().ok(),
            "grid" => e.grid_secs = v.parse().ok(),
            "gain" => e.gain_db = v.parse().ok(),
            "gridm" => e.grid_markers = crate::grid::Grid::parse_markers(&v),
            "cues" => e.cues = crate::grid::parse_cues(&v),
            "cover" => e.cover_file = Some(PathBuf::from(v)),
            "flags" => {
                e.played = v.contains('p');
                e.bpm_locked = v.contains('l');
                e.grid_user = v.contains('g');
                e.analyzed = v.contains('a');
                e.has_cover = v.contains('c');
                e.cover_removed = v.contains('x');
                e.failed = v.contains('f');
            }
            _ => {}
        }
    }
    if let Source::Demo(i) = e.source {
        if i >= DEMOS.len() {
            return None;
        }
    }
    Some(e)
}

// ---------------------------------------------------------------- stripes

pub fn stripe_file(r: &str) -> PathBuf {
    data_dir().join("Stripes").join(format!("{}.stripe", hash_str(r)))
}

/// Overview stripe saved after analysis: 400 columns of low, mid, high, peak (0..255 each).
pub const STRIPE_W: usize = 400;

pub fn make_stripe(t: &crate::track::Track) -> Vec<[u8; 4]> {
    let n = t.wave.len().max(1);
    (0..STRIPE_W)
        .map(|x| {
            let b0 = x * n / STRIPE_W;
            let b1 = ((x + 1) * n / STRIPE_W).max(b0 + 1).min(n) - 1;
            let c = crate::wave::column(&t.wave, b0, b1);
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
            [q(c.lo), q(c.mid), q(c.hi), q(c.max.abs().max(c.min.abs()))]
        })
        .collect()
}

pub fn save_stripe(r: &str, s: &[[u8; 4]]) {
    let f = stripe_file(r);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let bytes: Vec<u8> = s.iter().flatten().copied().collect();
    let _ = std::fs::write(f, bytes);
}

pub fn load_stripe(r: &str) -> Option<Vec<[u8; 4]>> {
    let b = std::fs::read(stripe_file(r)).ok()?;
    Some(b.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect())
}

// ---------------------------------------------------------------- analysis

/// Options of the Analyze dialog (manual lines 4366-4400).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnalyzeOpts {
    pub bpm: bool,
    /// Tempo range for this analysis (None = Analyze Options page).
    pub range: Option<(f64, f64)>,
    pub grid: bool,
    pub key: bool,
    pub gain: bool,
    pub replace_locked: bool,
    /// HV-177: an explicit Analyze the user confirmed ("Replace") may replace a grid edited by hand.
    /// Never set by automatic analysis (load, import, version re-analysis).
    pub replace_user_grid: bool,
}
impl AnalyzeOpts {
    /// "All": everything, as set on the Analyze Options page; locked values are kept.
    pub fn all() -> Self {
        AnalyzeOpts { bpm: true, range: None, grid: true, key: true, gain: true, replace_locked: false, replace_user_grid: false }
    }
}

pub struct AnalysisResult {
    pub bpm: f64,
    pub grid_secs: f64,
    pub key: Option<u8>,
    pub seconds: f64,
    pub gain_db: f32,
    pub stripe: Vec<[u8; 4]>,
}

pub struct Analysed {
    pub path: PathBuf,
    pub opts: AnalyzeOpts,
    pub result: Result<AnalysisResult, String>,
}

/// Auto-gain as Traktor 4.4.1 analyses it (HV-016, measured 11-12 Nov 2026 on 37 synthetic
/// files: `reference/parity/autogain/traktor441-synthetic-2026-11-12.tsv`). Traktor's gain falls
/// 1 dB for each dB louder, weighs frequencies by `TRAKTOR_WEIGHT`, ignores silence and lets the
/// loud parts decide: the model takes the mean level of the loudest 6 % of 200 ms blocks. Over the
/// 37 files it is within 0.51 dB of Traktor (RMS 0.21 dB). A track that comes with Traktor's own
/// gain keeps that (`collection`); this is for the rest.
pub fn auto_gain_db(t: &crate::track::Track) -> f32 {
    // a streamed song has no whole buffer to measure (the loudness pass over it comes with the streamed analysis)
    if t.stream.is_some() {
        return 0.0;
    }
    match traktor_loudness(&t.data, t.sr) {
        Some(l) => gain_for_loudness(l).clamp(-24.0, 24.0),
        None => 0.0,
    }
}

/// HV-016 `--gain-report <list.csv> <root> <out.csv>`: for each track of the list
/// (`reference/parity/autogain/traktor311-vs-harvesta-*.csv`: Traktor's stored gain, the old
/// model's, ..., the path under `root`), the new model's gain; writes `out.csv` and prints the
/// error spread of both models. The music files are only read. Returns the exit code.
pub fn gain_report(list: &Path, root: &Path, out: &Path) -> i32 {
    let Ok(text) = std::fs::read_to_string(list) else {
        eprintln!("cannot read {}", list.display());
        return 1;
    };
    let mut rows = vec!["traktor_db,old_db,new_db,loudness,file".to_string()];
    let (mut old_e, mut new_e) = (Vec::new(), Vec::new());
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.splitn(6, ',').collect();
        let (Some(t), Some(o), Some(file)) = (f.first().and_then(|x| x.parse::<f32>().ok()), f.get(1).and_then(|x| x.parse::<f32>().ok()), f.get(5)) else { continue };
        let path = root.join(file.replace('\\', std::path::MAIN_SEPARATOR_STR));
        match crate::track::decode_file(&path, crate::track::Timeline::Gapless) {
            Ok(d) => match traktor_loudness(&d.data, d.sr) {
                Some(l) => {
                    let g = gain_for_loudness(l).clamp(-24.0, 24.0);
                    old_e.push(o - t);
                    new_e.push(g - t);
                    rows.push(format!("{t},{o},{g:.3},{l:.3},\"{file}\""));
                }
                None => eprintln!("silent: {file}"),
            },
            Err(e) => eprintln!("cannot decode {file}: {e}"),
        }
    }
    let stat = |e: &[f32]| {
        let n = e.len().max(1) as f32;
        let mean = e.iter().sum::<f32>() / n;
        let mae = e.iter().map(|x| x.abs()).sum::<f32>() / n;
        let within = |d: f32| e.iter().filter(|x| x.abs() <= d).count() as f32 / n * 100.0;
        format!("n {} mean {mean:+.2} dB, mean abs {mae:.2} dB, within 0.6 dB {:.0} %, within 1 dB {:.0} %, worst {:.2} dB", e.len(), within(0.6), within(1.0), e.iter().fold(0.0f32, |m, x| m.max(x.abs())))
    };
    println!("old model: {}", stat(&old_e));
    println!("new model: {}", stat(&new_e));
    if std::fs::write(out, rows.join("
") + "
").is_err() {
        eprintln!("cannot write {}", out.display());
        return 1;
    }
    0
}

/// Traktor's gain for a loudness from `traktor_loudness` (unclamped).
pub fn gain_for_loudness(l: f32) -> f32 {
    -6.965 - l
}

/// Traktor's frequency weighting, dB against 1 kHz: the negative of its gain for a -12 dB sine at
/// each frequency, less its gain at 1 kHz (measured; 16 kHz is ignored, so it is set to -60).
const TRAKTOR_WEIGHT: [(f64, f64); 21] = [
    (31.5, -18.561),
    (40.0, -16.312),
    (50.0, -14.01),
    (60.0, -12.013),
    (63.0, -11.454),
    (80.0, -8.689),
    (100.0, -6.057),
    (125.0, -3.647),
    (160.0, -1.499),
    (250.0, 0.832),
    (400.0, 1.838),
    (630.0, 1.555),
    (1000.0, 0.0),
    (1600.0, 0.143),
    (2500.0, 4.969),
    (4000.0, 8.096),
    (6300.0, -1.642),
    (8000.0, -7.161),
    (10000.0, -8.726),
    (12500.0, -25.382),
    (16000.0, -60.0),
];

/// The weighting at `hz` (dB): straight lines in log frequency between the measured points, the
/// lowest slope carried on below 31.5 Hz, -60 above 16 kHz, never under -80.
fn traktor_weight_db(hz: f64) -> f64 {
    let lf = hz.max(1.0).log10();
    let p = |i: usize| (TRAKTOR_WEIGHT[i].0.log10(), TRAKTOR_WEIGHT[i].1);
    let w = if lf < p(0).0 {
        let ((x0, y0), (x1, y1)) = (p(0), p(1));
        y0 + (lf - x0) * (y1 - y0) / (x1 - x0)
    } else if lf >= p(TRAKTOR_WEIGHT.len() - 1).0 {
        -60.0
    } else {
        let i = (1..TRAKTOR_WEIGHT.len()).find(|&i| p(i).0 > lf).unwrap_or(TRAKTOR_WEIGHT.len() - 1);
        let ((x0, y0), (x1, y1)) = (p(i - 1), p(i));
        y0 + (lf - x0) * (y1 - y0) / (x1 - x0)
    };
    w.max(-80.0)
}

/// The loudness Traktor's auto-gain goes by, of interleaved stereo `data` (the two channels
/// summed at -3 dB each, as the fit's mono mix): 200 ms Hann-windowed blocks, each one's power weighted by `TRAKTOR_WEIGHT`; blocks
/// under -70 dB are silence and left out; the loudness is the mean level of the blocks at or above
/// the 94th percentile. None for silence or under one block of audio.
pub fn traktor_loudness(data: &[f32], sr: u32) -> Option<f32> {
    if sr == 0 {
        return None;
    }
    let n = (sr as f64 * 0.2).round() as usize;
    let frames = data.len() / 2;
    if frames < n || n < 2 {
        return None;
    }
    let hann: Vec<f64> = (0..n).map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (n - 1) as f64).cos()).collect();
    let norm = hann.iter().map(|h| h * h).sum::<f64>() * n as f64 / 2.0;
    let weights: Vec<f64> = (0..=n / 2).map(|k| 10f64.powf(traktor_weight_db(k as f64 * sr as f64 / n as f64) / 10.0)).collect();
    let fft = rustfft::FftPlanner::new().plan_fft_forward(n);
    let mut buf = vec![rustfft::num_complex::Complex::new(0.0f64, 0.0); n];
    let mut levels = Vec::with_capacity(frames / n);
    for b in 0..frames / n {
        for (i, c) in buf.iter_mut().enumerate() {
            let f = b * n + i;
            *c = rustfft::num_complex::Complex::new((data[f * 2] as f64 + data[f * 2 + 1] as f64) * std::f64::consts::FRAC_1_SQRT_2 * hann[i], 0.0);
        }
        fft.process(&mut buf);
        let pw = buf[..=n / 2].iter().zip(&weights).map(|(c, w)| c.norm_sqr() * w).sum::<f64>() / norm;
        let l = 10.0 * pw.max(1e-20).log10();
        if l > -70.0 {
            levels.push(l);
        }
    }
    if levels.is_empty() {
        return None;
    }
    levels.sort_by(|a, b| a.total_cmp(b));
    // the 94th percentile, interpolated between neighbours (as numpy's)
    let pos = 0.94 * (levels.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    let t = levels[lo] + (levels[hi] - levels[lo]) * (pos - lo as f64);
    let top: Vec<f64> = levels.iter().copied().filter(|&l| l >= t).collect();
    Some((top.iter().sum::<f64>() / top.len() as f64) as f32)
}

pub fn result_of(t: &crate::track::Track) -> AnalysisResult {
    AnalysisResult {
        bpm: t.bpm,
        grid_secs: t.grid_offset / t.sr as f64,
        key: t.key,
        seconds: t.seconds(),
        gain_db: auto_gain_db(t),
        stripe: make_stripe(t),
    }
}

/// Analyse songs in the background (tempo, grid, key, gain, stripe): one after another, or on
/// `threads` workers at once (Analyze dialog > Parallel Processing).
pub fn analyse_all(jobs: Vec<(PathBuf, AnalyzeOpts)>, ctx: egui::Context, threads: usize) -> Receiver<Analysed> {
    let (tx, rx) = channel();
    let queue = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from(jobs)));
    for _ in 0..threads.max(1) {
        let (tx, queue, ctx) = (tx.clone(), queue.clone(), ctx.clone());
        std::thread::spawn(move || {
            // HV-218: analysis never competes with the decks and the screen (the process may run at high priority in DJ mode)
            crate::sys::load_thread_priority();
            analysis_worker(&queue, &|| crate::heatguard::is_shed(crate::heatguard::Shed::BackgroundAnalysis) || crate::heatguard::hold_heavy(), &|| std::thread::sleep(std::time::Duration::from_millis(1000)), |p, opts| {
                let result = crate::track::with_bpm_range(opts.range, || {
                    crate::track::load_file_quiet(&p, String::new(), String::new()).map(|t| result_of(&t))
                });
                let sent = tx.send(Analysed { path: p, opts, result }).is_ok();
                if sent {
                    ctx.request_repaint();
                }
                sent
            });
        });
    }
    rx
}

/// HV-219: the worker loop of the background analysis. Before it takes the next song it asks `hot`
/// (heat guard level 3 or the battery hold); while that is true it waits (`pause`) and takes nothing,
/// so the songs stay in the queue (the counters count only finished songs) and the batch carries on by
/// itself when the level is given back. `run` returns false when the receiver is gone.
pub(crate) fn analysis_worker(
    queue: &std::sync::Mutex<std::collections::VecDeque<(PathBuf, AnalyzeOpts)>>,
    hot: &dyn Fn() -> bool,
    pause: &dyn Fn(),
    mut run: impl FnMut(PathBuf, AnalyzeOpts) -> bool,
) {
    let mut waiting = false;
    loop {
        while hot() {
            if !waiting {
                waiting = true;
                crate::health::event("analysis_paused", "the heat guard (or a low battery) holds the analysis batch between songs; it resumes by itself");
            }
            pause();
        }
        if waiting {
            waiting = false;
            crate::health::event("analysis_resumed", "the heat guard gave the level back; the analysis batch carries on");
        }
        let next = queue.lock().ok().and_then(|mut q| q.pop_front());
        let Some((p, opts)) = next else { return };
        if !run(p, opts) {
            return;
        }
    }
}

/// Store analysis results in an entry, keeping locked values unless asked to replace them.
pub fn store_analysis(e: &mut Entry, r: &AnalysisResult, o: &AnalyzeOpts) {
    store_analysis_fields(e, r, o);
    save_stripe(&entry_ref(e), &r.stripe);
}

/// `store_analysis` without writing the stripe file (a deck load's worker already wrote it).
pub fn store_analysis_fields(e: &mut Entry, r: &AnalysisResult, o: &AnalyzeOpts) {
    let locked = e.bpm_locked && !o.replace_locked;
    e.seconds = Some(r.seconds);
    if !locked {
        // HV-177: a grid edited by hand keeps its tempo and markers unless the user said Replace
        if o.bpm && (!e.grid_user || o.replace_user_grid) {
            e.bpm = Some(r.bpm);
            if o.grid {
                // a new analysis sets one Grid Marker; manual markers are removed
                e.grid_secs = Some(r.grid_secs);
                e.grid_markers.clear();
                e.grid_user = false;
            }
        }
        if o.key {
            e.key = r.key;
        }
        if o.gain {
            e.gain_db = Some(r.gain_db);
        }
    }
    e.analyzed = true;
    e.failed = false;
    e.has_stripe = true;
}

// ---------------------------------------------------------------- columns, sorting, searching

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Col {
    Index,
    Status,
    /// BPM-lock icon (its own column, as in Traktor's list).
    Lock,
    /// Letters of the decks the track is loaded in.
    DeckLetter,
    Cover,
    Title,
    Artist,
    Release,
    Mix,
    Remixer,
    Producer,
    Label,
    Genre,
    CatalogNo,
    ReleaseDate,
    TrackNo,
    Bpm,
    Key,
    KeyText,
    Time,
    Rating,
    Color,
    Comment,
    Comment2,
    Bitrate,
    PlayCount,
    LastPlayed,
    ImportDate,
    Gain,
    FileName,
    FilePath,
    Analyzed,
    Lyrics,
    /// Overview stripe of the track (Traktor's PREVIEW column).
    Preview,
    // History and Archive only
    StartTime,
    Duration,
    Deck,
}

pub const ALL_COLS: [Col; 37] = [
    Col::Index,
    Col::Status,
    Col::Lock,
    Col::DeckLetter,
    Col::Cover,
    Col::Title,
    Col::Artist,
    Col::Release,
    Col::Mix,
    Col::Remixer,
    Col::Producer,
    Col::Label,
    Col::Genre,
    Col::CatalogNo,
    Col::ReleaseDate,
    Col::TrackNo,
    Col::Bpm,
    Col::Key,
    Col::KeyText,
    Col::Time,
    Col::Rating,
    Col::Color,
    Col::Comment,
    Col::Comment2,
    Col::Bitrate,
    Col::PlayCount,
    Col::LastPlayed,
    Col::ImportDate,
    Col::Gain,
    Col::FileName,
    Col::FilePath,
    Col::Analyzed,
    Col::Lyrics,
    Col::Preview,
    Col::StartTime,
    Col::Duration,
    Col::Deck,
];

impl Col {
    pub fn name(self) -> &'static str {
        match self {
            Col::Index => "#",
            Col::Status => "",
            Col::Lock => "Lock",
            Col::DeckLetter => "Deck Letter",
            Col::Cover => "Cover Art",
            Col::Title => "Title",
            Col::Artist => "Artist",
            Col::Release => "Release",
            Col::Mix => "Mix",
            Col::Remixer => "Remixer",
            Col::Producer => "Producer",
            Col::Label => "Label",
            Col::Genre => "Genre",
            Col::CatalogNo => "Catalog No.",
            Col::ReleaseDate => "Release Date",
            Col::TrackNo => "Track No.",
            Col::Bpm => "BPM",
            Col::Key => "Key",
            Col::KeyText => "Key Text",
            Col::Time => "Time",
            Col::Rating => "Rating",
            Col::Color => "Color",
            Col::Comment => "Comment",
            Col::Comment2 => "Comment 2",
            Col::Bitrate => "Bitrate",
            Col::PlayCount => "Play Count",
            Col::LastPlayed => "Last Played",
            Col::ImportDate => "Import Date",
            Col::Gain => "Gain",
            Col::FileName => "File Name",
            Col::FilePath => "File Path",
            Col::Analyzed => "Analyzed",
            Col::Lyrics => "Lyrics",
            Col::Preview => "Preview",
            Col::StartTime => "Start Time",
            Col::Duration => "Duration",
            Col::Deck => "Deck",
        }
    }
    /// Name in the header's column menu (Traktor's wording: the status column is "Icons",
    /// the track number "Track").
    pub fn menu_name(self) -> &'static str {
        match self {
            Col::Status => "Icons",
            Col::TrackNo => "Track",
            c => c.name(),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Col::Index => "index",
            Col::Status => "status",
            Col::Lock => "lock",
            Col::DeckLetter => "deckletter",
            Col::Cover => "cover",
            Col::Comment2 => "comment2",
            Col::CatalogNo => "catno",
            Col::ReleaseDate => "date",
            Col::TrackNo => "trackno",
            Col::KeyText => "keytext",
            Col::PlayCount => "plays",
            Col::LastPlayed => "lastplayed",
            Col::ImportDate => "imported",
            Col::FileName => "file",
            Col::FilePath => "filepath",
            Col::Analyzed => "analyzed",
            Col::Lyrics => "lyrics",
            Col::Preview => "preview",
            Col::StartTime => "start",
            other => {
                // simple names
                match other {
                    Col::Title => "title",
                    Col::Artist => "artist",
                    Col::Release => "release",
                    Col::Mix => "mix",
                    Col::Remixer => "remixer",
                    Col::Producer => "producer",
                    Col::Label => "label",
                    Col::Genre => "genre",
                    Col::Bpm => "bpm",
                    Col::Key => "key",
                    Col::Time => "time",
                    Col::Rating => "rating",
                    Col::Color => "color",
                    Col::Comment => "comment",
                    Col::Bitrate => "bitrate",
                    Col::Gain => "gain",
                    Col::Duration => "duration",
                    _ => "deck",
                }
            }
        }
    }
    pub fn from_key(s: &str) -> Option<Col> {
        ALL_COLS.iter().copied().find(|c| c.key() == s)
    }
    /// Text tags that can be edited in the list (inline editing) and in the Edit dialog.
    pub fn editable(self) -> bool {
        matches!(
            self,
            Col::Title
                | Col::Artist
                | Col::Release
                | Col::Mix
                | Col::Remixer
                | Col::Producer
                | Col::Label
                | Col::Genre
                | Col::CatalogNo
                | Col::ReleaseDate
                | Col::Comment
                | Col::Comment2
                | Col::KeyText
                | Col::TrackNo
        )
    }
    pub fn history_only(self) -> bool {
        matches!(self, Col::StartTime | Col::Duration | Col::Deck)
    }
}

/// Text of an entry for a column (for display, sorting, search and export).
pub fn cell_text(e: &Entry, c: Col) -> String {
    match c {
        Col::Title => e.title.clone(),
        Col::Artist => e.artist.clone(),
        Col::Release => e.album.clone(),
        Col::Mix => e.mix.clone(),
        Col::Remixer => e.remixer.clone(),
        Col::Producer => e.producer.clone(),
        Col::Label => e.label.clone(),
        Col::Genre => e.genre.clone(),
        Col::CatalogNo => e.catalog_no.clone(),
        Col::ReleaseDate => e.release_date.clone(),
        Col::TrackNo => if e.track_no > 0 { e.track_no.to_string() } else { String::new() },
        Col::Bpm => e.bpm.map(|b| format!("{b:.2}")).unwrap_or_default(),
        Col::Key => e.key.map(crate::track::key_label).unwrap_or_default(),
        Col::KeyText => e.key_text.clone(),
        Col::Time => e.seconds.map(crate::wave::fmt_time).unwrap_or_default(),
        Col::Rating => "*".repeat(e.rating as usize),
        Col::Color => color_name(e.color).to_string(),
        Col::Comment => {
            if !e.comment.is_empty() {
                e.comment.clone()
            } else {
                match e.source {
                    Source::Demo(_) => "built-in demo".into(),
                    Source::File if e.failed => "could not be opened".into(),
                    _ => String::new(),
                }
            }
        }
        Col::Comment2 => e.comment2.clone(),
        Col::Bitrate => if e.bitrate > 0 { format!("{} kbps", e.bitrate) } else { String::new() },
        Col::PlayCount => if e.play_count > 0 { e.play_count.to_string() } else { String::new() },
        Col::LastPlayed => e.last_played.clone(),
        Col::ImportDate => e.import_date.clone(),
        Col::Gain => e.gain_db.map(|g| format!("{g:+.1} dB")).unwrap_or_default(),
        Col::FileName => e.file_name(),
        Col::FilePath => e.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        Col::Analyzed => if e.analyzed { "Yes".into() } else { String::new() },
        Col::Lyrics => e.lyrics.clone(),
        _ => String::new(),
    }
}

/// Set an editable text column (inline editing and the Edit dialog).
pub fn set_cell(e: &mut Entry, c: Col, v: &str) {
    let v = v.trim().to_string();
    match c {
        Col::Title => e.title = v,
        Col::Artist => e.artist = v,
        Col::Release => e.album = v,
        Col::Mix => e.mix = v,
        Col::Remixer => e.remixer = v,
        Col::Producer => e.producer = v,
        Col::Label => e.label = v,
        Col::Genre => e.genre = v,
        Col::CatalogNo => e.catalog_no = v,
        Col::ReleaseDate => e.release_date = v,
        Col::Comment => e.comment = v,
        Col::Comment2 => e.comment2 = v,
        Col::KeyText => e.key_text = v,
        Col::TrackNo => e.track_no = v.parse().unwrap_or(0),
        _ => {}
    }
}

/// Track status for the status column sort: played, playing, unplayed, missing
/// (manual lines 3872-3878).
pub fn status_rank(e: &Entry, playing: bool) -> u8 {
    if e.missing {
        3
    } else if playing {
        1
    } else if e.played {
        0
    } else {
        2
    }
}

/// Sort `rows` (entry indices) by a column. `rows` must be in original order; a stable sort
/// keeps the original order between equal values. `playing(i)` tells if entry i is playing.
pub fn sort_rows(entries: &[Entry], rows: &mut [usize], col: Col, ascending: bool, playing: &dyn Fn(usize) -> bool) {
    if col == Col::Index {
        if !ascending {
            rows.reverse();
        }
        return;
    }
    let num = |e: &Entry| -> Option<f64> {
        match col {
            Col::Bpm => e.bpm,
            Col::Time => e.seconds,
            Col::Rating => Some(e.rating as f64),
            Col::TrackNo => Some(e.track_no as f64),
            Col::Bitrate => Some(e.bitrate as f64),
            Col::PlayCount => Some(e.play_count as f64),
            Col::Gain => e.gain_db.map(|g| g as f64),
            Col::Key => e.key.map(|k| key_sort_value(k) as f64),
            Col::Color => if e.color == 0 { None } else { Some(e.color as f64) },
            Col::Cover => Some(if e.has_cover || e.cover_file.is_some() { 0.0 } else { 1.0 }),
            Col::Analyzed => Some(if e.analyzed { 0.0 } else { 1.0 }),
            Col::Preview => Some(if e.has_stripe { 0.0 } else { 1.0 }),
            _ => None,
        }
    };
    let numeric = matches!(
        col,
        Col::Bpm | Col::Time | Col::Rating | Col::TrackNo | Col::Bitrate | Col::PlayCount | Col::Gain | Col::Key | Col::Color | Col::Cover | Col::Analyzed | Col::Preview
    );
    if col == Col::Status {
        rows.sort_by_key(|&i| status_rank(&entries[i], playing(i)));
    } else if numeric {
        // empty values go last in either direction
        rows.sort_by(|&a, &b| match (num(&entries[a]), num(&entries[b])) {
            (Some(x), Some(y)) => {
                let o = x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal);
                if ascending { o } else { o.reverse() }
            }
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        });
        return;
    } else {
        let keys: HashMap<usize, String> = rows.iter().map(|&i| (i, cell_text(&entries[i], col).to_lowercase())).collect();
        rows.sort_by(|a, b| {
            let (x, y) = (&keys[a], &keys[b]);
            match (x.is_empty(), y.is_empty()) {
                (false, true) => std::cmp::Ordering::Less,
                (true, false) => std::cmp::Ordering::Greater,
                _ => {
                    let o = x.cmp(y);
                    if ascending { o } else { o.reverse() }
                }
            }
        });
        return;
    }
    if !ascending {
        rows.reverse();
    }
}

/// Keys sort in Open Key order (1d, 1m, 2d, 2m, ...).
pub fn key_sort_value(k: u8) -> u32 {
    let (n, minor) = crate::track::open_key_number(k);
    n as u32 * 2 + minor as u32
}

/// Live search: every word must be found in one of the text tags. "color:Red" matches a colour tag.
pub fn matches_search(e: &Entry, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = [
        &e.title, &e.artist, &e.album, &e.label, &e.genre, &e.comment, &e.comment2, &e.remixer, &e.producer, &e.mix,
        &e.catalog_no, &e.key_text, &e.release_date,
    ]
    .iter()
    .map(|s| s.to_lowercase())
    .collect::<Vec<_>>()
    .join("\u{1}")
        + "\u{1}"
        + &e.file_name().to_lowercase()
        + "\u{1}"
        + &e.key.map(crate::track::key_label).unwrap_or_default().to_lowercase();
    q.split_whitespace().all(|w| {
        if let Some(c) = w.strip_prefix("color:") {
            color_name(e.color).to_lowercase() == c
        } else {
            hay.contains(w)
        }
    })
}

/// Estimate the bitrate from the file size and length (kbps).
pub fn estimate_bitrate(path: &Path, seconds: f64) -> Option<u32> {
    let len = std::fs::metadata(path).ok()?.len();
    (seconds > 1.0).then(|| (len as f64 * 8.0 / seconds / 1000.0).round() as u32)
}

#[cfg(test)]
mod tests {


    #[test]
    fn the_old_recordings_folder_is_renamed_once_and_stored_paths_follow() {
        let root = std::env::temp_dir().join(format!("hv300-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (music, data) = (root.join("Music"), root.join("data"));
        let old = music.join("Harvesta PRO Recordings");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(data.join("Backup")).unwrap();
        std::fs::write(old.join("mix 1.wav"), b"RIFFdata").unwrap();
        let (o, n) = (old.to_string_lossy().into_owned(), music.join("Harvesta Recordings").to_string_lossy().into_owned());
        std::fs::write(data.join("collection.txt"), format!("track\t{o}\\mix 1.wav\ntrack\tD:\\other.mp3\n")).unwrap();
        let shouted = o.replace('\\', "/").to_uppercase().replace("HARVESTA PRO", "Harvesta PRO");
        std::fs::write(data.join("settings.txt"), format!("rec_dir={shouted}\n")).unwrap();
        std::fs::write(data.join("Backup").join("collection_old.txt"), &o).unwrap();
        let said = migrate_recordings_folder(&music, &data).expect("it ran");
        assert!(said.starts_with("renamed"), "{said}");
        assert!(!old.exists() && music.join("Harvesta Recordings").join("mix 1.wav").is_file());
        assert_eq!(std::fs::read(music.join("Harvesta Recordings").join("mix 1.wav")).unwrap(), b"RIFFdata", "the file is untouched");
        let c = std::fs::read_to_string(data.join("collection.txt")).unwrap();
        assert!(c.contains(&format!("{n}\\mix 1.wav")) && c.contains("D:\\other.mp3") && !c.contains("PRO"), "{c}");
        assert!(std::fs::read_to_string(data.join("settings.txt")).unwrap().to_ascii_lowercase().contains("harvesta recordings"));
        assert_eq!(std::fs::read_to_string(data.join("Backup").join("collection_old.txt")).unwrap(), o, "backups stay as they were");
        // once: the old folder is gone, so a second start does nothing
        assert_eq!(migrate_recordings_folder(&music, &data), None);
        // the target exists: nothing changes
        std::fs::create_dir_all(&old).unwrap();
        let said = migrate_recordings_folder(&music, &data).unwrap();
        assert!(said.starts_with("kept") && old.is_dir(), "{said}");
        let _ = std::fs::remove_dir_all(&root);
    }

#[test]
    fn a_mix_recorded_before_the_rename_shows_the_new_artist_name() {
        assert_eq!(renamed_recording_artist("Harvesta PRO recording"), Some("Harvesta recording"));
        assert_eq!(renamed_recording_artist("Harvesta recording"), None);
        assert_eq!(renamed_recording_artist("Harvesta PRO demo"), None);
        let src = include_str!("browser_logic.rs");
        assert!(src.contains("library::renamed_recording_artist(&e.artist)"));
        assert!(src.contains("\"Harvesta recording\".into()"), "new recordings already use the new name");
    }

    #[test]
    fn a_collection_saved_with_the_old_demo_artist_shows_the_new_name() {
        assert_eq!(renamed_demo_artist("Harvesta PRO demo"), Some("DECKS demo"));
        assert_eq!(renamed_demo_artist("Harvesta demo"), Some("DECKS demo"));
        assert_eq!(renamed_demo_artist("DECKS demo"), None);
        assert_eq!(renamed_demo_artist("Some Artist"), None);
        assert!(demo_entries().iter().all(|e| e.artist == "DECKS demo"), "new installs already use the new name");
        // the read path applies it (so an existing collection is rewritten under the new name)
        let src = include_str!("browser_logic.rs");
        assert!(src.contains("library::renamed_demo_artist(&d.artist)"));
    }

    use super::*;

    /// HV-219: the analysis worker asks the heat guard before each song, takes nothing while it is hot,
    /// keeps the queue intact, and carries on by itself when the level is given back (fake level, no clock).
    #[test]
    fn the_analysis_worker_pauses_between_songs_while_hot_and_resumes_by_itself() {
        use std::cell::{Cell, RefCell};
        use std::collections::VecDeque;
        let jobs: VecDeque<(PathBuf, AnalyzeOpts)> = (0..4).map(|i| (PathBuf::from(format!("s{i}.mp3")), AnalyzeOpts::all())).collect();
        let queue = std::sync::Mutex::new(jobs);
        let done = RefCell::new(Vec::new());
        let waits = Cell::new(0usize);
        let hot_now = Cell::new(false);
        // the fake level goes hot after the second song and cools after five pauses
        let hot = || hot_now.get();
        let pause = || {
            waits.set(waits.get() + 1);
            // while paused the queue still holds the two songs not started
            assert_eq!(queue.lock().unwrap().len(), 2, "a paused batch keeps its queue");
            assert_eq!(done.borrow().len(), 2, "a paused batch starts nothing");
            if waits.get() == 5 {
                hot_now.set(false);
            }
        };
        analysis_worker(&queue, &hot, &pause, |p, _| {
            done.borrow_mut().push(p);
            if done.borrow().len() == 2 {
                hot_now.set(true);
            }
            true
        });
        assert_eq!(waits.get(), 5, "it waited the whole hot spell");
        assert_eq!(done.borrow().len(), 4, "and then finished the batch by itself");
        assert!(queue.lock().unwrap().is_empty());
    }

    /// HV-219: a gone receiver ends the worker (no analysis of a cancelled batch).
    #[test]
    fn the_analysis_worker_stops_when_the_receiver_is_gone() {
        let queue = std::sync::Mutex::new((0..3).map(|i| (PathBuf::from(format!("s{i}.mp3")), AnalyzeOpts::all())).collect());
        let mut n = 0;
        analysis_worker(&queue, &|| false, &|| {}, |_, _| {
            n += 1;
            false
        });
        assert_eq!(n, 1);
    }

    /// HV-218: a thread that runs the analysis setup is below normal (read back from Windows).
    #[cfg(windows)]
    #[test]
    fn an_analysis_worker_thread_runs_below_normal() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> isize;
            fn GetThreadPriority(thread: isize) -> i32;
        }
        let p = std::thread::spawn(|| {
            crate::sys::load_thread_priority();
            // SAFETY: the pseudo-handle of this thread.
            unsafe { GetThreadPriority(GetCurrentThread()) }
        })
        .join()
        .unwrap();
        assert_eq!(p, -1);
    }

    /// HV-016: Traktor 4.4.1's analysed gain on its 37 synthetic test files (11-12 Nov 2026).
    fn traktor_gain(name: &str) -> f32 {
        include_str!("../../reference/parity/autogain/traktor441-synthetic-2026-11-12.tsv")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .find_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.first() == Some(&name)).then(|| f[1].parse().unwrap())
            })
            .unwrap_or_else(|| panic!("{name} not measured"))
    }

    const SR: u32 = 44100;

    /// Stereo (both channels the same) at `db` RMS.
    fn stereo_at(mono: &[f64], db: f64) -> Vec<f32> {
        let rms = (mono.iter().map(|x| x * x).sum::<f64>() / mono.len() as f64).sqrt();
        let g = 10f64.powf(db / 20.0) / rms;
        mono.iter().flat_map(|x| [(x * g) as f32; 2]).collect()
    }

    fn sine(hz: f64) -> Vec<f64> {
        (0..SR as usize * 20).map(|i| (std::f64::consts::TAU * hz * i as f64 / SR as f64).sin()).collect()
    }

    /// 20 s of pink (or white) noise from a fixed seed: random spectrum, 1/sqrt(f) for pink.
    fn noise(pink: bool, seed: u64) -> Vec<f64> {
        let n = SR as usize * 20;
        let mut x = seed;
        let mut rnd = || {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut s: Vec<rustfft::num_complex::Complex<f64>> = (0..n)
            .map(|k| {
                let f = k.min(n - k) as f64 * SR as f64 / n as f64;
                let a = if k == 0 { 0.0 } else if pink { 1.0 / f.sqrt() } else { 1.0 };
                // Box-Muller magnitude with a random phase
                let (u, v) = (rnd().max(1e-12), rnd());
                rustfft::num_complex::Complex::from_polar(a * (-2.0 * u.ln()).sqrt(), std::f64::consts::TAU * v)
            })
            .collect();
        rustfft::FftPlanner::new().plan_fft_inverse(n).process(&mut s);
        s.iter().map(|c| c.re).collect()
    }

    #[test]
    fn auto_gain_matches_traktors_weighting_on_sines() {
        // the weighting curve itself: a -12 dB sine gets Traktor's gain within 0.25 dB
        for hz in [31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0, 10000.0, 12500.0] {
            let l = traktor_loudness(&stereo_at(&sine(hz), -12.0), SR).unwrap();
            let want = traktor_gain(&format!("AG2 sine {hz} Hz -12 dB"));
            assert!((gain_for_loudness(l) - want).abs() < 0.25, "{hz} Hz: {} vs Traktor {want}", gain_for_loudness(l));
        }
        for hz in [60, 8000] {
            let l = traktor_loudness(&stereo_at(&sine(hz as f64), -12.0), SR).unwrap();
            let want = traktor_gain(&format!("AG sine {hz} Hz -12 dB"));
            assert!((gain_for_loudness(l) - want).abs() < 0.25, "{hz} Hz: {} vs Traktor {want}", gain_for_loudness(l));
        }
        // a level step is a gain step of the same size
        let a = traktor_loudness(&stereo_at(&sine(1000.0), -12.0), SR).unwrap();
        let b = traktor_loudness(&stereo_at(&sine(1000.0), -24.0), SR).unwrap();
        assert!((a - b - 12.0).abs() < 0.01, "{a} {b}");
        assert!(traktor_loudness(&vec![0.0; SR as usize * 4], SR).is_none() && traktor_loudness(&[0.1; 100], SR).is_none());
    }

    #[test]
    fn auto_gain_matches_traktor_on_noise_and_loud_or_quiet_parts() {
        // within 0.6 dB (the model's worst over Traktor's files is 0.51, white noise)
        let pink = noise(true, 16);
        let check = |data: Vec<f32>, name: &str| {
            let got = gain_for_loudness(traktor_loudness(&data, SR).unwrap());
            let want = traktor_gain(name);
            assert!((got - want).abs() < 0.6, "{name}: {got} vs Traktor {want}");
        };
        for db in [-18, -24, -30, -36] {
            let name = if db >= -24 { format!("AG pink {db} dB") } else { format!("AG2 pink {db} dB") };
            check(stereo_at(&pink, db as f64), &name);
        }
        check(stereo_at(&noise(false, 7), -12.0), "AG white -12 dB");
        // loud and quiet parts: silence does not count, a short loud part decides
        let parts = |fracs: &[(f64, Option<f64>)]| -> Vec<f32> {
            let n = pink.len();
            let mut out = Vec::with_capacity(n * 2);
            let mut i = 0;
            for (k, (fr, db)) in fracs.iter().enumerate() {
                let m = if k + 1 < fracs.len() { (n as f64 * fr) as usize } else { n - i };
                match db {
                    Some(db) => out.extend(stereo_at(&pink[i..i + m], *db)),
                    None => out.extend(std::iter::repeat_n(0.0f32, m * 2)),
                }
                i += m;
            }
            out
        };
        check(parts(&[(0.5, None), (0.5, Some(-18.0))]), "AG2 gate 50pc silence 50pc -18");
        check(parts(&[(0.5, Some(-18.0)), (0.5, Some(-30.0))]), "AG2 gate 50pc -18 50pc -30");
        // (the 10 % and 5 % loud files are checked on the files themselves, below: a 1-2 s slice
        // of this pink noise carries a random share of sub-audio energy, so a stand-in made here
        // is not the same loudness as Traktor's file)
    }

    /// The measured files themselves (C:\HvCapture\autogain and autogain2, mini PC):
    /// `cargo test --release auto_gain_on_traktors_test_files -- --ignored`.
    #[test]
    #[ignore]
    fn auto_gain_on_traktors_test_files() {
        let mut worst = (0.0f32, String::new());
        for (dir, prefix) in [(r"C:\HvCapture\autogain", "AG "), (r"C:\HvCapture\autogain2", "AG2 ")] {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                let name = p.file_stem().unwrap().to_string_lossy().to_string();
                if p.extension().is_none_or(|x| x != "wav") || !name.starts_with(prefix) || name.contains("16000") {
                    continue;
                }
                let t = crate::track::decode_file(&p, crate::track::Timeline::Gapless).unwrap();
                let got = gain_for_loudness(traktor_loudness(&t.data, t.sr).unwrap());
                let err = (got - traktor_gain(&name)).abs();
                if err > worst.0 {
                    worst = (err, name.clone());
                }
                assert!(err < 0.6, "{name}: {got} vs Traktor {}", traktor_gain(&name));
            }
        }
        eprintln!("worst {:.2} dB: {}", worst.0, worst.1);
    }

    #[test]
    fn the_demos_have_plain_names_with_their_tempo() {
        // HV-074: no cafe or bakery words; the name says the demo's BPM
        for (i, d) in DEMOS.iter().enumerate() {
            assert_eq!(d.title, format!("Demo Groove {} ({} BPM)", i + 1, d.bpm as u32));
            assert!(!LEGACY_DEMO_TITLES.contains(&d.title));
        }
        assert_eq!(LEGACY_DEMO_TITLES[1], "Sourdough Shuffle", "the old names in the same order");
    }

    #[test]
    fn a_network_share_is_the_same_folder_in_its_plain_and_its_verbatim_spelling() {
        // HV-050: a folder on a share must be found whichever way it is written
        let plain = PathBuf::from(r"\\nas\music\House");
        let verbatim = PathBuf::from(r"\\?\UNC\nas\music\House\mixes");
        assert!(inside_music_folder(&verbatim, &[plain.clone()]).is_some());
        assert!(inside_music_folder(&plain.join("sub"), &[PathBuf::from(r"\\?\unc\NAS\Music\house")]).is_some());
        assert!(inside_music_folder(&PathBuf::from(r"\\nas\music\House2"), &[plain]).is_none());
    }

    fn e(title: &str, artist: &str, bpm: Option<f64>) -> Entry {
        Entry { title: title.into(), artist: artist.into(), bpm, in_collection: true, ..Default::default() }
    }

    #[test]
    fn sorting_by_columns() {
        let es = vec![e("b", "Zed", Some(128.0)), e("a", "Amy", None), e("c", "Amy", Some(90.0))];
        let no = |_: usize| false;
        let mut rows = vec![0, 1, 2];
        sort_rows(&es, &mut rows, Col::Title, true, &no);
        assert_eq!(rows, vec![1, 0, 2]);
        let mut rows = vec![0, 1, 2];
        sort_rows(&es, &mut rows, Col::Title, false, &no);
        assert_eq!(rows, vec![2, 0, 1]);
        // stable: equal artists keep original order
        let mut rows = vec![0, 1, 2];
        sort_rows(&es, &mut rows, Col::Artist, true, &no);
        assert_eq!(rows, vec![1, 2, 0]);
        // numbers; empty values last both ways
        let mut rows = vec![0, 1, 2];
        sort_rows(&es, &mut rows, Col::Bpm, true, &no);
        assert_eq!(rows, vec![2, 0, 1]);
        let mut rows = vec![0, 1, 2];
        sort_rows(&es, &mut rows, Col::Bpm, false, &no);
        assert_eq!(rows, vec![0, 2, 1]);
        // # = original order, a second click reverses it
        let mut rows = vec![0, 1, 2];
        sort_rows(&es, &mut rows, Col::Index, false, &no);
        assert_eq!(rows, vec![2, 1, 0]);
    }

    #[test]
    fn status_sort_order() {
        let mut es = vec![e("unplayed", "", None), e("missing", "", None), e("played", "", None), e("playing", "", None)];
        es[1].missing = true;
        es[2].played = true;
        let playing = |i: usize| i == 3;
        let mut rows = vec![0, 1, 2, 3];
        sort_rows(&es, &mut rows, Col::Status, true, &playing);
        assert_eq!(rows, vec![2, 3, 0, 1]);
    }

    #[test]
    fn search_words_and_colour() {
        let mut x = e("Sunrise Groove", "DJ Toast", None);
        x.genre = "House".into();
        x.color = 4;
        assert!(matches_search(&x, "toast house"));
        assert!(matches_search(&x, "color:green"));
        assert!(!matches_search(&x, "color:red"));
        assert!(!matches_search(&x, "techno"));
    }

    #[test]
    fn collection_line_round_trip() {
        let mut x = e("A\tB", "C;D", Some(124.5));
        x.path = Some(PathBuf::from(r"C:\Music\a.mp3"));
        x.color = 3;
        x.rating = 4;
        x.bpm_locked = true;
        x.comment = "line1\nline2".into();
        let y = parse_entry_line(&entry_line(&x)).unwrap();
        assert_eq!(y.title, "A\tB");
        assert_eq!(y.artist, "C;D");
        assert_eq!(y.comment, "line1\nline2");
        assert_eq!(y.color, 3);
        assert_eq!(y.rating, 4);
        assert!(y.bpm_locked);
        assert_eq!(y.bpm, Some(124.5));
        assert_eq!(entry_ref(&y), r"C:\Music\a.mp3");
    }
}
