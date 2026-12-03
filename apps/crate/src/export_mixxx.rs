//! The Mixxx library data of an export, written as a NEW `mixxxdb.sqlite` inside the export pack (never Mixxx's own library: its folder is refused by Export).
//! The tables follow Mixxx's own schema (revision 40, the one `mixxx_import` reads, with a `settings` row saying so, so Mixxx upgrades it on opening): `track_locations`,
//! `library` (BPM), `cues` (type 1 hot cue, 2 main cue, 3 first beat, 4 loop; positions in frames), `Playlists` and `PlaylistTracks`. Each song's real sample rate is read from its file header
//! (frames and `library.samplerate`); a song whose rate cannot be read gets no cues (listed in the result), never a guessed rate. Only that grid BPM and the first beat are carried;
//! Mixxx's own beat-grid blob is built by its analysis, so a song's grid is rebuilt there from the BPM.

use crate::export_write::{Plan, Track};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::Path;

/// The sample rate in the file's own header (read only), or None when it cannot be read.
fn rate_of(file: &str) -> Option<u32> {
    use lofty::file::AudioFile;
    lofty::read_from_path(file).ok().and_then(|f| f.properties().sample_rate()).filter(|r| *r > 0)
}

/// Fills the (new, empty) database file at `path`. `file_of` maps a track's own path to the file its entry points at.
/// Returns the songs whose sample rate could not be read: their cues are left out (a frame position needs the real rate), never guessed.
pub fn write(plan: &Plan, path: &Path, file_of: &HashMap<String, String>) -> Result<Vec<String>, String> {
    let mut no_rate: Vec<String> = Vec::new();
    let c = Connection::open(path).map_err(|e| format!("{} could not be opened: {e}", path.display()))?;
    c.execute_batch(
        "CREATE TABLE settings (name TEXT UNIQUE NOT NULL, value TEXT, locked INTEGER DEFAULT 0, hidden INTEGER DEFAULT 0);
         CREATE TABLE track_locations (id INTEGER PRIMARY KEY AUTOINCREMENT, location varchar(512) UNIQUE, filename varchar(512), directory varchar(512), filesize INTEGER, fs_deleted INTEGER, needs_verification INTEGER);
         CREATE TABLE library (id INTEGER PRIMARY KEY AUTOINCREMENT, artist varchar(64), title varchar(64), album varchar(64), year varchar(16), genre varchar(64), tracknumber varchar(3), location INTEGER, comment varchar(256), url varchar(256), duration FLOAT, bitrate INTEGER, samplerate INTEGER, cuepoint INTEGER, bpm FLOAT, channels INTEGER, datetime_added DEFAULT CURRENT_TIMESTAMP, mixxx_deleted INTEGER, played INTEGER, header_parsed INTEGER DEFAULT 0, filetype varchar(8) DEFAULT '?', replaygain FLOAT DEFAULT 0, timesplayed INTEGER DEFAULT 0, rating INTEGER DEFAULT 0, key varchar(8) DEFAULT '');
         CREATE TABLE cues (id INTEGER PRIMARY KEY AUTOINCREMENT, track_id INTEGER NOT NULL, type INTEGER DEFAULT 0 NOT NULL, position INTEGER DEFAULT -1 NOT NULL, length INTEGER DEFAULT 0 NOT NULL, hotcue INTEGER DEFAULT -1 NOT NULL, label TEXT DEFAULT '' NOT NULL, color INTEGER DEFAULT 4294901760 NOT NULL);
         CREATE TABLE Playlists (id INTEGER PRIMARY KEY, name varchar(48), position INTEGER, hidden INTEGER DEFAULT 0 NOT NULL, date_created datetime, date_modified datetime, locked INTEGER DEFAULT 0);
         CREATE TABLE PlaylistTracks (id INTEGER PRIMARY KEY, playlist_id INTEGER, track_id INTEGER, position INTEGER, pl_datetime_added);
         INSERT INTO settings(name, value) VALUES ('mixxx.db.model.version', '40');",
    )
    .map_err(|e| format!("the Mixxx library could not be made: {e}"))?;
    let lists = || plan.gigs.iter().flat_map(|g| g.lists.iter().map(move |l| (format!("{} - {:02} {}", g.root, l.0, l.1.name), &l.1))).chain(plan.playlists.iter().map(|p| (p.name.clone(), p)));
    let mut ids: HashMap<String, i64> = HashMap::new();
    let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
    for t in lists().flat_map(|(_, l)| l.tracks.iter()) {
        if t.path.is_empty() || ids.contains_key(&t.path) {
            continue;
        }
        let file = file_of.get(&t.path).map(String::as_str).unwrap_or(&t.path).replace('\\', "/");
        let (dir, name) = file.rsplit_once('/').unwrap_or(("", &file));
        let size = std::fs::metadata(&file).map(|m| m.len() as i64).unwrap_or(0);
        tx.execute("INSERT INTO track_locations(location, filename, directory, filesize, fs_deleted, needs_verification) VALUES (?1, ?2, ?3, ?4, 0, 0)", params![file, name, dir, size]).map_err(|e| e.to_string())?;
        let loc = tx.last_insert_rowid();
        let rate = rate_of(&file);
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
        tx.execute(
            "INSERT INTO library(artist, title, album, genre, comment, location, url, duration, samplerate, bpm, mixxx_deleted, filetype, rating, key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?12, ?13)",
            params![t.artist, t.title, t.album, t.genre, t.comment, loc, file, t.secs.unwrap_or(0.0), rate.map(|r| r as i64), t.bpm.unwrap_or(0.0), ext, t.rating.unwrap_or(0), t.key],
        )
        .map_err(|e| e.to_string())?;
        let id = tx.last_insert_rowid();
        ids.insert(t.path.clone(), id);
        if plan.cues && !t.cues.is_empty() {
            match rate {
                Some(r) => cues(&tx, id, t, r as f64)?,
                None => no_rate.push(file.clone()),
            }
        }
    }
    for (i, (name, l)) in lists().enumerate() {
        tx.execute("INSERT INTO Playlists(name, position, hidden, date_created, date_modified, locked) VALUES (?1, ?2, 0, datetime('now'), datetime('now'), 0)", params![name, i as i64 + 1]).map_err(|e| e.to_string())?;
        let pid = tx.last_insert_rowid();
        for (n, t) in l.tracks.iter().filter_map(|t| ids.get(&t.path)).enumerate() {
            tx.execute("INSERT INTO PlaylistTracks(playlist_id, track_id, position, pl_datetime_added) VALUES (?1, ?2, ?3, datetime('now'))", params![pid, t, n as i64 + 1]).map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(no_rate)
}

fn cues(c: &Connection, id: i64, t: &Track, rate: f64) -> Result<(), String> {
    let frames = |ms: f64| (ms * rate / 1000.0).round() as i64;
    let mut grid_done = false;
    for q in &t.cues {
        if q.kind == 4 {
            if grid_done {
                continue;
            }
            grid_done = true;
        }
        let name = if q.name == "n.n." { "" } else { q.name.as_str() };
        // (type, position, length, hot cue slot)
        let row = match q.kind {
            0 if q.hotcue >= 0 => (1, frames(q.start_ms), 0, q.hotcue),
            0 | 3 => (2, frames(q.start_ms), 0, -1),
            4 => (3, frames(q.start_ms), 0, -1),
            5 => (4, frames(q.start_ms), frames(q.len_ms), q.hotcue),
            _ => continue,
        };
        c.execute("INSERT INTO cues(track_id, type, position, length, hotcue, label) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, row.0, row.1, row.2, row.3, name]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_nml::Cue;
    use crate::export_write::Plist;

    /// A 1-second mono 16-bit WAV at `rate` Hz.
    fn wav(path: &Path, rate: u32) {
        let data = vec![0u8; rate as usize * 2];
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&[1, 0, 1, 0]);
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&[2, 0, 16, 0]);
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(&data);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn the_library_holds_songs_cues_loops_and_flat_playlists_in_mixxx_tables_at_the_files_own_rate() {
        let cue = |name: &str, kind: i64, start_ms: f64, len_ms: f64, hotcue: i64| Cue { name: name.into(), kind, start_ms, len_ms, hotcue };
        let dir = std::env::temp_dir().join(format!("crate-mixxx-src-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.wav");
        wav(&a, 48_000);
        let cues = vec![cue("AutoGrid", 4, 500.0, 0.0, -1), cue("Drop", 0, 1000.0, 0.0, 2), cue("Loop", 5, 2000.0, 1000.0, -1)];
        let t = Track { title: "T".into(), artist: "A".into(), path: a.display().to_string(), bpm: Some(120.0), secs: Some(1.0), cues: cues.clone(), ..Default::default() };
        // a file that is not there: its rate cannot be read
        let gone = Track { title: "G".into(), path: dir.join("gone.mp3").display().to_string(), cues, ..Default::default() };
        let plan = Plan { playlists: vec![Plist { name: "P".into(), times: String::new(), tracks: vec![t, gone] }], cues: true, ..Default::default() };
        let p = dir.join("out.sqlite");
        let skipped = write(&plan, &p, &HashMap::new()).unwrap();
        assert_eq!(skipped.len(), 1, "no guessed rate: the song with no readable rate is reported");
        let c = Connection::open(&p).unwrap();
        let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((n("SELECT count(*) FROM library"), n("SELECT count(*) FROM Playlists"), n("SELECT count(*) FROM PlaylistTracks")), (2, 1, 2));
        assert_eq!(n("SELECT cast(bpm AS INTEGER) FROM library WHERE title = 'T'"), 120);
        assert_eq!(n("SELECT samplerate FROM library WHERE title = 'T'"), 48_000);
        assert_eq!((n("SELECT position FROM cues WHERE type = 1"), n("SELECT hotcue FROM cues WHERE type = 1"), n("SELECT length FROM cues WHERE type = 4")), (48_000, 2, 48_000));
        assert_eq!(n("SELECT count(*) FROM cues WHERE type = 3"), 1, "the first beat, once");
        assert_eq!(n("SELECT count(*) FROM cues"), 3, "nothing for the song with no readable rate");
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
