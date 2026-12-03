//! Path mapping ("Traktor's E:\Music is my D:\Music"): one prefix rule applied to every affected path at once, never per file.
//! Pure text work; whether a mapped file exists is asked through a function the caller gives (a metadata check, never opening a file).
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathMap {
    rules: Vec<(String, String)>,
}

fn norm(p: &str) -> String {
    p.replace('/', "\\")
}

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.is_char_boundary(prefix.len()) && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

impl PathMap {
    pub fn new() -> Self {
        PathMap::default()
    }

    /// Add "from" -> "to" (for example `E:\Music` -> `D:\Music`). A trailing backslash does not matter.
    pub fn add(&mut self, from: &str, to: &str) {
        let (f, t) = (norm(from).trim_end_matches('\\').to_string(), norm(to).trim_end_matches('\\').to_string());
        if !f.is_empty() && !self.rules.iter().any(|(a, _)| a.eq_ignore_ascii_case(&f)) {
            self.rules.push((f, t));
        }
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// The path with the longest matching rule applied (the drive letter or folder is compared without regard to case, and only whole
    /// folders match: `E:\Music` does not match `E:\Music2`). `None` when no rule matches.
    pub fn apply(&self, path: &str) -> Option<String> {
        let p = norm(path);
        let rule = self
            .rules
            .iter()
            .filter(|(f, _)| starts_with_ci(&p, f) && matches!(p.as_bytes().get(f.len()), None | Some(b'\\')))
            .max_by_key(|(f, _)| f.len())?;
        Some(format!("{}{}", rule.1, &p[rule.0.len()..]))
    }
}

/// The drive (or volume) a path starts with, `E:` for `E:\Music\a.mp3`; empty when there is none.
pub fn volume_of(path: &str) -> String {
    let p = norm(path);
    match p.find('\\') {
        Some(i) if i > 0 => p[..i].to_string(),
        _ => String::new(),
    }
}

/// How many of the paths sit on each volume and how many of those are not found: the numbers the one-time "where is that drive now"
/// question shows. `exists` is a metadata check supplied by the caller.
#[allow(dead_code)] // the report counts volumes itself; kept for the per-drive tests
pub fn volume_stats<'a>(paths: impl Iterator<Item = &'a str>, exists: &dyn Fn(&str) -> bool) -> BTreeMap<String, (u64, u64)> {
    let mut m: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for p in paths {
        let e = m.entry(volume_of(p).to_uppercase()).or_default();
        e.0 += 1;
        if !exists(p) {
            e.1 += 1;
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_moves_a_whole_folder_tree_and_only_whole_folders() {
        let mut m = PathMap::new();
        m.add(r"E:\Music", r"D:\Music\");
        assert_eq!(m.apply(r"E:\Music\House\a.mp3").as_deref(), Some(r"D:\Music\House\a.mp3"));
        assert_eq!(m.apply(r"e:\music\a.mp3").as_deref(), Some(r"D:\Music\a.mp3"), "the drive and folder match without regard to case");
        assert_eq!(m.apply(r"E:\Music2\a.mp3"), None, "E:\\Music is not E:\\Music2");
        assert_eq!(m.apply(r"C:\Music\a.mp3"), None);
        assert_eq!(m.apply("E:/Music/a.mp3").as_deref(), Some(r"D:\Music\a.mp3"), "forward slashes are read as backslashes");
    }

    #[test]
    fn the_longest_rule_wins_and_a_repeated_rule_is_ignored() {
        let mut m = PathMap::new();
        m.add(r"E:", r"D:");
        m.add(r"E:\Music\Old", r"F:\Archive");
        m.add(r"e:", r"G:");
        assert_eq!(m.apply(r"E:\Music\Old\a.mp3").as_deref(), Some(r"F:\Archive\a.mp3"));
        assert_eq!(m.apply(r"E:\Music\b.mp3").as_deref(), Some(r"D:\Music\b.mp3"));
    }

    #[test]
    fn volumes_are_counted_with_the_files_not_found() {
        let paths = [r"E:\a.mp3", r"E:\b.mp3", r"c:\c.mp3"];
        let st = volume_stats(paths.iter().copied(), &|p| p.starts_with('c'));
        assert_eq!(st["E:"], (2, 2));
        assert_eq!(st["C:"], (1, 0));
    }

    #[test]
    fn a_non_ascii_path_is_not_cut_inside_a_character() {
        let mut m = PathMap::new();
        m.add(r"E:\Musik", r"D:\Musik");
        assert_eq!(m.apply(r"E:\Müsik\a.mp3"), None);
        assert_eq!(m.apply(r"E:\Musik\Zoë\a.mp3").as_deref(), Some(r"D:\Musik\Zoë\a.mp3"));
    }
}
