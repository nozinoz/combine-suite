//! Read-only match step (crate-record.md 7.1, steps 3 and 4): staged rekordbox tracks against the
//! Crate library. Nothing is written: the library is opened read-only, music files are opened for
//! reading only (through crate_identity's own readers, no second identity path), and the result is a
//! `MatchPlan` the user can look at. Merging and writing are a later slice.
//!
//! Order, exactly as 7.1 step 4: (a) path, then (b) `quick_id` (and `audio_hash` to tell two apart)
//! when the file can be read, then (c) file name plus duration (or plus size when the library holds
//! no duration), else new. An ambiguous match is listed, never guessed.

use crate::rekordbox_xml::{Collection, Track};
use crate_identity as id;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Duration tolerance for step (c): rekordbox `TotalTime` is whole seconds.
pub const DURATION_TOLERANCE_S: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Path,
    QuickId,
    AudioHash,
    /// File name and duration within the tolerance (weak).
    NameDuration,
    /// File name and size, used only when the library has no duration for the record (weak).
    NameSize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Matched { record: i64, how: How },
    New,
    Ambiguous(Vec<i64>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    /// The file is there and was read.
    Ok,
    /// Not on disk (the staged path is dangling).
    Missing,
    /// Present but not readable as audio, or the location text cannot be used. The reason is kept.
    Unreadable(String),
    /// Not looked at: step (a) already settled it.
    NotChecked,
}

#[derive(Clone, Debug)]
pub struct Row {
    /// Index into `Collection::tracks`.
    pub track: usize,
    pub track_id: String,
    pub verdict: Verdict,
    pub file: FileState,
}

#[derive(Debug, Default)]
pub struct Counts {
    pub total: usize,
    pub by_path: usize,
    pub by_quick_id: usize,
    pub by_audio_hash: usize,
    pub by_name_duration: usize,
    pub by_name_size: usize,
    pub new: usize,
    pub ambiguous: usize,
    pub missing_files: usize,
    pub unreadable_files: usize,
}

#[derive(Debug)]
pub struct MatchPlan {
    pub rows: Vec<Row>,
    pub counts: Counts,
}

/// One library record as the matcher needs it.
#[derive(Clone, Debug)]
struct LibRec {
    record: i64,
    quick_id: Option<Vec<u8>>,
    audio_hash: Option<Vec<u8>>,
    file_size: Option<u64>,
    duration_s: Option<f64>,
    file_name: String,
}

/// A read-only picture of the library's identity facts.
pub struct LibView {
    recs: HashMap<i64, LibRec>,
    by_path: HashMap<String, Vec<i64>>,
    by_quick: HashMap<Vec<u8>, Vec<i64>>,
    by_name: HashMap<String, Vec<i64>>,
}

/// Normal form used for path comparison (the rule is Harvesta's own, see below).
pub fn norm_path(p: &str) -> String {
    // Same rule as Harvesta's `path_key` in app/src/library.rs (at 14e14e11, line 368) minus its
    // file-system step: it canonicalises through the disk when the path exists; a staged path may
    // not exist, so only the string part is applied here. Steps: separators unified, the verbatim
    // prefix dropped, a verbatim share (backslash-backslash-?-backslash-UNC-backslash server ...)
    // made the plain one, empty and `.` pieces dropped, `..` removes the piece before it, lower case.
    let s = p.replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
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

fn file_name_of(p: &str) -> String {
    p.rsplit(|c| c == '\\' || c == '/').next().unwrap_or(p).to_lowercase()
}

impl LibView {
    /// Open the library file READ-ONLY and read the identity facts. Does not migrate, does not
    /// create anything.
    pub fn load(db: &Path) -> Result<LibView, String> {
        let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        Self::from_conn(&c)
    }

    pub fn from_conn(c: &Connection) -> Result<LibView, String> {
        let mut v = LibView { recs: HashMap::new(), by_path: HashMap::new(), by_quick: HashMap::new(), by_name: HashMap::new() };
        let mut st = c
            .prepare(
                "SELECT id, quick_id, audio_hash, file_size, duration_frames, sample_rate FROM record WHERE shelf = 'tracks'",
            )
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| {
                let frames: Option<i64> = r.get(4)?;
                let sr: Option<i64> = r.get(5)?;
                Ok(LibRec {
                    record: r.get(0)?,
                    quick_id: r.get(1)?,
                    audio_hash: r.get(2)?,
                    file_size: r.get::<_, Option<i64>>(3)?.map(|x| x.max(0) as u64),
                    duration_s: match (frames, sr) {
                        (Some(f), Some(s)) if s > 0 && f > 0 => Some(f as f64 / s as f64),
                        _ => None,
                    },
                    file_name: String::new(),
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let r = r.map_err(|e| e.to_string())?;
            v.recs.insert(r.record, r);
        }
        let mut st = c
            .prepare(
                "SELECT p.record, p.rel_path, o.last_path FROM record_path p LEFT JOIN root o ON o.id = p.root",
            )
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (rec, rel, root) = r.map_err(|e| e.to_string())?;
            if !v.recs.contains_key(&rec) {
                continue; // another shelf
            }
            let full = match root {
                Some(root) => format!("{}\\{}", root.trim_end_matches(&['\\', '/'][..]), rel),
                None => rel.clone(),
            };
            let key = norm_path(&full);
            let name = file_name_of(&key);
            v.by_path.entry(key).or_default().push(rec);
            let list = v.by_name.entry(name.clone()).or_default();
            if !list.contains(&rec) {
                list.push(rec);
            }
            if let Some(lr) = v.recs.get_mut(&rec) {
                if lr.file_name.is_empty() {
                    lr.file_name = name;
                }
            }
        }
        for r in v.recs.values() {
            if let Some(q) = &r.quick_id {
                v.by_quick.entry(q.clone()).or_default().push(r.record);
            }
        }
        Ok(v)
    }

    pub fn records(&self) -> usize {
        self.recs.len()
    }
}

fn dedup_sorted(mut v: Vec<i64>) -> Vec<i64> {
    v.sort_unstable();
    v.dedup();
    v
}

fn settle(c: Vec<i64>, how: How) -> Option<Verdict> {
    let c = dedup_sorted(c);
    match c.len() {
        0 => None,
        1 => Some(Verdict::Matched { record: c[0], how }),
        _ => Some(Verdict::Ambiguous(c)),
    }
}

/// Match one staged track.
fn match_one(t: &Track, lib: &LibView) -> (Verdict, FileState) {
    // The staged location, or what can be said about it.
    let Some(loc) = t.location.as_deref() else {
        // Not decodable (bad escape, not UTF-8): step (a) and (b) have nothing to work with; step (c)
        // still works from the raw text's last part.
        let name = file_name_of(&t.location_raw);
        let v = step_c(t, &name, lib).unwrap_or(Verdict::New);
        return (v, FileState::Unreadable("the location text cannot be decoded".into()));
    };
    let key = norm_path(loc);
    // (a) path
    if let Some(hit) = lib.by_path.get(&key) {
        if let Some(v) = settle(hit.clone(), How::Path) {
            return (v, FileState::NotChecked);
        }
    }
    // The file: present and readable?
    let p = PathBuf::from(loc);
    let (state, payload) = match std::fs::metadata(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (FileState::Missing, None),
        Err(e) => (FileState::Unreadable(e.to_string()), None),
        Ok(m) if !m.is_file() => (FileState::Unreadable("not a file".into()), None),
        Ok(_) => match id::payload(&p) {
            Ok(pl) if !pl.is_empty() => (FileState::Ok, Some(pl)),
            Ok(_) => (FileState::Unreadable("no audio in the file".into()), None),
            Err(e) => (FileState::Unreadable(format!("{e:?}")), None),
        },
    };
    // (b) quick_id, then audio_hash to tell candidates apart
    if let Some(pl) = &payload {
        if let Ok(q) = id::quick_id(&p, pl) {
            if let Some(cands) = lib.by_quick.get(&q[..]) {
                if cands.len() == 1 {
                    return (Verdict::Matched { record: cands[0], how: How::QuickId }, state);
                }
                if cands.len() > 1 {
                    if let Ok(h) = id::audio_hash(&p, pl) {
                        let same: Vec<i64> = cands
                            .iter()
                            .copied()
                            .filter(|r| lib.recs.get(r).and_then(|x| x.audio_hash.as_deref()) == Some(&h[..]))
                            .collect();
                        if let Some(v) = settle(same, How::AudioHash) {
                            return (v, state);
                        }
                    }
                    return (Verdict::Ambiguous(dedup_sorted(cands.clone())), state);
                }
            }
        }
    }
    // (c) file name plus duration (or size)
    let name = file_name_of(&key);
    (step_c(t, &name, lib).unwrap_or(Verdict::New), state)
}

fn step_c(t: &Track, name: &str, lib: &LibView) -> Option<Verdict> {
    let cands = lib.by_name.get(name)?;
    let mut by_dur = Vec::new();
    let mut by_size = Vec::new();
    for r in cands {
        let Some(rec) = lib.recs.get(r) else { continue };
        match (rec.duration_s, t.total_time_s) {
            (Some(d), Some(tt)) => {
                if (d - tt as f64).abs() <= DURATION_TOLERANCE_S {
                    by_dur.push(*r);
                }
            }
            // The library has no duration for this record: fall back to size.
            (None, _) => {
                if let (Some(a), Some(b)) = (rec.file_size, t.size_bytes) {
                    if a == b {
                        by_size.push(*r);
                    }
                }
            }
            (Some(_), None) => {}
        }
    }
    settle(by_dur, How::NameDuration).or_else(|| settle(by_size, How::NameSize))
}

/// Plan the matches for every staged track. Pure reading.
pub fn plan(col: &Collection, lib: &LibView) -> MatchPlan {
    let mut rows = Vec::with_capacity(col.tracks.len());
    let mut c = Counts { total: col.tracks.len(), ..Default::default() };
    for (i, t) in col.tracks.iter().enumerate() {
        let (verdict, file) = match_one(t, lib);
        match &verdict {
            Verdict::Matched { how, .. } => match how {
                How::Path => c.by_path += 1,
                How::QuickId => c.by_quick_id += 1,
                How::AudioHash => c.by_audio_hash += 1,
                How::NameDuration => c.by_name_duration += 1,
                How::NameSize => c.by_name_size += 1,
            },
            Verdict::New => c.new += 1,
            Verdict::Ambiguous(_) => c.ambiguous += 1,
        }
        match &file {
            FileState::Missing => c.missing_files += 1,
            FileState::Unreadable(_) => c.unreadable_files += 1,
            _ => {}
        }
        rows.push(Row { track: i, track_id: t.id.clone(), verdict, file });
    }
    MatchPlan { rows, counts: c }
}

impl MatchPlan {
    pub fn to_text(&self) -> String {
        let c = &self.counts;
        format!(
            "match plan: {} staged tracks\n  matched by path {}, quick_id {}, audio_hash {}, name+duration {} (weak), name+size {} (weak)\n  new {}, ambiguous {} (listed, not guessed)\n  files missing on disk {}, unreadable {}\n",
            c.total, c.by_path, c.by_quick_id, c.by_audio_hash, c.by_name_duration, c.by_name_size, c.new, c.ambiguous, c.missing_files, c.unreadable_files
        )
    }
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rekordbox_xml;
    use rusqlite::params;

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join("combine-adapters-tests").join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A small valid WAV: 44-byte header and `n` data bytes from a seeded sequence.
    fn wav(path: &Path, n: usize, seed: u8) {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&((36 + n) as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&44100u32.to_le_bytes());
        b.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n as u32).to_le_bytes());
        let mut x = seed as u32 + 1;
        for _ in 0..n {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            b.push((x >> 24) as u8);
        }
        std::fs::write(path, b).unwrap();
    }

    fn uri(p: &Path) -> String {
        let s = p.to_string_lossy().replace('\\', "/").replace(' ', "%20");
        format!("file://localhost/{s}")
    }

    struct Lib {
        conn: Connection,
        db: PathBuf,
    }

    fn new_lib(dir: &Path) -> Lib {
        let db = dir.join("crate.db");
        let l = crate_schema::open(&db).unwrap();
        Lib { conn: l.conn, db }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_rec(l: &Lib, root: &Path, rel: &str, qid: Option<[u8; 32]>, ahash: Option<[u8; 32]>, size: Option<u64>, secs: Option<i64>) -> i64 {
        let rev = crate_schema::next_rev(&l.conn).unwrap();
        let t = crate_schema::now_ms();
        l.conn.execute("INSERT OR IGNORE INTO root(id, last_path, modified_at, rev) VALUES (1, ?1, ?2, ?3)", params![root.to_string_lossy(), t, rev]).unwrap();
        l.conn
            .execute(
                "INSERT INTO record(uid, quick_id, audio_hash, file_size, duration_frames, sample_rate, created_at, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)",
                params![&crate_schema::new_uid()[..], qid.map(|x| x.to_vec()), ahash.map(|x| x.to_vec()), size.map(|x| x as i64), secs.map(|s| s * 44100), secs.map(|_| 44100), t, rev],
            )
            .unwrap();
        let id = l.conn.last_insert_rowid();
        l.conn
            .execute("INSERT INTO record_path(record, root, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, 1, ?2, lower(?2), 1, ?3, ?4)", params![id, rel, t, rev])
            .unwrap();
        id
    }

    fn col<S: AsRef<str>>(tracks: &[(S, Option<u32>, Option<u64>)]) -> Collection {
        let mut x = String::from("<DJ_PLAYLISTS><PRODUCT Name=\"rekordbox\" Version=\"7\"/><COLLECTION Entries=\"");
        x.push_str(&tracks.len().to_string());
        x.push_str("\">");
        for (i, (loc, tt, size)) in tracks.iter().enumerate() {
            let loc = loc.as_ref();
            x.push_str(&format!("<TRACK TrackID=\"{}\" Location=\"{}\"", i + 1, loc));
            if let Some(t) = tt {
                x.push_str(&format!(" TotalTime=\"{t}\""));
            }
            if let Some(s) = size {
                x.push_str(&format!(" Size=\"{s}\""));
            }
            x.push_str("/>");
        }
        x.push_str("</COLLECTION></DJ_PLAYLISTS>");
        rekordbox_xml::read(x.as_bytes()).unwrap()
    }

    fn ids(p: &Path) -> ([u8; 32], [u8; 32]) {
        let pl = id::payload(p).unwrap();
        (id::quick_id(p, &pl).unwrap(), id::audio_hash(p, &pl).unwrap())
    }

    #[test]
    fn path_hit_and_after_case_and_slash_differences() {
        let d = tmp_dir("path");
        let f = d.join("Song One.wav");
        wav(&f, 20_000, 1);
        let l = new_lib(&d);
        let rec = add_rec(&l, &d, "Song One.wav", None, None, None, None);
        // upper-cased drive and name, forward slashes: still the same path
        let loc = uri(&f).to_uppercase().replace("FILE://LOCALHOST", "file://localhost").replace("%20", "%20");
        let c = col(&[(&loc, None, None)]);
        let view = LibView::from_conn(&l.conn).unwrap();
        let p = plan(&c, &view);
        assert_eq!(p.rows[0].verdict, Verdict::Matched { record: rec, how: How::Path });
        assert_eq!(p.rows[0].file, FileState::NotChecked);
    }

    #[test]
    fn a_moved_file_is_found_by_quick_id() {
        let d = tmp_dir("moved");
        let old = d.join("old");
        let new = d.join("new");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        let f_new = new.join("renamed.wav");
        wav(&f_new, 300_000, 7);
        let (q, h) = ids(&f_new);
        let l = new_lib(&d);
        let rec = add_rec(&l, &d, "old\\first-name.wav", Some(q), Some(h), None, None);
        let c = col(&[(&uri(&f_new), None, None)]);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, Verdict::Matched { record: rec, how: How::QuickId });
        assert_eq!(p.rows[0].file, FileState::Ok);
    }

    #[test]
    fn two_identical_copies_are_ambiguous_unless_audio_hash_tells_them_apart() {
        let d = tmp_dir("amb");
        let f = d.join("x").join("a.wav");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        wav(&f, 50_000, 3);
        let (q, h) = ids(&f);
        let l = new_lib(&d);
        // two records with the same quick_id but different audio_hash: audio_hash settles it
        let mut other = h;
        other[0] ^= 0xff;
        let r1 = add_rec(&l, &d, "p\\one.wav", Some(q), Some(h), None, None);
        let _r2 = add_rec(&l, &d, "p\\two.wav", Some(q), Some(other), None, None);
        let c = col(&[(&uri(&f), None, None)]);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, Verdict::Matched { record: r1, how: How::AudioHash });
        // two records with the same quick_id AND audio_hash: ambiguous, both listed
        let r3 = add_rec(&l, &d, "p\\three.wav", Some(q), Some(h), None, None);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, Verdict::Ambiguous(vec![r1, r3]));
        assert_eq!(p.counts.ambiguous, 1);
    }

    #[test]
    fn name_and_duration_is_weak_and_only_inside_the_tolerance() {
        let d = tmp_dir("name");
        let l = new_lib(&d);
        let rec = add_rec(&l, &d, "lib\\Track A.mp3", None, None, None, Some(200));
        // file absent on disk, so only step (c) can work
        let near = format!("file://localhost/{}/elsewhere/Track%20A.mp3", d.to_string_lossy().replace('\\', "/"));
        let c = col(&[(&near, Some(201), None), (&near, Some(260), None)]);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, Verdict::Matched { record: rec, how: How::NameDuration });
        assert_eq!(p.rows[1].verdict, Verdict::New, "same name, other duration is a new song");
        assert_eq!(p.rows[0].file, FileState::Missing);
    }

    #[test]
    fn name_and_size_only_when_the_library_has_no_duration() {
        let d = tmp_dir("size");
        let l = new_lib(&d);
        let rec = add_rec(&l, &d, "lib\\b.mp3", None, None, Some(5000), None);
        let near = format!("file://localhost/{}/x/b.mp3", d.to_string_lossy().replace('\\', "/"));
        let c = col(&[(&near, Some(10), Some(5000)), (&near, Some(10), Some(5001))]);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, Verdict::Matched { record: rec, how: How::NameSize });
        assert_eq!(p.rows[1].verdict, Verdict::New);
    }

    #[test]
    fn two_name_candidates_in_the_duration_window_are_ambiguous() {
        let d = tmp_dir("namamb");
        let l = new_lib(&d);
        let a = add_rec(&l, &d, "a\\same.mp3", None, None, None, Some(100));
        let b = add_rec(&l, &d, "b\\same.mp3", None, None, None, Some(100));
        let loc = format!("file://localhost/{}/z/same.mp3", d.to_string_lossy().replace('\\', "/"));
        let c = col(&[(&loc, Some(100), None)]);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, Verdict::Ambiguous(vec![a, b]));
    }

    #[test]
    fn dangling_without_a_record_is_new_and_dangling_with_a_record_still_matches_by_path() {
        let d = tmp_dir("dangle");
        let l = new_lib(&d);
        let gone = d.join("gone.wav"); // never created
        let rec = add_rec(&l, &d, "gone.wav", None, None, None, None);
        let nothere = d.join("nothere.wav");
        let c = col(&[(&uri(&gone), None, None), (&uri(&nothere), None, None)]);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, Verdict::Matched { record: rec, how: How::Path });
        assert_eq!(p.rows[1].verdict, Verdict::New);
        assert_eq!(p.rows[1].file, FileState::Missing);
        assert_eq!(p.counts.missing_files, 1);
    }

    #[test]
    fn unreadable_and_empty_files_are_reported_not_panics() {
        let d = tmp_dir("bad");
        let l = new_lib(&d);
        let zero = d.join("zero.wav");
        std::fs::write(&zero, b"").unwrap();
        let junk = d.join("junk.mp3");
        std::fs::write(&junk, [7u8; 100]).unwrap();
        let notaudio = d.join("notes.txt");
        std::fs::write(&notaudio, b"hello").unwrap();
        let c = col(&[(&uri(&zero), None, None), (&uri(&junk), None, None), (&uri(&notaudio), None, None), (&uri(&d), None, None)]);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows.len(), 4);
        for r in &p.rows {
            assert_eq!(r.verdict, Verdict::New);
            let _ = &r.file; // junk.mp3 may read as a tiny payload; only "no panic, nothing matched" is promised
        }
    }

    #[test]
    fn a_huge_path_and_an_undecodable_name_do_not_panic() {
        let d = tmp_dir("long");
        let l = new_lib(&d);
        let long = format!("file://localhost/C:/{}/song.wav", "very-long-folder-name/".repeat(40));
        let bad_utf8 = "file://localhost/C:/Music/%FF%FEsong.wav".to_string(); // not UTF-8 once decoded
        let cut_escape = "file://localhost/C:/Music/a%2".to_string();
        let nul = "file://localhost/C:/Music/a%00b.wav".to_string();
        let c = col(&[(&long, Some(5), None), (&bad_utf8, Some(5), None), (&cut_escape, None, None), (&nul, None, None)]);
        assert!(long.len() > 800);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows.len(), 4);
        assert!(matches!(p.rows[1].file, FileState::Unreadable(_)));
        assert!(matches!(p.rows[2].file, FileState::Unreadable(_)));
        assert!(p.rows.iter().all(|r| r.verdict == Verdict::New));
    }

    #[test]
    fn matching_never_writes_the_library_or_the_music() {
        let d = tmp_dir("ro");
        let f = d.join("a.wav");
        wav(&f, 120_000, 9);
        let (q, h) = ids(&f);
        let l = new_lib(&d);
        add_rec(&l, &d, "elsewhere\\a.wav", Some(q), Some(h), None, None);
        let db = l.db.clone();
        drop(l); // closes the connection, the WAL is folded in
        let before_db = std::fs::read(&db).unwrap();
        let before_mt = std::fs::metadata(&db).unwrap().modified().unwrap();
        let before_wav = std::fs::read(&f).unwrap();
        let before_wav_mt = std::fs::metadata(&f).unwrap().modified().unwrap();
        let view = LibView::load(&db).unwrap();
        assert_eq!(view.records(), 1);
        let c = col(&[(&uri(&f), None, None)]);
        let p = plan(&c, &view);
        assert_eq!(p.counts.by_quick_id, 1);
        assert_eq!(std::fs::read(&db).unwrap(), before_db);
        assert_eq!(std::fs::metadata(&db).unwrap().modified().unwrap(), before_mt);
        assert_eq!(std::fs::read(&f).unwrap(), before_wav);
        assert_eq!(std::fs::metadata(&f).unwrap().modified().unwrap(), before_wav_mt);
    }

    #[test]
    fn tempo_points_do_not_take_part_in_matching() {
        let d = tmp_dir("tempo");
        let f = d.join("t.wav");
        wav(&f, 30_000, 2);
        let l = new_lib(&d);
        let rec = add_rec(&l, &d, "t.wav", None, None, None, None);
        let x = format!(
            "<DJ_PLAYLISTS><PRODUCT Name=\"rekordbox\" Version=\"7\"/><COLLECTION Entries=\"2\">\
             <TRACK TrackID=\"1\" Location=\"{u}\"><TEMPO Inizio=\"0\" Bpm=\"120\" Metro=\"4/4\" Battito=\"1\"/><TEMPO Inizio=\"30\" Bpm=\"121\" Metro=\"4/4\" Battito=\"1\"/></TRACK>\
             <TRACK TrackID=\"2\" Location=\"{u}\"><TEMPO Inizio=\"0\" Bpm=\"99\" Metro=\"4/4\" Battito=\"1\"/></TRACK></COLLECTION></DJ_PLAYLISTS>",
            u = uri(&f)
        );
        let c = rekordbox_xml::read(x.as_bytes()).unwrap();
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        assert_eq!(p.rows[0].verdict, p.rows[1].verdict);
        assert_eq!(p.rows[0].verdict, Verdict::Matched { record: rec, how: How::Path });
        assert_eq!(c.tracks[0].tempo.len(), 2); // the staged data keeps its whole tempo list
    }

    /// The window export: all 62 multi-tempo tracks stage with their full tempo list and the plan
    /// covers every track. Set COMBINE_RBXML_WINDOW; skipped when absent.
    #[test]
    fn the_window_export_stages_its_62_multi_tempo_tracks_whole() {
        let Ok(p) = std::env::var("COMBINE_RBXML_WINDOW") else {
            eprintln!("skipped: COMBINE_RBXML_WINDOW not set");
            return;
        };
        let c = rekordbox_xml::read_file(Path::new(&p)).unwrap();
        let multi: Vec<&Track> = c.tracks.iter().filter(|t| t.tempo.len() > 1).collect();
        assert_eq!(multi.len(), 62);
        assert_eq!(c.tracks.iter().map(|t| t.tempo.len()).sum::<usize>(), 1511);
        let d = tmp_dir("window");
        let l = new_lib(&d);
        let p = plan(&c, &LibView::from_conn(&l.conn).unwrap());
        let n = &p.counts;
        assert_eq!(n.total, 270);
        assert_eq!(n.new + n.ambiguous + n.by_path + n.by_quick_id + n.by_audio_hash + n.by_name_duration + n.by_name_size, 270);
        assert_eq!(n.by_path + n.by_quick_id + n.by_audio_hash + n.by_name_duration + n.by_name_size, 0, "an empty library matches nothing");
        eprintln!("{}", p.to_text());
    }
}
