//! 0.0.2 item 1, step C: relink. Changes ONLY the stored primary path of one song. The service
//! never opens, stats, moves, renames or normalises anything on disk: the path is checked as TEXT
//! (absolute, no `..`, no control characters, no trailing separator) and compared by the same
//! `path_key` as the import. Finding the file and checking it exists is the caller's job.

use super::api::*;
use super::*;

/// Why a path is not acceptable, as text only.
fn path_problem(p: &str) -> Option<&'static str> {
    if p.trim().is_empty() {
        return Some("The path is empty.");
    }
    if p != p.trim() {
        return Some("The path starts or ends with a space.");
    }
    if p.chars().any(|c| c.is_control()) {
        return Some("The path has a control character in it.");
    }
    let b = p.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    let unc = p.starts_with("\\\\") && p.len() > 2;
    let unix = p.starts_with('/');
    if !(drive || unc || unix) {
        return Some("The path is not a full path (like C:\\Music\\song.mp3).");
    }
    if p.ends_with('\\') || p.ends_with('/') {
        return Some("The path names a folder, not a file.");
    }
    if p.split(['\\', '/']).any(|s| s == "..") {
        return Some("The path has a .. in it.");
    }
    None
}

impl LibraryHandle {
    /// Point a song at a new path. Refused when the path is not a full path as text, when another
    /// song already has that path, and (with `if_rev`) when the song changed since it was read.
    /// The old path is kept in `identity_history`; a song that was `missing` becomes `ok`. Setting
    /// the path it already has changes nothing (count 0).
    pub fn relink(&self, role: Role, uid: Uid, if_rev: Option<i64>, new_path: &str) -> Result<Saved, Refused> {
        if let Some(why) = path_problem(new_path) {
            return Err(refused(ErrorCode::Storage(why.to_string()), why));
        }
        let new_path = new_path.to_string();
        self.run_value(role, move |b| {
            let tx = b.tx();
            let key = path_key(&new_path);
            let (id, cur, state): (i64, i64, String) = tx
                .query_row("SELECT id, rev, state FROM record WHERE uid = ?1", [&uid[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()
                .map_err(storage)?
                .ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            if let Some(want) = if_rev {
                if want != cur {
                    return Err(refused(ErrorCode::Conflict { current_rev: cur }, "This song changed since you read it."));
                }
            }
            let owner: Option<i64> = tx.query_row("SELECT record FROM record_path WHERE path_key = ?1 AND is_primary = 1", [&key], |r| r.get(0)).optional().map_err(storage)?;
            if matches!(owner, Some(o) if o != id) {
                return Err(refused(ErrorCode::Conflict { current_rev: cur }, "Another song already has that path."));
            }
            let old: Option<(i64, String)> = tx.query_row("SELECT id, rel_path FROM record_path WHERE record = ?1 AND is_primary = 1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(storage)?;
            if matches!(&old, Some((_, p)) if *p == new_path) {
                return Ok(Saved { rev: cur, to: WriteTarget::Library, count: 0 });
            }
            let (rev, t) = (b.next_rev()?, cs::now_ms());
            match &old {
                Some((pid, _)) => {
                    tx.execute(
                        "UPDATE record_path SET rel_path = ?1, path_key = ?2, status = 'ok', size = NULL, mtime_ns = NULL, last_seen = NULL, modified_at = ?3, rev = ?4 WHERE id = ?5",
                        params![new_path, key, t, rev, pid],
                    )
                    .map_err(storage)?;
                }
                None => {
                    tx.execute("INSERT INTO record_path(record, rel_path, path_key, status, is_primary, modified_at, rev) VALUES (?1, ?2, ?3, 'ok', 1, ?4, ?5)", params![id, new_path, key, t, rev]).map_err(storage)?;
                }
            }
            tx.execute(
                "INSERT INTO identity_history(record, kind, old_value, new_value, at, why, rev) VALUES (?1, 'path', ?2, ?3, ?4, 'relink', ?5)",
                params![id, old.as_ref().map(|(_, p)| p.as_bytes().to_vec()), new_path.as_bytes(), t, rev],
            )
            .map_err(storage)?;
            let new_state = if state == "missing" { "ok" } else { state.as_str() };
            tx.execute("UPDATE record SET state = ?1, modified_at = ?2, rev = ?3 WHERE id = ?4", params![new_state, t, rev, id]).map_err(storage)?;
            Ok(Saved { rev, to: WriteTarget::Library, count: 1 })
        })
    }
}
