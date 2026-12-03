//! 0.0.2 item 3: ONE undo path for import runs, for the service importer and the adapters alike.
//!
//! The undo rows (`import_undo_row`, schema 2) are written in the same transaction as each change:
//! ```text
//! op 1 F  record, key = column name, old, new                      a record field filled
//! op 2 C  record, key = cue uid (16 bytes), new = pos_frames,
//!         extra = "end<TAB>name" (escaped), written_rev = cue.rev   a cue added
//! op 3 G  record, extra = "kind<TAB>bpm<TAB>first_frame<TAB>count", written_rev = grid.rev   a grid added
//! op 4 P  key = playlist uid, written_rev = playlist.rev           a playlist created
//! op 5 I  record, new = playlist uid (hex), extra = position, written_rev = item rev   an item added
//! op 6 R  record, new = song uid (hex), written_rev = record.rev   a song created
//! ```
//! The semantics of ops 1-5 are DEV4's (combine-adapters/src/undo.rs, ported verbatim, same report
//! strings); op 6 is new. `undo_import` runs them newest first through the hook: at most `BATCH`
//! undo rows per transaction, each row deleted as it is processed, so a run that is killed half way
//! simply continues on the next call (`undo_state` stays 'available' until the last batch, which
//! calls `finish_undo` in its own transaction). The `skipped` lines of batches processed before a
//! kill are lost (they live in memory); a re-run reports only the rest. A change is reverted only
//! while the library still holds what the import wrote: anything the user changed since is left
//! alone and listed. Undo is idempotent: a second call reports `already_undone`.
//!
//! Op 6 (song created by the run) deletes the song, and with it (foreign-key cascade) its cues, grid,
//! paths, origin rows, only when NOTHING of the user's is on it: `rev == written_rev` (no edit, hide,
//! remove, relink), not hidden/removed, no tags, no plays, not in a playlist the run did not make,
//! not used by a recording or clip. Otherwise the song is kept and WHY is listed. Blobs it
//! referenced (raw entry, grid anchors) are removed only if nothing else references them.

use super::api::*;
use super::*;
use rusqlite::types::Value;
use rusqlite::{Connection, Transaction};

/// The type of a record column an op 1 row can restore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColType {
    Text,
    Int,
    Real,
}

/// The record column for a diff field name (a fixed list: never pasted from data).
pub fn column(field: &str) -> Option<(&'static str, ColType)> {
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

/// A value of that type from text (a parse failure is NULL).
pub fn typed(t: ColType, s: &str) -> Value {
    match t {
        ColType::Text => Value::Text(s.to_string()),
        ColType::Int => s.parse::<i64>().map(Value::Integer).unwrap_or(Value::Null),
        ColType::Real => s.parse::<f64>().map(Value::Real).unwrap_or(Value::Null),
    }
}

/// A record column as text (`col` must come from `column()`).
pub fn current_text(c: &Connection, col: &str, record: i64) -> rusqlite::Result<Option<String>> {
    c.query_row(&format!("SELECT CAST({col} AS TEXT) FROM record WHERE id = ?1"), [record], |r| r.get(0))
}

/// Escape tab, newline, carriage return and backslash (for the packed text of `extra`).
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\t' => o.push_str("\\t"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UndoReport {
    pub restored: usize,
    /// Changes left alone, each with the reason (the library no longer holds what the import wrote).
    pub skipped: Vec<String>,
    pub already_undone: bool,
}

fn uid_from_hex(h: &str) -> Option<Vec<u8>> {
    if h.len() % 2 != 0 {
        return None;
    }
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok()).collect()
}

/// A batch takes undo rows until this many milliseconds have passed (at least one row, at most
/// `UNDO_BATCH_MAX`): a created song cascades about a dozen rows and its search entries (3 ms or
/// more), a field or cue row costs far less, so a time budget keeps the writer's hold short whatever
/// the mix, with far fewer batches than a fixed row count (measured: 50 rows gave a 149 ms gig wait
/// at p99, 10 rows gave 90 slow batches in a 5000-song undo, 5 rows gave 7).
const UNDO_BATCH_MS: u128 = 8;
const UNDO_BATCH_MAX: i64 = 50;

type URow = (i64, i64, Option<i64>, Option<Vec<u8>>, Option<String>, Option<String>, Option<String>, Option<i64>);

/// A query through the connection's prepared-statement cache: an undo runs the same ~15 statements
/// for every song, and preparing each of them every time was a large part of the cost.
fn qrow<T, P: rusqlite::Params>(tx: &Transaction, sql: &str, p: P, f: impl FnOnce(&rusqlite::Row<'_>) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
    tx.prepare_cached(sql)?.query_row(p, f)
}

fn exec<P: rusqlite::Params>(tx: &Transaction, sql: &str, p: P) -> rusqlite::Result<usize> {
    tx.prepare_cached(sql)?.execute(p)
}

fn st(e: rusqlite::Error) -> Refused {
    storage(e)
}

/// One batch of an undo: the checks (first batch only), then rows newest first until the time
/// budget is spent, each deleted as it is processed; the last batch finishes the undo. `Done` when
/// the run is finished (or was already undone).
fn undo_batch(tx: &Transaction, run: i64, first: bool, rep: &mut UndoReport) -> Result<Progress, Refused> {
    if first {
        let state: Option<String> = qrow(tx, "SELECT undo_state FROM import_run WHERE id = ?1", [run], |r| r.get(0)).optional().map_err(st)?;
        let state = state.ok_or_else(|| refused(ErrorCode::NotFound, "That import run is not in the library."))?;
        match state.as_str() {
            "used" => {
                rep.already_undone = true;
                return Ok(Progress::Done);
            }
            "expired" => return Err(refused(ErrorCode::Storage("expired".into()), "The undo data of this run was dropped (only the last runs keep it); restore its backup instead.")),
            "available" => {}
            _ => return Err(refused(ErrorCode::Storage("none".into()), "This run has no undo data (it did not finish or predates undo); restore the backup instead.")),
        }
        // a run started AFTER this one may depend on it; an older unfinished run does not
        let newer: i64 = qrow(tx, "SELECT count(*) FROM import_run WHERE finished IS NULL AND id > ?1", [run], |r| r.get(0)).map_err(st)?;
        if newer > 0 {
            return Err(refused(ErrorCode::Conflict { current_rev: 0 }, "A later import is still running; undo waits until it has finished."));
        }
    }
    // rows written to the run's songs with a rev above this are the user's, not the import's:
    // the rev the run was finished with (an unfinished run has no such mark: nothing counts as edited)
    let edit_rev: i64 = tx
        .query_row("SELECT CASE WHEN finished IS NOT NULL THEN rev ELSE 9223372036854775807 END FROM import_run WHERE id = ?1", [run], |r| r.get(0))
        .map_err(st)?;
    let rows: Vec<URow> = {
        let mut q = tx
            .prepare_cached("SELECT seq, op, record, CAST(key AS BLOB), CAST(old AS TEXT), CAST(new AS TEXT), CAST(extra AS TEXT), written_rev FROM import_undo_row WHERE run = ?1 ORDER BY seq DESC LIMIT ?2")
            .map_err(st)?;
        let v = q.query_map(params![run, UNDO_BATCH_MAX], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))).map_err(st)?.collect::<Result<_, _>>().map_err(st)?;
        v
    };
    let (now, t0) = (cs::now_ms(), Instant::now());
    let mut last: Option<i64> = None;
    for (seq, op, record, key, old, new, extra, wrev) in rows {
        step(tx, run, op, record.unwrap_or(0), key, old, new, extra, wrev, now, edit_rev, rep)?;
        last = Some(seq);
        if t0.elapsed().as_millis() >= UNDO_BATCH_MS {
            break;
        }
    }
    // the rows done are the newest `seq`s of the run: one delete for the whole batch
    if let Some(s) = last {
        exec(tx, "DELETE FROM import_undo_row WHERE run = ?1 AND seq >= ?2", params![run, s]).map_err(st)?;
    }
    let left: i64 = qrow(tx, "SELECT count(*) FROM import_undo_row WHERE run = ?1", [run], |r| r.get(0)).map_err(st)?;
    if left == 0 {
        cs::finish_undo(tx, run).map_err(st)?;
        Ok(Progress::Done)
    } else {
        Ok(Progress::More)
    }
}

/// The same undo on a plain connection (no service thread): for tests and tools that run offline,
/// after the service is closed. One transaction per batch, exactly the batches of the service.
pub fn undo_import_on(conn: &mut Connection, run: i64) -> Result<UndoReport, Refused> {
    let mut rep = UndoReport::default();
    let mut first = true;
    loop {
        let tx = conn.transaction().map_err(st)?;
        let p = undo_batch(&tx, run, first, &mut rep)?;
        tx.commit().map_err(st)?;
        first = false;
        if p == Progress::Done {
            return Ok(rep);
        }
    }
}

impl LibraryHandle {
    /// Undo an import run (see the module doc). Refused with `Conflict` while a LATER import run is
    /// unfinished (an older unfinished run does not block it: a killed import is exactly when you want
    /// undo), and with a plain message when the run's undo data is gone or never existed.
    pub fn undo_import(&self, role: Role, run: i64) -> Result<UndoReport, Refused> {
        let rep = Arc::new(Mutex::new(UndoReport::default()));
        let r2 = rep.clone();
        let mut first = true;
        self.run_write(role, move |b| {
            let mut local = UndoReport::default();
            let p = undo_batch(b.tx(), run, first, &mut local)?;
            first = false;
            let mut g = r2.lock().unwrap();
            g.restored += local.restored;
            g.skipped.extend(local.skipped);
            g.already_undone |= local.already_undone;
            Ok(p)
        })?;
        let v = rep.lock().unwrap().clone();
        Ok(v)
    }

    /// The import runs, newest first, with what can still be undone.
    pub fn list_import_runs(&self) -> Result<Vec<ImportRunView>, Refused> {
        self.read(Read::ListRuns)
    }
}

#[allow(clippy::too_many_arguments)]
fn step(tx: &Transaction, run: i64, op: i64, record: i64, key: Option<Vec<u8>>, old: Option<String>, new: Option<String>, extra: Option<String>, wrev: Option<i64>, now: i64, edit_rev: i64, rep: &mut UndoReport) -> Result<(), Refused> {
    match op {
        1 => {
            let colname = String::from_utf8_lossy(key.as_deref().unwrap_or(&[])).to_string();
            let Some((cn, ty)) = column(&colname) else { return Ok(()) };
            let cur = current_text(tx, cn, record).map_err(st)?;
            if cur == new && cur != old {
                let rev = cs::next_rev(tx).map_err(st)?;
                let v = match &old {
                    Some(s) => typed(ty, s),
                    None => Value::Null,
                };
                exec(tx, &format!("UPDATE record SET {cn} = ?1, modified_at = ?2, rev = ?3 WHERE id = ?4"), params![v, now, rev, record]).map_err(st)?;
                exec(tx, "DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = ?3", params![run, record, format!("field:{colname}")]).map_err(st)?;
                rep.restored += 1;
            } else if cur != old {
                rep.skipped.push(format!("record {record} {colname}: changed after the import (now {cur:?}, the import wrote {new:?}); left as it is"));
            }
        }
        2 => {
            let uid = key.unwrap_or_default();
            let row: Option<(Option<i64>, Option<i64>, Option<String>, i64)> = tx
                .query_row("SELECT pos_frames, end_frames, name, rev FROM cue WHERE uid = ?1", [&uid[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .optional()
                .map_err(st)?;
            if let Some((p, en, n, rev)) = row {
                let ex = extra.unwrap_or_default();
                let (end_t, name_t) = ex.split_once('\t').unwrap_or(("\\N", ""));
                let same = p.map(|x| x.to_string()) == new && en.map(|x| x.to_string()).unwrap_or_else(|| "\\N".into()) == end_t && esc(&n.unwrap_or_default()) == name_t;
                if same && Some(rev) == wrev {
                    exec(tx, "DELETE FROM cue WHERE uid = ?1", [&uid[..]]).map_err(st)?;
                    exec(tx, "DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = ?3", params![run, record, format!("cue:{}", cs::hex(&uid))]).map_err(st)?;
                    rep.restored += 1;
                } else {
                    rep.skipped.push(format!("record {record} cue {}: changed after the import; left as it is", cs::hex(&uid)));
                }
            }
        }
        3 => {
            let ex = extra.unwrap_or_default();
            let f: Vec<&str> = ex.split('\t').collect();
            let row: Option<(String, Option<f64>, Option<i64>, i64, i64)> = tx
                .query_row("SELECT kind, bpm, first_frame, anchor_count, rev FROM grid WHERE record = ?1", [record], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                .optional()
                .map_err(st)?;
            if let Some((k, b, ff, n, rev)) = row {
                let same = f.len() == 4 && k == f[0] && b == f[1].parse::<f64>().ok() && ff.map(|x| x.to_string()).as_deref() == Some(f[2]) && n.to_string() == f[3];
                if same && Some(rev) == wrev {
                    exec(tx, "DELETE FROM grid WHERE record = ?1", [record]).map_err(st)?;
                    exec(tx, "DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = 'grid'", params![run, record]).map_err(st)?;
                    rep.restored += 1;
                } else {
                    rep.skipped.push(format!("record {record} grid: changed after the import; left as it is"));
                }
            }
        }
        4 => {
            let uid = key.unwrap_or_default();
            let row: Option<(i64, i64)> = qrow(tx, "SELECT id, rev FROM playlist WHERE uid = ?1", [&uid[..]], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(st)?;
            if let Some((pid, rev)) = row {
                let items: i64 = qrow(tx, "SELECT count(*) FROM playlist_item WHERE playlist = ?1", [pid], |r| r.get(0)).map_err(st)?;
                let kids: i64 = qrow(tx, "SELECT count(*) FROM playlist WHERE parent = ?1", [pid], |r| r.get(0)).map_err(st)?;
                if items == 0 && kids == 0 && Some(rev) == wrev {
                    exec(tx, "DELETE FROM playlist WHERE id = ?1", [pid]).map_err(st)?;
                    rep.restored += 1;
                } else {
                    rep.skipped.push(format!("playlist {}: edited, or still holds {items} item(s) and {kids} sub-list(s) that are not from the import; kept", cs::hex(&uid)));
                }
            }
        }
        5 => {
            let puid = uid_from_hex(new.as_deref().unwrap_or("")).ok_or_else(|| storage("bad playlist id"))?;
            let pos: i64 = extra.as_deref().unwrap_or("").parse().map_err(|_| storage("bad position"))?;
            let pid: Option<i64> = qrow(tx, "SELECT id FROM playlist WHERE uid = ?1", [&puid[..]], |r| r.get(0)).optional().map_err(st)?;
            if let Some(pid) = pid {
                let cur: Option<i64> = qrow(tx, "SELECT rev FROM playlist_item WHERE playlist = ?1 AND record = ?2 AND position = ?3", params![pid, record, pos], |r| r.get(0)).optional().map_err(st)?;
                match cur {
                    Some(rev) if Some(rev) == wrev => {
                        exec(tx, "DELETE FROM playlist_item WHERE playlist = ?1 AND record = ?2 AND position = ?3", params![pid, record, pos]).map_err(st)?;
                        exec(tx, "DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = ?3", params![run, record, format!("playlist_item:{pid}")]).map_err(st)?;
                        rep.restored += 1;
                    }
                    Some(_) => rep.skipped.push(format!("playlist item (record {record}, position {pos}): changed after the import; left as it is")),
                    None => {}
                }
            }
        }
        6 => undo_created_record(tx, run, record, wrev, edit_rev, rep)?,
        _ => {}
    }
    Ok(())
}

/// Op 6: delete a song the run created, only when nothing of the user's is on it.
fn undo_created_record(tx: &Transaction, run: i64, record: i64, wrev: Option<i64>, edit_rev: i64, rep: &mut UndoReport) -> Result<(), Refused> {
    let row: Option<(i64, String, String)> = qrow(tx, "SELECT rev, state, title FROM record WHERE id = ?1", [record], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(st)?;
    let Some((rev, state, title)) = row else { return Ok(()) };
    let count = |sql: &str| -> Result<i64, Refused> { qrow(tx, sql, [record], |r| r.get(0)).map_err(st) };
    let mut why: Vec<&str> = Vec::new();
    match state.as_str() {
        "removed" => why.push("removed"),
        "hidden" => why.push("hidden"),
        _ => {}
    }
    if Some(rev) != wrev && why.is_empty() {
        why.push("edited");
    }
    if count("SELECT count(*) FROM record_tag WHERE record = ?1")? > 0 {
        why.push("tagged");
    }
    if count("SELECT count(*) FROM play WHERE record = ?1")? > 0 {
        why.push("played");
    }
    if count("SELECT count(*) FROM playlist_item WHERE record = ?1")? > 0 {
        why.push("in a playlist the import did not make");
    }
    if count("SELECT (SELECT count(*) FROM recording_track WHERE track = ?1) + (SELECT count(*) FROM clip WHERE source = ?1 OR rendered = ?1) + (SELECT count(*) FROM sound_info WHERE clip_of = ?1)")? > 0 {
        why.push("used in a recording or clip");
    }
    // rows of the song the user changed after the import (a cue or grid edit does not bump the record's rev)
    let by_user = |sql: &str, p: i64| -> Result<i64, Refused> { qrow(tx, sql, params![record, p], |r| r.get(0)).map_err(st) };
    if by_user("SELECT count(*) FROM cue WHERE record = ?1 AND rev > ?2", edit_rev)? > 0 {
        why.push("has cues the user changed or added");
    }
    if by_user("SELECT count(*) FROM grid WHERE record = ?1 AND rev > ?2", edit_rev)? > 0 {
        why.push("has a grid the user changed");
    }
    if by_user("SELECT count(*) FROM origin WHERE record = ?1 AND import_run IS NOT NULL AND import_run <> ?2", run)? > 0 {
        why.push("also imported by another run");
    }
    if !why.is_empty() {
        rep.skipped.push(format!("song {record} ({title}): kept, {}", why.join(", ")));
        return Ok(());
    }
    // the blobs it points at, to be removed once nothing references them
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    for sql in ["SELECT raw FROM origin WHERE record = ?1 AND raw IS NOT NULL", "SELECT anchors FROM grid WHERE record = ?1 AND anchors IS NOT NULL"] {
        let mut q = tx.prepare_cached(sql).map_err(st)?;
        let v: Vec<Vec<u8>> = q.query_map([record], |r| r.get(0)).map_err(st)?.collect::<Result<_, _>>().map_err(st)?;
        blobs.extend(v);
    }
    exec(tx, "DELETE FROM record WHERE id = ?1", [record]).map_err(st)?;
    for h in blobs {
        let used: i64 = tx
            .query_row(
                "SELECT (SELECT count(*) FROM origin WHERE raw = ?1) + (SELECT count(*) FROM grid WHERE anchors = ?1) + (SELECT count(*) FROM record WHERE fuzzy_fp = ?1) \
                 + (SELECT count(*) FROM analysis WHERE result_blob = ?1) + (SELECT count(*) FROM section_history WHERE payload_blob = ?1) + (SELECT count(*) FROM import_run WHERE report = ?1)",
                [&h[..]],
                |r| r.get(0),
            )
            .map_err(st)?;
        if used == 0 {
            exec(tx, "DELETE FROM blob WHERE hash = ?1", [&h[..]]).map_err(st)?; // blob_content goes with it (cascade)
        }
    }
    rep.restored += 1;
    Ok(())
}

pub(crate) fn list_runs(c: &Connection) -> Result<Vec<ImportRunView>, Refused> {
    let mut q = c
        .prepare(
            "SELECT r.id, r.uid, r.source_app, r.profile, r.started, r.finished, r.counts, r.undo_state, r.backup_id, (SELECT count(*) FROM import_undo_row u WHERE u.run = r.id) \
             FROM import_run r ORDER BY r.started DESC, r.id DESC",
        )
        .map_err(st)?;
    let rows = q
        .query_map([], |r| {
            Ok(ImportRunView {
                id: r.get(0)?,
                uid: r.get::<_, Vec<u8>>(1)?.as_slice().try_into().unwrap_or([0; 16]),
                source_app: r.get(2)?,
                label: r.get(3)?,
                started: r.get(4)?,
                finished: r.get(5)?,
                report_json: r.get(6)?,
                undo_state: r.get(7)?,
                backup_id: r.get(8)?,
                undo_rows: r.get(9)?,
            })
        })
        .map_err(st)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(st)
}
