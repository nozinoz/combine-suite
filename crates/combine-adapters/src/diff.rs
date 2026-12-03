//! The dry-run diff (write path, sub-slice 1): what merging a rekordbox import into the Crate library
//! WOULD change, per track, with nothing written. Pure and read-only: the library is opened
//! read-only, music files are not opened at all, and apply (sub-slice 2) will execute exactly this
//! diff (and refuse if `library_rev` moved since).
//!
//! Rules (crate-record.md 7.1 step 5, approved by Strategy):
//! * add-only: fill what is empty, never overwrite a value the user edited (`edited_fields`) or a
//!   locked cue or grid;
//! * where both have a value and they differ: KEEP OURS and list theirs (no "take theirs" in v1);
//! * ambiguous and new tracks are only listed; nothing is planned for them;
//! * MP3 offsets are never applied; MP3 cues are flagged `mp3_unverified`.
//!
//! Only rows that would change (or conflict) are kept per track; rows that are already equal are
//! counted in `Totals` so a 100,000-track diff stays small.

use crate::matcher::{MatchPlan, Verdict};
use crate::rekordbox_xml::{Collection, CueKind, NodeKind, PlaylistNode, Track};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Cue and loop positions within this many milliseconds count as the same place.
pub const POSITION_TOLERANCE_MS: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Ours is empty: theirs would be written.
    Fill,
    /// Same value: nothing to do (counted, not listed).
    Equal,
    /// Both have a value and they differ: ours stays, theirs is listed (a conflict).
    KeepOurs,
    /// The user edited this field: ours stays, theirs is listed.
    SkipEdited,
    /// The cue or grid is locked: ours stays, theirs is listed.
    SkipLocked,
    /// A new cue, grid or playlist item would be added.
    Add,
    /// Play count: ours is already higher or equal, nothing to do (not a conflict).
    OursHigher,
    /// The data is read and kept raw but cannot be applied yet (multi-tempo grid).
    RawKeptNotApplied,
}

impl Action {
    pub fn is_conflict(self) -> bool {
        matches!(self, Action::KeepOurs | Action::SkipEdited | Action::SkipLocked)
    }
    pub fn writes(self) -> bool {
        matches!(self, Action::Fill | Action::Add)
    }
}

#[derive(Clone, Debug)]
pub struct FieldDiff {
    pub field: &'static str,
    pub ours: Option<String>,
    pub theirs: String,
    pub action: Action,
}

#[derive(Clone, Debug)]
pub struct CueDiff {
    /// Library kind: `hot`, `cue` (memory), `loop`, `fade_in`, `fade_out`, `load` (crate-record 3.5).
    pub kind: &'static str,
    pub slot: Option<i64>,
    pub name: String,
    pub rgb: Option<(u8, u8, u8)>,
    /// None when no sample rate is known: the cue would be written `pending`.
    pub theirs_frames: Option<i64>,
    pub theirs_end_frames: Option<i64>,
    pub theirs_seconds: f64,
    pub ours_frames: Option<i64>,
    pub action: Action,
    /// An MP3: rekordbox's offset is not measured, none is applied; positions may be off.
    pub mp3_unverified: bool,
}

#[derive(Clone, Debug)]
pub struct GridDiff {
    pub tempo_points: usize,
    pub theirs_bpm: f64,
    pub theirs_first_frame: Option<i64>,
    /// The anchors (frame at the record's sample rate, bpm) a variable grid would carry; one entry
    /// for a constant grid. Empty when `action` is `RawKeptNotApplied`.
    pub anchors: Vec<(i64, f64)>,
    pub action: Action,
}

#[derive(Clone, Debug)]
pub struct TrackDiff {
    /// Index into `Collection::tracks`.
    pub track: usize,
    pub track_id: String,
    pub record: i64,
    pub fields: Vec<FieldDiff>,
    pub cues: Vec<CueDiff>,
    pub grid: Option<GridDiff>,
}

#[derive(Clone, Debug)]
pub struct PlaylistDiff {
    /// Names from the top folder down.
    pub path: Vec<String>,
    /// Deterministic id: the same node always gets the same one, so a re-run finds it.
    pub uid: [u8; 16],
    pub folder: bool,
    pub exists: bool,
    pub items_add: usize,
    /// The records to add, in the list's order (distinct, not already in the list).
    pub items: Vec<i64>,
    pub items_present: usize,
    /// rekordbox track ids in the list that are not matched (new, ambiguous, or unknown).
    pub items_unmatched: Vec<String>,
    pub repeated_entries: usize,
    pub note: Option<String>,
}

#[derive(Debug, Default)]
pub struct Totals {
    pub tracks_matched: usize,
    pub tracks_with_changes: usize,
    pub fields: HashMapCount,
    pub cues: HashMapCount,
    pub grids: HashMapCount,
    pub playlists_new: usize,
    pub playlists_existing: usize,
    pub playlist_items_add: usize,
    pub playlist_items_present: usize,
    pub playlist_items_unmatched: usize,
}

/// Counts per action.
#[derive(Debug, Default)]
pub struct HashMapCount(pub HashMap<Action, usize>);

impl HashMapCount {
    fn bump(&mut self, a: Action) {
        *self.0.entry(a).or_default() += 1;
    }
    pub fn get(&self, a: Action) -> usize {
        self.0.get(&a).copied().unwrap_or(0)
    }
}

#[derive(Debug)]
pub struct ImportDiff {
    /// The library's change counter when the diff was made. Apply refuses if it moved.
    pub library_rev: i64,
    pub tracks: Vec<TrackDiff>,
    pub playlists: Vec<PlaylistDiff>,
    /// rekordbox tracks with no match: listed only (decision Q1: nothing is created).
    pub new_tracks: Vec<String>,
    /// rekordbox tracks with several candidates: listed only, nothing is planned for them.
    pub ambiguous_tracks: Vec<(String, Vec<i64>)>,
    pub totals: Totals,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// What the library holds for a matched record

struct Ours {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    genre: Option<String>,
    label: Option<String>,
    remixer: Option<String>,
    mix: Option<String>,
    comment: Option<String>,
    year: Option<i64>,
    track_no: Option<i64>,
    key_text: Option<String>,
    bpm: Option<f64>,
    rating: i64,
    play_count: i64,
    sample_rate: Option<i64>,
    edited_fields: String,
}

struct OurCue {
    kind: String,
    slot: Option<i64>,
    pos_frames: Option<i64>,
    end_frames: Option<i64>,
    locked: bool,
}

struct OurGrid {
    kind: String,
    bpm: Option<f64>,
    first_frame: Option<i64>,
    anchor_count: i64,
    locked: bool,
}

fn load_ours(c: &Connection, record: i64) -> rusqlite::Result<Option<Ours>> {
    c.query_row(
        "SELECT title, artist, album, genre, label, remixer, mix, comment, year, track_no, key_text, bpm, rating, play_count, sample_rate, edited_fields FROM record WHERE id = ?1",
        [record],
        |r| {
            Ok(Ours {
                title: r.get(0)?,
                artist: r.get(1)?,
                album: r.get(2)?,
                genre: r.get(3)?,
                label: r.get(4)?,
                remixer: r.get(5)?,
                mix: r.get(6)?,
                comment: r.get(7)?,
                year: r.get(8)?,
                track_no: r.get(9)?,
                key_text: r.get(10)?,
                bpm: r.get(11)?,
                rating: r.get(12)?,
                play_count: r.get(13)?,
                sample_rate: r.get(14)?,
                edited_fields: r.get(15)?,
            })
        },
    )
    .optional()
}

fn load_cues(c: &Connection, record: i64) -> rusqlite::Result<Vec<OurCue>> {
    let mut st = c.prepare_cached("SELECT kind, slot, pos_frames, end_frames, locked FROM cue WHERE record = ?1")?;
    let rows = st.query_map([record], |r| {
        Ok(OurCue { kind: r.get(0)?, slot: r.get(1)?, pos_frames: r.get(2)?, end_frames: r.get(3)?, locked: r.get::<_, i64>(4)? != 0 })
    })?;
    rows.collect()
}

fn load_grid(c: &Connection, record: i64) -> rusqlite::Result<Option<OurGrid>> {
    c.query_row("SELECT kind, bpm, first_frame, anchor_count, locked FROM grid WHERE record = ?1", [record], |r| {
        Ok(OurGrid { kind: r.get(0)?, bpm: r.get(1)?, first_frame: r.get(2)?, anchor_count: r.get(3)?, locked: r.get::<_, i64>(4)? != 0 })
    })
    .optional()
}

/// `edited_fields` is a JSON list of field names; a quoted-name search is enough to read it.
fn is_edited(edited_fields: &str, field: &str) -> bool {
    edited_fields.contains(&format!("\"{field}\""))
}

// ---------------------------------------------------------------------------------------------
// Field rules

fn text_field(out: &mut Vec<FieldDiff>, t: &mut Totals, o: &Ours, name: &'static str, ours: &Option<String>, theirs: &str) {
    let theirs = theirs.trim();
    if theirs.is_empty() {
        return; // nothing to bring
    }
    let have = ours.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let action = match have {
        None if is_edited(&o.edited_fields, name) => Action::SkipEdited,
        None => Action::Fill,
        Some(h) if h == theirs => Action::Equal,
        Some(_) if is_edited(&o.edited_fields, name) => Action::SkipEdited,
        Some(_) => Action::KeepOurs,
    };
    t.fields.bump(action);
    if action != Action::Equal {
        out.push(FieldDiff { field: name, ours: have.map(|s| s.to_string()), theirs: theirs.to_string(), action });
    }
}

fn int_field(out: &mut Vec<FieldDiff>, t: &mut Totals, o: &Ours, name: &'static str, ours: Option<i64>, theirs: Option<u32>) {
    let Some(theirs) = theirs.filter(|v| *v > 0) else { return };
    let theirs = theirs as i64;
    let have = ours.filter(|v| *v > 0);
    let action = match have {
        None if is_edited(&o.edited_fields, name) => Action::SkipEdited,
        None => Action::Fill,
        Some(h) if h == theirs => Action::Equal,
        Some(_) if is_edited(&o.edited_fields, name) => Action::SkipEdited,
        Some(_) => Action::KeepOurs,
    };
    t.fields.bump(action);
    if action != Action::Equal {
        out.push(FieldDiff { field: name, ours: have.map(|v| v.to_string()), theirs: theirs.to_string(), action });
    }
}

fn track_fields(tr: &Track, o: &Ours, t: &mut Totals) -> Vec<FieldDiff> {
    let mut out = Vec::new();
    text_field(&mut out, t, o, "title", &o.title, &tr.name);
    text_field(&mut out, t, o, "artist", &o.artist, &tr.artist);
    text_field(&mut out, t, o, "album", &o.album, &tr.album);
    text_field(&mut out, t, o, "genre", &o.genre, &tr.genre);
    text_field(&mut out, t, o, "label", &o.label, &tr.label);
    text_field(&mut out, t, o, "remixer", &o.remixer, &tr.remixer);
    text_field(&mut out, t, o, "mix", &o.mix, &tr.mix);
    text_field(&mut out, t, o, "comment", &o.comment, &tr.comments);
    text_field(&mut out, t, o, "key_text", &o.key_text, &tr.key_text);
    int_field(&mut out, t, o, "year", o.year, tr.year);
    int_field(&mut out, t, o, "track_no", o.track_no, tr.track_number);
    // BPM: only fills when the library has none; a different analysed value stays ours.
    if let Some(theirs) = tr.average_bpm.filter(|b| *b > 0.0) {
        let have = o.bpm.filter(|b| *b > 0.0);
        let action = match have {
            None => Action::Fill,
            Some(h) if (h - theirs).abs() < 0.01 => Action::Equal,
            Some(_) => Action::KeepOurs,
        };
        t.fields.bump(action);
        if action != Action::Equal {
            out.push(FieldDiff { field: "bpm", ours: have.map(|b| format!("{b:.2}")), theirs: format!("{theirs:.2}"), action });
        }
    }
    // Rating: rekordbox 0..255 in steps of 51 (public description) becomes 0..5 stars.
    if let Some(stars) = tr.rating_stars().filter(|s| *s > 0) {
        let stars = stars as i64;
        let action = if o.rating == 0 {
            Action::Fill
        } else if o.rating == stars {
            Action::Equal
        } else {
            Action::KeepOurs
        };
        t.fields.bump(action);
        if action != Action::Equal {
            out.push(FieldDiff { field: "rating", ours: (o.rating > 0).then(|| o.rating.to_string()), theirs: stars.to_string(), action });
        }
    }
    // Play count: the higher of the two; never lowered.
    if let Some(theirs) = tr.play_count.filter(|p| *p > 0) {
        let theirs = theirs as i64;
        let action = if theirs > o.play_count {
            Action::Fill
        } else if theirs == o.play_count {
            Action::Equal
        } else {
            Action::OursHigher
        };
        t.fields.bump(action);
        if action != Action::Equal {
            out.push(FieldDiff { field: "play_count", ours: Some(o.play_count.to_string()), theirs: theirs.to_string(), action });
        }
    }
    out
}


// ---------------------------------------------------------------------------------------------
// Cue and grid rules

fn cue_kind(k: CueKind, num: i32) -> Option<(&'static str, Option<i64>)> {
    match k {
        CueKind::Cue if num >= 0 => Some(("hot", Some(num as i64))),
        CueKind::Cue => Some(("cue", None)),
        CueKind::FadeIn => Some(("fade_in", None)),
        CueKind::FadeOut => Some(("fade_out", None)),
        CueKind::Load => Some(("load", None)),
        CueKind::Loop => Some(("loop", if num >= 0 { Some(num as i64) } else { None })),
        CueKind::Other(_) => None,
    }
}

fn track_cues(tr: &Track, sample_rate: Option<i64>, ours: &[OurCue], t: &mut Totals, warnings: &mut Vec<String>) -> Vec<CueDiff> {
    let sr = sample_rate.filter(|s| *s > 0).or(tr.sample_rate.map(|s| s as i64).filter(|s| *s > 0));
    let tol = sr.map(|s| (s as f64 * POSITION_TOLERANCE_MS / 1000.0).round() as i64);
    let mp3 = tr.kind.to_lowercase().starts_with("mp3");
    let mut out = Vec::new();
    for m in &tr.marks {
        let Some((kind, slot)) = cue_kind(m.kind, m.num) else {
            warnings.push(format!("track {}: a mark of kind {:?} is kept raw, not planned", tr.id, m.kind));
            continue;
        };
        let theirs_frames = sr.map(|s| (m.start_s * s as f64).round() as i64);
        let theirs_end = match (sr, m.end_s) {
            (Some(s), Some(e)) => Some((e * s as f64).round() as i64),
            _ => None,
        };
        // the library's cue in the same place: same kind and slot (hot, loop with a slot), or, for
        // kinds without a slot, any cue of that kind close enough
        let same_slot: Vec<&OurCue> = ours.iter().filter(|c| c.kind == kind && c.slot == slot).collect();
        let near = |c: &&OurCue| match (c.pos_frames, theirs_frames, tol) {
            (Some(a), Some(b), Some(tol)) => (a - b).abs() <= tol && (kind != "loop" || ends_close(c.end_frames, theirs_end, tol)),
            _ => false,
        };
        let (ours_frames, action) = if slot.is_some() {
            match same_slot.first() {
                None => (None, Action::Add),
                Some(c) if near(c) => (c.pos_frames, Action::Equal),
                Some(c) if c.locked => (c.pos_frames, Action::SkipLocked),
                Some(c) => (c.pos_frames, Action::KeepOurs),
            }
        } else if let Some(c) = same_slot.iter().find(|c| near(c)) {
            (c.pos_frames, Action::Equal)
        } else {
            // memory cues, fades, loads without a slot: another one is added, never replaced
            (None, Action::Add)
        };
        t.cues.bump(action);
        if action != Action::Equal {
            out.push(CueDiff {
                kind,
                slot,
                name: m.name.clone(),
                rgb: m.rgb,
                theirs_frames,
                theirs_end_frames: theirs_end,
                theirs_seconds: m.start_s,
                ours_frames,
                action,
                mp3_unverified: mp3,
            });
        }
    }
    out
}

fn ends_close(a: Option<i64>, b: Option<i64>, tol: i64) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() <= tol,
        (None, None) => true,
        _ => false,
    }
}

fn track_grid(tr: &Track, sample_rate: Option<i64>, ours: Option<&OurGrid>, t: &mut Totals) -> Option<GridDiff> {
    let first = tr.tempo.first()?;
    let sr = sample_rate.filter(|s| *s > 0).or(tr.sample_rate.map(|s| s as i64).filter(|s| *s > 0));
    let first_frame = sr.map(|s| (first.start_s * s as f64).round() as i64);
    // the anchors in frames; without a sample rate, or if they do not strictly ascend, the grid
    // cannot be placed and the tempo list is kept raw only
    let anchors: Vec<(i64, f64)> = match sr {
        Some(s) => tr.tempo.iter().map(|p| ((p.start_s * s as f64).round() as i64, p.bpm)).collect(),
        None => Vec::new(),
    };
    let ascending = anchors.windows(2).all(|w| w[1].0 > w[0].0) && anchors.iter().all(|a| a.1.is_finite() && a.1 > 0.0);
    let action = if anchors.is_empty() || !ascending {
        Action::RawKeptNotApplied
    } else {
        match ours {
            None => Action::Add,
            Some(g) => {
                let tol = sr.map(|s| (s as f64 * POSITION_TOLERANCE_MS / 1000.0).round() as i64).unwrap_or(0);
                let want_kind = if anchors.len() > 1 { "variable" } else { "constant" };
                let same = g.kind == want_kind
                    && g.bpm.map(|b| (b - first.bpm).abs() < 0.01).unwrap_or(false)
                    && (want_kind == "constant" || g.anchor_count == anchors.len() as i64)
                    && match (g.first_frame, first_frame) {
                        (Some(a), Some(b)) => (a - b).abs() <= tol,
                        _ => false,
                    };
                if same {
                    Action::Equal
                } else if g.locked {
                    Action::SkipLocked
                } else {
                    Action::KeepOurs
                }
            }
        }
    };
    t.grids.bump(action);
    if action == Action::Equal {
        return None;
    }
    let anchors = if action == Action::RawKeptNotApplied { Vec::new() } else { anchors };
    Some(GridDiff { tempo_points: tr.tempo.len(), theirs_bpm: first.bpm, theirs_first_frame: first_frame, anchors, action })
}

// ---------------------------------------------------------------------------------------------
// Playlists

/// A stable id for one playlist node of one source: the same node path always gives the same id.
pub fn playlist_uid(source: &str, path: &[String]) -> [u8; 16] {
    let mut h = blake3::Hasher::new();
    h.update(source.as_bytes());
    for p in path {
        h.update(&[0]);
        h.update(p.as_bytes());
    }
    let mut u = [0u8; 16];
    u.copy_from_slice(&h.finalize().as_bytes()[..16]);
    u
}

fn walk_playlists(
    c: &Connection,
    _col: &Collection,
    by_track_id: &HashMap<&str, Option<i64>>,
    node: &PlaylistNode,
    path: &mut Vec<String>,
    out: &mut Vec<PlaylistDiff>,
    t: &mut Totals,
) -> rusqlite::Result<()> {
    for child in &node.children {
        path.push(child.name.clone());
        let uid = playlist_uid("rekordbox-xml", path);
        let folder = child.kind == NodeKind::Folder;
        let existing: Option<i64> = c.query_row("SELECT id FROM playlist WHERE uid = ?1", [&uid[..]], |r| r.get(0)).optional()?;
        let mut present_set: HashSet<i64> = HashSet::new();
        if let Some(pid) = existing {
            let mut st = c.prepare_cached("SELECT record FROM playlist_item WHERE playlist = ?1")?;
            let rows = st.query_map([pid], |r| r.get::<_, i64>(0))?;
            for r in rows {
                present_set.insert(r?);
            }
        }
        let (mut add, mut present, mut repeated) = (0usize, 0usize, 0usize);
        let mut items: Vec<i64> = Vec::new();
        let mut unmatched = Vec::new();
        let mut seen: HashSet<i64> = HashSet::new();
        if !folder {
            for key in &child.entries {
                // key_type 0 = TrackID; type 1 (locations) is not produced by rekordbox's own XML
                match by_track_id.get(key.as_str()).copied().flatten() {
                    Some(rec) => {
                        if !seen.insert(rec) {
                            repeated += 1;
                        } else if present_set.contains(&rec) {
                            present += 1;
                        } else {
                            add += 1;
                            items.push(rec);
                        }
                    }
                    None => unmatched.push(key.clone()),
                }
            }
        }
        let note = (!folder && child.name.to_lowercase().contains("intelligent")).then(|| {
            "named like a smart list: the rule is not in the XML, so it is imported as a static list".to_string()
        });
        t.playlist_items_add += add;
        t.playlist_items_present += present;
        t.playlist_items_unmatched += unmatched.len();
        if existing.is_some() {
            t.playlists_existing += 1;
        } else {
            t.playlists_new += 1;
        }
        out.push(PlaylistDiff { path: path.clone(), uid, folder, exists: existing.is_some(), items_add: add, items, items_present: present, items_unmatched: unmatched, repeated_entries: repeated, note });
        walk_playlists(c, _col, by_track_id, child, path, out, t)?;
        path.pop();
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------

/// Build the dry-run diff. Opens the library READ-ONLY and writes nothing anywhere.
pub fn diff(col: &Collection, plan: &MatchPlan, db: &Path) -> Result<ImportDiff, String> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let library_rev: i64 = c
        .query_row("SELECT v FROM library_meta WHERE k = 'rev'", [], |r| r.get::<_, String>(0))
        .optional()
        .map_err(|e| e.to_string())?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut d = ImportDiff { library_rev, tracks: Vec::new(), playlists: Vec::new(), new_tracks: Vec::new(), ambiguous_tracks: Vec::new(), totals: Totals::default(), warnings: Vec::new() };
    let mut by_track_id: HashMap<&str, Option<i64>> = HashMap::with_capacity(col.tracks.len());
    for row in &plan.rows {
        let tr = &col.tracks[row.track];
        match &row.verdict {
            Verdict::New => {
                d.new_tracks.push(row.track_id.clone());
                by_track_id.insert(tr.id.as_str(), None);
            }
            Verdict::Ambiguous(c) => {
                d.ambiguous_tracks.push((row.track_id.clone(), c.clone()));
                by_track_id.insert(tr.id.as_str(), None);
            }
            Verdict::Matched { record, .. } => {
                by_track_id.insert(tr.id.as_str(), Some(*record));
                d.totals.tracks_matched += 1;
                let Some(ours) = load_ours(&c, *record).map_err(|e| e.to_string())? else {
                    d.warnings.push(format!("track {}: the matched record {} is gone", row.track_id, record));
                    continue;
                };
                let cues_ours = load_cues(&c, *record).map_err(|e| e.to_string())?;
                let grid_ours = load_grid(&c, *record).map_err(|e| e.to_string())?;
                let fields = track_fields(tr, &ours, &mut d.totals);
                let cues = track_cues(tr, ours.sample_rate, &cues_ours, &mut d.totals, &mut d.warnings);
                let grid = track_grid(tr, ours.sample_rate, grid_ours.as_ref(), &mut d.totals);
                if !fields.is_empty() || !cues.is_empty() || grid.is_some() {
                    d.totals.tracks_with_changes += 1;
                    d.tracks.push(TrackDiff { track: row.track, track_id: row.track_id.clone(), record: *record, fields, cues, grid });
                }
            }
        }
    }
    if let Some(root) = &col.root {
        let mut path = Vec::new();
        walk_playlists(&c, col, &by_track_id, root, &mut path, &mut d.playlists, &mut d.totals).map_err(|e| e.to_string())?;
    }
    Ok(d)
}

impl ImportDiff {
    /// Everything the user must see before saying go.
    pub fn to_text(&self) -> String {
        let t = &self.totals;
        let mut o = String::new();
        o.push_str(&format!("import diff (dry run, nothing written; library rev {})\n", self.library_rev));
        o.push_str(&format!(
            "  {} tracks matched, {} would change; {} new (listed only), {} ambiguous (listed only)\n",
            t.tracks_matched, t.tracks_with_changes, self.new_tracks.len(), self.ambiguous_tracks.len()
        ));
        let line = |name: &str, c: &HashMapCount| {
            format!(
                "  {name}: fill/add {} + {}, equal {}, kept ours {} (conflicts), edited {}, locked {}, ours higher {}, raw only {}\n",
                c.get(Action::Fill), c.get(Action::Add), c.get(Action::Equal), c.get(Action::KeepOurs), c.get(Action::SkipEdited), c.get(Action::SkipLocked), c.get(Action::OursHigher), c.get(Action::RawKeptNotApplied)
            )
        };
        o.push_str(&line("fields", &t.fields));
        o.push_str(&line("cues and loops", &t.cues));
        o.push_str(&line("grids", &t.grids));
        o.push_str(&format!(
            "  playlists: {} new, {} existing; items to add {}, already there {}, unmatched {}\n",
            t.playlists_new, t.playlists_existing, t.playlist_items_add, t.playlist_items_present, t.playlist_items_unmatched
        ));
        let mp3 = self.tracks.iter().flat_map(|x| &x.cues).filter(|c| c.mp3_unverified && c.action.writes()).count();
        if mp3 > 0 {
            o.push_str(&format!("  {mp3} cue(s) are on MP3 files: rekordbox's MP3 offset is not measured and none is applied, positions may be off by tens of milliseconds\n"));
        }
        let pending = self.tracks.iter().flat_map(|x| &x.cues).filter(|c| c.theirs_frames.is_none()).count();
        if pending > 0 {
            o.push_str(&format!("  {pending} cue(s) have no known sample rate and would be written as pending\n"));
        }
        for p in &self.playlists {
            if let Some(n) = &p.note {
                o.push_str(&format!("  playlist '{}': {n}\n", p.path.join(" / ")));
            }
        }
        for w in &self.warnings {
            o.push_str(&format!("  warning: {w}\n"));
        }
        o.push_str("  evidence note: the rekordbox window export has cues on only 5 of 270 tracks; cue behaviour is thinly tested\n");
        o
    }
}
