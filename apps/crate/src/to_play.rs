//! The To play list: what the DJ means to play next. One song per line in `to-play.txt` in Crate's folder (the song's id as hex), in order. The list is plain
//! text so Harvesta can read the same file from Crate's folder; Crate only writes this one file.
use std::path::{Path, PathBuf};

pub fn file(library: &Path) -> PathBuf {
    library.join("to-play.txt")
}

fn hex(u: &[u8; 16]) -> String {
    u.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<[u8; 16]> {
    let s = s.trim();
    if s.len() != 32 {
        return None;
    }
    let mut o = [0u8; 16];
    for (i, b) in o.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(o)
}

pub fn load(library: &Path) -> Vec<[u8; 16]> {
    std::fs::read_to_string(file(library)).map(|t| t.lines().filter_map(unhex).collect()).unwrap_or_default()
}

pub fn save(library: &Path, list: &[[u8; 16]]) -> Result<(), String> {
    let text: String = list.iter().map(|u| format!("{}\n", hex(u))).collect();
    let part = file(library).with_extension("txt.part");
    std::fs::write(&part, text).map_err(|e| e.to_string())?;
    std::fs::rename(&part, file(library)).map_err(|e| e.to_string())
}

/// Add a song at the end (a song already on the list stays where it is).
pub fn add(list: &mut Vec<[u8; 16]>, uid: [u8; 16]) -> bool {
    if list.contains(&uid) {
        return false;
    }
    list.push(uid);
    true
}

/// Move the song at `from` so that it sits at `to` (both are places in the list).
pub fn move_to(list: &mut Vec<[u8; 16]>, from: usize, to: usize) {
    if from >= list.len() {
        return;
    }
    let u = list.remove(from);
    list.insert(to.min(list.len()), u);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_keeps_its_order_adds_once_moves_and_is_read_back() {
        let dir = std::env::temp_dir().join(format!("crate-toplay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut l = Vec::new();
        assert!(add(&mut l, [1; 16]));
        assert!(add(&mut l, [2; 16]));
        assert!(add(&mut l, [3; 16]));
        assert!(!add(&mut l, [2; 16]), "a song is on the list once");
        move_to(&mut l, 2, 0);
        assert_eq!(l, vec![[3; 16], [1; 16], [2; 16]]);
        save(&dir, &l).unwrap();
        assert_eq!(load(&dir), l);
        assert!(load(&dir.join("nothing")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
