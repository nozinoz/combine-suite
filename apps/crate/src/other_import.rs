//! Q-46 (B, C): the other sources of Import, all read only. "Something else…": an M3U / M3U8 list, a plain text list of paths, and a rekordbox XML file (tracks with their cue marks and
//! tempo, and the playlists). Serato: the crate files in the `_Serato_\Subcrates` folder the user picks (the songs they list, read from the files themselves) and the cue tags those files carry.
//! Nothing here writes: the picked file or folder is only read, and the songs' audio files are only opened for reading.

use crate::mixxx_import::{List, Mixxx};
use combine_library::api::{ImportCue, ImportGrid, ImportRecord};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// "%20" and the like back to text (bytes that are not valid UTF-8 are kept as they are).
fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn win(p: &str) -> String {
    if cfg!(windows) {
        p.replace('/', "\\")
    } else {
        p.to_string()
    }
}

/// A path as a file URI or plain text, on this machine's slashes.
fn path_of(s: &str) -> String {
    let s = s.trim();
    for pre in ["file://localhost/", "file:///"] {
        if let Some(r) = s.strip_prefix(pre) {
            return win(&pct_decode(r));
        }
    }
    win(s)
}

fn absolute(p: &str) -> bool {
    p.starts_with('/') || p.starts_with('\\') || p.as_bytes().get(1) == Some(&b':')
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// rekordbox on this computer: its library (`master.db`) or an XML file it exported.
pub fn read_rekordbox_any(path: &Path) -> Result<Mixxx, String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")) {
        read_rekordbox(path)
    } else {
        crate::rb_db::read(path)
    }
}

/// What `read` accepts: an M3U / M3U8, a text list of paths, or a rekordbox XML file.
pub fn read(path: &Path) -> Result<Mixxx, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let m = match ext.as_str() {
        "m3u" | "m3u8" | "txt" => read_list(path)?,
        "xml" => read_rekordbox(path)?,
        _ => return Err("Only an M3U, M3U8, text list or rekordbox XML file can be imported from here.".into()),
    };
    if m.tracks.is_empty() {
        return Err("No songs were found in this file.".into());
    }
    Ok(m)
}

fn read_list(path: &Path) -> Result<Mixxx, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("the file could not be read: {e}"))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let dir = path.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    let mut m = Mixxx { label: "List file".into(), ..Default::default() };
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut list = List { name: stem(path), paths: Vec::new() };
    let mut info: Option<(f64, String)> = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(r) = line.strip_prefix("#EXTINF:") {
            let (secs, title) = r.split_once(',').unwrap_or((r, ""));
            info = Some((secs.trim().parse().unwrap_or(-1.0), title.trim().to_string()));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let mut p = path_of(line);
        if !absolute(&p) {
            p = dir.join(&p).display().to_string();
        }
        let idx = *seen.entry(p.clone()).or_insert_with(|| {
            let mut r = ImportRecord { original_path: line.to_string(), path: p.clone(), ..Default::default() };
            if let Some((secs, t)) = info.take() {
                r.length_s = Some(secs).filter(|s| *s > 0.0);
                match t.split_once(" - ") {
                    Some((a, t)) => (r.artist, r.title) = (a.trim().into(), t.trim().into()),
                    None => r.title = t,
                }
            }
            if r.title.is_empty() {
                r.title = stem(Path::new(&p));
            }
            m.tracks.push(r);
            m.tracks.len() - 1
        });
        info = None;
        list.paths.push(m.tracks[idx].path.clone());
    }
    m.playlists.push(list);
    Ok(m)
}

fn attrs(e: &BytesStart) -> HashMap<String, String> {
    e.attributes().flatten().map(|a| (String::from_utf8_lossy(a.key.as_ref()).into_owned(), a.unescape_value().map(|v| v.into_owned()).unwrap_or_default())).collect()
}

fn read_rekordbox(path: &Path) -> Result<Mixxx, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("the file could not be read: {e}"))?;
    let mut rd = Reader::from_reader(std::io::BufReader::new(f));
    let mut m = Mixxx { label: "rekordbox XML".into(), ..Default::default() };
    let (mut in_coll, mut cur): (bool, Option<usize>) = (false, None);
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut tempos: Vec<(f64, f64)> = Vec::new();
    let mut list: Option<List> = None;
    let mut buf = Vec::new();
    loop {
        let ev = rd.read_event_into(&mut buf).map_err(|e| format!("this is not a rekordbox XML file: {e}"))?;
        let (e, empty) = match &ev {
            Event::Start(e) => (Some(e), false),
            Event::Empty(e) => (Some(e), true),
            Event::End(e) => {
                match e.name().as_ref() {
                    b"COLLECTION" => in_coll = false,
                    b"TRACK" if in_coll => {
                        finish_grid(&mut m, cur.take(), &mut tempos);
                    }
                    b"NODE" => {
                        if let Some(l) = list.take() {
                            m.playlists.push(l);
                        }
                    }
                    _ => {}
                }
                (None, false)
            }
            Event::Eof => break,
            _ => (None, false),
        };
        if let Some(e) = e {
            let a = attrs(e);
            let get = |k: &str| a.get(k).map(|s| s.as_str()).unwrap_or("");
            match e.name().as_ref() {
                b"COLLECTION" => in_coll = !empty,
                b"TRACK" if in_coll => {
                    let mut r = ImportRecord { title: get("Name").trim().into(), artist: get("Artist").trim().into(), album: get("Album").trim().into(), genre: get("Genre").trim().into(), comment: get("Comments").trim().into(), key: get("Tonality").trim().into(), ..Default::default() };
                    let loc = get("Location");
                    r.original_path = loc.to_string();
                    r.path = path_of(loc);
                    r.length_s = get("TotalTime").parse::<f64>().ok().filter(|s| *s > 0.0);
                    r.bpm = get("AverageBpm").parse::<f64>().ok().filter(|b| *b > 0.0);
                    r.year = get("Year").parse().ok().filter(|y: &i64| *y > 1900);
                    r.rating = get("Rating").parse::<i64>().ok().map(|x| (x + 25) / 51).filter(|x| (1..=5).contains(x));
                    r.play_count = get("PlayCount").parse().unwrap_or(0);
                    r.bitrate_kbps = get("BitRate").parse::<i64>().ok().filter(|b| *b > 0);
                    r.first_imported = (get("DateAdded").len() == 10).then(|| crate::mixxx_import::parse_ms(&format!("{} 00:00:00", get("DateAdded")))).flatten();
                    if r.title.is_empty() {
                        r.title = stem(Path::new(&r.path));
                    }
                    if r.path.is_empty() {
                        r.path = String::new();
                    }
                    let idx = m.tracks.len();
                    m.tracks.push(r);
                    ids.insert(get("TrackID").to_string(), idx);
                    if empty {
                        tempos.clear();
                    } else {
                        cur = Some(idx);
                        tempos.clear();
                    }
                }
                b"TEMPO" if cur.is_some() => {
                    if let (Ok(t), Ok(b)) = (get("Inizio").parse::<f64>(), get("Bpm").parse::<f64>()) {
                        tempos.push((t * 1000.0, b));
                    }
                }
                b"POSITION_MARK" if cur.is_some() => {
                    let (Ok(start), ty) = (get("Start").parse::<f64>(), get("Type").parse::<i64>().unwrap_or(0)) else { continue };
                    let (start_ms, num) = (start * 1000.0, get("Num").parse::<i64>().unwrap_or(-1));
                    let end = get("End").parse::<f64>().ok().map(|e| e * 1000.0 - start_ms).filter(|l| *l > 0.0);
                    let slot = Some(num).filter(|n| (0..8).contains(n));
                    let (kind, len) = match ty {
                        0 => ("cue", None),
                        1 => ("fadein", None),
                        2 => ("fadeout", None),
                        3 => ("load", None),
                        4 => ("loop", end),
                        _ => continue,
                    };
                    let r = &mut m.tracks[cur.unwrap()];
                    r.cues.push(ImportCue { kind: kind.into(), slot, name: get("Name").to_string(), pos_ms: start_ms, len_ms: len });
                    r.positions_unverified = true;
                }
                // a playlist is a NODE of Type 1; a folder (Type 0) is not a list of its own
                b"NODE" if get("Type") == "1" => {
                    let l = List { name: get("Name").to_string(), paths: Vec::new() };
                    if empty {
                        m.playlists.push(l);
                    } else {
                        list = Some(l);
                    }
                }
                b"TRACK" => {
                    if let Some(l) = list.as_mut() {
                        let key = get("Key");
                        if let Some(i) = ids.get(key) {
                            l.paths.push(m.tracks[*i].path.clone());
                        } else if key.contains(':') || key.starts_with("file:") {
                            l.paths.push(path_of(key));
                        }
                    }
                }
                _ => {}
            }
        }
        buf.clear();
    }
    Ok(m)
}

/// One TEMPO (or several of the same tempo) is a constant grid.
fn finish_grid(m: &mut Mixxx, idx: Option<usize>, tempos: &mut Vec<(f64, f64)>) {
    if let (Some(i), Some(&(t0, b0))) = (idx, tempos.first()) {
        if tempos.iter().all(|(_, b)| (b - b0).abs() < 1e-6) {
            m.tracks[i].grid = Some(ImportGrid { kind: "constant".into(), bpm: b0, offset_ms: t0, locked: false, anchors: Vec::new() });
        }
    }
    tempos.clear();
}

// ---- Serato

fn utf16be(d: &[u8]) -> String {
    let u: Vec<u16> = d.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u)
}

/// The records of a Serato file: a 4-letter tag, a big-endian u32 length and the data.
fn records(mut d: &[u8]) -> Vec<(String, &[u8])> {
    let mut out = Vec::new();
    while d.len() >= 8 {
        let n = u32::from_be_bytes([d[4], d[5], d[6], d[7]]) as usize;
        if 8 + n > d.len() {
            break;
        }
        out.push((String::from_utf8_lossy(&d[..4]).into_owned(), &d[8..8 + n]));
        d = &d[8 + n..];
    }
    out
}

/// The song paths of one `.crate` file (as Serato wrote them: from the root of the drive, without its letter).
pub fn crate_paths(bytes: &[u8]) -> Vec<String> {
    records(bytes).into_iter().filter(|(t, _)| t == "otrk").flat_map(|(_, d)| records(d).into_iter().filter(|(t, _)| t == "ptrk").map(|(_, p)| utf16be(p)).collect::<Vec<_>>()).collect()
}

/// The folder with the crate files: the picked folder, or its `Subcrates` folder.
fn crates_dir(dir: &Path) -> PathBuf {
    let sub = dir.join("Subcrates");
    if sub.is_dir() {
        sub
    } else {
        dir.to_path_buf()
    }
}

/// Reads Serato's crates from `_Serato_` (or its Subcrates folder). The songs are the ones the crates list, with their tags and Serato cue tags read from the files (only read).
pub fn read_serato(dir: &Path) -> Result<Mixxx, String> {
    let cd = crates_dir(dir);
    let drive: String = dir.to_string_lossy().chars().take(2).collect::<String>();
    let drive = if drive.ends_with(':') { drive } else { "C:".to_string() };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&cd).map_err(|e| format!("the folder could not be read: {e}"))?.flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("crate"))).collect();
    files.sort();
    let mut m = Mixxx { label: "Serato crates".into(), ..Default::default() };
    let mut seen: HashMap<String, usize> = HashMap::new();
    for f in files {
        let bytes = std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        let mut list = List { name: stem(&f).replace("%%", " / "), paths: Vec::new() };
        for p in crate_paths(&bytes) {
            let full = win(&format!("{drive}/{}", p.trim_start_matches('/')));
            let idx = *seen.entry(full.clone()).or_insert_with(|| {
                let fp = Path::new(&full);
                let mut r = if fp.is_file() { crate::setup_scan::import_record(fp, fp) } else { ImportRecord { title: stem(fp), path: full.clone(), original_path: full.clone(), ..Default::default() } };
                r.original_path = p.clone();
                r.cues = crate::export_tags::read_markers(fp);
                r.positions_unverified = !r.cues.is_empty();
                m.tracks.push(r);
                m.tracks.len() - 1
            });
            list.paths.push(m.tracks[idx].path.clone());
        }
        m.crates.push(list);
    }
    if m.crates.is_empty() {
        return Err("No Serato crates were found in this folder.".into());
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crate-other-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_m3u8_gives_songs_with_their_info_a_relative_path_and_one_list() {
        let d = temp("m3u");
        let f = d.join("Warm up.m3u8");
        std::fs::write(&f, "\u{feff}#EXTM3U\n#EXTINF:200,A - One\nC:/Music/a.mp3\n\n#EXTINF:-1,Two\nsub/b.flac\nC:/Music/a.mp3\n").unwrap();
        let m = read(&f).unwrap();
        assert_eq!(m.tracks.len(), 2, "a path listed twice is one song");
        assert_eq!((m.tracks[0].artist.as_str(), m.tracks[0].title.as_str(), m.tracks[0].length_s), ("A", "One", Some(200.0)));
        assert_eq!((m.tracks[1].title.as_str(), m.tracks[1].length_s), ("Two", None));
        assert_eq!(m.tracks[1].path, win(&d.join("sub/b.flac").display().to_string()), "a relative path is taken from the list's folder");
        assert_eq!(m.playlists.len(), 1);
        assert_eq!((m.playlists[0].name.as_str(), m.playlists[0].paths.len()), ("Warm up", 3), "the list keeps its order and its repeat");
        // a text list of plain paths
        let t = d.join("x.txt");
        std::fs::write(&t, "C:\\Music\\z.mp3\r\n").unwrap();
        assert_eq!(read(&t).unwrap().tracks[0].title, "z");
        assert!(read(&d.join("other.bin")).is_err());
        std::fs::write(d.join("empty.m3u"), "#EXTM3U\n").unwrap();
        assert!(read(&d.join("empty.m3u")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_rekordbox_xml_gives_tracks_cues_a_grid_and_playlists() {
        let d = temp("rb");
        let f = d.join("rekordbox.xml");
        std::fs::write(
            &f,
            r#"<?xml version="1.0" encoding="UTF-8" ?>
<DJ_PLAYLISTS Version="1.0.0"><PRODUCT Name="rekordbox"/>
<COLLECTION Entries="2">
<TRACK TrackID="1" Name="One &amp; Co" Artist="A" Album="Alb" Genre="House" TotalTime="200" AverageBpm="124.00" Rating="204" PlayCount="3" Tonality="Am" Location="file://localhost/C:/Music/One%20a.mp3">
<TEMPO Inizio="0.250" Bpm="124.00" Metro="4/4" Battito="1"/><TEMPO Inizio="30.0" Bpm="124.00" Metro="4/4" Battito="1"/>
<POSITION_MARK Name="Drop" Type="0" Start="61.000" Num="2"/><POSITION_MARK Name="" Type="0" Start="1.5" Num="-1"/><POSITION_MARK Name="L" Type="4" Start="10.000" End="12.000" Num="-1"/>
</TRACK>
<TRACK TrackID="2" Name="Two" Location="file://localhost/C:/Music/b.flac"/>
</COLLECTION>
<PLAYLISTS><NODE Type="0" Name="ROOT" Count="2"><NODE Name="Gig" Type="0" Count="1"><NODE Name="Warm" Type="1" KeyType="0" Entries="2"><TRACK Key="2"/><TRACK Key="1"/></NODE></NODE><NODE Name="Empty" Type="1" KeyType="0" Entries="0"/></NODE></PLAYLISTS></DJ_PLAYLISTS>"#,
        )
        .unwrap();
        let m = read(&f).unwrap();
        assert_eq!(m.tracks.len(), 2);
        let a = &m.tracks[0];
        assert_eq!((a.title.as_str(), a.artist.as_str(), a.rating, a.play_count, a.bpm, a.length_s, a.key.as_str()), ("One & Co", "A", Some(4), 3, Some(124.0), Some(200.0), "Am"));
        assert_eq!(a.path, win("C:/Music/One a.mp3"), "the file URI is decoded");
        let cues: Vec<(String, Option<i64>, i64, Option<i64>)> = a.cues.iter().map(|c| (c.kind.clone(), c.slot, c.pos_ms.round() as i64, c.len_ms.map(|l| l.round() as i64))).collect();
        assert_eq!(cues, [("cue".to_string(), Some(2), 61000, None), ("cue".to_string(), None, 1500, None), ("loop".to_string(), None, 10000, Some(2000))]);
        let g = a.grid.as_ref().unwrap();
        assert_eq!((g.kind.as_str(), g.bpm, g.offset_ms), ("constant", 124.0, 250.0));
        assert!(m.tracks[1].grid.is_none() && m.tracks[1].cues.is_empty());
        assert_eq!(m.playlists.len(), 2);
        assert_eq!((m.playlists[0].name.as_str(), m.playlists[0].paths.len()), ("Warm", 2));
        assert_eq!(m.playlists[0].paths[0], win("C:/Music/b.flac"));
        assert_eq!(m.playlists[1].paths.len(), 0);
        std::fs::write(d.join("bad.xml"), "<a><b></a>").unwrap();
        assert!(read(&d.join("bad.xml")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_flac_with_a_serato_cue_tag_reads_back_and_a_plain_file_gives_none() {
        let d = temp("flac");
        let f = d.join("a.flac");
        std::fs::write(&f, crate::export_tags::tests::flac_bytes()).unwrap();
        assert!(crate::export_tags::read_markers(&f).is_empty());
        let cue = crate::export_nml::Cue { name: "Intro".into(), kind: 0, start_ms: 1500.0, len_ms: 0.0, hotcue: 0 };
        crate::export_tags::write_copy(&f, &d, &[cue]).unwrap();
        let c = crate::export_tags::read_markers(&f);
        assert_eq!((c.len(), c[0].slot, c[0].pos_ms.round() as i64, c[0].name.as_str()), (1, Some(0), 1500, "Intro"));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn rec(tag: &str, data: &[u8]) -> Vec<u8> {
        let mut v = tag.as_bytes().to_vec();
        v.extend((data.len() as u32).to_be_bytes());
        v.extend(data);
        v
    }

    fn crate_file(paths: &[&str]) -> Vec<u8> {
        let u16be = |s: &str| s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect::<Vec<u8>>();
        let mut out = rec("vrsn", &u16be("1.0/Serato ScratchLive Crate"));
        for p in paths {
            out.extend(rec("otrk", &rec("ptrk", &u16be(p))));
        }
        out
    }

    #[test]
    fn serato_crates_are_read_with_their_songs_tags_and_cue_tags_and_nothing_is_written() {
        let d = temp("serato");
        let ser = d.join("_Serato_");
        std::fs::create_dir_all(ser.join("Subcrates")).unwrap();
        let music = d.join("Music");
        std::fs::create_dir_all(&music).unwrap();
        let mp3 = music.join("a.mp3");
        std::fs::write(&mp3, crate::export_tags::tests::mp3_bytes()).unwrap();
        // a cue tag as the Serato export writes it
        let cue = crate::export_nml::Cue { name: "Drop".into(), kind: 0, start_ms: 61000.0, len_ms: 0.0, hotcue: 3 };
        crate::export_tags::write_copy(&mp3, &d, &[cue]).unwrap();
        let rel = |p: &Path| p.display().to_string().replace('\\', "/");
        // the crate lists the path from the root of the drive (the temp folder is on one)
        let drive_less = rel(&mp3).split_once(':').map(|x| x.1.to_string()).unwrap_or_else(|| rel(&mp3));
        std::fs::write(ser.join("Subcrates").join("Gig%%Warm.crate"), crate_file(&[&drive_less, "/Music/missing.mp3"])).unwrap();
        std::fs::write(ser.join("Subcrates").join("Empty.crate"), crate_file(&[])).unwrap();
        let before = std::fs::read(&mp3).unwrap();
        let m = read_serato(&ser).unwrap();
        assert_eq!(std::fs::read(&mp3).unwrap(), before, "the song file is only read");
        let names: Vec<&str> = m.crates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Empty", "Gig / Warm"]);
        assert_eq!(m.crates[1].paths.len(), 2);
        assert_eq!(m.tracks.len(), 2);
        let t = &m.tracks[0];
        assert_eq!(t.cues.len(), 1);
        assert_eq!((t.cues[0].slot, t.cues[0].pos_ms.round() as i64, t.cues[0].name.as_str()), (Some(3), 61000, "Drop"));
        assert!(m.tracks[1].cues.is_empty() && m.tracks[1].title == "missing");
        assert!(read_serato(&d.join("nothing")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
