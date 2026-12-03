//! VirtualDJ's database file, written as a NEW `database.xml` inside the export pack (never VirtualDJ's own database: its folder is refused by Export).
//! Layout from VirtualDJ's public database page (VDJPedia, "VDJ_database"): `VirtualDJ_Database` > `Song` (FilePath, FileSize) > `Tags`, `Infos`, `Scan`, `Poi`.
//! Scan->Bpm is the time in seconds between two beats (60 / BPM); a Poi's Pos is in seconds; Type "beatgrid" is the grid, "cue" a cue (Num from 1) and "loop" a loop (Size in seconds).
//! The page gives the attribute names only: the value forms for loops and cues come from VirtualDJ's forum and manual, so the file is checked here structurally, never opened in VirtualDJ.

use crate::export_nml::esc;
use crate::export_write::{Plan, Track};
use std::collections::HashMap;

fn song(t: &Track, file: &str, cues: bool) -> String {
    let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let mut s = format!("<Song FilePath=\"{}\" FileSize=\"{size}\">\n", esc(&file.replace('/', "\\")));
    let mut tags = format!("<Tags Author=\"{}\" Title=\"{}\"", esc(&t.artist), esc(&t.title));
    if !t.album.is_empty() {
        tags.push_str(&format!(" Album=\"{}\"", esc(&t.album)));
    }
    if !t.genre.is_empty() {
        tags.push_str(&format!(" Genre=\"{}\"", esc(&t.genre)));
    }
    if !t.key.is_empty() {
        tags.push_str(&format!(" Key=\"{}\"", esc(&t.key)));
    }
    if let Some(r) = t.rating.filter(|r| (1..=5).contains(r)) {
        tags.push_str(&format!(" Stars=\"{r}\""));
    }
    tags.push_str("/>\n");
    s.push_str(&tags);
    if let Some(x) = t.secs.filter(|x| *x > 0.0) {
        s.push_str(&format!("<Infos SongLength=\"{x:.6}\"/>\n"));
    }
    let bpm = t.bpm.filter(|b| *b > 0.0);
    let mut scan = String::from("<Scan Version=\"801\"");
    if let Some(b) = bpm {
        scan.push_str(&format!(" Bpm=\"{:.6}\"", 60.0 / b));
    }
    if !t.key.is_empty() {
        scan.push_str(&format!(" Key=\"{}\"", esc(&t.key)));
    }
    scan.push_str("/>\n");
    s.push_str(&scan);
    if cues {
        if let Some(g) = t.cues.iter().find(|c| c.kind == 4) {
            s.push_str(&format!("<Poi Pos=\"{:.6}\" Type=\"beatgrid\"/>\n", g.start_ms / 1000.0));
        }
        for c in &t.cues {
            let name = if c.name == "n.n." { String::new() } else { c.name.clone() };
            let num = if c.hotcue >= 0 { format!(" Num=\"{}\"", c.hotcue + 1) } else { String::new() };
            match c.kind {
                0 | 3 => s.push_str(&format!("<Poi Name=\"{}\" Pos=\"{:.6}\"{num} Type=\"cue\"/>\n", esc(&name), c.start_ms / 1000.0)),
                5 => s.push_str(&format!("<Poi Name=\"{}\" Pos=\"{:.6}\" Size=\"{:.6}\"{num} Type=\"loop\"/>\n", esc(&name), c.start_ms / 1000.0, c.len_ms / 1000.0)),
                _ => {}
            }
        }
    }
    s.push_str("</Song>\n");
    s
}

/// The XML text for `plan`: every distinct track once. `file_of` maps a track's own path to the file its entry points at (its copy, with copying on).
pub fn build(plan: &Plan, file_of: &HashMap<String, String>) -> String {
    let lists = plan.gigs.iter().flat_map(|g| g.lists.iter().map(|l| &l.1)).chain(plan.playlists.iter());
    let mut seen = std::collections::HashSet::new();
    let mut body = String::new();
    for t in lists.flat_map(|l| l.tracks.iter()) {
        if t.path.is_empty() || !seen.insert(t.path.clone()) {
            continue;
        }
        body.push_str(&song(t, file_of.get(&t.path).map(String::as_str).unwrap_or(&t.path), plan.cues));
    }
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<VirtualDJ_Database Version=\"8.1\">\n{body}</VirtualDJ_Database>\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_nml::Cue;
    use crate::export_write::Plist;

    #[test]
    fn songs_carry_grid_cues_and_loops_in_seconds_and_the_beat_time() {
        let cue = |name: &str, kind: i64, start_ms: f64, len_ms: f64, hotcue: i64| Cue { name: name.into(), kind, start_ms, len_ms, hotcue };
        let t = Track { title: "T & U".into(), artist: "A".into(), path: "C:\\m\\a.mp3".into(), bpm: Some(120.0), key: "8A".into(), cues: vec![cue("AutoGrid", 4, 500.0, 0.0, -1), cue("Drop", 0, 12_500.0, 0.0, 0), cue("n.n.", 5, 20_000.0, 4_000.0, 2)], ..Default::default() };
        let plan = Plan { playlists: vec![Plist { name: "P".into(), times: String::new(), tracks: vec![t.clone(), t] }], cues: true, ..Default::default() };
        let x = build(&plan, &HashMap::new());
        assert_eq!(x.matches("<Song ").count(), 1, "a track once");
        assert!(x.contains("Title=\"T &amp; U\"") && x.contains("<Scan Version=\"801\" Bpm=\"0.500000\" Key=\"8A\"/>"));
        assert!(x.contains("<Poi Pos=\"0.500000\" Type=\"beatgrid\"/>"));
        assert!(x.contains("<Poi Name=\"Drop\" Pos=\"12.500000\" Num=\"1\" Type=\"cue\"/>"));
        assert!(x.contains("<Poi Name=\"\" Pos=\"20.000000\" Size=\"4.000000\" Num=\"3\" Type=\"loop\"/>"));
        let off = build(&Plan { cues: false, ..plan }, &HashMap::new());
        assert!(!off.contains("<Poi"), "cues off");
    }
}
