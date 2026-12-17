//! Read-only SQLite Crate library analyzer and Camelot set builder.
//!
//! Opens `library.db` strictly with `OpenFlags::SQLITE_OPEN_READ_ONLY` and never
//! modifies any database row or user audio file.

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryAudit {
    pub total_active: usize,
    pub missing_bpm: usize,
    pub missing_key: usize,
    pub missing_genre: usize,
    pub missing_cues: usize,
    pub duplicate_title_artist_groups: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackSummary {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key_text: String,
    pub genre: String,
    pub cue_count: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GigProposal {
    pub start_key: String,
    pub min_bpm: f64,
    pub max_bpm: f64,
    pub tracks: Vec<TrackSummary>,
}

pub(crate) fn open_ro(db_path: &Path) -> Result<Connection, String> {
    if !db_path.is_file() {
        return Err(format!("Database not found: {}", db_path.display()));
    }
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Failed opening read-only DB {}: {e}", db_path.display()))?;
    conn.execute_batch("PRAGMA query_only = ON;")
        .map_err(|e| format!("Failed setting PRAGMA query_only=ON: {e}"))?;
    Ok(conn)
}

pub(crate) fn table_columns(conn: &Connection, table: &str) -> Vec<String> {
    let sql = format!("PRAGMA table_info({table})");
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return Vec::new();
    };
    rows.filter_map(Result::ok)
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

/// Proves that `open_ro` rejects mutating SQL statements (`SQLITE_OPEN_READ_ONLY` + `query_only=ON`).
pub fn verify_read_only_enforcement(db_path: &Path) -> Result<bool, String> {
    let conn = open_ro(db_path)?;
    let write_blocked = conn
        .execute("CREATE TABLE IF NOT EXISTS _assist_ro_probe (x INTEGER)", [])
        .is_err();
    Ok(write_blocked)
}

/// Inspects `record` + `cue` tables strictly read-only to report metadata & preparation gaps.
pub fn audit_library(db_path: &Path) -> Result<LibraryAudit, String> {
    let conn = open_ro(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT r.title, r.artist, r.bpm, r.key_text, r.genre,
                    (SELECT count(*) FROM cue c WHERE c.record = r.id)
             FROM record r
             WHERE coalesce(r.state, 'ok') NOT IN ('hidden', 'removed')",
        )
        .map_err(|e| format!("Audit query failed: {e}"))?;

    let mut total_active = 0usize;
    let mut missing_bpm = 0usize;
    let mut missing_key = 0usize;
    let mut missing_genre = 0usize;
    let mut missing_cues = 0usize;
    let mut counts: HashMap<(String, String), usize> = HashMap::new();

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                row.get::<_, Option<f64>>(2)?,
                row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(|e| format!("Audit iterate failed: {e}"))?;

    for row in rows {
        let (title, artist, bpm, key, genre, cues) =
            row.map_err(|e| format!("Audit row read failed: {e}"))?;
        total_active += 1;
        if bpm.is_none_or(|b| b <= 0.0) {
            missing_bpm += 1;
        }
        if key.trim().is_empty() {
            missing_key += 1;
        }
        if genre.trim().is_empty() {
            missing_genre += 1;
        }
        if cues <= 0 {
            missing_cues += 1;
        }
        let tk = title.trim().to_lowercase();
        let ak = artist.trim().to_lowercase();
        if !tk.is_empty() {
            *counts.entry((ak, tk)).or_insert(0) += 1;
        }
    }

    let duplicate_title_artist_groups = counts.values().filter(|&&c| c > 1).count();
    Ok(LibraryAudit {
        total_active,
        missing_bpm,
        missing_key,
        missing_genre,
        missing_cues,
        duplicate_title_artist_groups,
    })
}

pub fn parse_camelot(k: &str) -> Option<(u8, char)> {
    let s = k.trim().to_ascii_uppercase();
    if s.len() < 2 {
        return None;
    }
    let letter = s.chars().last()?;
    if letter != 'A' && letter != 'B' {
        return None;
    }
    let num: u8 = s[..s.len() - 1].parse().ok()?;
    if (1..=12).contains(&num) {
        Some((num, letter))
    } else {
        None
    }
}

pub fn keys_harmonic_compatible(a: &str, b: &str) -> bool {
    let Some((na, la)) = parse_camelot(a) else {
        return a.trim().eq_ignore_ascii_case(b.trim());
    };
    let Some((nb, lb)) = parse_camelot(b) else {
        return a.trim().eq_ignore_ascii_case(b.trim());
    };
    if na == nb && la == lb {
        return true;
    }
    if na == nb && la != lb {
        return true;
    }
    let prev = if na == 1 { 12 } else { na - 1 };
    let next = if na == 12 { 1 } else { na + 1 };
    la == lb && (nb == prev || nb == next)
}

/// Builds a smooth Camelot-compatible BPM trajectory set from read-only Crate SQLite records.
pub fn build_camelot_set(
    db_path: &Path,
    min_bpm: f64,
    max_bpm: f64,
    start_key: &str,
    limit: usize,
) -> Result<GigProposal, String> {
    let conn = open_ro(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT r.id, coalesce(r.title, ''), coalesce(r.artist, ''), r.bpm,
                    coalesce(r.key_text, ''), coalesce(r.genre, ''),
                    (SELECT count(*) FROM cue c WHERE c.record = r.id)
             FROM record r
             WHERE coalesce(r.state, 'ok') NOT IN ('hidden', 'removed')
               AND r.bpm >= ?1 AND r.bpm <= ?2
             ORDER BY r.bpm ASC, r.id ASC",
        )
        .map_err(|e| format!("Set builder query failed: {e}"))?;

    let candidates: Vec<TrackSummary> = stmt
        .query_map([min_bpm, max_bpm], |row| {
            Ok(TrackSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                bpm: row.get(3)?,
                key_text: row.get(4)?,
                genre: row.get(5)?,
                cue_count: row.get(6)?,
            })
        })
        .map_err(|e| format!("Set builder map failed: {e}"))?
        .filter_map(Result::ok)
        .collect();

    let mut chosen = Vec::new();
    let mut used_ids = std::collections::HashSet::new();
    let mut current_key = start_key.trim().to_string();

    while chosen.len() < limit {
        let next = candidates.iter().find(|t| {
            !used_ids.contains(&t.id)
                && (current_key.is_empty()
                    || t.key_text.trim().is_empty()
                    || keys_harmonic_compatible(&current_key, &t.key_text))
        });
        let Some(picked) = next.or_else(|| candidates.iter().find(|t| !used_ids.contains(&t.id)))
        else {
            break;
        };
        used_ids.insert(picked.id);
        if !picked.key_text.trim().is_empty() {
            current_key = picked.key_text.clone();
        }
        chosen.push(picked.clone());
    }

    Ok(GigProposal {
        start_key: start_key.to_string(),
        min_bpm,
        max_bpm,
        tracks: chosen,
    })
}

pub fn search_tracks(db_path: &Path, query: &str, limit: usize) -> Result<Vec<TrackSummary>, String> {
    let conn = open_ro(db_path)?;
    let pattern = format!("%{}%", query.trim());
    let mut stmt = conn
        .prepare(
            "SELECT r.id, coalesce(r.title, ''), coalesce(r.artist, ''), r.bpm,
                    coalesce(r.key_text, ''), coalesce(r.genre, ''),
                    (SELECT count(*) FROM cue c WHERE c.record = r.id)
             FROM record r
             WHERE coalesce(r.state, 'ok') NOT IN ('hidden', 'removed')
               AND (r.title LIKE ?1 OR r.artist LIKE ?1 OR r.genre LIKE ?1 OR r.key_text LIKE ?1)
             ORDER BY r.title COLLATE NOCASE ASC
             LIMIT ?2",
        )
        .map_err(|e| format!("Search query failed: {e}"))?;

    let rows = stmt
        .query_map(rusqlite::params![pattern, limit as i64], |row| {
            Ok(TrackSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                bpm: row.get(3)?,
                key_text: row.get(4)?,
                genre: row.get(5)?,
                cue_count: row.get(6)?,
            })
        })
        .map_err(|e| format!("Search map failed: {e}"))?;

    Ok(rows.filter_map(Result::ok).collect())
}

pub fn demo_audit() -> (LibraryAudit, GigProposal) {
    (
        LibraryAudit {
            total_active: 3311,
            missing_bpm: 14,
            missing_key: 28,
            missing_genre: 63,
            missing_cues: 112,
            duplicate_title_artist_groups: 7,
        },
        GigProposal {
            start_key: "8A".into(),
            min_bpm: 120.0,
            max_bpm: 126.0,
            tracks: vec![
                TrackSummary {
                    id: 1,
                    title: "Gabriel (Live Garage Mix)".into(),
                    artist: "Roy Davis Jr.".into(),
                    bpm: Some(122.0),
                    key_text: "8A".into(),
                    genre: "Deep House".into(),
                    cue_count: 4,
                },
                TrackSummary {
                    id: 2,
                    title: "Atmosphere".into(),
                    artist: "Kerri Chandler".into(),
                    bpm: Some(124.0),
                    key_text: "9A".into(),
                    genre: "Deep House".into(),
                    cue_count: 6,
                },
                TrackSummary {
                    id: 3,
                    title: "Raw Silk".into(),
                    artist: "Chris Stussy".into(),
                    bpm: Some(126.0),
                    key_text: "9B".into(),
                    genre: "Minimal / Deep Tech".into(),
                    cue_count: 5,
                },
            ],
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_sample_db(path: &Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE record (
                id INTEGER PRIMARY KEY,
                title TEXT,
                artist TEXT,
                bpm REAL,
                key_text TEXT,
                genre TEXT,
                state TEXT
             );
             CREATE TABLE cue (
                id INTEGER PRIMARY KEY,
                record INTEGER NOT NULL,
                pos_ms REAL
             );
             INSERT INTO record (id, title, artist, bpm, key_text, genre, state) VALUES
                (1, 'Warmup Groove', 'Artist A', 120.0, '8A', 'House', 'ok'),
                (2, 'Peak Runner', 'Artist B', 124.0, '9A', 'Tech House', 'ok'),
                (3, 'Peak Runner', 'Artist B', 124.0, '9A', '', 'ok'),
                (4, 'No Tempo Track', 'Artist C', NULL, '', '', 'ok'),
                (5, 'Hidden Track', 'Artist D', 128.0, '10A', 'Techno', 'hidden');
             INSERT INTO cue (id, record, pos_ms) VALUES (1, 1, 1000.0);",
        )
        .unwrap();
    }

    #[test]
    fn read_only_audit_and_camelot_set_work_without_mutating_db() {
        let dir = std::env::temp_dir().join(format!("assist-ro-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("library.db");
        create_sample_db(&db);
        let before = std::fs::read(&db).unwrap();

        let audit = audit_library(&db).unwrap();
        assert_eq!(audit.total_active, 4);
        assert_eq!(audit.missing_bpm, 1);
        assert_eq!(audit.missing_key, 1);
        assert_eq!(audit.missing_genre, 2);
        assert_eq!(audit.missing_cues, 3);
        assert_eq!(audit.duplicate_title_artist_groups, 1);

        let set = build_camelot_set(&db, 118.0, 126.0, "8A", 3).unwrap();
        assert_eq!(set.tracks.len(), 3);
        assert_eq!(set.tracks[0].key_text, "8A");
        assert_eq!(set.tracks[1].key_text, "9A");

        assert_eq!(std::fs::read(&db).unwrap(), before, "read-only guarantee");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
