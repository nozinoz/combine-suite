//! EDT-052/053 and EDT-047: the song facts the library has no column for (Composer, Colour, Grouping, Tags) and the song image, kept by Crate in its own
//! small text file next to the library: one line per value, `<song id in hex>\t<name>\t<value>`. Nothing here touches the music file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "song-extras.tsv";
pub const NAMES: [&str; 5] = ["composer", "colour", "grouping", "tags", "image"];

fn hex(u: &[u8; 16]) -> String {
    u.iter().map(|b| format!("{b:02x}")).collect()
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

fn read_all(dir: &Path) -> BTreeMap<(String, String), String> {
    let mut m = BTreeMap::new();
    if let Ok(t) = std::fs::read_to_string(dir.join(FILE)) {
        for l in t.lines() {
            let mut p = l.splitn(3, '\t');
            if let (Some(u), Some(n), Some(v)) = (p.next(), p.next(), p.next()) {
                m.insert((u.to_string(), n.to_string()), v.to_string());
            }
        }
    }
    m
}

fn write_all(dir: &Path, m: &BTreeMap<(String, String), String>) -> Result<(), String> {
    let mut out = String::new();
    for ((u, n), v) in m {
        out += &format!("{u}\t{n}\t{v}\n");
    }
    // a whole new file then a rename, so a crash never leaves half a file
    let tmp = dir.join(format!("{FILE}.part"));
    std::fs::write(&tmp, out).map_err(|e| format!("could not save the song facts: {e}"))?;
    std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| format!("could not save the song facts: {e}"))
}

/// One song's values by name ("composer", "colour", "grouping", "tags", "image").
pub fn get(dir: &Path, uid: &[u8; 16]) -> BTreeMap<String, String> {
    let u = hex(uid);
    read_all(dir).into_iter().filter(|((k, _), _)| *k == u).map(|((_, n), v)| (n, v)).collect()
}

/// Set one value; an empty value removes it.
pub fn set(dir: &Path, uid: &[u8; 16], name: &str, value: &str) -> Result<(), String> {
    let mut m = read_all(dir);
    let k = (hex(uid), name.to_string());
    let v = clean(value.trim());
    if v.is_empty() {
        m.remove(&k);
    } else {
        m.insert(k, v);
    }
    write_all(dir, &m)
}

/// Where a song image is kept: copied into the library folder so it survives the original being moved.
pub fn keep_image(dir: &Path, uid: &[u8; 16], src: &Path) -> Result<PathBuf, String> {
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
    let folder = dir.join("song-images");
    std::fs::create_dir_all(&folder).map_err(|e| format!("could not make the image folder: {e}"))?;
    let dest = folder.join(format!("{}.{ext}", hex(uid)));
    std::fs::copy(src, &dest).map_err(|e| format!("could not keep the image: {e}"))?;
    Ok(dest)
}

/// Persist downloaded cover-art bytes into `<dir>/song-images/<uid>.<ext>` atomically.
pub fn keep_image_bytes(dir: &Path, uid: &[u8; 16], ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let clean_ext = if ext.eq_ignore_ascii_case("png") { "png" } else { "jpg" };
    let folder = dir.join("song-images");
    std::fs::create_dir_all(&folder).map_err(|e| format!("could not make the image folder: {e}"))?;
    let dest = folder.join(format!("{}.{clean_ext}", hex(uid)));
    let tmp = folder.join(format!("{}.{clean_ext}.tmp", hex(uid)));
    std::fs::write(&tmp, bytes).map_err(|e| format!("could not write the image: {e}"))?;
    std::fs::rename(&tmp, &dest).map_err(|e| format!("could not save the image: {e}"))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_kept_per_song_and_an_empty_value_removes_it() {
        let d = std::env::temp_dir().join(format!("crate-extras-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = ([1u8; 16], [2u8; 16]);
        set(&d, &a, "tags", "vocal, groovy").unwrap();
        set(&d, &b, "tags", "dub").unwrap();
        set(&d, &a, "colour", "Amber").unwrap();
        assert_eq!(get(&d, &a).get("tags").map(String::as_str), Some("vocal, groovy"));
        assert_eq!(get(&d, &b).get("tags").map(String::as_str), Some("dub"));
        set(&d, &a, "tags", "").unwrap();
        assert!(get(&d, &a).get("tags").is_none());
        assert_eq!(get(&d, &a).get("colour").map(String::as_str), Some("Amber"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
