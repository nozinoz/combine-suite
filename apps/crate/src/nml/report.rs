//! The dry-run report: what an import WOULD do, shown before anything is written. Pure: it reads the parsed tracks and asks the caller's
//! `exists` (a metadata check) about each mapped path.
use super::map::{volume_of, PathMap};
use super::reader::{NmlNode, NmlReport, NmlTrack, NodeKind};
use std::collections::{BTreeMap, BTreeSet};

/// Facts that depend on the still-pending Traktor calibration export (crate-stage4-plan Q5): imported, but marked unverified, raw text kept.
pub const UNVERIFIED: [&str; 3] = ["cue LEN unit (read as milliseconds)", "hot cue slot base (read as 0..7)", "colours"];

#[derive(Clone, Debug, Default)]
pub struct DryRun {
    pub tracks: u64,
    pub declared: Option<u64>,
    pub playlists: u64,
    pub folders: u64,
    pub smart_lists: u64,
    pub duplicates: u64,
    pub without_location: u64,
    /// songs whose path the library already knows (counted only when a lookup was given)
    pub already: u64,
    /// songs the library already has as a different music file (counted only when a lookup was given)
    pub different: u64,
    /// per volume: (tracks, not found after mapping)
    pub volumes: BTreeMap<String, (u64, u64)>,
    /// the first few paths not found (after mapping): marked for relink later, not dropped
    pub not_found: Vec<String>,
    pub not_found_total: u64,
    pub mapped: u64,
    /// not found, and no mapping rule covers the path: reported, left exactly as Traktor wrote it
    pub unmapped: u64,
    /// the volumes those paths are on
    pub unmapped_volumes: BTreeSet<String>,
    pub cues: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub unverified: Vec<&'static str>,
    pub error: Option<String>,
}

pub const NOT_FOUND_SHOWN: usize = 20;

fn count(nodes: &[NmlNode], d: &mut DryRun) {
    for n in nodes {
        if n.kind == NodeKind::Smart {
            d.smart_lists += 1;
        }
        count(&n.children, d);
    }
}

/// The dry run built one track at a time: it keeps counts only, never the tracks, so a 100,000-song collection costs a few kilobytes.
pub struct DryBuilder<'a> {
    d: DryRun,
    map: &'a PathMap,
    exists: &'a dyn Fn(&str) -> bool,
    known: Option<&'a dyn Fn(&str) -> bool>,
    /// (mapped path, length, title, artist) -> the library has this song as another music file
    different: Option<&'a dyn Fn(&str, Option<f64>, &str, &str) -> bool>,
}

impl<'a> DryBuilder<'a> {
    pub fn new(map: &'a PathMap, exists: &'a dyn Fn(&str) -> bool) -> Self {
        DryBuilder { d: DryRun { unverified: UNVERIFIED.to_vec(), ..Default::default() }, map, exists, known: None, different: None }
    }

    /// Also count the songs the library already has (by the same path the write would use).
    pub fn with_known(mut self, known: &'a dyn Fn(&str) -> bool) -> Self {
        self.known = Some(known);
        self
    }

    /// Also count the songs the library has as a different music file.
    pub fn with_different(mut self, f: &'a dyn Fn(&str, Option<f64>, &str, &str) -> bool) -> Self {
        self.different = Some(f);
        self
    }

    pub fn add(&mut self, t: &NmlTrack) {
        let d = &mut self.d;
        d.tracks += 1;
        d.cues += t.cues.len() as u64;
        let (path, was_mapped) = match self.map.apply(&t.path) {
            Some(p) => {
                d.mapped += 1;
                (p, true)
            }
            None => (t.path.clone(), false),
        };
        let found = (self.exists)(&path);
        if let Some(k) = self.known {
            if k(&path) {
                d.already += 1;
            }
        }
        if let Some(f) = self.different {
            if f(&path, t.seconds, &t.title, &t.artist) {
                d.different += 1;
            }
        }
        if !found && !was_mapped {
            d.unmapped += 1;
            d.unmapped_volumes.insert(volume_of(&path).to_uppercase());
        }
        let v = d.volumes.entry(volume_of(&path).to_uppercase()).or_default();
        v.0 += 1;
        if !found {
            v.1 += 1;
            d.not_found_total += 1;
            if d.not_found.len() < NOT_FOUND_SHOWN {
                d.not_found.push(path);
            }
        }
    }

    pub fn finish(mut self, rep: &NmlReport, tree: &[NmlNode]) -> DryRun {
        let d = &mut self.d;
        d.declared = rep.declared_entries;
        d.playlists = rep.playlists;
        d.folders = rep.folders;
        d.duplicates = rep.duplicates;
        d.without_location = rep.without_location;
        d.error = rep.error.clone();
        count(tree, d);
        self.d
    }
}

/// Build the report from tracks already in memory (the small cases and the tests). Nothing is written anywhere.
#[allow(dead_code)] // the in-memory form, used by the tests
pub fn dry_run(tracks: &[NmlTrack], tree: &[NmlNode], rep: &NmlReport, map: &PathMap, exists: &dyn Fn(&str) -> bool) -> DryRun {
    let mut b = DryBuilder::new(map, exists);
    for t in tracks {
        b.add(t);
    }
    b.finish(rep, tree)
}

impl DryRun {
    /// The one-screen text the user confirms before anything is written.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn text(&self) -> String {
        let mut s = format!("{} tracks", self.tracks);
        if let Some(n) = self.declared {
            if n != self.tracks {
                s += &format!(" (the file says {n}: {} repeated, {} without a location)", self.duplicates, self.without_location);
            }
        }
        s += &format!(", {} playlists ({} smart, kept as their search text), {} folders, {} cues.\n", self.playlists, self.smart_lists, self.folders, self.cues);
        for (v, (n, miss)) in &self.volumes {
            let v = if v.is_empty() { "(no drive)" } else { v.as_str() };
            s += &format!("{v}: {n} tracks, {miss} not found now\n");
        }
        if self.mapped > 0 {
            s += &format!("{} paths changed by your drive mapping.\n", self.mapped);
        }
        if self.unmapped > 0 {
            let v: Vec<&str> = self.unmapped_volumes.iter().map(|v| if v.is_empty() { "(no drive)" } else { v.as_str() }).collect();
            s += &format!("{} files are not found and no mapping covers them (on {}): their paths stay as Traktor wrote them.
", self.unmapped, v.join(", "));
        }
        if self.not_found_total > 0 {
            s += &format!("{} files not found: they come in marked for relink, none is dropped.\n", self.not_found_total);
        }
        s += &format!("Marked unverified until Traktor's calibration export is read: {}.\n", self.unverified.join("; "));
        if let Some(e) = &self.error {
            s += &format!("The file was damaged: {e}. What was read before that is shown.\n");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nml::reader::read_nml;

    fn fixture() -> Vec<u8> {
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml")).unwrap()
    }

    #[test]
    fn the_dry_run_counts_what_the_file_holds_and_writes_nothing() {
        let mut v = Vec::new();
        let (tree, rep) = read_nml(&fixture()[..], |t| v.push(t));
        let d = dry_run(&v, &tree, &rep, &PathMap::new(), &|_| false);
        assert_eq!(d.tracks as usize, v.len());
        assert_eq!(d.not_found_total, d.tracks, "nothing exists in this check: every file is marked for relink, none dropped");
        assert_eq!(d.not_found.len(), NOT_FOUND_SHOWN);
        assert!(d.playlists >= 6 && d.folders >= 1);
        assert!(d.text().contains("tracks") && d.text().contains("unverified"));
    }

    #[test]
    fn a_drive_mapping_changes_the_paths_and_the_report_says_how_many() {
        let mut v = Vec::new();
        let (tree, rep) = read_nml(&fixture()[..], |t| v.push(t));
        let mut m = PathMap::new();
        m.add(r"C:\Users\nosta\Music", r"D:\Music");
        let d = dry_run(&v, &tree, &rep, &m, &|p| p.starts_with("D:\\"));
        assert!(d.mapped > 0 && d.mapped <= d.tracks);
        assert_eq!(d.not_found_total, d.tracks - d.mapped, "mapped files are found on D:, the rest is not");
        assert!(d.text().contains("changed by your drive mapping"));
    }
}
