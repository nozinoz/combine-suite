//! Q-33: the Export presets: up to six saved choices (format, location, what, how), kept in `export-presets.txt` in the library folder, one per line.
//! "Save as a preset" adds the current choices; a chip applies one; its "×" removes it. The board shows "N of 6 saved".

use std::path::{Path, PathBuf};

/// How many presets the board keeps ("5 of 6 saved").
pub const MAX: usize = 6;
const FILE: &str = "export-presets.txt";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset {
    pub name: String,
    pub format: usize,
    /// 0 a folder, 1 a USB stick, 2 a stick and a folder
    pub loc: u8,
    pub all: bool,
    pub playlists: Vec<i64>,
    pub gig_lists: Vec<i64>,
    /// copy, convert, aiff, cues, mp3fix, stems, tag
    pub how: [bool; 7],
}

#[derive(Default)]
pub struct Presets {
    pub items: Vec<Preset>,
    dir: Option<PathBuf>,
}

fn ids(v: &[i64]) -> String {
    v.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

fn parse_ids(s: &str) -> Vec<i64> {
    s.split(',').filter_map(|x| x.trim().parse().ok()).collect()
}

impl Preset {
    /// Whether `other` holds the same choices (the name apart).
    pub fn same_choices(&self, other: &Preset) -> bool {
        self.format == other.format && self.loc == other.loc && self.all == other.all && self.how == other.how && self.playlists == other.playlists && self.gig_lists == other.gig_lists
    }

    fn line(&self) -> String {
        let how: String = self.how.iter().map(|b| if *b { '1' } else { '0' }).collect();
        format!("{}\t{}\t{}\t{}\t{}\t{}\t{}", self.name.replace(['\t', '\n', '\r'], " "), self.format, self.loc, self.all as u8, how, ids(&self.playlists), ids(&self.gig_lists))
    }

    fn parse(line: &str) -> Option<Preset> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 || f[0].trim().is_empty() {
            return None;
        }
        let mut how = [false; 7];
        for (i, c) in f[4].chars().take(7).enumerate() {
            how[i] = c == '1';
        }
        Some(Preset { name: f[0].to_string(), format: f[1].parse().ok()?, loc: f[2].parse().ok()?, all: f[3] == "1", how, playlists: parse_ids(f[5]), gig_lists: parse_ids(f[6]) })
    }
}

impl Presets {
    pub fn load(dir: &Path) -> Presets {
        let items = std::fs::read_to_string(dir.join(FILE)).map(|t| t.lines().filter_map(Preset::parse).take(MAX).collect()).unwrap_or_default();
        Presets { items, dir: Some(dir.to_path_buf()) }
    }

    fn save(&self) {
        if let Some(d) = &self.dir {
            let body: String = self.items.iter().map(|p| p.line() + "\n").collect();
            let _ = std::fs::write(d.join(FILE), body);
        }
    }

    pub fn full(&self) -> bool {
        self.items.len() >= MAX
    }

    /// "5 of 6 saved".
    pub fn count_text(&self) -> String {
        format!("{} of {MAX} saved", self.items.len())
    }

    /// Saves `p` (its name made different from the others); false when the six places are used.
    pub fn add(&mut self, mut p: Preset) -> bool {
        if self.full() {
            return false;
        }
        let base = p.name.clone();
        let mut n = 1;
        while self.items.iter().any(|x| x.name == p.name) {
            n += 1;
            p.name = format!("{base} {n}");
        }
        self.items.push(p);
        self.save();
        true
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.items.len() {
            self.items.remove(i);
            self.save();
        }
    }
}

/// A name for a preset made from what is picked, as the board's "Traktor, all music": the format, then what.
pub fn auto_name(format: &str, all: bool, gigs: &[String], playlists: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    if all {
        parts.push("all music".to_string());
    }
    match gigs.len() {
        0 => {}
        1 => parts.push(gigs[0].clone()),
        n => parts.push(format!("{n} gigs")),
    }
    if playlists > 0 {
        parts.push(if playlists == 1 { "1 playlist".to_string() } else { format!("{playlists} playlists") });
    }
    if parts.is_empty() {
        format.to_string()
    } else {
        format!("{format}, {}", parts.join(" + "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> Preset {
        Preset { name: name.into(), format: 1, loc: 2, all: true, playlists: vec![3, 9], gig_lists: vec![11], how: [true, true, false, true, true, false, true] }
    }

    #[test]
    fn a_preset_is_saved_kept_across_a_restart_and_removed_by_its_cross() {
        let d = std::env::temp_dir().join(format!("crate-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut s = Presets::load(&d);
        assert_eq!(s.count_text(), "0 of 6 saved");
        assert!(s.add(p("Traktor, all music")));
        assert!(s.add(p("Traktor, all music")));
        assert_eq!(s.items.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Traktor, all music", "Traktor, all music 2"]);
        // kept: the same choices come back
        let again = Presets::load(&d);
        assert_eq!(again.items[0], p("Traktor, all music"));
        assert_eq!(again.count_text(), "2 of 6 saved");
        // the cross removes it, and the removal is kept
        let mut s = again;
        s.remove(0);
        assert_eq!(Presets::load(&d).items.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn six_places_and_no_more() {
        let mut s = Presets::default();
        for i in 0..MAX {
            assert!(s.add(p(&format!("P{i}"))));
        }
        assert!(s.full());
        assert!(!s.add(p("one too many")));
        assert_eq!((s.items.len(), s.count_text()), (6, "6 of 6 saved".to_string()));
    }

    #[test]
    fn names_follow_the_board() {
        assert_eq!(auto_name("Traktor", true, &[], 0), "Traktor, all music");
        assert_eq!(auto_name("Serato", false, &["Wedding".to_string()], 0), "Serato, Wedding");
        assert_eq!(auto_name("Mixxx", false, &[], 2), "Mixxx, 2 playlists");
        assert_eq!(auto_name("Other", false, &[], 0), "Other");
        // a damaged line is skipped
        assert_eq!(Preset::parse("x\t1"), None);
    }
}
