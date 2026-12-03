//! Relink with the same mapping rule as the import (Q-8): which library songs are missing on disk but exist at their mapped path, and which
//! are missing with no rule covering them. `plan` only reads the library and asks whether files exist. `apply` (Q-9) writes the library's own
//! `relink`: it changes the song's record and never opens, moves or touches a music file. A relink onto a path another song already has is
//! refused with a line in the report and the rest go on.
use crate::nml::map::PathMap;
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, Uid, PAGE_MAX};
use combine_library::{LibraryHandle, Role};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RelinkPlan {
    /// (song, path now, path it would take)
    pub moves: Vec<(Uid, String, String)>,
    /// missing, a rule applies, but the mapped file is not there either
    pub still_missing: Vec<String>,
    /// missing and no rule covers the path: reported, left as it is
    pub unmapped: Vec<String>,
}

pub fn plan(songs: &[(Uid, String)], map: &PathMap, exists: &dyn Fn(&str) -> bool) -> RelinkPlan {
    let mut p = RelinkPlan::default();
    for (u, path) in songs {
        if exists(path) {
            continue;
        }
        match map.apply(path) {
            Some(n) if exists(&n) => p.moves.push((*u, path.clone(), n)),
            Some(_) => p.still_missing.push(path.clone()),
            None => p.unmapped.push(path.clone()),
        }
    }
    p
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub relinked: usize,
    /// the song already had that path
    pub unchanged: usize,
    /// (song's path now, the path asked for, why it was refused): nothing was written for these
    pub refused: Vec<(String, String, String)>,
}

pub fn apply(h: &LibraryHandle, moves: &[(Uid, String, String)]) -> Applied {
    let mut a = Applied::default();
    for (u, old, new) in moves {
        match h.relink(Role::Prep, *u, None, new) {
            Ok(s) if s.count == 0 => a.unchanged += 1,
            Ok(_) => a.relinked += 1,
            Err(e) => a.refused.push((old.clone(), new.clone(), e.plain.clone())),
        }
    }
    a
}

/// Every song's path, read page by page.
pub fn library_paths(h: &LibraryHandle) -> Result<Vec<(Uid, String)>, String> {
    let (mut out, mut after) = (Vec::new(), None);
    loop {
        let page = h
            .list_page(ListQuery { sort: SortKey::Path, dir: Dir::Asc, after: after.take(), limit: Some(PAGE_MAX), filter: Filter::default(), columns: ColumnSet(vec![Column::Path]) })
            .map_err(|e| format!("{e:?}"))?;
        out.extend(page.rows.iter().filter_map(|r| r.path.clone().map(|p| (r.uid, p))));
        match page.next {
            Some(n) => after = Some(n),
            None => return Ok(out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_songs_are_split_into_moves_still_missing_and_unmapped() {
        let songs = vec![([1; 16], r"E:\Music\a.mp3".to_string()), ([2; 16], r"E:\Music\b.mp3".to_string()), ([3; 16], r"F:\x\c.mp3".to_string()), ([4; 16], r"D:\Music\d.mp3".to_string())];
        let mut map = PathMap::new();
        map.add(r"E:\Music", r"D:\Music");
        let exists = |p: &str| p == r"D:\Music\a.mp3" || p == r"D:\Music\d.mp3";
        let p = plan(&songs, &map, &exists);
        assert_eq!(p.moves, vec![([1; 16], r"E:\Music\a.mp3".to_string(), r"D:\Music\a.mp3".to_string())]);
        assert_eq!(p.still_missing, vec![r"E:\Music\b.mp3".to_string()]);
        assert_eq!(p.unmapped, vec![r"F:\x\c.mp3".to_string()]);
    }

    #[test]
    fn relinking_changes_the_record_and_a_relink_onto_another_song_is_refused_with_a_report() {
        use crate::library::Library;
        let dir = std::env::temp_dir().join(format!("crate-relink-w-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = Library::open(&dir).unwrap();
        let (done, phase) = (std::sync::atomic::AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-small.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
        let songs = library_paths(&lib.handle).unwrap();
        assert!(songs.len() >= 3);
        let mut map = PathMap::new();
        map.add(r"C:", r"Z:");
        let p = plan(&songs, &map, &|path: &str| path.starts_with("Z:"));
        assert_eq!(p.moves.len(), songs.len(), "every song's mapped file is there");
        // one move points at another song's path: refused; the rest are written
        let mut moves = p.moves.clone();
        moves[0].2 = songs[1].1.clone();
        let a = apply(&lib.handle, &moves);
        assert_eq!((a.relinked, a.refused.len()), (songs.len() - 1, 1), "{a:?}");
        assert_eq!(a.refused[0].0, songs[0].1);
        assert!(a.refused[0].2.contains("already has that path"), "{:?}", a.refused);
        assert_eq!(lib.handle.find_by_path(&songs[0].1).unwrap(), Some(songs[0].0), "the refused song stays where it was");
        for (u, _, new) in moves.iter().skip(1) {
            assert_eq!(lib.handle.find_by_path(new).unwrap(), Some(*u), "the record points at the new path");
        }
        // the same moves again change nothing
        let again = apply(&lib.handle, &moves[1..]);
        assert_eq!((again.relinked, again.unchanged), (0, songs.len() - 1));
        assert!(!std::path::Path::new(&moves[1].2).exists(), "no file was made");
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_plan_reads_the_library_and_writes_nothing() {
        use crate::library::Library;
        let dir = std::env::temp_dir().join(format!("crate-relink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = Library::open(&dir).unwrap();
        let (done, phase) = (std::sync::atomic::AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-small.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
        let songs = library_paths(&lib.handle).unwrap();
        assert_eq!(songs.len() as i64, lib.handle.status().unwrap().records);
        let mut map = PathMap::new();
        map.add(r"C:", r"Z:");
        let p = plan(&songs, &map, &|_| false);
        assert_eq!(p.moves.len() + p.still_missing.len() + p.unmapped.len(), songs.len());
        assert_eq!(lib.handle.status().unwrap().records as usize, songs.len(), "nothing was written");
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
