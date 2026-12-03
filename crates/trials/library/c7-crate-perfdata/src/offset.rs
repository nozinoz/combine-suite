//! The cue offset tool's core (V2-082, crate-record.md 3.5 rule 2): shift a song's cues and
//! grid together, with a preview first, by steps of plus or minus 1 or 10 ms; and apply one
//! offset to every song of an import. Undo is the opposite shift: because `edited_since` is
//! derived, a song shifted and shifted back is unedited again and exports its kept text.

use crate::blobs::Blobs;
use crate::store;
use rusqlite::{params, Connection};

type R<T> = Result<T, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// `cue <kind> <slot>`, `cue end ...` or `grid`.
    pub what: String,
    pub old: i64,
    pub new: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub record: i64,
    pub delta_frames: i64,
    pub delta_ms: f64,
    pub changes: Vec<Change>,
    /// Pending cues (file missing) are not moved; they are counted here.
    pub skipped_pending: usize,
}

/// A step in ms as frames at the song's rate (the screen offers +-1 and +-10 ms).
pub fn step_frames(sr: u32, ms: f64) -> i64 {
    (ms * sr as f64 / 1000.0).round() as i64
}

fn sr_of(c: &Connection, record: i64) -> R<u32> {
    let v: Option<i64> = c.query_row("SELECT sample_rate FROM record WHERE id = ?1", [record], |r| r.get(0)).map_err(|e| e.to_string())?;
    v.map(|x| x as u32).ok_or_else(|| "the song's rate is unknown (file missing)".into())
}

/// What a shift of `delta` frames would change. Writes nothing.
pub fn preview(c: &Connection, blobs: &Blobs, record: i64, delta: i64) -> R<Preview> {
    let sr = sr_of(c, record)?;
    let mut changes = Vec::new();
    let mut skipped = 0;
    for q in store::cues(c, record)? {
        let Some(p) = q.pos_frames else {
            skipped += 1;
            continue;
        };
        let label = format!("cue {} {}", q.kind, q.slot.map_or("-".into(), |s| s.to_string()));
        changes.push(Change { what: label.clone(), old: p, new: p + delta });
        if let Some(en) = q.end_frames {
            changes.push(Change { what: format!("{label} end"), old: en, new: en + delta });
        }
    }
    if let Some((g, _)) = store::grid(c, blobs, record)? {
        changes.push(Change { what: "grid".into(), old: g.anchors[0].frame, new: g.anchors[0].frame + delta });
    }
    Ok(Preview { record, delta_frames: delta, delta_ms: delta as f64 * 1000.0 / sr as f64, changes, skipped_pending: skipped })
}

fn shift(c: &Connection, blobs: &Blobs, record: i64, delta: i64) -> R<()> {
    let rev = crate_schema::next_rev(c).map_err(|e| e.to_string())?;
    c.execute(
        "UPDATE cue SET pos_frames = pos_frames + ?2, end_frames = CASE WHEN end_frames IS NULL THEN NULL ELSE end_frames + ?2 END, modified_at = ?3, rev = ?4 WHERE record = ?1 AND pending = 0",
        params![record, delta, crate_schema::now_ms(), rev],
    )
    .map_err(|e| e.to_string())?;
    if let Some((g, _)) = store::grid(c, blobs, record)? {
        let source: String = c.query_row("SELECT source FROM grid WHERE record = ?1", [record], |r| r.get(0)).map_err(|e| e.to_string())?;
        store::set_grid(c, blobs, record, &g.shifted(delta), &source)?;
    }
    store::refresh_edited(c, record)
}

/// Shift one song's cues and grid together, in one transaction. Returns what changed.
pub fn apply(c: &Connection, blobs: &Blobs, record: i64, delta: i64) -> R<Preview> {
    let p = preview(c, blobs, record, delta)?;
    let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
    shift(&tx, blobs, record, delta)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(p)
}

/// The songs an import touched.
pub fn songs_of_import(c: &Connection, run: i64) -> R<Vec<i64>> {
    let mut st = c.prepare("SELECT DISTINCT record FROM origin WHERE import_run = ?1 ORDER BY record").map_err(|e| e.to_string())?;
    let v = st.query_map([run], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    Ok(v)
}

/// One offset in ms for every song of an import ("apply this offset to this import"), all in
/// one transaction: each song in frames at its own rate.
pub fn apply_to_import(c: &Connection, blobs: &Blobs, run: i64, ms: f64) -> R<Vec<Preview>> {
    let songs = songs_of_import(c, run)?;
    let mut out = Vec::new();
    for &s in &songs {
        if let Ok(sr) = sr_of(c, s) {
            out.push(preview(c, blobs, s, step_frames(sr, ms))?);
        }
    }
    let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
    for p in &out {
        shift(&tx, blobs, p.record, p.delta_frames)?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(out)
}
