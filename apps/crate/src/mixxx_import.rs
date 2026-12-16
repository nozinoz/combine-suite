//! Q-46 (A): the Mixxx source of Import. Read only: the live `mixxxdb.sqlite` is never opened; a COPY of it (and of its -wal and -shm files) is made in a temporary folder and that copy is
//! read, then the copy is removed. What it reads (the table and column facts are from Mixxx's own schema.xml, revision 40; the columns a given database does not have are skipped):
//! the songs (`library` with their place in `track_locations`, deleted ones left out), their hot, main, intro, outro and loop cues (`cues`; positions are frames, turned into milliseconds
//! with the song's sample rate), the playlists (`Playlists` and `PlaylistTracks`, history and hidden lists left out) and the crates (`crates` and `crate_tracks`).

use crate::import_run::{KeepFile, Summary};
use crate::stage::{LibView, Verdict};
use combine_library::api::{CueMode, Field, FieldEdit, FieldValue, ImportCue, ImportRecord, PlaylistKind, Uid};
use combine_library::{LibraryHandle, Role};
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::path::{Path, PathBuf};

/// What the user chose on the page: the play counts and history only when asked for, and the lists switched off (by name).
#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub play_counts: bool,
    /// card 3: false (the default) = a safe copy of each new song's file goes into the Crate library's Music folder; true = the songs are used where they are
    pub in_place: bool,
    pub lists_off: HashSet<String>,
    /// card 4, "Ratings, colours, comments": false = fill the gaps only, true = use the source's values
    pub fields_theirs: bool,
    /// card 4, "Playlists with the same name"
    pub same_name: SameName,
    /// the name the "(from …)" copy of a list and the "From …" cue set carry
    pub source_name: String,
    /// card 4, "Cues and loops" and "Beat grids", for songs Crate already has
    pub cues: CueChoice,
    pub grids: GridChoice,
    /// "Ask me for each track": the songs whose grid the user ticked to be replaced
    pub grid_pick: HashSet<Uid>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CueChoice {
    /// theirs are left out
    KeepMine,
    /// mine are replaced, kept in history
    UseTheirs,
    /// theirs go in a second set named "From <source>"
    #[default]
    KeepBoth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridChoice {
    #[default]
    KeepMine,
    UseTheirs,
    /// a list opens before anything is written; the grids ticked there are replaced
    Ask,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SameName {
    /// the songs are added to the list Crate has, none removed
    #[default]
    Merge,
    /// the source's list comes in as a list of its own, named "<name> (from <source>)"
    Both,
    /// nothing is added
    Skip,
}

/// The rating and comment the library holds for each song (read once, when a song already in Crate needs them).
fn user_fields(h: &LibraryHandle) -> Result<HashMap<Uid, (Option<i64>, String)>, String> {
    use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, PAGE_MAX};
    let (mut out, mut after) = (HashMap::new(), None);
    loop {
        let page = h.list_page(ListQuery { sort: SortKey::Path, dir: Dir::Asc, after: after.take(), limit: Some(PAGE_MAX), filter: Filter::default(), columns: ColumnSet(vec![Column::Rating, Column::Comment]) }).map_err(|e| format!("{e:?}"))?;
        for r in &page.rows {
            out.insert(r.uid, (r.rating, r.comment.clone().unwrap_or_default()));
        }
        match page.next {
            Some(n) => after = Some(n),
            None => return Ok(out),
        }
    }
}

/// What the check shows once the library is read: the songs and lists, and how many of the songs Crate already has.
pub struct Report {
    pub data: Mixxx,
    pub source: PathBuf,
    /// songs whose path the library already has
    pub already: usize,
    /// songs the library has as a different music file (same song, other folder or format)
    pub different: usize,
    /// songs Crate has whose grid differs from the source's: (song, title, mine, theirs), for "Ask me for each track"
    pub grid_diffs: Vec<(Uid, String, String, String)>,
    /// songs Crate has whose cues differ from the source's (the source has cues and Crate holds another number of them)
    pub cues_diff: usize,
    /// lists of the source that carry the name of a list Crate already has
    pub lists_shared: usize,
}

/// A read under way on its own thread: poll `done` from the window's frame.
pub struct Job {
    pub source: PathBuf,
    rx: std::sync::mpsc::Receiver<Result<Report, String>>,
}

impl Job {
    pub fn start(db: &Path, library: Option<LibraryHandle>) -> Job {
        Self::start_with(db, library, read)
    }

    /// The same read for another source: `reader` turns the picked file or folder into songs and lists.
    pub fn start_with(db: &Path, library: Option<LibraryHandle>, reader: fn(&Path) -> Result<Mixxx, String>) -> Job {
        let (tx, rx) = std::sync::mpsc::channel();
        let p = db.to_path_buf();
        std::thread::spawn(move || {
            let r = reader(&p).map(|data| {
                let (mut already, mut different, mut cues_diff, mut lists_shared) = (0, 0, 0, 0);
                let mut grid_diffs = Vec::new();
                if let Some(view) = library.as_ref().and_then(|h| LibView::load(h).ok()) {
                    for t in &data.tracks {
                        match view.judge_track(&t.path, t.length_s, &t.title, &t.artist) {
                            Verdict::Path(u) => {
                                already += 1;
                                if !t.cues.is_empty() && library.as_ref().and_then(|h| h.get_cues(u).ok()).map_or(true, |c| c.len() != t.cues.len()) {
                                    cues_diff += 1;
                                }
                                if let (Some(g), Some(h)) = (&t.grid, library.as_ref()) {
                                    let mine = h.get_grid(u).ok().flatten();
                                    if mine.as_ref().map_or(true, |m| m.bpm.map_or(true, |b| (b - g.bpm).abs() > 1e-6) || m.first_ms.map_or(true, |x| (x - g.offset_ms).abs() >= 0.5)) {
                                        grid_diffs.push((u, t.title.clone(), mine.and_then(|m| m.bpm).map(|b| format!("{b:.1}")).unwrap_or_else(|| "none".into()), format!("{:.1}", g.bpm)));
                                    }
                                }
                            }
                            Verdict::NameLength(_) | Verdict::TitleLength(_) => different += 1,
                            _ => {}
                        }
                    }
                }
                if let Some(h) = library.as_ref() {
                    if let Ok(tree) = h.playlist_tree() {
                        let mut seen = HashSet::new();
                        lists_shared = data.playlists.iter().chain(data.crates.iter()).filter(|l| seen.insert(l.name.clone())).filter(|l| tree.iter().any(|x| x.parent.is_none() && x.name == l.name)).count();
                    }
                }
                Report { data, source: p.clone(), already, different, grid_diffs, cues_diff, lists_shared }
            });
            let _ = tx.send(r);
        });
        Job { source: db.to_path_buf(), rx }
    }

    pub fn done(&self) -> Option<Result<Report, String>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err("the reading stopped unexpectedly".into())),
        }
    }
}

/// A list of songs by their paths (a Mixxx playlist is ordered; a crate has no order).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub name: String,
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Mixxx {
    /// what the import run is called in the library's history (empty: "Mixxx library")
    pub label: String,
    pub tracks: Vec<ImportRecord>,
    pub playlists: Vec<List>,
    pub crates: Vec<List>,
    /// Traktor: the collection's playlist tree (folders kept); when it is there the lists are made from it instead of `playlists`
    pub nml_tree: Vec<crate::nml::reader::NmlNode>,
}

/// Where Mixxx keeps its library on Windows (`%LOCALAPPDATA%\Mixxx\mixxxdb.sqlite`), if it is there.
pub fn default_db() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Mixxx").join("mixxxdb.sqlite")).filter(|p| p.is_file())
}

fn columns(c: &Connection, table: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    if let Ok(mut st) = c.prepare(&format!("PRAGMA table_info({table})")) {
        if let Ok(rows) = st.query_map([], |r| r.get::<_, String>(1)) {
            out.extend(rows.flatten().map(|s| s.to_lowercase()));
        }
    }
    out
}

/// "2024-03-02 21:15:04" (UTC, as SQLite writes CURRENT_TIMESTAMP) as ms since the epoch.
pub(crate) fn parse_ms(s: &str) -> Option<i64> {
    let (d, t) = s.trim().split_once([' ', 'T'])?;
    let mut dp = d.split('-').map(|x| x.parse::<i64>());
    let (y, m, dd) = (dp.next()?.ok()?, dp.next()?.ok()?, dp.next()?.ok()?);
    let mut tp = t.trim_end_matches('Z').split(':').map(|x| x.split('.').next().unwrap_or("0").parse::<i64>());
    let (h, mi, se) = (tp.next()?.ok()?, tp.next().unwrap_or(Ok(0)).ok()?, tp.next().unwrap_or(Ok(0)).ok()?);
    // days from civil (Howard Hinnant)
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + se * 1000)
}

/// Copies the database and its sidecar files into `dir` (the original is only read).
fn copy_db(db: &Path, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("a temporary folder could not be made: {e}"))?;
    let to = dir.join("mixxxdb.sqlite");
    std::fs::copy(db, &to).map_err(|e| format!("the Mixxx library could not be copied: {e}"))?;
    for ext in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{ext}", db.display()));
        if side.is_file() {
            let _ = std::fs::copy(&side, dir.join(format!("mixxxdb.sqlite{ext}")));
        }
    }
    Ok(to)
}

/// Reads a Mixxx library (a copy of it). The live file and its folder are not changed.
pub fn read(db: &Path) -> Result<Mixxx, String> {
    static NEXT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = NEXT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!("crate-mixxx-{}-{seq}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    let copy = copy_db(db, &tmp)?;
    let r = read_copy(&copy);
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

fn read_copy(copy: &Path) -> Result<Mixxx, String> {
    let c = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| format!("this is not a Mixxx library: {e}"))?;
    let have = columns(&c, "library");
    if !have.contains("title") || columns(&c, "track_locations").is_empty() {
        return Err("this is not a Mixxx library".into());
    }
    // the columns to read, each only if the database has it
    let col = |name: &str, fallback: &str| if have.contains(name) { format!("l.{name}") } else { fallback.to_string() };
    let sql = format!(
        "SELECT l.id, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, tl.location FROM library l JOIN track_locations tl ON l.location = tl.id WHERE {} ORDER BY l.id",
        col("artist", "''"), col("title", "''"), col("album", "''"), col("genre", "''"), col("comment", "''"), col("year", "''"), col("tracknumber", "''"), col("duration", "NULL"),
        col("bitrate", "NULL"), col("samplerate", "NULL"), col("bpm", "NULL"), col("key", "''"), col("rating", "0"), col("timesplayed", "0"), col("datetime_added", "NULL"),
        if have.contains("mixxx_deleted") { "coalesce(l.mixxx_deleted, 0) = 0" } else { "1" },
    );
    let mut st = c.prepare(&sql).map_err(|e| format!("the songs could not be read: {e}"))?;
    let mut ids: Vec<(i64, f64)> = Vec::new();
    let mut tracks: Vec<ImportRecord> = Vec::new();
    let mut by_id: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    let rows = st
        .query_map([], |r| {
            let s = |i: usize| -> String { r.get::<_, rusqlite::types::Value>(i).map(|v| match v { rusqlite::types::Value::Text(t) => t, rusqlite::types::Value::Integer(n) => n.to_string(), rusqlite::types::Value::Real(f) => f.to_string(), _ => String::new() }).unwrap_or_default() };
            let f = |i: usize| -> Option<f64> { r.get::<_, Option<f64>>(i).ok().flatten() };
            let n = |i: usize| -> Option<i64> { r.get::<_, Option<i64>>(i).ok().flatten().or_else(|| f(i).map(|x| x as i64)) };
            Ok((r.get::<_, i64>(0)?, s(1), s(2), s(3), s(4), s(5), s(6), s(7), f(8), n(9), f(10), f(11), s(12), n(13), n(14), s(15), s(16)))
        })
        .map_err(|e| e.to_string())?;
    for row in rows.flatten() {
        let (id, artist, title, album, genre, comment, year, tracknumber, duration, bitrate, samplerate, bpm, key, rating, played, added, location) = row;
        let mut rec = ImportRecord { artist: artist.trim().into(), title: title.trim().into(), album: album.trim().into(), genre: genre.trim().into(), comment: comment.trim().into(), key: key.trim().into(), original_path: location.clone(), path: if cfg!(windows) { location.replace('/', "\\") } else { location }, ..Default::default() };
        rec.year = year.trim().get(..4).and_then(|y| y.parse().ok());
        rec.track_no = tracknumber.split('/').next().and_then(|t| t.trim().parse().ok());
        rec.length_s = duration.filter(|d| *d > 0.0);
        // Mixxx keeps the bitrate in kbit/s (a value over 1000 is taken as bit/s)
        rec.bitrate_kbps = bitrate.filter(|b| *b > 0).map(|b| if b > 1000 { b / 1000 } else { b });
        rec.bpm = bpm.filter(|b| *b > 0.0);
        rec.rating = rating.filter(|r| (1..=5).contains(r));
        rec.play_count = played.unwrap_or(0).max(0);
        rec.first_imported = parse_ms(&added);
        if rec.title.is_empty() {
            rec.title = Path::new(&rec.path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        by_id.insert(id, tracks.len());
        ids.push((id, samplerate.unwrap_or(0.0)));
        tracks.push(rec);
    }
    // the cues: positions are frames; the song's sample rate turns them into milliseconds (a song with no sample rate gets no cues)
    if !columns(&c, "cues").is_empty() {
        let rate: std::collections::HashMap<i64, f64> = ids.into_iter().collect();
        if let Ok(mut st) = c.prepare("SELECT track_id, type, position, length, hotcue, coalesce(label, '') FROM cues ORDER BY track_id, id") {
            let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, f64>(2)?, r.get::<_, f64>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5)?)));
            if let Ok(rows) = rows {
                for (tid, ty, pos, len, hot, label) in rows.flatten() {
                    let (Some(&idx), Some(&sr)) = (by_id.get(&tid), rate.get(&tid)) else { continue };
                    if sr <= 0.0 || pos < 0.0 {
                        continue;
                    }
                    let ms = |frames: f64| frames / sr * 1000.0;
                    // the types are Mixxx's CueType: 1 hot cue, 2 main cue, 4 loop, 6 intro, 7 outro (others are Mixxx's own housekeeping and are not brought in)
                    let cue = match ty {
                        1 if hot >= 0 => ImportCue { kind: "cue".into(), slot: Some(hot).filter(|h| (0..8).contains(h)), name: label, pos_ms: ms(pos), len_ms: None },
                        2 => ImportCue { kind: "cue".into(), slot: None, name: if label.is_empty() { "Main cue".into() } else { label }, pos_ms: ms(pos), len_ms: None },
                        4 => ImportCue { kind: "loop".into(), slot: Some(hot).filter(|h| (0..8).contains(h)), name: label, pos_ms: ms(pos), len_ms: Some(ms(len)) },
                        6 => ImportCue { kind: "cue".into(), slot: None, name: if label.is_empty() { "Intro".into() } else { label }, pos_ms: ms(pos), len_ms: None },
                        7 => ImportCue { kind: "cue".into(), slot: None, name: if label.is_empty() { "Outro".into() } else { label }, pos_ms: ms(pos), len_ms: None },
                        _ => continue,
                    };
                    tracks[idx].cues.push(cue);
                    tracks[idx].positions_unverified = true;
                }
            }
        }
    }
    let path_of = |tid: i64| by_id.get(&tid).map(|i| tracks[*i].path.clone());
    let mut out = Mixxx::default();
    // the playlists: normal ones only (hidden = 0), in their order
    if !columns(&c, "playlists").is_empty() {
        let (mut pl, mut order): (Vec<(i64, String)>, std::collections::HashMap<i64, Vec<String>>) = (Vec::new(), Default::default());
        if let Ok(mut st) = c.prepare("SELECT id, name FROM Playlists WHERE coalesce(hidden, 0) = 0 ORDER BY coalesce(position, id), id") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                pl.extend(rows.flatten());
            }
        }
        if let Ok(mut st) = c.prepare("SELECT playlist_id, track_id FROM PlaylistTracks ORDER BY playlist_id, position, id") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
                for (p, t) in rows.flatten() {
                    if let Some(path) = path_of(t) {
                        order.entry(p).or_default().push(path);
                    }
                }
            }
        }
        out.playlists = pl.into_iter().map(|(id, name)| List { name, paths: order.remove(&id).unwrap_or_default() }).collect();
    }
    if !columns(&c, "crates").is_empty() {
        let (mut cr, mut members): (Vec<(i64, String)>, std::collections::HashMap<i64, Vec<String>>) = (Vec::new(), Default::default());
        if let Ok(mut st) = c.prepare("SELECT id, name FROM crates ORDER BY name") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                cr.extend(rows.flatten());
            }
        }
        if let Ok(mut st) = c.prepare("SELECT crate_id, track_id FROM crate_tracks ORDER BY crate_id, track_id") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
                for (cid, t) in rows.flatten() {
                    if let Some(path) = path_of(t) {
                        members.entry(cid).or_default().push(path);
                    }
                }
            }
        }
        out.crates = cr.into_iter().map(|(id, name)| List { name, paths: members.remove(&id).unwrap_or_default() }).collect();
    }
    out.tracks = tracks;
    Ok(out)
}

/// The import: backup first (a failed backup writes nothing), then one import run for the songs (judged like the Traktor import: a song the library already has is left alone, one with a
/// different music file follows `keep`), then the lists as plain lists at the top of the playlist tree (a list of the same name is reused and only gains songs; nothing is taken out of it).
/// Nothing is written to Mixxx or beside its files.
pub fn write(h: &LibraryHandle, lib_dir: &Path, source: &Path, m: &Mixxx, done: &AtomicU64, phase: &Mutex<String>, keep: KeepFile, opts: &Opts) -> Result<Summary, String> {
    let set = |s: &str| *phase.lock().unwrap_or_else(|e| e.into_inner()) = s.to_string();
    set("Backing up the library");
    let backup = h.backup(&lib_dir.join("backups")).map_err(|e| format!("The backup failed, so nothing was imported: {e:?}"))?;
    set("Matching songs");
    let view = LibView::load(h)?;
    let mut resolved: HashMap<String, Uid> = HashMap::new();
    set("Importing songs");
    let run = h.begin_import(Role::Prep, if m.label.is_empty() { "Mixxx library" } else { &m.label }, &source.display().to_string()).map_err(|e| format!("{e:?}"))?;
    let mut sum = Summary { backup: backup.display().to_string(), ..Default::default() };
    let mut chunk: Vec<ImportRecord> = Vec::new();
    let mut have: Option<HashMap<Uid, (Option<i64>, String)>> = None;
    // the songs copied into the library: the source's path -> the copy's path (the playlists name the source's path)
    let mut moved: HashMap<String, String> = HashMap::new();
    let flush = |chunk: &mut Vec<ImportRecord>, sum: &mut Summary| -> Result<(), String> {
        if chunk.is_empty() {
            return Ok(());
        }
        let n = chunk.len() as u64;
        let s = h.import_records(Role::Prep, run, std::mem::take(chunk)).map_err(|e| format!("{e:?}"))?;
        sum.created += s.created;
        sum.existing += s.existing;
        done.fetch_add(n, Relaxed);
        Ok(())
    };
    for t in &m.tracks {
        sum.entries += 1;
        let mut rec = t.clone();
        if !opts.play_counts {
            (rec.play_count, rec.last_played) = (0, None);
        }
        rec.unverified = !Path::new(&rec.path).exists();
        let verdict = view.judge_track(&rec.path, rec.length_s, &rec.title, &rec.artist);
        let comes_in = matches!(verdict, Verdict::New) || (matches!(verdict, Verdict::NameLength(_) | Verdict::TitleLength(_)) && keep == KeepFile::Both);
        if comes_in && !opts.in_place {
            // the music is copied, never moved: the original is only read
            if let Some(to) = copy_into_library(lib_dir, Path::new(&rec.path)) {
                moved.insert(rec.path.clone(), to.display().to_string());
                rec.path = to.display().to_string();
                rec.unverified = false;
            }
        }
        match verdict {
            Verdict::New => chunk.push(rec),
            Verdict::NameLength(_) | Verdict::TitleLength(_) if keep == KeepFile::Both => {
                sum.different_file += 1;
                chunk.push(rec);
            }
            v => {
                match &v {
                    Verdict::Path(u) => {
                        sum.matched_path += 1;
                        resolved.insert(rec.path.clone(), *u);
                        // cues and loops of a song Crate already has: left out, replaced (the old ones kept in history) or added as a second set
                        if !rec.cues.is_empty() {
                            let n = match opts.cues {
                                CueChoice::KeepMine => 0,
                                CueChoice::UseTheirs => h.add_cues(Role::Prep, *u, rec.cues.clone(), CueMode::Replace, rec.positions_unverified).map_err(|e| format!("{e:?}"))?,
                                CueChoice::KeepBoth => h.add_cues(Role::Prep, *u, rec.cues.clone(), CueMode::SecondSet(format!("From {}", opts.source_name)), rec.positions_unverified).map_err(|e| format!("{e:?}"))?,
                            };
                            sum.cues_changed += (n > 0) as usize;
                        }
                        // the grid: left out, replaced (the old one kept), or replaced for the songs ticked in the list
                        if let Some(g) = &rec.grid {
                            let take = match opts.grids {
                                GridChoice::KeepMine => false,
                                GridChoice::UseTheirs => true,
                                GridChoice::Ask => opts.grid_pick.contains(u),
                            };
                            if take && h.set_grid(Role::Prep, run, *u, g.clone(), rec.positions_unverified).map_err(|e| format!("{e:?}"))? {
                                sum.grids_changed += 1;
                            }
                        }
                        // a song Crate already has: its rating and comment are filled in or replaced, as chosen (the edit log keeps the old values)
                        if rec.rating.is_some() || !rec.comment.is_empty() {
                            if have.is_none() {
                                have = Some(user_fields(h)?);
                            }
                            let (cur_rating, cur_comment) = have.as_ref().and_then(|m| m.get(u)).cloned().unwrap_or((None, String::new()));
                            let mut edits = Vec::new();
                            if let Some(r) = rec.rating {
                                if opts.fields_theirs && cur_rating != Some(r) || !opts.fields_theirs && cur_rating.map_or(true, |c| c == 0) {
                                    edits.push(FieldEdit { field: Field::Rating, value: FieldValue::Int(r) });
                                }
                            }
                            if !rec.comment.is_empty() && cur_comment != rec.comment && (opts.fields_theirs || cur_comment.is_empty()) {
                                edits.push(FieldEdit { field: Field::Comment, value: FieldValue::Text(rec.comment.clone()) });
                            }
                            if !edits.is_empty() {
                                h.edit_fields(Role::Prep, *u, None, edits).map_err(|e| format!("{e:?}"))?;
                                sum.fields_changed += 1;
                            }
                        }
                    }
                    Verdict::NameLength(u) | Verdict::TitleLength(u) => {
                        sum.matched_name += 1;
                        sum.different_file += 1;
                        resolved.insert(rec.path.clone(), *u);
                        // "keep the better quality": the old file stays where it is; only the Crate song's pointer may change
                        if keep == KeepFile::Better {
                            if let Some(old) = view.path_of(u) {
                                if let (Some(nq), Some(oq)) = (crate::quality::of(Path::new(&rec.path), rec.length_s), crate::quality::of(Path::new(old), rec.length_s)) {
                                    if nq > oq && h.relink(Role::Prep, *u, None, &rec.path).is_ok() {
                                        sum.pointed_to_better += 1;
                                    }
                                }
                            }
                        }
                    }
                    _ => sum.ambiguous += 1,
                }
                sum.matches.push(crate::stage::MatchLine { path: rec.path, verdict: v });
            }
        }
        if chunk.len() >= 500 {
            flush(&mut chunk, &mut sum)?;
        }
    }
    flush(&mut chunk, &mut sum)?;
    set("Making the playlists");
    if !m.nml_tree.is_empty() {
        // Traktor: the tree as the file has it (folders keep their layout); the lists switched off are left out
        let tree = prune(&m.nml_tree, &opts.lists_off);
        for (src, dst) in &moved {
            if let Some(u) = h.find_by_path(dst).map_err(|e| format!("{e:?}"))? {
                resolved.insert(src.clone(), u);
            }
        }
        let mut walk = crate::import_run::Tree::new(h.playlist_tree().map_err(|e| format!("{e:?}"))?);
        crate::import_run::add_nodes(h, &tree, None, &crate::nml::map::PathMap::new(), &resolved, &mut walk)?;
        (sum.playlists, sum.playlists_matched, sum.members_added) = (walk.created, walk.matched, walk.members_added);
        let report = format!("{{\"created\":{},\"existing\":{},\"matched_path\":{},\"matched_name\":{},\"ambiguous\":{},\"playlists\":{},\"playlists_matched\":{},\"members_added\":{},\"backup\":{:?}}}", sum.created, sum.existing, sum.matched_path, sum.matched_name, sum.ambiguous, sum.playlists, sum.playlists_matched, sum.members_added, sum.backup);
        h.finish_import(Role::Prep, run, &report).map_err(|e| format!("{e:?}"))?;
        return Ok(sum);
    }
    let existing = h.playlist_tree().map_err(|e| format!("{e:?}"))?;
    let mut used: HashSet<i64> = HashSet::new();
    let mut made: HashMap<String, i64> = HashMap::new();
    for l in m.playlists.iter().chain(m.crates.iter()).filter(|l| !opts.lists_off.contains(&l.name)) {
        // a playlist and a crate of one name make one list; a list the library already had is reused (merged into), kept apart under "(from …)", or left alone, as chosen
        let in_crate = existing.iter().any(|x| x.parent.is_none() && x.name == l.name && x.kind == PlaylistKind::List);
        if in_crate && opts.same_name == SameName::Skip && !made.contains_key(&l.name) {
            continue;
        }
        let name = if in_crate && opts.same_name == SameName::Both && !made.contains_key(&l.name) { format!("{} (from {})", l.name, opts.source_name) } else { l.name.clone() };
        let found = made.get(&l.name).copied().or_else(|| existing.iter().find(|x| x.parent.is_none() && x.name == name && x.kind == PlaylistKind::List && !used.contains(&x.id)).map(|x| x.id));
        let id = match found {
            Some(id) => {
                sum.playlists_matched += 1;
                id
            }
            None => {
                sum.playlists += 1;
                h.create_playlist(Role::Prep, None, &name, PlaylistKind::List, None).map_err(|e| format!("{e:?}"))?
            }
        };
        made.insert(l.name.clone(), id);
        used.insert(id);
        let mut uids: Vec<Uid> = Vec::new();
        for p in &l.paths {
            if let Some(u) = resolved.get(p) {
                uids.push(*u);
            } else if let Some(u) = h.find_by_path(moved.get(p).unwrap_or(p)).map_err(|e| format!("{e:?}"))? {
                uids.push(u);
            }
        }
        if found.is_some() {
            let have = crate::import_run::members_of(h, id)?;
            uids.retain(|u| !have.contains(u));
        }
        if !uids.is_empty() {
            sum.members_added += h.add_playlist_items(Role::Prep, id, uids).map_err(|e| format!("{e:?}"))?;
        }
    }
    let report = format!("{{\"created\":{},\"existing\":{},\"matched_path\":{},\"matched_name\":{},\"ambiguous\":{},\"playlists\":{},\"playlists_matched\":{},\"members_added\":{},\"backup\":{:?}}}", sum.created, sum.existing, sum.matched_path, sum.matched_name, sum.ambiguous, sum.playlists, sum.playlists_matched, sum.members_added, sum.backup);
    h.finish_import(Role::Prep, run, &report).map_err(|e| format!("{e:?}"))?;
    Ok(sum)
}

/// The tree without the lists the user switched off (folders stay).
fn prune(nodes: &[crate::nml::reader::NmlNode], off: &HashSet<String>) -> Vec<crate::nml::reader::NmlNode> {
    use crate::nml::reader::NodeKind;
    nodes.iter().filter(|n| n.kind == NodeKind::Folder || !off.contains(&n.name)).map(|n| crate::nml::reader::NmlNode { children: prune(&n.children, off), ..n.clone() }).collect()
}

/// A safe copy of the music file `src` in `<library>/Music` (a name already taken there gets " (2)", " (3)" …). The original is only read.
/// None when the file is not there or cannot be copied: the song then keeps pointing at the original.
fn copy_into_library(lib_dir: &Path, src: &Path) -> Option<PathBuf> {
    if !src.is_file() {
        return None;
    }
    let dir = lib_dir.join("Music");
    std::fs::create_dir_all(&dir).ok()?;
    let stem = src.file_stem()?.to_string_lossy().to_string();
    let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let size = std::fs::metadata(src).ok()?.len();
    for n in 1.. {
        let name = if n == 1 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") };
        let to = dir.join(name);
        if to.exists() {
            // the same file copied before: reuse it
            if std::fs::metadata(&to).map_or(false, |m| m.len() == size) {
                return Some(to);
            }
            continue;
        }
        return std::fs::copy(src, &to).ok().map(|_| to);
    }
    None
}

/// The import on a thread of its own (the song count is the progress bar's total).
pub fn start_import(h: LibraryHandle, lib_dir: PathBuf, source: PathBuf, m: Mixxx, keep: KeepFile, opts: Opts) -> crate::import_run::ImportRun {
    crate::import_run::ImportRun::spawn(m.tracks.len() as u64, move |done, phase| write(&h, &lib_dir, &source, &m, done, phase, keep, &opts))
}

/// The Traktor import with the Import page's options: the collection is read again on the thread of its own (read only) and written like the other sources.
pub fn start_traktor(h: LibraryHandle, lib_dir: PathBuf, source: PathBuf, total: u64, map: crate::nml::map::PathMap, keep: KeepFile, opts: Opts) -> crate::import_run::ImportRun {
    crate::import_run::ImportRun::spawn(total, move |done, phase| {
        *phase.lock().unwrap_or_else(|e| e.into_inner()) = "Reading the collection".to_string();
        let m = crate::traktor_read::read(&source, &map)?;
        write(&h, &lib_dir, &source, &m, done, phase, keep, &opts)
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A Mixxx library as schema.xml (revision 40) makes it, with a few songs, cues, a playlist, a hidden history playlist and a crate.
    pub fn make_db(path: &Path) {
        let c = Connection::open(path).unwrap();
        c.execute_batch(
            "CREATE TABLE track_locations (id INTEGER PRIMARY KEY AUTOINCREMENT, location varchar(512) UNIQUE, filename varchar(512), directory varchar(512), filesize INTEGER, fs_deleted INTEGER, needs_verification INTEGER);
             CREATE TABLE library (id INTEGER PRIMARY KEY AUTOINCREMENT, artist varchar(64), title varchar(64), album varchar(64), year varchar(16), genre varchar(64), tracknumber varchar(3), location INTEGER, comment varchar(256), url varchar(256), duration FLOAT, bitrate INTEGER, samplerate INTEGER, cuepoint INTEGER, bpm FLOAT, channels INTEGER, datetime_added DEFAULT CURRENT_TIMESTAMP, mixxx_deleted INTEGER, played INTEGER, header_parsed INTEGER DEFAULT 0, filetype varchar(8) DEFAULT '?', replaygain FLOAT DEFAULT 0, timesplayed INTEGER DEFAULT 0, rating INTEGER DEFAULT 0, key varchar(8) DEFAULT '');
             CREATE TABLE cues (id INTEGER PRIMARY KEY AUTOINCREMENT, track_id INTEGER NOT NULL, type INTEGER DEFAULT 0 NOT NULL, position INTEGER DEFAULT -1 NOT NULL, length INTEGER DEFAULT 0 NOT NULL, hotcue INTEGER DEFAULT -1 NOT NULL, label TEXT DEFAULT '' NOT NULL, color INTEGER DEFAULT 4294901760 NOT NULL);
             CREATE TABLE Playlists (id INTEGER PRIMARY KEY, name varchar(48), position INTEGER, hidden INTEGER DEFAULT 0 NOT NULL, date_created datetime, date_modified datetime, locked INTEGER DEFAULT 0);
             CREATE TABLE PlaylistTracks (id INTEGER PRIMARY KEY, playlist_id INTEGER, track_id INTEGER, position INTEGER, pl_datetime_added);
             CREATE TABLE crates (id INTEGER PRIMARY KEY AUTOINCREMENT, name varchar(48) UNIQUE NOT NULL, count INTEGER DEFAULT 0, show INTEGER DEFAULT 1, locked INTEGER DEFAULT 0, autodj_source INTEGER DEFAULT 0);
             CREATE TABLE crate_tracks (crate_id INTEGER NOT NULL, track_id INTEGER NOT NULL, UNIQUE (crate_id, track_id));
             INSERT INTO track_locations(id, location) VALUES (1, 'C:\\Music\\a.mp3'), (2, 'C:/Music/b.flac'), (3, 'C:\\Music\\gone.mp3');
             INSERT INTO library(id, artist, title, album, year, genre, tracknumber, location, comment, duration, bitrate, samplerate, bpm, datetime_added, mixxx_deleted, timesplayed, rating, key) VALUES
               (1, 'A', 'One', 'Alb', '2019-05-01', 'House', '3/12', 1, 'c1', 200.5, 320, 44100, 124.0, '2024-03-02 21:15:04', 0, 7, 4, 'Am'),
               (2, 'B', '', '', '', '', '', 2, '', 100.0, 1411000, 48000, 0, '2024-03-03 00:00:00', 0, 0, 0, ''),
               (3, 'C', 'Gone', '', '', '', '', 3, '', 50.0, 128, 44100, 100.0, '2024-03-04 00:00:00', 1, 0, 0, '');
             INSERT INTO cues(track_id, type, position, length, hotcue, label) VALUES (1, 1, 44100, 0, 0, 'Drop'), (1, 1, 88200, 0, 3, ''), (1, 2, 4410, 0, -1, ''), (1, 4, 441000, 88200, -1, 'Loop'), (1, 0, 1, 0, -1, 'n'), (2, 1, 96000, 0, 1, 'x');
             INSERT INTO Playlists(id, name, position, hidden) VALUES (1, 'Warm-up', 1, 0), (2, 'Set history', 2, 2), (3, 'Auto DJ', 3, 1);
             INSERT INTO PlaylistTracks(playlist_id, track_id, position) VALUES (1, 2, 1), (1, 1, 2), (1, 3, 3), (2, 1, 1);
             INSERT INTO crates(id, name) VALUES (1, 'Peak'), (2, 'Empty');
             INSERT INTO crate_tracks VALUES (1, 1), (1, 2);",
        )
        .unwrap();
    }

    #[test]
    fn a_mixxx_library_is_read_from_a_copy_and_the_original_is_not_touched() {
        let d = std::env::temp_dir().join(format!("crate-mixxx-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("mixxxdb.sqlite");
        make_db(&db);
        let before = (std::fs::read(&db).unwrap(), std::fs::metadata(&db).unwrap().modified().unwrap());
        let m = read(&db).unwrap();
        assert_eq!((std::fs::read(&db).unwrap(), std::fs::metadata(&db).unwrap().modified().unwrap()), before, "the original is untouched");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing was left beside it");
        // the deleted song is left out; the others carry their fields
        assert_eq!(m.tracks.len(), 2);
        let a = &m.tracks[0];
        assert_eq!((a.artist.as_str(), a.title.as_str(), a.album.as_str(), a.genre.as_str(), a.key.as_str(), a.comment.as_str()), ("A", "One", "Alb", "House", "Am", "c1"));
        assert_eq!((a.year, a.track_no, a.bpm, a.rating, a.play_count, a.bitrate_kbps), (Some(2019), Some(3), Some(124.0), Some(4), 7, Some(320)));
        assert_eq!(a.length_s, Some(200.5));
        assert_eq!(a.first_imported, Some(1_709_414_104_000));
        assert_eq!(a.path, "C:\\Music\\a.mp3");
        let b = &m.tracks[1];
        assert_eq!((b.title.as_str(), b.bitrate_kbps, b.bpm, b.rating), ("b", Some(1411), None, None), "no title: the file name; bit/s become kbit/s");
        // the cues: hot cues by slot, the main cue and the loop, frames turned into milliseconds; the type Mixxx does not use for cues is left out
        let cues: Vec<(String, Option<i64>, i64, Option<i64>)> = a.cues.iter().map(|c| (c.name.clone(), c.slot, c.pos_ms.round() as i64, c.len_ms.map(|l| l.round() as i64))).collect();
        assert_eq!(cues, [("Drop".to_string(), Some(0), 1000, None), (String::new(), Some(3), 2000, None), ("Main cue".to_string(), None, 100, None), ("Loop".to_string(), None, 10000, Some(2000))]);
        assert_eq!((b.cues.len(), b.cues[0].pos_ms.round() as i64, b.cues[0].slot), (1, 2000, Some(1)), "48 kHz");
        // the playlists: the normal one, in its order, without the deleted song and without the history and Auto DJ lists; the crates
        assert_eq!(m.playlists, [List { name: "Warm-up".into(), paths: vec!["C:\\Music\\b.flac".into(), "C:\\Music\\a.mp3".into()] }]);
        assert_eq!(m.crates.len(), 2);
        assert_eq!(m.crates[0], List { name: "Empty".into(), paths: vec![] });
        assert_eq!(m.crates[1], List { name: "Peak".into(), paths: vec!["C:\\Music\\a.mp3".into(), "C:\\Music\\b.flac".into()] });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_import_backs_up_first_adds_songs_cues_and_lists_and_a_second_one_adds_nothing() {
        let d = std::env::temp_dir().join(format!("crate-mixxx-imp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("mixxxdb.sqlite");
        make_db(&db);
        let before = std::fs::read(&db).unwrap();
        let mut lib = crate::library::Library::open(&d.join("lib")).unwrap();
        let m = read(&db).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let s = write(&lib.handle, &lib.dir, &db, &m, &done, &phase, KeepFile::Better, &Opts { play_counts: true, ..Default::default() }).expect("imports");
        assert_eq!((s.created, s.existing, s.playlists, s.members_added), (2, 0, 3, 4), "two songs; Warm-up, Peak and Empty; 2 + 2 + 0 members");
        assert!(Path::new(&s.backup).exists(), "the backup exists");
        assert_eq!(done.load(Relaxed), 2);
        assert_eq!(lib.handle.status().unwrap().records, 2);
        let tree = lib.handle.playlist_tree().unwrap();
        let mut names: Vec<_> = tree.iter().map(|n| n.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["Empty", "Peak", "Warm-up"]);
        assert_eq!(tree.iter().find(|n| n.name == "Warm-up").unwrap().items, 2);
        // the song carries its cues
        let uid = lib.handle.find_by_path("C:\\Music\\a.mp3").unwrap().expect("the song is in the library");
        assert_eq!(lib.handle.get_record(uid).unwrap().cues, 4);
        // a second import adds nothing
        let s2 = write(&lib.handle, &lib.dir, &db, &m, &done, &phase, KeepFile::Better, &Opts { play_counts: true, ..Default::default() }).unwrap();
        assert_eq!((s2.created, s2.matched_path, s2.playlists, s2.playlists_matched, s2.members_added), (0, 2, 0, 3, 0));
        assert_eq!(std::fs::read(&db).unwrap(), before, "Mixxx's library is untouched");
        lib.close();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_song_already_in_crate_gets_the_sources_rating_and_comment_as_chosen_and_lists_of_one_name_follow_the_choice() {
        let d = std::env::temp_dir().join(format!("crate-mixxx-opt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("mixxxdb.sqlite");
        make_db(&db);
        let mut lib = crate::library::Library::open(&d.join("lib")).unwrap();
        let m = read(&db).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        write(&lib.handle, &lib.dir, &db, &m, &done, &phase, KeepFile::Better, &Opts::default()).unwrap();
        let fields = |h: &LibraryHandle| {
            let f = user_fields(h).unwrap();
            let u = h.find_by_path("C:\\Music\\a.mp3").unwrap().unwrap();
            f[&u].clone()
        };
        assert_eq!(fields(&lib.handle), (Some(4), "c1".to_string()));
        // the source now says rating 2 and another comment
        let mut m2 = m.clone();
        m2.tracks[0].rating = Some(2);
        m2.tracks[0].comment = "new".into();
        // fill the gaps only: nothing is empty, nothing changes
        let s = write(&lib.handle, &lib.dir, &db, &m2, &done, &phase, KeepFile::Better, &Opts::default()).unwrap();
        assert_eq!((s.fields_changed, fields(&lib.handle)), (0, (Some(4), "c1".to_string())));
        // use theirs: both are replaced
        let s = write(&lib.handle, &lib.dir, &db, &m2, &done, &phase, KeepFile::Better, &Opts { fields_theirs: true, ..Default::default() }).unwrap();
        assert_eq!((s.fields_changed, fields(&lib.handle)), (1, (Some(2), "new".to_string())));
        // lists of the same name: skip adds nothing, keep both makes "(from Mixxx)" copies, merge reuses
        let before = lib.handle.playlist_tree().unwrap().len();
        let s = write(&lib.handle, &lib.dir, &db, &m, &done, &phase, KeepFile::Better, &Opts { same_name: SameName::Skip, ..Default::default() }).unwrap();
        assert_eq!((s.playlists, s.playlists_matched, lib.handle.playlist_tree().unwrap().len()), (0, 0, before));
        let s = write(&lib.handle, &lib.dir, &db, &m, &done, &phase, KeepFile::Better, &Opts { same_name: SameName::Both, source_name: "Mixxx".into(), ..Default::default() }).unwrap();
        assert_eq!(s.playlists, 3);
        let mut names: Vec<String> = lib.handle.playlist_tree().unwrap().iter().map(|n| n.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["Empty", "Empty (from Mixxx)", "Peak", "Peak (from Mixxx)", "Warm-up", "Warm-up (from Mixxx)"]);
        lib.close();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_cue_and_grid_choices_for_a_song_already_in_crate_change_exactly_what_was_chosen() {
        use combine_library::api::ImportGrid;
        let d = std::env::temp_dir().join(format!("crate-mixxx-d2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("mixxxdb.sqlite");
        make_db(&db);
        let mut lib = crate::library::Library::open(&d.join("lib")).unwrap();
        let m = read(&db).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        write(&lib.handle, &lib.dir, &db, &m, &done, &phase, KeepFile::Better, &Opts::default()).unwrap();
        let (u0, u1) = (lib.handle.find_by_path("C:\\Music\\a.mp3").unwrap().unwrap(), lib.handle.find_by_path("C:\\Music\\b.flac").unwrap().unwrap());
        let (mine0, mine1) = (lib.handle.get_cues(u0).unwrap(), lib.handle.get_cues(u1).unwrap());
        assert!(lib.handle.get_grid(u0).unwrap().is_none());
        // the source now has other cues and a grid for both songs
        let mut m2 = m.clone();
        for t in &mut m2.tracks {
            t.cues = vec![ImportCue { kind: "cue".into(), slot: Some(5), name: "New".into(), pos_ms: 5000.0, len_ms: None }];
            t.grid = Some(ImportGrid { kind: "constant".into(), bpm: 126.0, offset_ms: 100.0, locked: false, anchors: vec![] });
        }
        let go = |o: Opts| write(&lib.handle, &lib.dir, &db, &m2, &done, &phase, KeepFile::Better, &o).unwrap();
        let backups = |n: usize| assert!(std::fs::read_dir(lib.dir.join("backups")).unwrap().count() >= n, "a backup comes before every run");
        // Keep mine (cues) and Keep mine (grids): nothing changes
        let s = go(Opts { cues: CueChoice::KeepMine, grids: GridChoice::KeepMine, ..Default::default() });
        assert_eq!((s.cues_changed, s.grids_changed), (0, 0));
        assert_eq!((lib.handle.get_cues(u0).unwrap(), lib.handle.get_cues(u1).unwrap()), (mine0.clone(), mine1.clone()));
        assert!(lib.handle.get_grid(u0).unwrap().is_none());
        backups(1);
        // Ask me for each track, with only song 1 ticked: only its grid is written
        let s = go(Opts { cues: CueChoice::KeepMine, grids: GridChoice::Ask, grid_pick: [u1].into_iter().collect(), ..Default::default() });
        assert_eq!(s.grids_changed, 1);
        assert!(lib.handle.get_grid(u0).unwrap().is_none());
        assert_eq!(lib.handle.get_grid(u1).unwrap().unwrap().bpm, Some(126.0));
        // Keep both: song cues untouched, a set of its own beside them
        let s = go(Opts { cues: CueChoice::KeepBoth, source_name: "Mixxx".into(), ..Default::default() });
        assert_eq!(s.cues_changed, 2);
        assert_eq!((lib.handle.get_cues(u0).unwrap(), lib.handle.get_cues(u1).unwrap()), (mine0, mine1));
        // Use theirs: the cue list is theirs now, and the grid of song 0 too
        let s = go(Opts { cues: CueChoice::UseTheirs, grids: GridChoice::UseTheirs, source_name: "Mixxx".into(), ..Default::default() });
        assert_eq!((s.cues_changed, s.grids_changed), (2, 1), "song 1 already has this grid");
        let now = lib.handle.get_cues(u0).unwrap();
        assert_eq!((now.len(), now[0].name.as_str(), now[0].slot), (1, "New", Some(5)));
        assert_eq!(lib.handle.get_grid(u0).unwrap().unwrap().bpm, Some(126.0));
        lib.close();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn something_that_is_not_a_mixxx_library_is_refused() {
        let d = std::env::temp_dir().join(format!("crate-mixxx-not-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("other.sqlite");
        Connection::open(&f).unwrap().execute_batch("CREATE TABLE x (a INTEGER);").unwrap();
        assert!(read(&f).is_err());
        std::fs::write(d.join("junk.sqlite"), b"not a database").unwrap();
        assert!(read(&d.join("junk.sqlite")).is_err());
        assert!(read(&d.join("missing.sqlite")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dates_become_milliseconds() {
        assert_eq!(parse_ms("1970-01-01 00:00:00"), Some(0));
        assert_eq!(parse_ms("2024-03-02 21:15:04"), Some(1_709_414_104_000));
        assert_eq!(parse_ms("nonsense"), None);
    }
}
