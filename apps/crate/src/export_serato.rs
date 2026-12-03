//! Q-37: the Serato crates Export writes, as NEW files in `<export folder>/_Serato_/Subcrates/` (never Serato's own `_Serato_` folder: the destination checks of
//! `export_write` refuse it). A crate is a binary tag stream: each entry is a 4-byte tag name and a 4-byte big-endian length, then the value; text is UTF-16-BE
//! with no terminator. The layout is the one third-party readers and writers use (serato-tools, the Scratch Live notes); Serato's own acceptance of it is unverified,
//! so the user opens the stick in Serato once before a gig. Track paths are stored without a drive letter, with "/" separators, relative to the drive root.
//! A sub-crate is its own file named "<parent>%%<child>.crate". The gig is a crate with its numbered playlists as sub-crates.

use crate::export_write::{safe, Plan};
use std::collections::HashMap;

const VERSION: &str = "1.0/Serato ScratchLive Crate";
/// the columns a crate shows, in this order (the Scratch Live default set)
const COLUMNS: [&str; 9] = ["song", "playCount", "artist", "bpm", "key", "album", "length", "comment", "added"];

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect()
}

fn tag(name: &str, value: &[u8]) -> Vec<u8> {
    let mut v = name.as_bytes().to_vec();
    v.extend((value.len() as u32).to_be_bytes());
    v.extend(value);
    v
}

/// A track path as a crate stores it: no drive letter, "/" separators, no leading slash.
pub fn rel_path(p: &str) -> String {
    let p = p.replace('\\', "/");
    let p = match p.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => &p[2..],
        _ => &p[..],
    };
    p.trim_start_matches('/').to_string()
}

/// The bytes of one crate holding `paths` (already in the stored form), in order.
pub fn crate_bytes(paths: &[String]) -> Vec<u8> {
    let mut out = tag("vrsn", &utf16(VERSION));
    out.extend(tag("osrt", &[tag("tvcn", &utf16("key")), tag("brev", &[0u8])].concat()));
    for c in COLUMNS {
        out.extend(tag("ovct", &[tag("tvcn", &utf16(c)), tag("tvcw", &utf16("0"))].concat()));
    }
    for p in paths {
        out.extend(tag("otrk", &tag("ptrk", &utf16(p))));
    }
    out
}

/// A crate's name as a file stem: nothing a file system refuses, and no "%%" of its own (that is the separator between parent and child).
pub fn crate_name(n: &str) -> String {
    safe(&n.replace("%%", "%"))
}

/// Writes the crates of `plan` into `<root>/_Serato_/Subcrates` (new files only) and a gig sheet per gig at `root`; returns the files made.
/// `rel` maps a track's own path to its copy under `root` (relative form), when copying is on.
pub fn write(plan: &Plan, root: &std::path::Path, rel: &HashMap<String, String>) -> Result<usize, String> {
    let dir = root.join("_Serato_").join("Subcrates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    let mut files = 0;
    let stored = |t: &crate::export_write::Track| -> String {
        match rel.get(&t.path) {
            Some(r) => rel_path(&root.join(r).display().to_string()),
            None => rel_path(&t.path),
        }
    };
    let mut put = |stem: &str, ext: &str, body: &[u8], to: &std::path::Path| -> Result<(), String> {
        let (mut f, _) = crate::export_write::new_file(to, stem, ext)?;
        std::io::Write::write_all(&mut f, body).map_err(|e| format!("{stem}{ext} could not be written: {e}"))?;
        files += 1;
        Ok(())
    };
    for g in &plan.gigs {
        let parent = crate_name(&g.root);
        put(&parent, ".crate", &crate_bytes(&[]), &dir)?;
        let mut sheet = format!("{}\r\n\r\n", g.root);
        for (num, l) in &g.lists {
            let paths: Vec<String> = l.tracks.iter().filter(|t| !t.path.is_empty()).map(|t| stored(t)).collect();
            put(&format!("{parent}%%{}", crate_name(&format!("{num:02} {}", l.name))), ".crate", &crate_bytes(&paths), &dir)?;
            sheet.push_str(&format!("{num:02}  {}{}  ({} {})\r\n", if l.times.is_empty() { String::new() } else { format!("{}  ", l.times) }, l.name, l.tracks.len(), if l.tracks.len() == 1 { "track" } else { "tracks" }));
        }
        put(&format!("{} - Gig sheet", g.root), ".txt", sheet.as_bytes(), root)?;
    }
    for l in &plan.playlists {
        let paths: Vec<String> = l.tracks.iter().filter(|t| !t.path.is_empty()).map(|t| stored(t)).collect();
        put(&crate_name(&l.name), ".crate", &crate_bytes(&paths), &dir)?;
    }
    Ok(files)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Reads a crate back: its version string and the track paths, by the same framing (name, big-endian length, value).
    pub fn read(b: &[u8]) -> (String, Vec<String>) {
        fn text(v: &[u8]) -> String {
            String::from_utf16(&v.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()).unwrap()
        }
        let (mut i, mut vrsn, mut tracks) = (0, String::new(), Vec::new());
        while i < b.len() {
            let name = std::str::from_utf8(&b[i..i + 4]).unwrap().to_string();
            let len = u32::from_be_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
            let val = &b[i + 8..i + 8 + len];
            match name.as_str() {
                "vrsn" => vrsn = text(val),
                "otrk" => {
                    assert_eq!(&val[0..4], b"ptrk");
                    let l = u32::from_be_bytes(val[4..8].try_into().unwrap()) as usize;
                    assert_eq!(l + 8, val.len());
                    tracks.push(text(&val[8..]));
                }
                _ => {}
            }
            i += 8 + len;
        }
        (vrsn, tracks)
    }

    #[test]
    fn a_crate_is_framed_as_serato_reads_it() {
        let b = crate_bytes(&["Users/me/Music/é a.mp3".to_string(), "x.flac".to_string()]);
        assert_eq!(&b[0..4], b"vrsn");
        assert_eq!(u32::from_be_bytes(b[4..8].try_into().unwrap()), 56, "the version string is 28 UTF-16 characters");
        let (v, t) = read(&b);
        assert_eq!(v, "1.0/Serato ScratchLive Crate");
        assert_eq!(t, ["Users/me/Music/é a.mp3", "x.flac"]);
        assert_eq!(read(&crate_bytes(&[])).1.len(), 0);
    }

    #[test]
    fn paths_are_relative_to_the_drive_root_and_names_keep_the_separator_for_children_only() {
        assert_eq!(rel_path("C:\\Users\\me\\Music\\a.mp3"), "Users/me/Music/a.mp3");
        assert_eq!(rel_path("E:/Crate export/Music/0001 a.mp3"), "Crate export/Music/0001 a.mp3");
        assert_eq!(rel_path("/already/rel.mp3"), "already/rel.mp3");
        assert_eq!(crate_name("Wed%%ding: 6/Dec"), "Wed%ding_ 6_Dec");
    }
}
