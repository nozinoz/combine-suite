//! The apply step (write path, sub-slice 2): executes an `ImportDiff` against the library, on a plain
//! connection (the service integration is sub-slice 3). It writes exactly what the diff showed:
//! `Fill` and `Add` actions only. A conflict is never written (ours stays, theirs is listed); a
//! user-edited field, a locked cue or a locked grid is never touched.
//!
//! Order: refuse (performance or DJ power mode, passed in) -> nothing to do? -> stale check (library
//! rev must equal the diff's) -> BACKUP (a failure stops everything, nothing written) -> import_run
//! row -> writes in batches of at most 50 tracks, one transaction each -> the undo blob -> the run is
//! marked finished. A kill between batches leaves a valid, partly merged library with
//! `import_run.finished` NULL; re-running completes it (every write is "only if still absent/empty").
//!
//! Every record-scoped write has an `origin` row. Playlist rows themselves cannot (origin needs a
//! record); they are in the undo blob and the run report, and their items have origin rows.
//! No music file is opened.

use crate::anchors;
use crate::diff::{Action, CueDiff, GridDiff, ImportDiff, PlaylistDiff, TrackDiff};
use crate::rekordbox_xml::{Collection, Track};
use std::collections::VecDeque;
use crate::undo::esc;
use crate_schema as cs;
use rusqlite::{params, types::Value, Connection, OptionalExtension, Transaction};
use combine_library::{ErrorCode, LibraryHandle, Progress, Refused, Role};
use std::sync::{Arc, Mutex};

pub const SOURCE: &str = "rekordbox-xml";
/// Tracks per write transaction (the service's BATCH rule).
pub const BATCH_TRACKS: usize = 50;
/// Tracks per batch on the service route: a track is ~15 rows (fields, cues, grid, origin and undo rows),
/// so 20 tracks are ~300 rows and ~7 ms in a release build (10 tracks left ~1.6 ms/batch overhead: 100k took 62 s).
pub const SERVICE_BATCH_TRACKS: usize = 20;
/// Playlist items per batch on the service route (an item is a playlist_item, an origin and an undo row).
pub const SERVICE_BATCH_ITEMS: usize = 100;

#[derive(Debug, Default)]
pub struct ApplyOptions {
    pub source_path: Option<String>,
    /// Set by the caller when writing is not allowed now (performance mode, DJ power mode): apply
    /// refuses and writes nothing.
    pub refuse_reason: Option<String>,
    /// The folder the service backup goes to (`apply_via_service` only).
    pub backup_dir: Option<std::path::PathBuf>,
    /// Called at the start of each service batch with the number of batches already committed (the kill test
    /// uses it as its acknowledgement: batch k-1 is on disk when batch k starts).
    pub on_batch: Option<BatchHook>,
    /// Continue an interrupted run of an earlier import (same run, same backup, its undo rows kept) instead of
    /// refusing with `UnfinishedRun` (`apply_via_service` only). The diff must be a fresh one.
    pub resume: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApplyError {
    Refused(String),
    Stale { diff_rev: i64, library_rev: i64 },
    BackupFailed(String),
    /// An earlier import was interrupted (its run never finished): resume it (`opts.resume`) or restore its backup.
    UnfinishedRun { run: i64, backup: Option<String> },
    /// The interrupted run's undo rows no longer match what it wrote: resuming would make undo wrong.
    /// Restore the backup (it was taken before the run's first write) and import again.
    NeedsRestore { run: i64, backup: Option<String>, why: String },
    Storage(String),
}

fn st(e: impl std::fmt::Display) -> ApplyError {
    ApplyError::Storage(e.to_string())
}

#[derive(Debug, Default)]
pub struct ApplyReport {
    pub import_run: Option<i64>,
    pub nothing_to_do: bool,
    pub backup: Option<String>,
    pub fields: usize,
    pub cues: usize,
    pub grids: usize,
    pub playlists: usize,
    pub items: usize,
    /// Conflicts kept as ours, with rekordbox's value listed. Never silent.
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
    /// How long each service batch took, in ms (`apply_via_service`).
    pub batch_ms: Vec<f64>,
}

/// The conflicts a diff lists: both sides have a value (or the user edited, or it is locked).
pub fn conflicts(d: &ImportDiff) -> Vec<String> {
    let mut out = Vec::new();
    for t in &d.tracks {
        for f in &t.fields {
            if f.action.is_conflict() {
                out.push(format!("track {} {}: ours {:?} kept ({:?}), rekordbox has {:?}", t.track_id, f.field, f.ours, f.action, f.theirs));
            }
        }
        for c in &t.cues {
            if c.action.is_conflict() {
                out.push(format!("track {} {} slot {:?}: ours at frame {:?} kept ({:?}), rekordbox has {:.3} s", t.track_id, c.kind, c.slot, c.ours_frames, c.action, c.theirs_seconds));
            }
        }
        if let Some(g) = &t.grid {
            if g.action.is_conflict() || g.action == Action::RawKeptNotApplied {
                out.push(format!("track {} grid: {:?} (rekordbox {} tempo point(s), first {:.2} bpm)", t.track_id, g.action, g.tempo_points, g.theirs_bpm));
            }
        }
    }
    out
}

fn writes(d: &ImportDiff) -> usize {
    let mut n = 0;
    for t in &d.tracks {
        n += t.fields.iter().filter(|f| f.action == Action::Fill).count();
        n += t.cues.iter().filter(|c| c.action == Action::Add).count();
        n += t.grid.iter().filter(|g| g.action == Action::Add).count();
    }
    for p in &d.playlists {
        if !p.exists || !p.items.is_empty() {
            n += 1;
        }
    }
    n
}

fn read_rev(c: &Connection) -> Result<i64, ApplyError> {
    Ok(c.query_row("SELECT v FROM library_meta WHERE k = 'rev'", [], |r| r.get::<_, String>(0))
        .optional()
        .map_err(st)?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0))
}

/// Apply a diff. `backup` is called once, after the stale check and before the first write; its error
/// stops the run with nothing written. In production it is the library service's backup.
pub fn apply(
    conn: &mut Connection,
    col: &Collection,
    d: &ImportDiff,
    backup: &mut dyn FnMut() -> Result<String, String>,
    opts: &ApplyOptions,
) -> Result<ApplyReport, ApplyError> {
    if let Some(r) = &opts.refuse_reason {
        return Err(ApplyError::Refused(r.clone()));
    }
    let mut rep = ApplyReport { conflicts: conflicts(d), warnings: d.warnings.clone(), ..Default::default() };
    if writes(d) == 0 {
        rep.nothing_to_do = true;
        return Ok(rep);
    }
    let now_rev = read_rev(conn)?;
    if now_rev != d.library_rev {
        return Err(ApplyError::Stale { diff_rev: d.library_rev, library_rev: now_rev });
    }
    let backup_id = backup().map_err(ApplyError::BackupFailed)?;
    rep.backup = Some(backup_id.clone());
    let now = cs::now_ms();
    let run_id = {
        let tx = conn.transaction().map_err(st)?;
        let rev = cs::next_rev(&tx).map_err(st)?;
        tx.execute(
            "INSERT INTO import_run(uid, source_app, source_version, source_path, started, backup_id, rev, undo_state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'available')",
            params![&cs::new_uid()[..], SOURCE, col.product_version, opts.source_path, now, backup_id, rev],
        )
        .map_err(st)?;
        let id = tx.last_insert_rowid();
        tx.commit().map_err(st)?;
        id
    };
    let ctx = Ctx { run: run_id, version: col.product_version.clone(), now, seq: std::cell::Cell::new(0), batch_rev: std::cell::Cell::new(0) };
    // the undo rows of a batch are written in that batch's own transaction (schema 2)
    for chunk in d.tracks.chunks(BATCH_TRACKS) {
        ctx.batch_rev.set(0);
        let tx = conn.transaction().map_err(st)?;
        for t in chunk {
            apply_track(&tx, col, t, &ctx, &mut rep)?;
        }
        tx.commit().map_err(st)?;
    }
    for p in &d.playlists {
        if p.exists && p.items.is_empty() {
            continue;
        }
        let tx = conn.transaction().map_err(st)?;
        ctx.batch_rev.set(0);
        apply_playlist(&tx, p, &p.items, &ctx, &mut rep)?;
        tx.commit().map_err(st)?;
    }
    // the report, retention of older runs' undo rows, and the run is finished
    let tx = conn.transaction().map_err(st)?;
    let rev = cs::next_rev(&tx).map_err(st)?;
    let counts = format!("fields {} cues {} grids {} playlists {} items {}", rep.fields, rep.cues, rep.grids, rep.playlists, rep.items);
    tx.execute("UPDATE import_run SET finished = ?1, counts = ?2, rev = ?3 WHERE id = ?4", params![cs::now_ms(), counts, rev, run_id]).map_err(st)?;
    cs::expire_old_undo(&tx, cs::UNDO_RUNS_KEPT).map_err(st)?;
    tx.commit().map_err(st)?;
    rep.import_run = Some(run_id);
    Ok(rep)
}

struct Ctx {
    run: i64,
    version: String,
    now: i64,
    /// the run's undo row counter (the `seq` of `import_undo_row`)
    seq: std::cell::Cell<i64>,
    /// the batch's one `rev` (allocated on first use, reset per batch): every row of a batch shares it
    batch_rev: std::cell::Cell<i64>,
}

impl Ctx {
    /// The batch's rev: one per batch (a later edit of a row bumps its own rev above it, which is what undo checks).
    fn rev(&self, tx: &Transaction) -> Result<i64, ApplyError> {
        let r = self.batch_rev.get();
        if r != 0 {
            return Ok(r);
        }
        let n = cs::next_rev(tx).map_err(st)?;
        self.batch_rev.set(n);
        Ok(n)
    }
}

/// One `import_undo_row`, written in the caller's transaction. `old`/`new`/`extra` are text or NULL.
fn undo_row(tx: &Transaction, ctx: &Ctx, op: i64, record: Option<i64>, key: Option<&[u8]>, old: Option<&str>, new: Option<&str>, extra: Option<&str>, written_rev: Option<i64>) -> Result<(), ApplyError> {
    let seq = ctx.seq.get() + 1;
    ctx.seq.set(seq);
    tx.execute(
        "INSERT INTO import_undo_row(run, seq, op, record, key, old, new, extra, written_rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![ctx.run, seq, op, record, key, old, new, extra, written_rev],
    )
    .map_err(st)?;
    Ok(())
}

struct OriginRow<'a> {
    record: i64,
    target: String,
    unit: Option<&'a str>,
    value: Option<String>,
    slot: Option<i64>,
    typ: Option<&'a str>,
    colour: Option<String>,
    mp3_profile: Option<&'a str>,
    raw: Option<[u8; 32]>,
}

fn origin(tx: &Transaction, ctx: &Ctx, o: OriginRow) -> Result<(), ApplyError> {
    let rev = ctx.rev(tx)?;
    tx.execute(
        "INSERT INTO origin(record, target, import_run, source_app, source_version, source_unit, source_value, source_slot, source_type, source_colour, mp3_profile, raw, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![o.record, o.target, ctx.run, SOURCE, ctx.version, o.unit, o.value, o.slot, o.typ, o.colour, o.mp3_profile, o.raw.map(|h| h.to_vec()), ctx.now, rev],
    )
    .map_err(st)?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColType {
    Text,
    Int,
    Real,
}

/// The record column for a diff field name (a fixed list: never pasted from data).
pub(crate) fn column(field: &str) -> Option<(&'static str, ColType)> {
    Some(match field {
        "title" => ("title", ColType::Text),
        "artist" => ("artist", ColType::Text),
        "album" => ("album", ColType::Text),
        "genre" => ("genre", ColType::Text),
        "label" => ("label", ColType::Text),
        "remixer" => ("remixer", ColType::Text),
        "mix" => ("mix", ColType::Text),
        "comment" => ("comment", ColType::Text),
        "key_text" => ("key_text", ColType::Text),
        "year" => ("year", ColType::Int),
        "track_no" => ("track_no", ColType::Int),
        "rating" => ("rating", ColType::Int),
        "play_count" => ("play_count", ColType::Int),
        "bpm" => ("bpm", ColType::Real),
        _ => return None,
    })
}

pub(crate) fn typed(t: ColType, s: &str) -> Value {
    match t {
        ColType::Text => Value::Text(s.to_string()),
        ColType::Int => s.parse::<i64>().map(Value::Integer).unwrap_or(Value::Null),
        ColType::Real => s.parse::<f64>().map(Value::Real).unwrap_or(Value::Null),
    }
}

pub(crate) fn current_text(c: &Connection, col: &str, record: i64) -> rusqlite::Result<Option<String>> {
    c.query_row(&format!("SELECT CAST({col} AS TEXT) FROM record WHERE id = ?1"), [record], |r| r.get(0))
}

fn apply_track(tx: &Transaction, col: &Collection, t: &TrackDiff, ctx: &Ctx, rep: &mut ApplyReport) -> Result<(), ApplyError> {
    let rec_uid: Vec<u8> = tx.query_row("SELECT uid FROM record WHERE id = ?1", [t.record], |r| r.get(0)).map_err(st)?;
    // all of a track's fills in ONE UPDATE (the trigram index trigger runs once per track, not once per field)
    let mut fills = Vec::new();
    for f in t.fields.iter().filter(|f| f.action == Action::Fill) {
        match column(f.field) {
            Some((colname, ty)) => fills.push((f, colname, ty)),
            None => rep.warnings.push(format!("track {}: unknown field {}", t.track_id, f.field)),
        }
    }
    let mut olds = Vec::with_capacity(fills.len());
    if !fills.is_empty() {
        for (_, colname, _) in &fills {
            olds.push(current_text(tx, colname, t.record).map_err(st)?);
        }
        let rev = ctx.rev(tx)?;
        let n = fills.len();
        let sets = fills.iter().enumerate().map(|(i, (_, c, _))| format!("{c} = ?{}", i + 1)).collect::<Vec<_>>().join(", ");
        let mut vals: Vec<Value> = fills.iter().map(|(f, _, ty)| typed(*ty, &f.theirs)).collect();
        vals.push(Value::Integer(ctx.now));
        vals.push(Value::Integer(rev));
        vals.push(Value::Integer(t.record));
        tx.execute(&format!("UPDATE record SET {sets}, modified_at = ?{}, rev = ?{} WHERE id = ?{}", n + 1, n + 2, n + 3), rusqlite::params_from_iter(vals)).map_err(st)?;
    }
    for ((f, colname, _), old) in fills.iter().zip(olds) {
        let new = current_text(tx, colname, t.record).map_err(st)?;
        undo_row(tx, ctx, 1, Some(t.record), Some(colname.as_bytes()), old.as_deref(), new.as_deref(), None, None)?;
        origin(tx, ctx, OriginRow { record: t.record, target: format!("field:{}", f.field), unit: None, value: Some(f.theirs.clone()), slot: None, typ: None, colour: None, mp3_profile: None, raw: None })?;
        rep.fields += 1;
    }
    for c in t.cues.iter().filter(|c| c.action == Action::Add) {
        write_cue(tx, t, &rec_uid, c, ctx, rep)?;
    }
    if let Some(g) = t.grid.as_ref().filter(|g| g.action == Action::Add) {
        write_grid(tx, col, t, g, ctx, rep)?;
    }
    Ok(())
}

fn cue_uid(rec_uid: &[u8], c: &CueDiff) -> [u8; 16] {
    let mut h = blake3::Hasher::new();
    h.update(b"rekordbox-xml\0cue\0");
    h.update(rec_uid);
    h.update(c.kind.as_bytes());
    match c.slot {
        Some(s) => h.update(format!("\0slot{s}").as_bytes()),
        // a cue without a slot is told apart by where it is
        None => h.update(format!("\0pos{:?}", c.theirs_frames.unwrap_or(-1)).as_bytes()),
    };
    let mut u = [0u8; 16];
    u.copy_from_slice(&h.finalize().as_bytes()[..16]);
    u
}

fn trim_name(s: &str) -> String {
    let mut n = s.to_string();
    while n.len() > 255 {
        n.pop();
    }
    n
}

fn write_cue(tx: &Transaction, t: &TrackDiff, rec_uid: &[u8], c: &CueDiff, ctx: &Ctx, rep: &mut ApplyReport) -> Result<(), ApplyError> {
    let uid = cue_uid(rec_uid, c);
    let bank: Option<&str> = match c.kind {
        "hot" => Some("hot"),
        "cue" => Some("memory"),
        "loop" => Some(if c.slot.is_some() { "hot" } else { "loop" }),
        _ => None,
    };
    let colour = c.rgb.map(|(r, g, b)| ((r as i64) << 16) | ((g as i64) << 8) | b as i64);
    let rev = ctx.rev(tx)?;
    let name = trim_name(&c.name);
    let extra = if c.mp3_unverified { "{\"mp3_unverified\":true}" } else { "{}" };
    let n = tx
        .execute(
            "INSERT OR IGNORE INTO cue(uid, record, kind, bank, slot, pos_frames, end_frames, name, colour_rgb, created_by, pending, extra, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'import:rekordbox', ?10, ?11, ?12, ?13)",
            params![&uid[..], t.record, c.kind, bank, c.slot, c.theirs_frames, c.theirs_end_frames, name, colour, c.theirs_frames.is_none() as i64, extra, ctx.now, rev],
        )
        .map_err(st)?;
    if n == 0 {
        rep.warnings.push(format!("track {}: a {} cue with this id already exists; left as is", t.track_id, c.kind));
        return Ok(());
    }
    let hex = cs::hex(&uid);
    // C: new = pos_frames, extra = "end<TAB>name" (both escaped); undo checks these and the row's rev
    let extra_txt = format!("{}\t{}", c.theirs_end_frames.map(|x| x.to_string()).unwrap_or_else(|| "\\N".into()), esc(&name));
    undo_row(tx, ctx, 2, Some(t.record), Some(&uid[..]), None, c.theirs_frames.map(|x| x.to_string()).as_deref(), Some(&extra_txt), Some(rev))?;
    origin(
        tx,
        ctx,
        OriginRow {
            record: t.record,
            target: format!("cue:{hex}"),
            unit: Some("seconds"),
            value: Some(format!("{:.3}", c.theirs_seconds)),
            slot: c.slot,
            typ: Some(c.kind),
            colour: c.rgb.map(|(r, g, b)| format!("{r},{g},{b}")),
            mp3_profile: c.mp3_unverified.then_some("unverified"),
            raw: None,
        },
    )?;
    rep.cues += 1;
    Ok(())
}

fn write_grid(tx: &Transaction, col: &Collection, t: &TrackDiff, g: &GridDiff, ctx: &Ctx, rep: &mut ApplyReport) -> Result<(), ApplyError> {
    // the raw tempo list, as read, kept as a blob (raw_import): untouched source data
    let tr = &col.tracks[t.track];
    let mut raw = String::new();
    for p in &tr.tempo {
        raw.push_str(&format!("{}\t{}\t{}\t{}\n", p.start_s, p.bpm, p.metro, p.beat));
    }
    let rev = ctx.rev(tx)?;
    let raw_hash = cs::put_blob_content(tx, "raw_import", raw.as_bytes(), true, rev, ctx.now).map_err(ApplyError::Storage)?;
    let first = g.anchors[0];
    let (kind, count, anchors_hash): (&str, i64, Option<Vec<u8>>) = if g.anchors.len() > 1 {
        let a: Vec<anchors::Anchor> = g.anchors.iter().map(|(f, b)| anchors::Anchor { frame: *f, bpm: *b }).collect();
        let bytes = anchors::encode(&a).map_err(|e| ApplyError::Storage(format!("anchors: {e:?}")))?;
        let h = cs::put_blob_content(tx, "grid_anchors", &bytes, true, rev, ctx.now).map_err(ApplyError::Storage)?;
        ("variable", g.anchors.len() as i64, Some(h.to_vec()))
    } else {
        ("constant", 0, None)
    };
    let n = tx
        .execute(
            "INSERT OR IGNORE INTO grid(record, kind, bpm, anchor_count, anchors, first_frame, source, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'import:rekordbox', ?7, ?8)",
            params![t.record, kind, first.1, count, anchors_hash, first.0, ctx.now, rev],
        )
        .map_err(st)?;
    if n == 0 {
        rep.warnings.push(format!("track {}: a grid already exists; left as is", t.track_id));
        return Ok(());
    }
    undo_row(tx, ctx, 3, Some(t.record), None, None, None, Some(&format!("{kind}\t{}\t{}\t{count}", first.1, first.0)), Some(rev))?;
    origin(tx, ctx, OriginRow { record: t.record, target: "grid".to_string(), unit: Some("seconds"), value: Some(format!("{} tempo point(s)", g.tempo_points)), slot: None, typ: Some(kind), colour: None, mp3_profile: None, raw: Some(raw_hash) })?;
    rep.grids += 1;
    Ok(())
}

fn lookup_playlist(tx: &Transaction, uid: &[u8; 16]) -> Result<Option<i64>, ApplyError> {
    tx.query_row("SELECT id FROM playlist WHERE uid = ?1", [&uid[..]], |r| r.get(0)).optional().map_err(st)
}

/// Create the playlist if it is not there and add `items` (a slice of `p.items`) to it.
fn apply_playlist(tx: &Transaction, p: &PlaylistDiff, items: &[i64], ctx: &Ctx, rep: &mut ApplyReport) -> Result<(), ApplyError> {
    let id = match lookup_playlist(tx, &p.uid)? {
        Some(id) => id,
        None => {
            let parent = if p.path.len() > 1 { lookup_playlist(tx, &crate::diff::playlist_uid(SOURCE, &p.path[..p.path.len() - 1]))? } else { None };
            let order: i64 = tx
                .query_row("SELECT COALESCE(MAX(sort_order), 0) + 1024 FROM playlist WHERE parent IS ?1", [parent], |r| r.get(0))
                .map_err(st)?;
            let rev = ctx.rev(tx)?;
            let name = p.path.last().cloned().unwrap_or_default();
            tx.execute(
                "INSERT INTO playlist(uid, parent, name, kind, sort_order, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![&p.uid[..], parent, name, if p.folder { "folder" } else { "list" }, order, ctx.now, rev],
            )
            .map_err(st)?;
            undo_row(tx, ctx, 4, None, Some(&p.uid[..]), None, None, None, Some(rev))?;
            rep.playlists += 1;
            tx.last_insert_rowid()
        }
    };
    let mut pos: i64 = tx.query_row("SELECT COALESCE(MAX(position), 0) FROM playlist_item WHERE playlist = ?1", [id], |r| r.get(0)).map_err(st)?;
    for rec in items {
        pos += 1024;
        let rev = ctx.rev(tx)?;
        tx.execute("INSERT INTO playlist_item(playlist, position, record, added_at, rev) VALUES (?1, ?2, ?3, ?4, ?5)", params![id, pos, rec, ctx.now, rev]).map_err(st)?;
        // I: new = the playlist's uid (hex), extra = the position; written_rev = the item's rev
        undo_row(tx, ctx, 5, Some(*rec), None, None, Some(&cs::hex(&p.uid)), Some(&pos.to_string()), Some(rev))?;
        origin(tx, ctx, OriginRow { record: *rec, target: format!("playlist_item:{id}"), unit: None, value: Some(p.path.join(" / ")), slot: None, typ: None, colour: None, mp3_profile: None, raw: None })?;
        rep.items += 1;
    }
    Ok(())
}

/// Slow-batch warning threshold of the service's own log (a batch above this is listed in the report).
pub const SLOW_BATCH_MS: f64 = 25.0;

/// A progress callback (a newtype so `ApplyOptions` stays `Debug`).
#[derive(Clone)]
pub struct BatchHook(pub Arc<dyn Fn(usize) + Send + Sync>);

impl std::fmt::Debug for BatchHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BatchHook")
    }
}

/// Apply a diff through the library service (sub-slice 3): the writes run on the service's owner thread as
/// `run_write` hook batches with `Role::Background` (so a gig request is served between batches), each
/// batch is one transaction whole or absent, with its undo rows in that same transaction. Refused when
/// `opts.refuse_reason` is set or the service is in performance mode (checked before every batch too).
/// A batch is one call of the closure: run row, then at most `BATCH_TRACKS` tracks, then one playlist each,
/// then the finishing batch. A refusal or failure part-way leaves the finished batches in place and the
/// run unfinished (re-running completes it: every write is "only if still absent/empty").
pub fn apply_via_service(h: &LibraryHandle, col: Arc<Collection>, d: Arc<ImportDiff>, opts: &ApplyOptions) -> Result<ApplyReport, ApplyError> {
    if let Some(r) = &opts.refuse_reason {
        return Err(ApplyError::Refused(r.clone()));
    }
    let mut first = ApplyReport { conflicts: conflicts(&d), warnings: d.warnings.clone(), ..Default::default() };
    // an interrupted run of an earlier import (killed, or refused part-way): resume it, or refuse
    let unfinished = unfinished_run(h)?;
    let resume_run: Option<(i64, i64)> = match (&unfinished, opts.resume) {
        (Some(u), false) => return Err(ApplyError::UnfinishedRun { run: u.id, backup: u.backup.clone() }),
        (Some(u), true) => {
            if let Some(why) = u.inconsistent.clone() {
                return Err(ApplyError::NeedsRestore { run: u.id, backup: u.backup.clone(), why });
            }
            Some((u.id, u.max_seq))
        }
        (None, _) => None,
    };
    if writes(&d) == 0 && resume_run.is_none() {
        first.nothing_to_do = true;
        return Ok(first);
    }
    let status = h.status().map_err(|r| ApplyError::Storage(r.plain))?;
    if status.performance_mode {
        return Err(ApplyError::Refused("performance mode is on".into()));
    }
    if status.rev != d.library_rev {
        return Err(ApplyError::Stale { diff_rev: d.library_rev, library_rev: status.rev });
    }
    // a resumed run keeps its one backup (taken before its first write): no second backup
    let backup_id = match &unfinished {
        Some(u) => u.backup.clone().unwrap_or_default(),
        None => {
            let dir = opts.backup_dir.clone().ok_or_else(|| ApplyError::BackupFailed("no backup folder given".into()))?;
            h.backup(&dir).map_err(|r| ApplyError::BackupFailed(r.plain))?.display().to_string()
        }
    };
    first.backup = Some(backup_id.clone());

    let rep = Arc::new(Mutex::new(first));
    let err: Arc<Mutex<Option<ApplyError>>> = Arc::new(Mutex::new(None));
    // playlist batches: (playlist, from, to) over its items, at most SERVICE_BATCH_ITEMS items each; a new
    // empty playlist is one batch of its own (a 3000-item list in one transaction held the owner thread ~250 ms)
    let mut playlists: Vec<(usize, usize, usize)> = Vec::new();
    for (i, p) in d.playlists.iter().enumerate() {
        if p.exists && p.items.is_empty() {
            continue;
        }
        if p.items.is_empty() {
            playlists.push((i, 0, 0));
        }
        let mut from = 0;
        while from < p.items.len() {
            let to = (from + SERVICE_BATCH_ITEMS).min(p.items.len());
            playlists.push((i, from, to));
            from = to;
        }
    }
    let n_chunks = d.tracks.len().div_ceil(SERVICE_BATCH_TRACKS);
    let source_path = opts.source_path.clone();
    let hook = opts.on_batch.clone();
    let version = col.product_version.clone();
    let mut staged = Staged::take(col, d);
    let (h2, rep2, err2) = (h.clone(), rep.clone(), err.clone());
    let backup_id2 = backup_id.clone();
    let mut step = 0usize;
    let mut ctx: Option<Ctx> = None;
    let mut run_id = 0i64;
    let result = h.run_write(Role::Background, move |b| {
        if let Some(hk) = &hook {
            (hk.0)(step); // `step` batches are committed by now
        }
        let t0 = std::time::Instant::now();
        // performance mode may switch on between batches: refuse the rest, keep what is whole
        if h2.status().map(|s| s.performance_mode).unwrap_or(false) {
            *err2.lock().unwrap() = Some(ApplyError::Refused("performance mode is on".into()));
            return Err(Refused { code: ErrorCode::PerformanceMode, plain: "Performance mode: the library is read-only.".into() });
        }
        let fail = |e: ApplyError| -> Refused {
            let plain = format!("{e:?}");
            *err2.lock().unwrap() = Some(e);
            Refused { code: ErrorCode::Storage(plain.clone()), plain }
        };
        if let Some(c) = &ctx {
            c.batch_rev.set(0); // one rev per batch
        }
        let tx = b.tx();
        let total = 1 + n_chunks + playlists.len() + 1;
        if step == 0 && resume_run.is_some() {
            // resuming: the run row, its backup and its undo rows are already there; continue its numbering
            let (rid, max_seq) = resume_run.unwrap();
            run_id = rid;
            ctx = Some(Ctx { run: rid, version: version.clone(), now: cs::now_ms(), seq: std::cell::Cell::new(max_seq), batch_rev: std::cell::Cell::new(0) });
        } else if step == 0 {
            let rev = b.next_rev()?;
            let now = cs::now_ms();
            tx.execute(
                "INSERT INTO import_run(uid, source_app, source_version, source_path, started, backup_id, rev, undo_state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'available')",
                params![&cs::new_uid()[..], SOURCE, version, source_path, now, backup_id2, rev],
            )
            .map_err(|e| fail(st(e)))?;
            run_id = tx.last_insert_rowid();
            ctx = Some(Ctx { run: run_id, version: version.clone(), now, seq: std::cell::Cell::new(0), batch_rev: std::cell::Cell::new(0) });
        } else if step <= n_chunks {
            let c = ctx.as_ref().unwrap();
            // the batch's tracks: taken (so freed once written) when the caller handed over the only reference
            let chunk: Vec<TrackDiff> = match &staged.d_shared {
                Some(d) => d.tracks.chunks(SERVICE_BATCH_TRACKS).nth(step - 1).unwrap().to_vec(),
                None => staged.chunks.pop_front().unwrap_or_default(),
            };
            {
                let colr: &Collection = staged.col.as_ref().or(staged.col_shared.as_deref()).unwrap();
                let mut r = rep2.lock().unwrap();
                for t in &chunk {
                    apply_track(tx, colr, t, c, &mut r).map_err(fail)?;
                }
            }
            if let Some(cc) = staged.col.as_mut() {
                for t in &chunk {
                    cc.tracks[t.track] = Track::default(); // this track's staged export is no longer needed
                }
            }
        } else if step < total - 1 {
            let c = ctx.as_ref().unwrap();
            let (pi, from, to) = playlists[step - 1 - n_chunks];
            let p = &staged.playlists[pi];
            let mut r = rep2.lock().unwrap();
            apply_playlist(tx, p, &p.items[from..to], c, &mut r).map_err(fail)?;
        } else {
            let rev = b.next_rev()?;
            let r = rep2.lock().unwrap();
            let counts = format!("fields {} cues {} grids {} playlists {} items {}", r.fields, r.cues, r.grids, r.playlists, r.items);
            tx.execute("UPDATE import_run SET finished = ?1, counts = ?2, rev = ?3 WHERE id = ?4", params![cs::now_ms(), counts, rev, run_id]).map_err(|e| fail(st(e)))?;
            cs::expire_old_undo(tx, cs::UNDO_RUNS_KEPT).map_err(|e| fail(st(e)))?;
        }
        step += 1;
        rep2.lock().unwrap().batch_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        Ok(if step >= total { Progress::Done } else { Progress::More })
    });
    let mut rep = Arc::try_unwrap(rep).map(|m| m.into_inner().unwrap()).unwrap_or_else(|a| std::mem::take(&mut *a.lock().unwrap()));
    match result {
        Ok(_) => {
            let slow = rep.batch_ms.iter().filter(|m| **m > SLOW_BATCH_MS).count();
            if slow > 0 {
                rep.warnings.push(format!("{slow} batch(es) took more than {SLOW_BATCH_MS} ms (slowest {:.1} ms)", rep.batch_ms.iter().cloned().fold(0.0, f64::max)));
            }
            rep.import_run = Some(match resume_run {
                Some((id, _)) => id,
                None => import_run_id(h, &backup_id)?,
            });
            Ok(rep)
        }
        Err(r) => Err(err.lock().unwrap().take().unwrap_or_else(|| match r.code {
            ErrorCode::PerformanceMode => ApplyError::Refused(r.plain),
            ErrorCode::Closed => ApplyError::Storage("the library service is closed".into()),
            _ => ApplyError::Storage(r.plain),
        })),
    }
}

/// The staged export and diff of an `apply_via_service` call. When the caller passed the only reference, they are
/// owned here and each batch's tracks are freed as the batch is written (100k tracks: ~150 MB that would
/// otherwise stay until the end); when they are shared (the caller kept a clone) they are read in place.
struct Staged {
    col: Option<Collection>,
    col_shared: Option<Arc<Collection>>,
    chunks: VecDeque<Vec<TrackDiff>>,
    d_shared: Option<Arc<ImportDiff>>,
    playlists: Vec<PlaylistDiff>,
}

impl Staged {
    fn take(col: Arc<Collection>, d: Arc<ImportDiff>) -> Staged {
        let (col, col_shared) = match Arc::try_unwrap(col) {
            Ok(c) => (Some(c), None),
            Err(a) => (None, Some(a)),
        };
        match Arc::try_unwrap(d) {
            Ok(mut dd) => {
                let tracks = std::mem::take(&mut dd.tracks);
                let playlists = std::mem::take(&mut dd.playlists);
                let mut chunks = VecDeque::new();
                let mut it = tracks.into_iter();
                loop {
                    let c: Vec<TrackDiff> = it.by_ref().take(SERVICE_BATCH_TRACKS).collect();
                    if c.is_empty() {
                        break;
                    }
                    chunks.push_back(c);
                }
                Staged { col, col_shared, chunks, d_shared: None, playlists }
            }
            Err(a) => {
                let playlists = a.playlists.clone();
                Staged { col, col_shared, chunks: VecDeque::new(), d_shared: Some(a), playlists }
            }
        }
    }
}

/// An import run of this source that never finished (its undo is still 'available').
struct Unfinished {
    id: i64,
    backup: Option<String>,
    max_seq: i64,
    /// Some(why) when its undo rows no longer match what it wrote (rows lost): only the backup can undo it
    inconsistent: Option<String>,
}

fn unfinished_run(h: &LibraryHandle) -> Result<Option<Unfinished>, ApplyError> {
    let db = h.status().map_err(|r| ApplyError::Storage(r.plain))?.library_path;
    let c = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(st)?;
    let run: Option<(i64, Option<String>)> = c
        .query_row("SELECT id, backup_id FROM import_run WHERE source_app = ?1 AND finished IS NULL AND undo_state = 'available' ORDER BY id DESC LIMIT 1", [SOURCE], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(st)?;
    let Some((id, backup)) = run else { return Ok(None) };
    let q = |sql: &str| -> Result<i64, ApplyError> { c.query_row(sql, [id], |r| r.get(0)).map_err(st) };
    let rows = q("SELECT count(*) FROM import_undo_row WHERE run = ?1")?;
    let max_seq = q("SELECT COALESCE(max(seq), 0) FROM import_undo_row WHERE run = ?1")?;
    let playlists = q("SELECT count(*) FROM import_undo_row WHERE run = ?1 AND op = 4")?;
    let origin = q("SELECT count(*) FROM origin WHERE import_run = ?1")?;
    let inconsistent = if max_seq != rows {
        Some(format!("its undo rows have gaps ({rows} rows, last number {max_seq})"))
    } else if rows - playlists != origin {
        Some(format!("its undo rows ({rows}, {playlists} of them playlists) do not match its {origin} origin rows"))
    } else {
        None
    };
    Ok(Some(Unfinished { id, backup, max_seq, inconsistent }))
}

/// The id of the run just written (found by its backup id, which is unique per run).
fn import_run_id(h: &LibraryHandle, backup_id: &str) -> Result<i64, ApplyError> {
    let db = h.status().map_err(|r| ApplyError::Storage(r.plain))?.library_path;
    let c = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(st)?;
    c.query_row("SELECT id FROM import_run WHERE backup_id = ?1 ORDER BY id DESC LIMIT 1", [backup_id], |r| r.get(0)).map_err(st)
}
