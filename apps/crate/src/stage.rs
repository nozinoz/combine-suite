//! Staging and song-identity matching for an import (Q-6): every staged song is matched against the library BEFORE anything is written.
//! The order is: (a) the mapped path (the library's own path key), then (b) the same file name with the same length (within one second),
//! so a song that moved folder or drive is still the same song. More than one candidate is listed as ambiguous and never guessed.
//! A match is never written over: the library's song stays as it is. Nothing here writes.
use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey, Uid, PAGE_MAX};
use combine_library::LibraryHandle;
use std::collections::HashMap;

/// How long two lengths may differ and still be the same song (Traktor and the library measure slightly differently).
pub const LENGTH_TOLERANCE_S: f64 = 1.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// the library already has this path
    Path(Uid),
    /// same file name and length, other folder or drive
    NameLength(Uid),
    /// same title (and artist, when both have one) and length, another file: the same song as a different music file (Q-21b)
    TitleLength(Uid),
    /// several library songs fit: listed, not guessed, nothing written
    Ambiguous(Vec<Uid>),
    New,
}

/// One line of the match report: the song as staged and what it matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchLine {
    pub path: String,
    pub verdict: Verdict,
}

/// The library's paths, file names and lengths, read once before the import (read only).
#[derive(Default)]
pub struct LibView {
    by_path: HashMap<String, Uid>,
    by_name: HashMap<String, Vec<(Uid, Option<f64>)>>,
    /// lower-case title -> (song, length, lower-case artist)
    by_title: HashMap<String, Vec<(Uid, Option<f64>, String)>>,
    paths: HashMap<Uid, String>,
    pub songs: usize,
}

/// The library's own path key (its rule: no verbatim prefix, forward slashes, lower case).
fn path_key(p: &str) -> String {
    p.strip_prefix(r"\\?\").unwrap_or(p).replace('\\', "/").to_lowercase()
}

fn file_name_of(path: &str) -> String {
    path.rsplit(|c| c == '\\' || c == '/').next().unwrap_or(path).to_lowercase()
}

impl LibView {
    pub fn load(h: &LibraryHandle) -> Result<LibView, String> {
        let mut v = LibView::default();
        let mut after = None;
        loop {
            let page = h
                .list_page(ListQuery {
                    sort: SortKey::Path,
                    dir: Dir::Asc,
                    after: after.take(),
                    limit: Some(PAGE_MAX),
                    filter: Filter::default(),
                    columns: ColumnSet(vec![Column::Path, Column::Length, Column::Title, Column::Artist]),
                })
                .map_err(|e| format!("{e:?}"))?;
            for r in &page.rows {
                v.add(r.uid, r.path.as_deref(), r.length_s);
                v.add_meta(r.uid, r.title.as_deref(), r.artist.as_deref(), r.length_s);
            }
            match page.next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
        Ok(v)
    }

    fn add_meta(&mut self, uid: Uid, title: Option<&str>, artist: Option<&str>, length_s: Option<f64>) {
        let t = title.unwrap_or("").trim().to_lowercase();
        if !t.is_empty() {
            self.by_title.entry(t).or_default().push((uid, length_s, artist.unwrap_or("").trim().to_lowercase()));
        }
    }

    /// The path the library holds for a song.
    pub fn path_of(&self, uid: &Uid) -> Option<&str> {
        self.paths.get(uid).map(|s| s.as_str())
    }

    /// `judge`, then (when the path and the file name found nothing) the same title and length: the same song as a different music file. Both lengths
    /// must be known, and when both sides name an artist the artists must agree.
    pub fn judge_track(&self, path: &str, length_s: Option<f64>, title: &str, artist: &str) -> Verdict {
        let v = self.judge(path, length_s);
        if v != Verdict::New {
            return v;
        }
        let (t, a) = (title.trim().to_lowercase(), artist.trim().to_lowercase());
        let (Some(len), false) = (length_s, t.is_empty()) else { return Verdict::New };
        let Some(c) = self.by_title.get(&t) else { return Verdict::New };
        let mut hit: Vec<Uid> = c.iter().filter(|(_, l, ar)| l.is_some_and(|l| (l - len).abs() <= LENGTH_TOLERANCE_S) && (a.is_empty() || ar.is_empty() || *ar == a)).map(|(u, _, _)| *u).collect();
        hit.sort_unstable();
        hit.dedup();
        match hit.len() {
            0 => Verdict::New,
            1 => Verdict::TitleLength(hit[0]),
            _ => Verdict::Ambiguous(hit),
        }
    }

    fn add(&mut self, uid: Uid, path: Option<&str>, length_s: Option<f64>) {
        self.songs += 1;
        if let Some(p) = path {
            self.paths.insert(uid, p.to_string());
            self.by_path.entry(path_key(p)).or_insert(uid);
            self.by_name.entry(file_name_of(p)).or_default().push((uid, length_s));
        }
    }

    /// The match for one staged song: (a) path, then (b) file name and length (a length unknown on either side does not rule it out).
    pub fn judge(&self, path: &str, length_s: Option<f64>) -> Verdict {
        if let Some(u) = self.by_path.get(&path_key(path)) {
            return Verdict::Path(*u);
        }
        let Some(c) = self.by_name.get(&file_name_of(path)) else { return Verdict::New };
        // a length missing on either side cannot rule the song out: the file name alone counts then (several such songs: ambiguous)
        let same = |l: &Option<f64>| match (l, length_s) {
            (Some(a), Some(b)) => (a - b).abs() <= LENGTH_TOLERANCE_S,
            _ => true,
        };
        let mut hit: Vec<Uid> = c.iter().filter(|(_, l)| same(l)).map(|(u, _)| *u).collect();
        hit.sort_unstable();
        hit.dedup();
        match hit.len() {
            0 => Verdict::New,
            1 => Verdict::NameLength(hit[0]),
            _ => Verdict::Ambiguous(hit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(rows: &[(&str, u8, Option<f64>)]) -> LibView {
        let mut v = LibView::default();
        for (p, u, l) in rows {
            v.add([*u; 16], Some(p), *l);
        }
        v
    }

    #[test]
    fn the_same_file_name_and_length_in_another_folder_is_the_same_song() {
        let v = view(&[(r"D:\Music\House\a.mp3", 1, Some(200.4)), (r"D:\Music\b.mp3", 2, Some(100.0))]);
        assert_eq!(v.judge(r"E:\Old\A.MP3", Some(201.0)), Verdict::NameLength([1; 16]));
        assert_eq!(v.judge(r"E:\Old\a.mp3", Some(260.0)), Verdict::New, "same name, other length: another song");
        assert_eq!(v.judge(r"E:\Old\a.mp3", None), Verdict::NameLength([1; 16]), "no length: the unique file name counts");
    }

    #[test]
    fn the_path_wins_before_name_and_length() {
        let v = view(&[(r"D:\Music\a.mp3", 1, Some(200.0)), (r"D:\Other\a.mp3", 2, Some(200.0))]);
        assert_eq!(v.judge(r"d:/music/A.mp3", Some(999.0)), Verdict::Path([1; 16]));
    }

    #[test]
    fn two_candidates_are_ambiguous_not_guessed() {
        let v = view(&[(r"D:\x\a.mp3", 1, Some(200.0)), (r"D:\y\a.mp3", 2, Some(200.5))]);
        assert_eq!(v.judge(r"E:\a.mp3", Some(200.0)), Verdict::Ambiguous(vec![[1; 16], [2; 16]]));
    }
}
