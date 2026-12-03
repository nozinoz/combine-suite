//! Import from VirtualDJ (IMP-032, 047, 075), read only: `database.xml` (one `<Song>` per file with its tags, length, play history, beat grid and cue marks) and the
//! playlists next to it (the `Folders` folder of `.vdjfolder` files, and `.m3u` / `.m3u8` lists). Nothing here writes: the picked file and the folders are only read.
//! VirtualDJ keeps a tempo as seconds per beat (`Bpm="0.4838"`), positions in seconds, and times as Unix seconds.

use crate::mixxx_import::{List, Mixxx};
use combine_library::api::{ImportCue, ImportGrid, ImportRecord};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where VirtualDJ keeps its database on Windows (`Documents\VirtualDJ\database.xml`), if it is there.
pub fn default_db() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
    [home.join("Documents").join("VirtualDJ").join("database.xml"), home.join("OneDrive").join("Documents").join("VirtualDJ").join("database.xml")].into_iter().find(|p| p.is_file())
}

fn attrs(e: &BytesStart) -> HashMap<String, String> {
    e.attributes().flatten().map(|a| (String::from_utf8_lossy(a.key.as_ref()).into_owned(), a.unescape_value().map(|v| v.into_owned()).unwrap_or_default())).collect()
}

fn win(p: &str) -> String {
    if cfg!(windows) {
        p.replace('/', "\\")
    } else {
        p.to_string()
    }
}

/// Seconds per beat to beats per minute (a value that is not a plausible tempo is no tempo).
fn bpm_of(spb: &str) -> Option<f64> {
    let s: f64 = spb.trim().parse().ok()?;
    if s <= 0.0 {
        return None;
    }
    let b = 60.0 / s;
    (20.0..=400.0).contains(&b).then_some(b)
}

fn key_of(k: &str) -> String {
    k.trim().to_string()
}

/// Read `database.xml`, and the playlists in the folder beside it.
pub fn read(path: &Path) -> Result<Mixxx, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("the file could not be read: {e}"))?;
    let mut m = read_xml(std::io::BufReader::new(f))?;
    if let Some(dir) = path.parent() {
        m.playlists = playlists(dir);
    }
    Ok(m)
}

fn read_xml<R: std::io::BufRead>(src: R) -> Result<Mixxx, String> {
    let mut rd = Reader::from_reader(src);
    let mut m = Mixxx { label: "VirtualDJ".into(), ..Default::default() };
    let mut cur: Option<ImportRecord> = None;
    let mut grid_pos: Vec<f64> = Vec::new();
    let mut seen = false;
    let mut buf = Vec::new();
    loop {
        let ev = rd.read_event_into(&mut buf).map_err(|e| format!("this is not a VirtualDJ database: {e}"))?;
        match &ev {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => {
                let a = attrs(e);
                let get = |k: &str| a.get(k).map(|s| s.as_str()).unwrap_or("");
                let empty = matches!(ev, Event::Empty(_));
                match e.name().as_ref() {
                    b"VirtualDJ_Database" => seen = true,
                    b"Song" => {
                        if let Some(r) = cur.take() {
                            m.tracks.push(r);
                        }
                        let p = get("FilePath");
                        let mut r = ImportRecord { original_path: p.to_string(), path: win(p), ..Default::default() };
                        r.title = Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        grid_pos.clear();
                        if empty {
                            m.tracks.push(r);
                        } else {
                            cur = Some(r);
                        }
                    }
                    b"Tags" => {
                        if let Some(r) = cur.as_mut() {
                            if !get("Title").trim().is_empty() {
                                r.title = get("Title").trim().into();
                            }
                            r.artist = get("Author").trim().into();
                            r.album = get("Album").trim().into();
                            r.genre = get("Genre").trim().into();
                            r.label = get("Label").trim().into();
                            r.remixer = get("Remix").trim().into();
                            r.comment = get("Comment").trim().into();
                            r.year = get("Year").trim().parse().ok().filter(|y: &i64| *y > 1900);
                            r.track_no = get("TrackNumber").trim().parse().ok().filter(|n: &i64| *n > 0);
                            if !get("Key").trim().is_empty() {
                                r.key = key_of(get("Key"));
                            }
                            if let Some(b) = bpm_of(get("Bpm")) {
                                r.bpm = Some(b);
                            }
                        }
                    }
                    b"Infos" => {
                        if let Some(r) = cur.as_mut() {
                            r.length_s = get("SongLength").trim().parse::<f64>().ok().filter(|s| *s > 0.0);
                            r.play_count = get("PlayCount").trim().parse().unwrap_or(0);
                            r.bitrate_kbps = get("Bitrate").trim().parse::<i64>().ok().filter(|b| *b > 0);
                            r.first_imported = get("FirstSeen").trim().parse::<i64>().ok().filter(|s| *s > 0).map(|s| s * 1000);
                            r.last_played = get("LastPlay").trim().parse::<i64>().ok().filter(|s| *s > 0).map(|s| s * 1000);
                        }
                    }
                    b"Scan" => {
                        if let Some(r) = cur.as_mut() {
                            // the scan's own tempo and key fill in what the tags did not say
                            if r.bpm.is_none() {
                                r.bpm = bpm_of(get("Bpm"));
                            }
                            if r.key.is_empty() && !get("Key").trim().is_empty() {
                                r.key = key_of(get("Key"));
                            }
                        }
                    }
                    b"Poi" => {
                        let Some(r) = cur.as_mut() else { continue };
                        let Ok(pos) = get("Pos").trim().parse::<f64>() else { continue };
                        let ms = pos * 1000.0;
                        match get("Type") {
                            "beatgrid" => {
                                grid_pos.push(ms);
                                if grid_pos.len() == 1 {
                                    if let Some(b) = r.bpm {
                                        r.grid = Some(ImportGrid { kind: "constant".into(), bpm: b, offset_ms: ms, locked: false, anchors: Vec::new() });
                                    }
                                }
                            }
                            "cue" => {
                                let num = get("Num").trim().parse::<i64>().unwrap_or(0);
                                // VirtualDJ numbers its hot cues from 1; Crate's slots start at 0
                                let slot = (1..=8).contains(&num).then_some(num - 1);
                                r.cues.push(ImportCue { kind: "cue".into(), slot, name: get("Name").to_string(), pos_ms: ms, len_ms: None });
                                r.positions_unverified = true;
                            }
                            "loop" => {
                                let len = get("Size").trim().parse::<f64>().ok().map(|s| s * 1000.0).filter(|l| *l > 0.0);
                                let num = get("Num").trim().parse::<i64>().unwrap_or(0);
                                let slot = (1..=8).contains(&num).then_some(num - 1);
                                r.cues.push(ImportCue { kind: "loop".into(), slot, name: get("Name").to_string(), pos_ms: ms, len_ms: len });
                                r.positions_unverified = true;
                            }
                            "automix" => {
                                let kind = match get("Point") {
                                    "realStart" | "cutStart" => Some("load"),
                                    "fadeStart" => Some("fadein"),
                                    "fadeEnd" | "realEnd" | "cutEnd" => Some("fadeout"),
                                    _ => None,
                                };
                                if let Some(k) = kind {
                                    r.cues.push(ImportCue { kind: k.into(), slot: None, name: String::new(), pos_ms: ms, len_ms: None });
                                    r.positions_unverified = true;
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) if e.name().as_ref() == b"Song" => {
                if let Some(r) = cur.take() {
                    m.tracks.push(r);
                }
            }
            _ => {}
        }
        buf.clear();
    }
    if let Some(r) = cur.take() {
        m.tracks.push(r);
    }
    if !seen {
        return Err("this is not a VirtualDJ database (no VirtualDJ_Database element)".into());
    }
    Ok(m)
}

/// The playlists beside the database: `Folders\*.vdjfolder` (XML, the list's name is the file's name) and any `.m3u` / `.m3u8` in `Folders` or `Playlists`.
fn playlists(dir: &Path) -> Vec<List> {
    let mut out = Vec::new();
    for sub in ["Folders", "Playlists"] {
        let Ok(rd) = std::fs::read_dir(dir.join(sub)) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for f in files {
            let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let name = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let Ok(bytes) = std::fs::read(&f) else { continue };
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let paths = match ext.as_str() {
                "vdjfolder" => vdjfolder_paths(&text),
                "m3u" | "m3u8" => text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(win).collect(),
                _ => continue,
            };
            out.push(List { name, paths });
        }
    }
    out
}

fn vdjfolder_paths(text: &str) -> Vec<String> {
    let mut rd = Reader::from_str(text);
    let mut out = Vec::new();
    let mut buf = Vec::new();
    while let Ok(ev) = rd.read_event_into(&mut buf) {
        match &ev {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) if e.name().as_ref().eq_ignore_ascii_case(b"song") => {
                let a = attrs(e);
                if let Some(p) = a.get("path").or_else(|| a.get("FilePath")).filter(|p| !p.is_empty()) {
                    out.push(win(p));
                }
            }
            _ => {}
        }
        buf.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DB: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<VirtualDJ_Database Version="8.5">
 <Song FilePath="C:\Music\Alpha.mp3" FileSize="1234">
  <Tags Author="Ann" Title="Alpha" Genre="House" Year="2019" Bpm="0.483871" Key="8A" Comment="warm"/>
  <Infos SongLength="238.5" FirstSeen="1600000000" LastPlay="1700000000" PlayCount="7" Bitrate="320"/>
  <Scan Version="800" Bpm="0.483871" Key="8A"/>
  <Poi Pos="0.412" Type="beatgrid"/>
  <Poi Pos="30.5" Type="cue" Num="1" Name="Drop"/>
  <Poi Pos="60" Type="loop" Num="2" Size="7.74"/>
  <Poi Pos="200" Type="automix" Point="fadeStart"/>
 </Song>
 <Song FilePath="C:\Music\Beta.flac"><Tags Title="Beta"/></Song>
</VirtualDJ_Database>"#;

    #[test]
    fn songs_tags_tempo_history_grid_and_cues_are_read() {
        let m = read_xml(DB.as_bytes()).unwrap();
        assert_eq!(m.tracks.len(), 2);
        let a = &m.tracks[0];
        assert_eq!((a.title.as_str(), a.artist.as_str(), a.genre.as_str(), a.year), ("Alpha", "Ann", "House", Some(2019)));
        assert!((a.bpm.unwrap() - 124.0).abs() < 0.01, "{:?}", a.bpm);
        assert_eq!(a.key, "8A");
        assert_eq!((a.play_count, a.bitrate_kbps, a.first_imported, a.last_played), (7, Some(320), Some(1_600_000_000_000), Some(1_700_000_000_000)));
        assert_eq!(a.length_s, Some(238.5));
        let g = a.grid.as_ref().unwrap();
        assert!((g.offset_ms - 412.0).abs() < 1e-6 && (g.bpm - 124.0).abs() < 0.01);
        assert_eq!(a.cues.len(), 3);
        assert_eq!((a.cues[0].kind.as_str(), a.cues[0].slot, a.cues[0].pos_ms), ("cue", Some(0), 30500.0));
        assert_eq!((a.cues[1].kind.as_str(), a.cues[1].slot, a.cues[1].len_ms), ("loop", Some(1), Some(7740.0)));
        assert_eq!(a.cues[2].kind, "fadein");
        assert_eq!(m.tracks[1].title, "Beta");
        assert!(m.tracks[1].bpm.is_none());
    }

    #[test]
    fn a_file_that_is_not_a_virtualdj_database_is_refused() {
        assert!(read_xml("<other/>".as_bytes()).is_err());
    }

    #[test]
    fn a_vdjfolder_lists_its_songs_in_order() {
        let t = r#"<VirtualFolder NoDuplicates="no"><song path="C:\M\a.mp3" artist="x"/><song path="C:\M\b.mp3"/></VirtualFolder>"#;
        assert_eq!(vdjfolder_paths(t), vec![win(r"C:\M\a.mp3"), win(r"C:\M\b.mp3")]);
    }
}
