//! Cues, the grid and their origins in the library (crate-record.md 3.5, 3.8).
//!
//! - Positions are cp1 frames. A value read from another app is converted on import (its unit,
//!   then the profile's MP3 offset for this file) and its text is kept exactly in an `origin`
//!   row, with a raw copy of the source in a blob.
//! - Export to the same profile writes the kept text back while the value is unedited;
//!   otherwise it converts from the cp1 value with the profile's unit, rounding and offset.
//! - `edited_since` is derived, not set: a value is edited when it no longer equals what its
//!   origin converts to. So moving a cue back (or undoing an offset) makes it unedited again.
//! - Changing the grid never moves a cue; it bumps `grid_rev`.
//! - A file whose rate is unknown (missing) keeps raw text with `pending`; `resolve_pending`
//!   converts once the file is found.

use crate::blobs::Blobs;
use crate::cp1::{self, Mp3Head};
use crate::grid::Grid;
use crate::profile::Profile;
use crate::units::{self, Unit};
use rusqlite::{params, Connection, OptionalExtension};

type R<T> = Result<T, String>;

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

// ---- the file's MP3 facts, kept on the record so nothing needs the file at export ----------

/// Write the MP3 head facts onto the record (columns of 3.3).
pub fn set_mp3_facts(c: &Connection, record: i64, h: &Mp3Head) -> R<()> {
    let lame = match (h.encoder, h.lame) {
        (Some(en), Some(l)) => Some(format!(
            "{{\"encoder\":\"{}\",\"delay\":{},\"padding\":{},\"crc_ok\":{},\"crc\":{},\"protected\":{}}}",
            String::from_utf8_lossy(&en).replace(['"', '\\'], "?"),
            l.delay,
            l.padding,
            l.crc_ok,
            h.tag_crc.map_or("null".to_string(), |v| v.to_string()),
            h.protected
        )),
        _ => None,
    };
    c.execute(
        "UPDATE record SET mp3_class = ?2, mp3_info_frame = ?3, mp3_lame = ?4, decoder_id = ?5 WHERE id = ?1",
        params![record, h.class.map(|x| x.to_string()), h.tag_frame as i64, lame, cp1::DECODER],
    )
    .map_err(e)?;
    Ok(())
}

fn json_field<'a>(j: &'a str, k: &str) -> Option<&'a str> {
    let at = j.find(&format!("\"{k}\":"))? + k.len() + 3;
    let rest = &j[at..];
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    Some(rest[..end].trim_matches('"'))
}

/// The MP3 head facts back from the record (None for anything that is not an MP3).
pub fn mp3_facts(c: &Connection, record: i64) -> R<Option<Mp3Head>> {
    let row: Option<(Option<String>, Option<i64>, Option<String>, Option<i64>)> = c
        .query_row("SELECT mp3_class, mp3_info_frame, mp3_lame, sample_rate FROM record WHERE id = ?1", [record], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()
        .map_err(e)?;
    let Some((Some(class), info, lame, sr)) = row else { return Ok(None) };
    let sr = sr.unwrap_or(44100) as u32;
    let mut h = Mp3Head { sr, frame_len: if sr >= 32000 { 1152 } else { 576 }, tag_frame: info == Some(1), encoder: None, class: class.chars().next(), lame: None, tag_crc: None, protected: false };
    if let Some(j) = lame {
        let num = |k: &str| json_field(&j, k).and_then(|v| v.parse::<u32>().ok());
        let en = json_field(&j, "encoder").unwrap_or("");
        let mut b = [b' '; 4];
        for (k, x) in en.bytes().take(4).enumerate() {
            b[k] = x;
        }
        h.encoder = Some(b);
        h.lame = Some(crate_identity::Lame {
            delay: num("delay").unwrap_or(0) as u16,
            padding: num("padding").unwrap_or(0) as u16,
            crc_ok: json_field(&j, "crc_ok") == Some("true"),
            lavc: en.starts_with("Lavc") || en.starts_with("Lavf"),
        });
        h.tag_crc = num("crc").map(|v| v as u16);
        h.protected = json_field(&j, "protected") == Some("true");
    }
    Ok(Some(h))
}

fn sample_rate(c: &Connection, record: i64) -> R<Option<u32>> {
    let v: Option<i64> = c.query_row("SELECT sample_rate FROM record WHERE id = ?1", [record], |r| r.get(0)).map_err(e)?;
    Ok(v.map(|x| x as u32))
}

// ---- import runs ----------------------------------------------------------------------------

pub fn new_import_run(c: &Connection, p: &Profile, version: &str, source_path: &str) -> R<i64> {
    let rev = crate_schema::next_rev(c).map_err(e)?;
    c.execute(
        "INSERT INTO import_run(uid, source_app, source_version, source_path, profile, started, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![&crate_schema::new_uid()[..], p.app, version, source_path, p.id, crate_schema::now_ms(), rev],
    )
    .map_err(e)?;
    Ok(c.last_insert_rowid())
}

// ---- cues -----------------------------------------------------------------------------------

/// A cue as another app stores it: numbers as text, exactly as read.
pub struct CueIn<'a> {
    pub kind: &'a str,
    pub bank: Option<&'a str>,
    /// The app's own slot number (counted from the profile's slot base); None for a memory cue.
    pub source_slot: Option<i64>,
    pub start: &'a str,
    pub end: Option<&'a str>,
    pub name: &'a str,
    pub source_type: Option<&'a str>,
    /// The source's own bytes for this cue (an NML element, a tag entry), kept as a blob.
    pub raw: &'a [u8],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub uid: Vec<u8>,
    pub record: i64,
    pub kind: String,
    pub slot: Option<i64>,
    pub pos_frames: Option<i64>,
    pub end_frames: Option<i64>,
    pub name: String,
    pub pending: bool,
}

struct Origin {
    id: i64,
    unit: Unit,
    value: String,
    profile: String,
    raw: Option<Vec<u8>>,
    edited: bool,
}

fn origin(c: &Connection, record: i64, target: &str) -> R<Option<Origin>> {
    c.query_row(
        "SELECT id, source_unit, source_value, mp3_profile, raw, edited_since FROM origin WHERE record = ?1 AND target = ?2 ORDER BY id DESC LIMIT 1",
        params![record, target],
        |r| {
            Ok(Origin {
                id: r.get(0)?,
                unit: Unit::parse(&r.get::<_, String>(1)?).unwrap_or(Unit::Ms),
                value: r.get(2)?,
                profile: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                raw: r.get(4)?,
                edited: r.get::<_, i64>(5)? != 0,
            })
        },
    )
    .optional()
    .map_err(e)
}

#[allow(clippy::too_many_arguments)]
fn put_origin(c: &Connection, record: i64, target: &str, run: i64, p: &Profile, value: &str, slot: Option<i64>, source_type: Option<&str>, head: Option<&Mp3Head>, offset: i64, raw: Option<&[u8; 32]>) -> R<()> {
    let rev = crate_schema::next_rev(c).map_err(e)?;
    let version: Option<String> = c.query_row("SELECT source_version FROM import_run WHERE id = ?1", [run], |r| r.get(0)).map_err(e)?;
    c.execute(
        "INSERT INTO origin(record, target, import_run, source_app, source_version, source_unit, source_value, source_rounding, source_slot, slot_base, source_type, mp3_class, mp3_profile, mp3_offset_frames, decoder, raw, edited_since, modified_at, rev)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, 0, ?17, ?18)",
        params![
            record,
            target,
            run,
            p.app,
            version,
            p.unit.key(),
            value,
            p.rounding.key(),
            slot,
            p.slot_base,
            source_type,
            head.and_then(|h| h.class).map(|x| x.to_string()),
            p.id,
            offset,
            cp1::DECODER,
            raw.map(|h| h.to_vec()),
            crate_schema::now_ms(),
            rev
        ],
    )
    .map_err(e)?;
    Ok(())
}

/// Import one cue. Returns its uid.
pub fn import_cue(c: &Connection, blobs: &Blobs, run: i64, record: i64, p: &Profile, cue: &CueIn) -> R<Vec<u8>> {
    let sr = sample_rate(c, record)?;
    let head = mp3_facts(c, record)?;
    let offset = p.offset(head.as_ref());
    let conv = |t: &str| -> R<i64> { Ok(units::to_frames(p.unit, t, sr.unwrap(), None)? - offset) };
    let (pos, end, pending) = match sr {
        Some(_) => (Some(conv(cue.start)?), cue.end.map(conv).transpose()?, false),
        None => (None, None, true),
    };
    let uid = crate_schema::new_uid().to_vec();
    let rev = crate_schema::next_rev(c).map_err(e)?;
    let slot = cue.source_slot.map(|s| s - p.slot_base);
    c.execute(
        "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, end_frames, name, created_by, pending, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![&uid, record, cue.kind, cue.bank, slot, pos, end, cue.name, format!("import:{}", p.app), pending as i64, crate_schema::now_ms(), rev],
    )
    .map_err(e)?;
    let raw = blobs.put(c, "raw_import", cue.raw)?;
    let t = format!("cue:{}", crate_schema::hex(&uid));
    put_origin(c, record, &t, run, p, cue.start, cue.source_slot, cue.source_type, head.as_ref(), offset, Some(&raw))?;
    if let Some(en) = cue.end {
        put_origin(c, record, &format!("cue_end:{}", crate_schema::hex(&uid)), run, p, en, cue.source_slot, cue.source_type, head.as_ref(), offset, None)?;
    }
    Ok(uid)
}

pub fn cues(c: &Connection, record: i64) -> R<Vec<Cue>> {
    let mut st = c
        .prepare("SELECT uid, record, kind, slot, pos_frames, end_frames, name, pending FROM cue WHERE record = ?1 ORDER BY kind, slot, pos_frames, id")
        .map_err(e)?;
    let v = st
        .query_map([record], |r| {
            Ok(Cue {
                uid: r.get(0)?,
                record: r.get(1)?,
                kind: r.get(2)?,
                slot: r.get(3)?,
                pos_frames: r.get(4)?,
                end_frames: r.get(5)?,
                name: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                pending: r.get::<_, i64>(7)? != 0,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(v)
}

/// The user moves a cue (or a tool does): cp1 frames.
pub fn move_cue(c: &Connection, uid: &[u8], pos: i64, end: Option<i64>) -> R<()> {
    let rev = crate_schema::next_rev(c).map_err(e)?;
    let record: i64 = c.query_row("SELECT record FROM cue WHERE uid = ?1", [uid], |r| r.get(0)).map_err(e)?;
    c.execute("UPDATE cue SET pos_frames = ?2, end_frames = ?3, modified_at = ?4, rev = ?5 WHERE uid = ?1", params![uid, pos, end, crate_schema::now_ms(), rev]).map_err(e)?;
    refresh_edited(c, record)
}

/// A value converted for export.
#[derive(Debug, PartialEq)]
pub struct Exported {
    pub start: String,
    pub end: Option<String>,
    /// In the destination's own numbering.
    pub slot: Option<i64>,
    /// The kept text was written back (same profile, unedited).
    pub from_origin: bool,
    /// The source's raw bytes, when `from_origin`.
    pub raw: Option<Vec<u8>>,
}

/// A cue as the destination profile wants it.
pub fn export_cue(c: &Connection, blobs: &Blobs, uid: &[u8], p: &Profile) -> R<Exported> {
    let (record, slot, pos, end, pending): (i64, Option<i64>, Option<i64>, Option<i64>, i64) = c
        .query_row("SELECT record, slot, pos_frames, end_frames, pending FROM cue WHERE uid = ?1", [uid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .map_err(e)?;
    let x = crate_schema::hex(uid);
    let o = origin(c, record, &format!("cue:{x}"))?;
    let oe = origin(c, record, &format!("cue_end:{x}"))?;
    let slot = slot.map(|s| s + p.slot_base);
    if let Some(o) = o.as_ref().filter(|o| o.profile == p.id && (!o.edited || pending != 0)) {
        let raw = o.raw.as_ref().map(|h| blobs.get(h)).transpose()?;
        return Ok(Exported { start: o.value.clone(), end: oe.map(|v| v.value), slot, from_origin: true, raw });
    }
    if pending != 0 {
        return Err("the cue is pending (file missing) and its origin is another app's".into());
    }
    let sr = sample_rate(c, record)?.ok_or("no sample rate")?;
    let head = mp3_facts(c, record)?;
    let off = p.offset(head.as_ref());
    let grid = grid(c, blobs, record)?.map(|g| g.0);
    let f = |v: i64| units::from_frames(p.unit, p.rounding, v + off, sr, grid.as_ref());
    Ok(Exported { start: f(pos.unwrap())?, end: end.map(f).transpose()?, slot, from_origin: false, raw: None })
}

/// Recompute `edited_since` for every origin of a record.
pub fn refresh_edited(c: &Connection, record: i64) -> R<()> {
    let Some(sr) = sample_rate(c, record)? else { return Ok(()) };
    let mut st = c.prepare("SELECT id, target FROM origin WHERE record = ?1").map_err(e)?;
    let rows: Vec<(i64, String)> = st.query_map([record], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (id, target) in rows {
        let o = c
            .query_row("SELECT source_unit, source_value, mp3_offset_frames FROM origin WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))
            .map_err(e)?;
        let unit = Unit::parse(&o.0).unwrap_or(Unit::Ms);
        let now: Option<i64> = if let Some(u) = target.strip_prefix("cue:") {
            c.query_row("SELECT pos_frames FROM cue WHERE lower(hex(uid)) = ?1", [u], |r| r.get(0)).optional().map_err(e)?.flatten()
        } else if let Some(u) = target.strip_prefix("cue_end:") {
            c.query_row("SELECT end_frames FROM cue WHERE lower(hex(uid)) = ?1", [u], |r| r.get(0)).optional().map_err(e)?.flatten()
        } else if target == "grid" {
            c.query_row("SELECT first_frame FROM grid WHERE record = ?1", [record], |r| r.get(0)).optional().map_err(e)?.flatten()
        } else {
            continue;
        };
        let value = if target == "grid" { o.1.split('@').next().unwrap_or("").to_string() } else { o.1.clone() };
        let want = units::to_frames(unit, &value, sr, None)? - o.2.unwrap_or(0);
        let mut edited = now != Some(want);
        if target == "grid" && !edited {
            // the tempo is part of the grid's value too
            let bpm_src: Option<f64> = o.1.split('@').nth(1).and_then(|v| v.parse().ok());
            let bpm_now: Option<f64> = c.query_row("SELECT bpm FROM grid WHERE record = ?1", [record], |r| r.get(0)).map_err(e)?;
            edited = match (bpm_src, bpm_now) {
                (Some(a), Some(b)) => (a - b).abs() > 1e-9,
                _ => false,
            };
        }
        c.execute("UPDATE origin SET edited_since = ?2 WHERE id = ?1 AND edited_since != ?2", params![id, edited as i64]).map_err(e)?;
    }
    Ok(())
}

/// The file has been found: convert pending cues from their origins.
pub fn resolve_pending(c: &Connection, record: i64, sr: u32, head: Option<&Mp3Head>, profiles: &std::collections::BTreeMap<String, Profile>) -> R<usize> {
    c.execute("UPDATE record SET sample_rate = ?2 WHERE id = ?1", params![record, sr]).map_err(e)?;
    if let Some(h) = head {
        set_mp3_facts(c, record, h)?;
    }
    let pend: Vec<Vec<u8>> = {
        let mut st = c.prepare("SELECT uid FROM cue WHERE record = ?1 AND pending = 1").map_err(e)?;
        let v = st.query_map([record], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    };
    for uid in &pend {
        let x = crate_schema::hex(uid);
        let o = origin(c, record, &format!("cue:{x}"))?.ok_or("a pending cue without an origin")?;
        let p = profiles.get(&o.profile).ok_or(format!("unknown profile {}", o.profile))?;
        let off = p.offset(head);
        let pos = units::to_frames(o.unit, &o.value, sr, None)? - off;
        let end = origin(c, record, &format!("cue_end:{x}"))?.map(|oe| units::to_frames(oe.unit, &oe.value, sr, None).map(|v| v - off)).transpose()?;
        let rev = crate_schema::next_rev(c).map_err(e)?;
        c.execute("UPDATE cue SET pos_frames = ?2, end_frames = ?3, pending = 0, rev = ?4 WHERE uid = ?1", params![uid, pos, end, rev]).map_err(e)?;
        c.execute("UPDATE origin SET mp3_offset_frames = ?2, mp3_class = ?3 WHERE id = ?1 OR (record = ?4 AND target = ?5)", params![o.id, off, head.and_then(|h| h.class).map(|x| x.to_string()), record, format!("cue_end:{x}")]).map_err(e)?;
    }
    refresh_edited(c, record)?;
    Ok(pend.len())
}

// ---- the grid -------------------------------------------------------------------------------

/// The record's grid and its revision.
pub fn grid(c: &Connection, blobs: &Blobs, record: i64) -> R<Option<(Grid, i64)>> {
    let row: Option<(String, Option<f64>, Option<Vec<u8>>, Option<i64>, i64)> = c
        .query_row("SELECT kind, bpm, anchors, first_frame, grid_rev FROM grid WHERE record = ?1", [record], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .optional()
        .map_err(e)?;
    let Some((kind, bpm, anchors, first, rev)) = row else { return Ok(None) };
    let g = if kind == "variable" {
        Grid::unpack(&blobs.get(&anchors.ok_or("a variable grid without anchors")?)?)?
    } else {
        Grid::constant(first.ok_or("a constant grid without an anchor")?, bpm.ok_or("a constant grid without a tempo")?)
    };
    Ok(Some((g, rev)))
}

/// Set a record's grid. Cues are never moved; `grid_rev` goes up by one.
pub fn set_grid(c: &Connection, blobs: &Blobs, record: i64, g: &Grid, source: &str) -> R<i64> {
    g.check()?;
    let rev = crate_schema::next_rev(c).map_err(e)?;
    let anchors = if g.kind() == "variable" { Some(blobs.put(c, "grid_anchors", &g.pack())?.to_vec()) } else { None };
    let first = g.anchors[0].frame;
    c.execute(
        "INSERT INTO grid(record, kind, bpm, anchor_count, anchors, first_frame, source, grid_rev, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9)
         ON CONFLICT(record) DO UPDATE SET kind = ?2, bpm = ?3, anchor_count = ?4, anchors = ?5, first_frame = ?6, source = ?7, grid_rev = grid_rev + 1, modified_at = ?8, rev = ?9",
        params![record, g.kind(), g.bpm(), g.anchors.len() as i64, anchors, first, source, crate_schema::now_ms(), rev],
    )
    .map_err(e)?;
    refresh_edited(c, record)?;
    c.query_row("SELECT grid_rev FROM grid WHERE record = ?1", [record], |r| r.get(0)).map_err(e)
}

/// Import another app's constant grid: the anchor's position as text and the tempo as text.
pub fn import_grid(c: &Connection, blobs: &Blobs, run: i64, record: i64, p: &Profile, start: &str, bpm: &str, raw: &[u8]) -> R<i64> {
    let sr = sample_rate(c, record)?.ok_or("the grid of a missing file is kept for later (not in C7)")?;
    let head = mp3_facts(c, record)?;
    let offset = p.offset(head.as_ref());
    let frame = units::to_frames(p.unit, start, sr, None)? - offset;
    let tempo: f64 = bpm.trim().parse().map_err(|_| format!("tempo {bpm:?}"))?;
    let raw = blobs.put(c, "raw_import", raw)?;
    put_origin(c, record, "grid", run, p, &format!("{start}@{bpm}"), None, None, head.as_ref(), offset, Some(&raw))?;
    set_grid(c, blobs, record, &Grid::constant(frame, tempo), &format!("import:{}", p.app))
}

/// The grid's anchor and tempo as the destination profile wants them.
pub fn export_grid(c: &Connection, blobs: &Blobs, record: i64, p: &Profile) -> R<(String, String, bool)> {
    if let Some(o) = origin(c, record, "grid")?.filter(|o| o.profile == p.id && !o.edited) {
        let (s, b) = o.value.split_once('@').ok_or("bad grid origin")?;
        return Ok((s.to_string(), b.to_string(), true));
    }
    let (g, _) = grid(c, blobs, record)?.ok_or("no grid")?;
    let sr = sample_rate(c, record)?.ok_or("no sample rate")?;
    let off = p.offset(mp3_facts(c, record)?.as_ref());
    let a = g.anchors[0];
    Ok((units::from_frames(p.unit, p.rounding, a.frame + off, sr, None)?, units::fmt6(a.bpm), false))
}

/// Round to a profile, for tests and reports: what a value would read as in that app.
pub fn as_app_text(p: &Profile, frames_cp1: i64, sr: u32, head: Option<&Mp3Head>) -> R<String> {
    units::from_frames(p.unit, p.rounding, frames_cp1 + p.offset(head), sr, None)
}

