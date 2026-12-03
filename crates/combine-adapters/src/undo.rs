//! Per-run undo (write path). The apply step writes one `import_undo_row` per change (schema 2), in the
//! same transaction as the change itself (see `merge.rs`):
//!
//! ```text
//! op 1 F  record, key = column name, old, new                      a record field filled
//! op 2 C  record, key = cue uid (16 bytes), new = pos_frames,
//!         extra = "end<TAB>name" (escaped), written_rev = cue.rev   a cue added
//! op 3 G  record, extra = "kind<TAB>bpm<TAB>first_frame<TAB>count", written_rev = grid.rev   a grid added
//! op 4 P  key = playlist uid, written_rev = playlist.rev           a playlist created
//! op 5 I  record, new = playlist uid (hex), extra = position, written_rev = item rev   an item added
//! ```
//!
//! Undo goes through the rows newest first. A change is reverted only while the library still holds
//! what the import wrote; anything the user changed since is left alone and listed. Undo is
//! idempotent: a second undo changes nothing (`undo_state` is 'used' and the rows are gone).

use crate::merge::{column, current_text, typed};
use crate_schema as cs;
use rusqlite::{params, Connection, OptionalExtension};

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

#[derive(Debug, Default)]
pub struct UndoReport {
    pub restored: usize,
    /// Changes left alone because the library no longer holds what the import wrote.
    pub skipped: Vec<String>,
    pub already_undone: bool,
}

fn uid_from_hex(h: &str) -> Option<Vec<u8>> {
    if h.len() % 2 != 0 {
        return None;
    }
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok()).collect()
}

type Row = (i64, Option<i64>, Option<Vec<u8>>, Option<String>, Option<String>, Option<String>, Option<i64>);

/// Revert one import run from its `import_undo_row` rows. F rows revert only if the column still holds
/// the row's `new`; C/G/P/I rows are deleted only when the values match AND the row's `rev` still equals
/// the row's `written_rev` (any later edit bumps rev). A finished undo deletes the rows and sets
/// `undo_state` = 'used'; a second undo reports `already_undone`.
pub fn undo(conn: &mut Connection, run_id: i64) -> Result<UndoReport, String> {
    let state: Option<String> = conn.query_row("SELECT undo_state FROM import_run WHERE id = ?1", [run_id], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    let state = state.ok_or_else(|| format!("no import run {run_id}"))?;
    let mut rep = UndoReport::default();
    match state.as_str() {
        "used" => {
            rep.already_undone = true;
            return Ok(rep);
        }
        "expired" => return Err("the undo data of this run was dropped (only the last runs keep it); restore its backup instead".into()),
        "available" => {}
        _ => return Err("this run has no undo data (it did not finish or predates undo); restore the backup instead".into()),
    }
    let rows: Vec<Row> = {
        let mut st = conn
            .prepare("SELECT op, record, key, CAST(old AS TEXT), CAST(new AS TEXT), CAST(extra AS TEXT), written_rev FROM import_undo_row WHERE run = ?1 ORDER BY seq DESC")
            .map_err(|e| e.to_string())?;
        let v = st
            .query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<Row>, _>>()
            .map_err(|e| e.to_string())?;
        v
    };
    let now = cs::now_ms();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let e = |x: rusqlite::Error| x.to_string();
    for (op, record, key, old, new, extra, wrev) in rows {
        let record = record.unwrap_or(0);
        match op {
            1 => {
                let colname = String::from_utf8_lossy(key.as_deref().unwrap_or(&[])).to_string();
                let Some((cn, ty)) = column(&colname) else { continue };
                let cur = current_text(&tx, cn, record).map_err(e)?;
                if cur == new && cur != old {
                    let rev = cs::next_rev(&tx).map_err(e)?;
                    let v = match &old {
                        Some(s) => typed(ty, s),
                        None => rusqlite::types::Value::Null,
                    };
                    tx.execute(&format!("UPDATE record SET {cn} = ?1, modified_at = ?2, rev = ?3 WHERE id = ?4"), params![v, now, rev, record]).map_err(e)?;
                    tx.execute("DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = ?3", params![run_id, record, format!("field:{colname}")]).map_err(e)?;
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
                    .map_err(e)?;
                if let Some((p, en, n, rev)) = row {
                    let ex = extra.unwrap_or_default();
                    let (end_t, name_t) = ex.split_once('\t').unwrap_or(("\\N", ""));
                    let same = p.map(|x| x.to_string()) == new && en.map(|x| x.to_string()).unwrap_or_else(|| "\\N".into()) == end_t && esc(&n.unwrap_or_default()) == name_t;
                    if same && Some(rev) == wrev {
                        tx.execute("DELETE FROM cue WHERE uid = ?1", [&uid[..]]).map_err(e)?;
                        tx.execute("DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = ?3", params![run_id, record, format!("cue:{}", cs::hex(&uid))]).map_err(e)?;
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
                    .map_err(e)?;
                if let Some((k, b, ff, n, rev)) = row {
                    let same = f.len() == 4 && k == f[0] && b == f[1].parse::<f64>().ok() && ff.map(|x| x.to_string()).as_deref() == Some(f[2]) && n.to_string() == f[3];
                    if same && Some(rev) == wrev {
                        tx.execute("DELETE FROM grid WHERE record = ?1", [record]).map_err(e)?;
                        tx.execute("DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = 'grid'", params![run_id, record]).map_err(e)?;
                        rep.restored += 1;
                    } else {
                        rep.skipped.push(format!("record {record} grid: changed after the import; left as it is"));
                    }
                }
            }
            5 => {
                let puid = uid_from_hex(new.as_deref().unwrap_or("")).ok_or("bad playlist id")?;
                let pos: i64 = extra.as_deref().unwrap_or("").parse().map_err(|_| "bad position")?;
                let pid: Option<i64> = tx.query_row("SELECT id FROM playlist WHERE uid = ?1", [&puid[..]], |r| r.get(0)).optional().map_err(e)?;
                if let Some(pid) = pid {
                    let cur: Option<i64> = tx
                        .query_row("SELECT rev FROM playlist_item WHERE playlist = ?1 AND record = ?2 AND position = ?3", params![pid, record, pos], |r| r.get(0))
                        .optional()
                        .map_err(e)?;
                    match cur {
                        Some(rev) if Some(rev) == wrev => {
                            tx.execute("DELETE FROM playlist_item WHERE playlist = ?1 AND record = ?2 AND position = ?3", params![pid, record, pos]).map_err(e)?;
                            tx.execute("DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = ?3", params![run_id, record, format!("playlist_item:{pid}")]).map_err(e)?;
                            rep.restored += 1;
                        }
                        Some(_) => rep.skipped.push(format!("playlist item (record {record}, position {pos}): changed after the import; left as it is")),
                        None => {}
                    }
                }
            }
            4 => {
                let uid = key.unwrap_or_default();
                let row: Option<(i64, i64)> = tx.query_row("SELECT id, rev FROM playlist WHERE uid = ?1", [&uid[..]], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(e)?;
                if let Some((pid, rev)) = row {
                    let items: i64 = tx.query_row("SELECT count(*) FROM playlist_item WHERE playlist = ?1", [pid], |r| r.get(0)).map_err(e)?;
                    let kids: i64 = tx.query_row("SELECT count(*) FROM playlist WHERE parent = ?1", [pid], |r| r.get(0)).map_err(e)?;
                    if items == 0 && kids == 0 && Some(rev) == wrev {
                        tx.execute("DELETE FROM playlist WHERE id = ?1", [pid]).map_err(e)?;
                        rep.restored += 1;
                    } else {
                        rep.skipped.push(format!("playlist {}: edited, or still holds {items} item(s) and {kids} sub-list(s) that are not from the import; kept", cs::hex(&uid)));
                    }
                }
            }
            _ => {}
        }
    }
    cs::finish_undo(&tx, run_id).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(rep)
}
