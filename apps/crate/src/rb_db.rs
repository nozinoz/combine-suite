//! Import from rekordbox on this computer (IMP-029, 044, 072), read only: its library `master.db` (a SQLCipher 4 database: tracks, cues and loops, playlists and folders)
//! and, for each track, the analysis file in rekordbox's `share` folder (the beat grid). The database is read from a decrypted copy made in the temp folder
//! and deleted afterwards; the original is only opened for reading, and rekordbox may stay open.
use crate::mixxx_import::{List, Mixxx};
use aes::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
use combine_library::api::{ImportCue, ImportRecord};
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// rekordbox's own passphrase for its library file (the same for every installation; it is not a secret of the user).
const PASSPHRASE: &[u8] = b"402fd482c38817c35ffa8ffb8c7d93143b749e7d315df7a81732a1ff43608497";
const PAGE: usize = 4096;
const RESERVE: usize = 80;

/// Where rekordbox keeps its library on Windows (`%APPDATA%\Pioneer\rekordbox\master.db`), if it is there.
pub fn default_db() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Pioneer").join("rekordbox").join("master.db")).filter(|p| p.is_file())
}

/// SQLCipher 4 to a plain SQLite file: the key is PBKDF2-HMAC-SHA512 of the passphrase with the file's first 16 bytes, 256000 rounds; each 4096-byte page is
/// AES-256-CBC with its own IV in the last 80 bytes (the first page keeps its 16 salt bytes, which become SQLite's header).
pub fn decrypt(src: &[u8]) -> Result<Vec<u8>, String> {
    if src.len() < PAGE || src.len() % PAGE != 0 {
        return Err("this is not a rekordbox library (master.db)".into());
    }
    if src.starts_with(b"SQLite format 3\0") {
        return Ok(src.to_vec());
    }
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha512>(PASSPHRASE, &src[..16], 256_000, &mut key);
    let mut out = Vec::with_capacity(src.len());
    for (n, page) in src.chunks_exact(PAGE).enumerate() {
        let start = if n == 0 { 16 } else { 0 };
        let end = PAGE - RESERVE;
        let mut iv = [0u8; 16];
        iv.copy_from_slice(&page[end..end + 16]);
        let mut buf = page[start..end].to_vec();
        cbc::Decryptor::<aes::Aes256>::new(&key.into(), &iv.into()).decrypt_padded_mut::<NoPadding>(&mut buf).map_err(|_| "the library could not be decrypted".to_string())?;
        if n == 0 {
            out.extend_from_slice(b"SQLite format 3\0");
        }
        out.extend_from_slice(&buf);
        out.extend_from_slice(&page[end..]);
    }
    if !out.starts_with(b"SQLite format 3\0") || out.get(16..18) != Some(&[0x10, 0x00]) {
        return Err("the library could not be decrypted (a newer rekordbox may use another key)".into());
    }
    Ok(out)
}

fn win(p: &str) -> String {
    if cfg!(windows) {
        p.replace('/', "\\")
    } else {
        p.to_string()
    }
}

/// Rows of a query as text columns; a table or column this rekordbox version does not have gives no rows.
fn rows(c: &Connection, sql: &str, n: usize) -> Vec<Vec<String>> {
    let Ok(mut st) = c.prepare(sql) else { return Vec::new() };
    let Ok(it) = st.query_map([], |r| (0..n).map(|i| r.get::<_, rusqlite::types::Value>(i).map(text)).collect::<Result<Vec<_>, _>>()) else { return Vec::new() };
    it.flatten().collect()
}

fn text(v: rusqlite::types::Value) -> String {
    use rusqlite::types::Value::*;
    match v {
        Null => String::new(),
        Integer(i) => i.to_string(),
        Real(f) => f.to_string(),
        Text(s) => s,
        Blob(_) => String::new(),
    }
}

fn names(c: &Connection, sql: &str) -> HashMap<String, String> {
    rows(c, sql, 2).into_iter().map(|r| (r[0].clone(), r[1].clone())).collect()
}

/// Read `master.db` (the file `default_db` finds, or one the user picked).
pub fn read(path: &Path) -> Result<Mixxx, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("the library could not be read: {e}"))?;
    let plain = decrypt(&bytes)?;
    let tmp = std::env::temp_dir().join(format!("crate-rekordbox-{}.db", std::process::id()));
    std::fs::write(&tmp, &plain).map_err(|e| format!("the library copy could not be made: {e}"))?;
    let share = path.parent().map(|d| d.join("share")).unwrap_or_default();
    let out = Connection::open_with_flags(&tmp, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string()).and_then(|c| load(&c, &share));
    let _ = std::fs::remove_file(&tmp);
    out
}

fn load(c: &Connection, share: &Path) -> Result<Mixxx, String> {
    let artists = names(c, "SELECT CAST(ID AS TEXT), Name FROM djmdArtist");
    let albums = names(c, "SELECT CAST(ID AS TEXT), Name FROM djmdAlbum");
    let genres = names(c, "SELECT CAST(ID AS TEXT), Name FROM djmdGenre");
    let keys = names(c, "SELECT CAST(ID AS TEXT), ScaleName FROM djmdKey");
    let content = rows(c, "SELECT CAST(ID AS TEXT), FolderPath, Title, CAST(ArtistID AS TEXT), CAST(AlbumID AS TEXT), CAST(GenreID AS TEXT), BPM, Length, TrackNo, BitRate, Commnt, Rating, ReleaseYear, CAST(KeyID AS TEXT), DJPlayCount, created_at, AnalysisDataPath FROM djmdContent WHERE COALESCE(rb_local_deleted, 0) = 0", 17);
    if content.is_empty() && rows(c, "SELECT 1 FROM sqlite_master WHERE name = 'djmdContent'", 1).is_empty() {
        return Err("this is not a rekordbox library: it has no tracks table".into());
    }
    let mut m = Mixxx { label: "rekordbox".into(), ..Default::default() };
    let mut by_id: HashMap<String, usize> = HashMap::new();
    for r in &content {
        let num = |i: usize| r[i].trim().parse::<f64>().ok();
        let mut rec = ImportRecord { original_path: r[1].clone(), path: win(&r[1]), title: r[2].trim().into(), artist: artists.get(&r[3]).cloned().unwrap_or_default(), album: albums.get(&r[4]).cloned().unwrap_or_default(), genre: genres.get(&r[5]).cloned().unwrap_or_default(), comment: r[10].trim().into(), key: keys.get(&r[13]).cloned().unwrap_or_default(), ..Default::default() };
        rec.bpm = num(6).map(|b| b / 100.0).filter(|b| *b > 0.0);
        rec.length_s = num(7).filter(|s| *s > 0.0);
        rec.track_no = num(8).map(|n| n as i64).filter(|n| *n > 0);
        rec.bitrate_kbps = num(9).map(|n| n as i64).filter(|n| *n > 0);
        rec.rating = num(11).map(|x| (x as i64 + 25) / 51).filter(|x| (1..=5).contains(x));
        rec.year = num(12).map(|y| y as i64).filter(|y| *y > 1900);
        rec.play_count = num(14).map(|n| n as i64).unwrap_or(0);
        rec.first_imported = r[15].get(..10).and_then(|d| crate::mixxx_import::parse_ms(&format!("{d} 00:00:00")));
        if rec.title.is_empty() {
            rec.title = Path::new(&rec.path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        if !r[16].is_empty() {
            if let Ok(bytes) = std::fs::read(share.join(r[16].trim_start_matches(['/', '\\']).replace('/', "\\"))) {
                crate::rb_usb::anlz(&bytes, &mut rec);
            }
        }
        by_id.insert(r[0].clone(), m.tracks.len());
        m.tracks.push(rec);
    }
    // cues: Kind 0 is a memory cue, 1 and up a hot cue; a cue with an end is a loop. The database's own marks replace the ones the analysis file gave.
    let mut cleared: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for r in rows(c, "SELECT CAST(ContentID AS TEXT), InMsec, OutMsec, Kind, Comment FROM djmdCue WHERE COALESCE(rb_local_deleted, 0) = 0", 5) {
        let (Some(i), Ok(start)) = (by_id.get(&r[0]), r[1].trim().parse::<f64>()) else { continue };
        let (end, kind) = (r[2].trim().parse::<f64>().ok().filter(|e| *e > start), r[3].trim().parse::<i64>().unwrap_or(0));
        let tr = &mut m.tracks[*i];
        if cleared.insert(*i) {
            tr.cues.clear();
        }
        tr.cues.push(ImportCue { kind: if end.is_some() { "loop" } else { "cue" }.into(), slot: (1..=8).contains(&kind).then_some(kind - 1), name: r[4].clone(), pos_ms: start, len_ms: end.map(|e| e - start) });
        tr.positions_unverified = true;
    }
    // playlists (Attribute 0) in tree order; folders (1) and smart lists (4) are not lists of their own
    let mut songs: HashMap<String, Vec<(i64, String)>> = HashMap::new();
    for r in rows(c, "SELECT CAST(PlaylistID AS TEXT), CAST(ContentID AS TEXT), TrackNo FROM djmdSongPlaylist", 3) {
        songs.entry(r[0].clone()).or_default().push((r[2].parse().unwrap_or(0), r[1].clone()));
    }
    let mut lists = rows(c, "SELECT CAST(ID AS TEXT), Name, Seq, CAST(ParentID AS TEXT) FROM djmdPlaylist WHERE Attribute = 0", 4);
    lists.sort_by_key(|r| (r[3].clone(), r[2].parse::<i64>().unwrap_or(0)));
    for r in lists {
        let mut s = songs.remove(&r[0]).unwrap_or_default();
        s.sort();
        m.playlists.push(List { name: r[1].clone(), paths: s.iter().filter_map(|(_, id)| by_id.get(id)).map(|i| m.tracks[*i].path.clone()).collect() });
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockEncryptMut;

    /// What rekordbox does, the other way round, to make a library file for the test.
    fn encrypt(plain: &[u8]) -> Vec<u8> {
        let salt = [7u8; 16];
        let mut key = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<sha2::Sha512>(PASSPHRASE, &salt, 256_000, &mut key);
        let mut out = Vec::new();
        for (n, page) in plain.chunks_exact(PAGE).enumerate() {
            let start = if n == 0 { 16 } else { 0 };
            let end = PAGE - RESERVE;
            let iv = [n as u8 + 1; 16];
            let mut buf = page[start..end].to_vec();
            let len = buf.len();
            cbc::Encryptor::<aes::Aes256>::new(&key.into(), &iv.into()).encrypt_padded_mut::<NoPadding>(&mut buf, len).unwrap();
            if n == 0 {
                out.extend_from_slice(&salt);
            }
            out.extend_from_slice(&buf);
            let mut tail = vec![0u8; RESERVE];
            tail[..16].copy_from_slice(&iv);
            out.extend_from_slice(&tail);
        }
        out
    }

    fn library() -> Vec<u8> {
        let p = std::env::temp_dir().join(format!("crate-rbdb-src-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&p);
        {
            let c = Connection::open(&p).unwrap();
            // the encrypted format keeps 80 reserved bytes in every page, which the header's byte 20 says
            c.execute_batch("PRAGMA page_size = 4096;").unwrap();
            // SQLITE_FCNTL_RESERVE_BYTES (38): keep 80 bytes free at the end of every page, as the encrypted format does
            unsafe {
                let mut n: std::os::raw::c_int = RESERVE as std::os::raw::c_int;
                rusqlite::ffi::sqlite3_file_control(c.handle(), b"main ".as_ptr() as *const _, 38, &mut n as *mut _ as *mut std::os::raw::c_void);
            }
            c.execute_batch(
                "CREATE TABLE djmdArtist (ID VARCHAR, Name VARCHAR);
                 CREATE TABLE djmdAlbum (ID VARCHAR, Name VARCHAR);
                 CREATE TABLE djmdGenre (ID VARCHAR, Name VARCHAR);
                 CREATE TABLE djmdKey (ID VARCHAR, ScaleName VARCHAR);
                 CREATE TABLE djmdContent (ID VARCHAR, FolderPath VARCHAR, Title VARCHAR, ArtistID VARCHAR, AlbumID VARCHAR, GenreID VARCHAR, BPM INTEGER, Length INTEGER, TrackNo INTEGER, BitRate INTEGER, Commnt VARCHAR, Rating INTEGER, ReleaseYear INTEGER, KeyID VARCHAR, DJPlayCount VARCHAR, created_at VARCHAR, AnalysisDataPath VARCHAR, rb_local_deleted INTEGER);
                 CREATE TABLE djmdCue (ContentID VARCHAR, InMsec INTEGER, OutMsec INTEGER, Kind INTEGER, Comment VARCHAR, rb_local_deleted INTEGER);
                 CREATE TABLE djmdPlaylist (ID VARCHAR, Name VARCHAR, Seq INTEGER, ParentID VARCHAR, Attribute INTEGER);
                 CREATE TABLE djmdSongPlaylist (PlaylistID VARCHAR, ContentID VARCHAR, TrackNo INTEGER);
                 INSERT INTO djmdArtist VALUES ('1', 'Ann');
                 INSERT INTO djmdKey VALUES ('3', '8A');
                 INSERT INTO djmdContent VALUES ('100', 'C:/Music/alpha.mp3', 'Alpha', '1', '', '', 12400, 240, 3, 320, 'warm', 204, 2019, '3', '5', '2020-02-03 10:00:00.000 +00:00', '', 0);
                 INSERT INTO djmdContent VALUES ('101', 'C:/Music/gone.mp3', 'Gone', '1', '', '', 0, 100, 0, 0, '', 0, 0, '', '0', '', '', 1);
                 INSERT INTO djmdCue VALUES ('100', 30500, -1, 1, 'Drop', 0);
                 INSERT INTO djmdCue VALUES ('100', 60000, 67740, 2, '', 0);
                 INSERT INTO djmdPlaylist VALUES ('9', 'Warm-up', 1, 'root', 0);
                 INSERT INTO djmdPlaylist VALUES ('8', 'A folder', 0, 'root', 1);
                 INSERT INTO djmdSongPlaylist VALUES ('9', '100', 1);",
            )
            .unwrap();
        }
        std::fs::read(&p).map(|d| {
            let _ = std::fs::remove_file(&p);
            d
        })
        .unwrap()
    }

    #[test]
    fn an_encrypted_library_is_decrypted_and_its_tracks_cues_and_playlists_are_read() {
        let plain = library();
        assert_eq!(plain[20] as usize, RESERVE, "the test library keeps 80 reserved bytes per page");
        let enc = encrypt(&plain);
        assert_ne!(&enc[16..32], &plain[16..32]);
        let back = decrypt(&enc).unwrap();
        assert_eq!(&back[..16], b"SQLite format 3\0");
        // the decrypted pages are the originals (the reserved tail of each page is not part of the data)
        assert_eq!(&back[16..PAGE - RESERVE], &plain[16..PAGE - RESERVE]);
        let p = std::env::temp_dir().join(format!("crate-rbdb-enc-{}.db", std::process::id()));
        std::fs::write(&p, &enc).unwrap();
        let m = read(&p);
        let _ = std::fs::remove_file(&p);
        let m = m.unwrap();
        assert_eq!(m.tracks.len(), 1, "a track deleted in rekordbox is not read");
        let a = &m.tracks[0];
        assert_eq!((a.title.as_str(), a.artist.as_str(), a.key.as_str(), a.bpm, a.rating, a.year, a.play_count), ("Alpha", "Ann", "8A", Some(124.0), Some(4), Some(2019), 5));
        assert_eq!(a.cues.len(), 2);
        assert_eq!((a.cues[0].kind.as_str(), a.cues[0].slot, a.cues[0].name.as_str()), ("cue", Some(0), "Drop"));
        assert_eq!((a.cues[1].kind.as_str(), a.cues[1].len_ms), ("loop", Some(7740.0)));
        assert_eq!(m.playlists.len(), 1);
        assert_eq!(m.playlists[0].name, "Warm-up");
    }

    #[test]
    fn a_file_that_is_not_encrypted_with_rekordbox_s_key_is_refused() {
        assert!(decrypt(&[1u8; 8192]).is_err());
        assert!(decrypt(&[1u8; 100]).is_err());
    }
}
