//! Step C: imports and playlists on the service. Every write is a hook batch (`run_write`): at
//! most `BATCH` rows per transaction, whole or absent, `rev` only from `BatchTx::next_rev`.
//!
//! Known gap (asked of Packaging): the schema's `blob` table holds metadata only, so the raw
//! source entry and a variable grid's anchor bytes have no place to go yet; this step keeps the
//! anchor count and the first frame and drops `raw`.

use super::api::*;
use super::*;
use rusqlite::Connection;
use std::sync::atomic::AtomicI64;

/// The key a path is compared by: separators and `\\?\` normalised, case folded.
pub fn path_key(p: &str) -> String {
    let p = p.strip_prefix("\\\\?\\").unwrap_or(p);
    p.replace('\\', "/").to_lowercase()
}

/// What `import_records` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportSaved {
    pub created: usize,
    /// the path was already in the library: not touched
    pub existing: usize,
}

fn hexs(u: &[u8]) -> String {
    u.iter().map(|b| format!("{b:02x}")).collect()
}

/// Store bytes in the library (`blob` + `blob_content`), zstd level 3 when that makes them smaller,
/// plain otherwise (c4's `put_blob_content`; the hash is BLAKE3 of the plain bytes).
fn put_blob(b: &BatchTx, kind: &str, bytes: &[u8], rev: i64, t: i64) -> Result<[u8; 32], Refused> {
    cs::put_blob_content(b.tx(), kind, bytes, true, rev, t).map_err(storage)
}

/// A variable grid's anchors: magic CGRD, u16 version 1, u16 reserved, u32 count, then LE i64
/// frame and f64 bpm pairs (the layout DEV4 wrote down in ANCHORS.md).
fn anchors_bytes(a: &[(i64, f64)]) -> Vec<u8> {
    let mut v = Vec::with_capacity(12 + a.len() * 16);
    v.extend(b"CGRD");
    v.extend(1u16.to_le_bytes());
    v.extend(0u16.to_le_bytes());
    v.extend((a.len() as u32).to_le_bytes());
    for (f, bpm) in a {
        v.extend(f.to_le_bytes());
        v.extend(bpm.to_le_bytes());
    }
    v
}

impl LibraryHandle {
    /// First load of a song, when its real sample rate is known: the pending cues and grid get
    /// frames (`round(ms * rate / 1000) + offset_frames`), `pending` goes to 0. The milliseconds
    /// stay (cue.extra, grid.first_ms) so a Traktor re-export is exact. Returns the rows converted.
    pub fn convert_pending(&self, role: Role, record: Uid, sample_rate: u32, offset_frames: i64) -> Result<usize, Refused> {
        self.run_value(role, move |b| {
            let tx = b.tx();
            let id: i64 = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&record[..]], |r| r.get(0)).optional().map_err(storage)?.ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            let (rate, t) = (sample_rate as f64, cs::now_ms());
            let rev = b.next_rev()?;
            let cues = tx
                .execute(
                    "UPDATE cue SET pos_frames = CAST(round(json_extract(extra, '$.pos_ms') * ?1 / 1000.0) AS INTEGER) + ?2, \
                     end_frames = CASE WHEN json_extract(extra, '$.len_ms') IS NOT NULL THEN CAST(round((json_extract(extra, '$.pos_ms') + json_extract(extra, '$.len_ms')) * ?1 / 1000.0) AS INTEGER) + ?2 END, \
                     pending = 0, modified_at = ?3, rev = ?4 WHERE record = ?5 AND pending = 1 AND json_extract(extra, '$.pos_ms') IS NOT NULL",
                    params![rate, offset_frames, t, rev, id],
                )
                .map_err(storage)?;
            let grids = tx
                .execute("UPDATE grid SET first_frame = CAST(round(first_ms * ?1 / 1000.0) AS INTEGER) + ?2, pending = 0, modified_at = ?3, rev = ?4 WHERE record = ?5 AND pending = 1 AND first_ms IS NOT NULL", params![rate, offset_frames, t, rev, id])
                .map_err(storage)?;
            if cues + grids > 0 {
                tx.execute("UPDATE record SET sample_rate = ?1, modified_at = ?2, rev = ?3 WHERE id = ?4", params![sample_rate, t, rev, id]).map_err(storage)?;
            }
            Ok(cues + grids)
        })
    }

    /// The song's real length, known once the file has been read: the exact frames and the true
    /// sample rate go in, and `duration_ms` is refined from them (it was the source's figure).
    pub fn set_duration(&self, role: Role, record: Uid, sample_rate: u32, duration_frames: i64) -> Result<(), Refused> {
        self.run_value(role, move |b| {
            let rev = b.next_rev()?;
            let ms = (duration_frames as f64 * 1000.0 / sample_rate as f64).round() as i64;
            let n = b
                .tx()
                .execute("UPDATE record SET sample_rate = ?1, duration_frames = ?2, duration_ms = ?3, modified_at = ?4, rev = ?5 WHERE uid = ?6", params![sample_rate, duration_frames, ms, cs::now_ms(), rev, &record[..]])
                .map_err(storage)?;
            if n == 0 {
                return Err(refused(ErrorCode::NotFound, "That song is not in the library."));
            }
            Ok(())
        })
    }

    /// Recover any unfinished `import_run` rows (`finished IS NULL`) left by a killed process (`Q-62`), keeping committed rows and undo metadata intact.
    pub fn recover_unfinished_imports(&self, role: Role) -> Result<usize, Refused> {
        self.run_value(role, move |b| {
            let tx = b.tx();
            let pending: i64 = tx
                .query_row("SELECT count(*) FROM import_run WHERE finished IS NULL", [], |r| r.get(0))
                .map_err(storage)?;
            if pending == 0 {
                return Ok(0);
            }
            let _ = b.next_rev()?;
            let n = tx
                .execute(
                    "UPDATE import_run SET finished = ?1, undo_state = COALESCE(undo_state, 'available') WHERE finished IS NULL",
                    [cs::now_ms()],
                )
                .map_err(storage)?;
            Ok(n)
        })
    }

    /// Run one closure as a single hook batch and hand back its value.
    pub(crate) fn run_value<T: Send + 'static>(&self, role: Role, f: impl FnOnce(&BatchTx) -> Result<T, Refused> + Send + 'static) -> Result<T, Refused> {
        let slot: Arc<Mutex<Option<T>>> = Arc::new(Mutex::new(None));
        let (s2, mut f) = (slot.clone(), Some(f));
        self.run_write(role, move |b| {
            let v = (f.take().expect("one batch"))(b)?;
            *s2.lock().unwrap() = Some(v);
            Ok(Progress::Done)
        })?;
        let v = slot.lock().unwrap().take();
        v.ok_or_else(|| storage("no value"))
    }

    /// Start an import: a new `import_run` whose undo is available.
    pub fn begin_import(&self, role: Role, label: &str, source: &str) -> Result<i64, Refused> {
        let (label, source) = (label.to_string(), source.to_string());
        self.run_value(role, move |b| {
            let rev = b.next_rev()?;
            b.tx()
                .execute(
                    "INSERT INTO import_run(uid, source_app, profile, started, rev, undo_state) VALUES (?1, ?2, ?3, ?4, ?5, 'available')",
                    params![&cs::new_uid()[..], source, label, cs::now_ms(), rev],
                )
                .map_err(storage)?;
            Ok(b.tx().last_insert_rowid())
        })
    }

    /// Finish an import: the report is kept as the run's counts and the runs beyond the last five
    /// lose their undo rows in the same transaction.
    pub fn finish_import(&self, role: Role, run: i64, report_json: &str) -> Result<(), Refused> {
        let report = report_json.to_string();
        self.run_value(role, move |b| {
            let rev = b.next_rev()?;
            let n = b
                .tx()
                .execute("UPDATE import_run SET finished = ?1, counts = ?2, rev = ?3 WHERE id = ?4 AND finished IS NULL", params![cs::now_ms(), report, rev, run])
                .map_err(storage)?;
            if n == 0 {
                return Err(refused(ErrorCode::NotFound, "That import is not running."));
            }
            cs::expire_old_undo(b.tx(), cs::UNDO_RUNS_KEPT).map_err(storage)?;
            Ok(())
        })
    }

    /// Lay songs into the library in batches of 50. A song whose path is already in the library
    /// is left alone and counted. Each created song writes one undo row (op 6).
    pub fn import_records(&self, role: Role, run: i64, recs: Vec<ImportRecord>) -> Result<ImportSaved, Refused> {
        let out = Arc::new(Mutex::new(ImportSaved::default()));
        let o2 = out.clone();
        let mut at = 0usize;
        let mut seq: Option<i64> = None;
        self.run_write(role, move |b| {
            let end = (at + IMPORT_BATCH).min(recs.len());
            let tx = b.tx();
            let next = match seq {
                Some(s) => s,
                None => tx.query_row("SELECT coalesce(max(seq), 0) FROM import_undo_row WHERE run = ?1", [run], |r| r.get(0)).map_err(storage)?,
            };
            let mut seq_now = next;
            let (mut created, mut existing) = (0, 0);
            for r in &recs[at..end] {
                let key = path_key(&r.path);
                let there: Option<i64> = tx.query_row("SELECT record FROM record_path WHERE path_key = ?1 AND is_primary = 1", [&key], |x| x.get(0)).optional().map_err(storage)?;
                if there.is_some() {
                    existing += 1;
                    continue;
                }
                let rev = b.next_rev()?;
                let t = cs::now_ms();
                let uid = r.uid.unwrap_or_else(cs::new_uid);
                tx.execute(
                    "INSERT INTO record(uid, title, artist, album, genre, comment, key_text, bpm, rating, year, created_at, modified_at, rev, first_imported, \
                     label, remixer, producer, mix, catalog_no, release_name, lyrics, comment2, track_no, release_date, key_index, play_count, last_played, bitrate_kbps, duration_ms) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, coalesce(?9, 0), ?10, ?11, ?11, ?12, coalesce(?13, ?11), \
                     ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28)",
                    params![
                        &uid[..], r.title, r.artist, r.album, r.genre, r.comment, r.key, r.bpm, r.rating, r.year, t, rev, r.first_imported, r.label, r.remixer, r.producer, r.mix, r.catalog_no,
                        r.release_name, r.lyrics, r.comment2, r.track_no, r.release_date, r.key_index, r.play_count, r.last_played, r.bitrate_kbps,
                        r.length_s.map(|s| (s * 1000.0).round() as i64)
                    ],
                )
                .map_err(storage)?;
                let id = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO record_path(record, rel_path, path_key, status, is_primary, modified_at, rev) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6)",
                    params![id, r.path, key, if r.unverified { "changed" } else { "ok" }, t, rev],
                )
                .map_err(storage)?;
                for c in &r.cues {
                    let bank: Option<&str> = match (c.slot, c.kind.as_str()) {
                        (Some(_), _) => Some("hot"),
                        (None, "cue") => Some("memory"),
                        _ => None,
                    };
                    let crev = b.next_rev()?;
                    // the ms are the facts: kept in extra for good; the frames come at first load
                    let extra = format!(
                        "{{\"pos_ms\":{},\"len_ms\":{},\"unverified\":{}}}",
                        c.pos_ms,
                        c.len_ms.map(|l| l.to_string()).unwrap_or_else(|| "null".into()),
                        r.positions_unverified
                    );
                    tx.execute(
                        "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, end_frames, pending, extra, name, created_by, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, 1, ?6, ?7, 'import', ?8, ?9)",
                        params![&cs::new_uid()[..], id, c.kind, bank, c.slot, extra, c.name, t, crev],
                    )
                    .map_err(storage)?;
                }
                if let Some(g) = &r.grid {
                    let grev = b.next_rev()?;
                    let anchors = if g.anchors.is_empty() { None } else { Some(put_blob(b, "grid_anchors", &anchors_bytes(&g.anchors), rev, t)?) };
                    tx.execute(
                        "INSERT INTO grid(record, kind, bpm, anchor_count, anchors, first_frame, first_ms, pending, unverified, locked, source, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, 1, ?7, ?8, 'import', ?9, ?10)",
                        params![id, g.kind, g.bpm, g.anchors.len() as i64, anchors.as_ref().map(|h| &h[..]), g.offset_ms, r.positions_unverified as i64, g.locked as i64, t, grev],
                    )
                    .map_err(storage)?;
                }
                for (name, val) in &r.facts {
                    let frev = b.next_rev()?;
                    tx.execute(
                        "INSERT INTO origin(record, target, import_run, source_app, source_value, modified_at, rev) VALUES (?1, ?2, ?3, coalesce((SELECT source_app FROM import_run WHERE id = ?3), ''), ?4, ?5, ?6)",
                        params![id, format!("field:{name}"), run, val, t, frev],
                    )
                    .map_err(storage)?;
                }
                if !r.raw.is_empty() {
                    let h = put_blob(b, "raw_import", &r.raw, rev, t)?;
                    let orev = b.next_rev()?;
                    tx.execute(
                        "INSERT INTO origin(record, target, import_run, source_app, raw, modified_at, rev) VALUES (?1, 'raw', ?2, coalesce((SELECT source_app FROM import_run WHERE id = ?2), ''), ?3, ?4, ?5)",
                        params![id, run, &h[..], t, orev],
                    )
                    .map_err(storage)?;
                }
                seq_now += 1;
                tx.execute(
                    "INSERT INTO import_undo_row(run, seq, op, record, key, old, new, written_rev) VALUES (?1, ?2, 6, ?3, 'record', NULL, ?4, ?5)",
                    params![run, seq_now, id, hexs(&uid), rev],
                )
                .map_err(storage)?;
                created += 1;
            }
            {
                let mut o = o2.lock().unwrap();
                o.created += created;
                o.existing += existing;
            }
            seq = Some(seq_now);
            at = end;
            Ok(if at >= recs.len() { Progress::Done } else { Progress::More })
        })?;
        let v = out.lock().unwrap().clone();
        Ok(v)
    }

    /// Cues from another app for a song the library already has (Q-46 D2). `Replace` moves the song's present cues into its history and puts the given ones in their place; `SecondSet(name)`
    /// adds them as a set of their own. Cues equal to the present ones (replace), or a set of that name already there (second set), change nothing. Returns the cues written. `unverified`: the
    /// positions are not checked against the audio, as in `import_records`. One transaction; the caller makes the backup first.
    pub fn add_cues(&self, role: Role, uid: Uid, cues: Vec<ImportCue>, mode: CueMode, unverified: bool) -> Result<usize, Refused> {
        self.run_value(role, move |b| {
            let tx = b.tx();
            let id: i64 = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&uid[..]], |r| r.get(0)).optional().map_err(storage)?.ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            if cues.is_empty() {
                return Ok(0);
            }
            let t = cs::now_ms();
            let set_bank = match &mode {
                CueMode::SecondSet(n) => Some(format!("set:{n}")),
                CueMode::Replace => None,
            };
            match &set_bank {
                Some(bank) => {
                    let n: i64 = tx.query_row("SELECT count(*) FROM cue WHERE record = ?1 AND bank = ?2", params![id, bank], |r| r.get(0)).map_err(storage)?;
                    if n > 0 {
                        return Ok(0);
                    }
                }
                None => {
                    // the same cues already there (as an import wrote them): nothing to replace
                    let mut st = tx
                        .prepare("SELECT kind, slot, json_extract(extra, '$.pos_ms') FROM cue WHERE record = ?1 AND coalesce(bank, '') != 'history' AND coalesce(bank, '') NOT LIKE 'set:%'")
                        .map_err(storage)?;
                    let have: Vec<(String, Option<i64>, Option<f64>)> = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(storage)?.flatten().collect();
                    let same = have.len() == cues.len() && cues.iter().all(|c| have.iter().any(|(k, s, p)| *k == c.kind && *s == c.slot && p.map_or(false, |p| (p - c.pos_ms).abs() < 1.0)));
                    if same {
                        return Ok(0);
                    }
                    let rev = b.next_rev()?;
                    tx.execute("UPDATE cue SET bank = 'history', modified_at = ?2, rev = ?3 WHERE record = ?1 AND coalesce(bank, '') != 'history' AND coalesce(bank, '') NOT LIKE 'set:%'", params![id, t, rev]).map_err(storage)?;
                }
            }
            for c in &cues {
                let bank: Option<String> = match (&set_bank, c.slot, c.kind.as_str()) {
                    (Some(s), _, _) => Some(s.clone()),
                    (None, Some(_), _) => Some("hot".into()),
                    (None, None, "cue") => Some("memory".into()),
                    _ => None,
                };
                let crev = b.next_rev()?;
                let extra = format!("{{\"pos_ms\":{},\"len_ms\":{},\"unverified\":{}}}", c.pos_ms, c.len_ms.map(|l| l.to_string()).unwrap_or_else(|| "null".into()), unverified);
                tx.execute(
                    "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, end_frames, pending, extra, name, created_by, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, 1, ?6, ?7, 'import', ?8, ?9)",
                    params![&cs::new_uid()[..], id, c.kind, bank, c.slot, extra, c.name, t, crev],
                )
                .map_err(storage)?;
            }
            Ok(cues.len())
        })
    }

    /// A grid from another app for a song the library already has (Q-46 D2): the song's present grid is replaced, and the old one is kept as an origin row "grid:before" of `run` (its
    /// kind, tempo and first position as text). A song with no grid just gets this one. The same tempo and position change nothing. Returns whether the grid was written.
    pub fn set_grid(&self, role: Role, run: i64, uid: Uid, g: ImportGrid, unverified: bool) -> Result<bool, Refused> {
        self.run_value(role, move |b| {
            let tx = b.tx();
            let id: i64 = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&uid[..]], |r| r.get(0)).optional().map_err(storage)?.ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            let t = cs::now_ms();
            let old: Option<(String, Option<f64>, Option<f64>, Option<i64>, i64)> = tx
                .query_row("SELECT kind, bpm, first_ms, first_frame, locked FROM grid WHERE record = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                .optional()
                .map_err(storage)?;
            if let Some((kind, bpm, first_ms, first_frame, locked)) = &old {
                if bpm.map_or(false, |x| (x - g.bpm).abs() < 1e-6) && first_ms.map_or(false, |x| (x - g.offset_ms).abs() < 0.5) && *kind == g.kind {
                    return Ok(false);
                }
                let orev = b.next_rev()?;
                let before = format!("{{\"kind\":\"{kind}\",\"bpm\":{},\"first_ms\":{},\"first_frame\":{},\"locked\":{locked}}}", bpm.map(|x| x.to_string()).unwrap_or_else(|| "null".into()), first_ms.map(|x| x.to_string()).unwrap_or_else(|| "null".into()), first_frame.map(|x| x.to_string()).unwrap_or_else(|| "null".into()));
                tx.execute(
                    "INSERT INTO origin(record, target, import_run, source_app, source_value, modified_at, rev) VALUES (?1, 'grid:before', ?2, coalesce((SELECT source_app FROM import_run WHERE id = ?2), ''), ?3, ?4, ?5)",
                    params![id, run, before, t, orev],
                )
                .map_err(storage)?;
                tx.execute("DELETE FROM grid WHERE record = ?1", [id]).map_err(storage)?;
            }
            let rev = b.next_rev()?;
            let grev = b.next_rev()?;
            let anchors = if g.anchors.is_empty() { None } else { Some(put_blob(b, "grid_anchors", &anchors_bytes(&g.anchors), rev, t)?) };
            tx.execute(
                "INSERT INTO grid(record, kind, bpm, anchor_count, anchors, first_frame, first_ms, pending, unverified, locked, source, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, 1, ?7, ?8, 'import', ?9, ?10)",
                params![id, g.kind, g.bpm, g.anchors.len() as i64, anchors.as_ref().map(|h| &h[..]), g.offset_ms, unverified as i64, g.locked as i64, t, grev],
            )
            .map_err(storage)?;
            Ok(true)
        })
    }

    pub fn find_by_path(&self, path: &str) -> Result<Option<Uid>, Refused> {
        self.read(|r| Read::FindPath(path.to_string(), r))
    }

    pub fn playlist_tree(&self) -> Result<Vec<PlaylistNode>, Refused> {
        self.read(Read::PlaylistTree)
    }

    pub fn create_playlist(&self, role: Role, parent: Option<i64>, name: &str, kind: PlaylistKind, rule: Option<&str>) -> Result<i64, Refused> {
        self.create_playlist_in_run(role, None, parent, name, kind, rule)
    }

    /// Like `create_playlist`, and with a run the playlist is written to that run's undo rows (op 4),
    /// so undoing the import removes it too (while it is still empty and untouched).
    pub fn create_playlist_in_run(&self, role: Role, run: Option<i64>, parent: Option<i64>, name: &str, kind: PlaylistKind, rule: Option<&str>) -> Result<i64, Refused> {
        let (name, rule) = (name.to_string(), rule.map(str::to_string));
        self.run_value(role, move |b| {
            if kind == PlaylistKind::Smart {
                super::query::check_smart(b.tx(), (None, &name, rule.as_deref().unwrap_or("")))?;
            }
            let rev = b.next_rev()?;
            let k = match kind {
                PlaylistKind::List => "list",
                PlaylistKind::Folder => "folder",
                PlaylistKind::Smart => "smart",
            };
            let order: i64 = b
                .tx()
                .query_row("SELECT coalesce(max(sort_order), 0) + 10 FROM playlist WHERE parent IS ?1", [parent], |r| r.get(0))
                .map_err(storage)?;
            let puid = cs::new_uid();
            b.tx()
                .execute(
                    "INSERT INTO playlist(uid, parent, name, kind, sort_order, rule, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![&puid[..], parent, name, k, order, rule, cs::now_ms(), rev],
                )
                .map_err(storage)?;
            let id = b.tx().last_insert_rowid();
            if let Some(run) = run {
                let seq: i64 = b.tx().query_row("SELECT coalesce(max(seq), 0) + 1 FROM import_undo_row WHERE run = ?1", [run], |r| r.get(0)).map_err(storage)?;
                b.tx().execute("INSERT INTO import_undo_row(run, seq, op, key, written_rev) VALUES (?1, ?2, 4, ?3, ?4)", params![run, seq, &puid[..], rev]).map_err(storage)?;
            }
            Ok(id)
        })
    }

    /// Append songs (by uid) to a list in batches of 50; a uid not in the library is skipped and
    /// counted out of the result. Returns how many were added.
    pub fn add_playlist_items(&self, role: Role, playlist: i64, uids: Vec<Uid>) -> Result<usize, Refused> {
        self.add_playlist_items_in_run(role, None, playlist, uids)
    }

    /// Take songs (by uid) out of a plain list, 200 at a time. Only the list's rows go: the songs stay in the library, and a uid that is not
    /// in the list is skipped. Returns how many were taken out. Refused for a folder or a smart list.
    pub fn remove_playlist_items(&self, role: Role, playlist: i64, uids: Vec<Uid>) -> Result<usize, Refused> {
        let mut removed = 0usize;
        for chunk in uids.chunks(200) {
            let chunk = chunk.to_vec();
            removed += self.run_value(role, move |b| {
                let tx = b.tx();
                let kind: String = tx
                    .query_row("SELECT kind FROM playlist WHERE id = ?1", [playlist], |r| r.get(0))
                    .optional()
                    .map_err(storage)?
                    .ok_or_else(|| refused(ErrorCode::NotFound, "That playlist is not in the library."))?;
                if kind != "list" {
                    return Err(refused(ErrorCode::Storage("not a plain list".into()), "Songs can only be taken out of a plain list."));
                }
                let mut n = 0usize;
                for u in &chunk {
                    n += tx.execute("DELETE FROM playlist_item WHERE playlist = ?1 AND record = (SELECT id FROM record WHERE uid = ?2)", params![playlist, &u[..]]).map_err(storage)?;
                }
                if n > 0 {
                    let rev = b.next_rev()?;
                    tx.execute("UPDATE playlist SET modified_at = ?1, rev = ?2 WHERE id = ?3", params![cs::now_ms(), rev, playlist]).map_err(storage)?;
                }
                Ok(n)
            })?;
        }
        Ok(removed)
    }

    /// Like `add_playlist_items`, and with a run every item is written to that run's undo rows (op 5).
    pub fn add_playlist_items_in_run(&self, role: Role, run: Option<i64>, playlist: i64, uids: Vec<Uid>) -> Result<usize, Refused> {
        let added = Arc::new(AtomicI64::new(0));
        let a2 = added.clone();
        let mut at = 0usize;
        let mut pos: Option<i64> = None;
        let mut puid_hex: Option<String> = None;
        self.run_write(role, move |b| {
            let tx = b.tx();
            let mut p = match pos {
                Some(p) => p,
                None => tx.query_row("SELECT coalesce(max(position), 0) FROM playlist_item WHERE playlist = ?1", [playlist], |r| r.get(0)).map_err(storage)?,
            };
            if run.is_some() && puid_hex.is_none() {
                let u: Vec<u8> = tx.query_row("SELECT uid FROM playlist WHERE id = ?1", [playlist], |r| r.get(0)).optional().map_err(storage)?.ok_or_else(|| refused(ErrorCode::NotFound, "That playlist is not in the library."))?;
                puid_hex = Some(hexs(&u));
            }
            let mut seq: i64 = match run {
                Some(run) => tx.query_row("SELECT coalesce(max(seq), 0) FROM import_undo_row WHERE run = ?1", [run], |r| r.get(0)).map_err(storage)?,
                None => 0,
            };
            let end = (at + BATCH).min(uids.len());
            let mut n = 0;
            for u in &uids[at..end] {
                let id: Option<i64> = tx.query_row("SELECT id FROM record WHERE uid = ?1", [&u[..]], |r| r.get(0)).optional().map_err(storage)?;
                let Some(id) = id else { continue };
                p += 10;
                let rev = b.next_rev()?;
                tx.execute("INSERT INTO playlist_item(playlist, position, record, added_at, rev) VALUES (?1, ?2, ?3, ?4, ?5)", params![playlist, p, id, cs::now_ms(), rev]).map_err(storage)?;
                if let (Some(run), Some(ph)) = (run, &puid_hex) {
                    seq += 1;
                    tx.execute("INSERT INTO import_undo_row(run, seq, op, record, new, extra, written_rev) VALUES (?1, ?2, 5, ?3, ?4, ?5, ?6)", params![run, seq, id, ph, p.to_string(), rev]).map_err(storage)?;
                }
                n += 1;
            }
            a2.fetch_add(n, Ordering::SeqCst);
            pos = Some(p);
            at = end;
            Ok(if at >= uids.len() { Progress::Done } else { Progress::More })
        })?;
        Ok(added.load(Ordering::SeqCst) as usize)
    }
}

pub(crate) fn find_by_path(c: &Connection, path: &str) -> Result<Option<Uid>, Refused> {
    let key = path_key(path);
    let u: Option<Vec<u8>> = c
        .query_row("SELECT r.uid FROM record_path p JOIN record r ON r.id = p.record WHERE p.path_key = ?1 AND p.is_primary = 1 LIMIT 1", [&key], |r| r.get(0))
        .optional()
        .map_err(storage)?;
    Ok(u.and_then(|v| <Uid>::try_from(v.as_slice()).ok()))
}

pub(crate) fn playlist_tree(c: &Connection) -> Result<Vec<PlaylistNode>, Refused> {
    let mut st = c
        .prepare(
            "SELECT p.id, p.parent, p.name, p.kind, p.is_prep, p.rule, p.sort_order, (SELECT count(*) FROM playlist_item i JOIN record r ON r.id = i.record WHERE i.playlist = p.id AND r.state NOT IN ('hidden', 'removed')) \
             FROM playlist p ORDER BY coalesce(p.parent, 0), p.sort_order, p.id",
        )
        .map_err(storage)?;
    let rows = st
        .query_map([], |r| {
            let kind: String = r.get(3)?;
            Ok(PlaylistNode {
                id: r.get(0)?,
                parent: r.get(1)?,
                name: r.get(2)?,
                kind: match kind.as_str() {
                    "folder" => PlaylistKind::Folder,
                    "smart" => PlaylistKind::Smart,
                    _ => PlaylistKind::List,
                },
                is_prep: r.get::<_, i64>(4)? != 0,
                rule: r.get(5)?,
                position: r.get(6)?,
                items: r.get::<_, i64>(7)? as u64,
            })
        })
        .map_err(storage)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
}
