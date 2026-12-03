//! The LIBRARY card's two lines on Home: how many songs are unverified (a path the import flagged as changed) and how many files are missing (a song or a
//! path the library has marked missing). Read from the library file with a read-only connection; only what the library already holds is counted, no file is looked at.
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// (unverified, missing) of the library at `db`; (0, 0) when it cannot be read.
pub fn counts(db: &Path) -> (u64, u64) {
    let Ok(c) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return (0, 0) };
    let _ = c.busy_timeout(std::time::Duration::ZERO);
    let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).map(|v| v.max(0) as u64).unwrap_or(0);
    let unverified = n("SELECT count(DISTINCT r.id) FROM record r JOIN record_path p ON p.record = r.id WHERE p.status = 'changed' AND r.state NOT IN ('hidden', 'removed', 'missing')");
    let missing = n("SELECT count(DISTINCT r.id) FROM record r LEFT JOIN record_path p ON p.record = r.id WHERE r.state = 'missing' OR p.status = 'missing'");
    (unverified, missing)
}

/// What the Status column says of one song, apart from a missing file: 2 = unverified (a path the import flagged as changed), 1 = analysed, 0 = nothing.
pub fn row_status(db: &Path, uid: [u8; 16]) -> u8 {
    let Ok(c) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return 0 };
    let _ = c.busy_timeout(std::time::Duration::ZERO);
    let n = |sql: &str| c.query_row(sql, [uid.to_vec()], |r| r.get::<_, i64>(0)).unwrap_or(0);
    if n("SELECT count(*) FROM record r JOIN record_path p ON p.record = r.id WHERE r.uid = ?1 AND p.status = 'changed'") > 0 {
        2
    } else if n("SELECT count(*) FROM record r WHERE r.uid = ?1 AND r.analyzed = 1") > 0 {
        1
    } else {
        0
    }
}

/// Where a song came from, as the import recorded it ("Traktor 3.11.1"); None for a song nothing was imported for.
pub fn source_of(db: &Path, uid: [u8; 16]) -> Option<String> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let _ = c.busy_timeout(std::time::Duration::ZERO);
    let (app, ver): (String, Option<String>) = c.query_row("SELECT o.source_app, o.source_version FROM origin o JOIN record r ON r.id = o.record WHERE r.uid = ?1 ORDER BY o.id LIMIT 1", [uid.to_vec()], |r| Ok((r.get(0)?, r.get(1)?))).ok()?;
    Some(match ver.filter(|v| !v.is_empty()) {
        Some(v) => format!("{app} {v}"),
        None => app,
    })
}

/// The gain the analysis measured for a song (record.gain_db), when it has one.
pub fn gain_of(db: &Path, uid: [u8; 16]) -> Option<f64> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let _ = c.busy_timeout(std::time::Duration::ZERO);
    c.query_row("SELECT gain_db FROM record WHERE uid = ?1", [uid.to_vec()], |r| r.get::<_, Option<f64>>(0)).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unverified_and_missing_songs_are_counted_once_each_and_hidden_ones_are_left_out() {
        let f = std::env::temp_dir().join(format!("crate-facts-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&f);
        let c = Connection::open(&f).unwrap();
        c.execute_batch(
            "CREATE TABLE record(id INTEGER PRIMARY KEY, state TEXT NOT NULL); CREATE TABLE record_path(record INTEGER, status TEXT);
             INSERT INTO record VALUES (1,'ok'),(2,'ok'),(3,'missing'),(4,'hidden'),(5,'ok');
             INSERT INTO record_path VALUES (1,'changed'),(1,'changed'),(2,'ok'),(3,'ok'),(4,'changed'),(5,'missing');",
        )
        .unwrap();
        drop(c);
        assert_eq!(counts(&f), (1, 2), "song 1 unverified once; 3 and 5 missing; the hidden song 4 is not counted");
        assert_eq!(counts(&std::env::temp_dir().join("crate-facts-nothing.db")), (0, 0));
        let _ = std::fs::remove_file(&f);
    }
}
