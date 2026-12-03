//! Q-34: the Traktor collection file (NML) Export writes. A NEW file `collection.nml` in the new export folder, never Traktor's own collection:
//! the destination checks of `export_write` refuse Traktor's folders, and the file is made with `create_new`. Layout as Traktor 3 / 4 write it (NML VERSION 19,
//! read back from real collections): COLLECTION > ENTRY (LOCATION, ALBUM, INFO, TEMPO, CUE_V2), PLAYLISTS > NODE FOLDER "$ROOT" > a FOLDER per gig holding its
//! numbered playlists, then the library playlists; a playlist lists ENTRY > PRIMARYKEY TYPE="TRACK" with the Traktor path (VOLUME + DIR + FILE).
//! Only the facts the library holds are written; a value Crate does not hold is left out, not invented.

use crate::export_write::{Plan, Plist, Track};
use std::collections::HashMap;

/// A cue as Traktor files it: TYPE 0 cue, 1 fade-in, 2 fade-out, 3 load, 4 grid, 5 loop; HOTCUE the button 0..7 (-1 a memory cue).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cue {
    pub name: String,
    pub kind: i64,
    pub start_ms: f64,
    pub len_ms: f64,
    pub hotcue: i64,
}

/// The library's cue kind as Traktor's TYPE (None for a kind Traktor has no type for).
pub fn traktor_type(kind: &str) -> Option<i64> {
    Some(match kind {
        "cue" => 0,
        "fadein" => 1,
        "fadeout" => 2,
        "load" => 3,
        "grid" => 4,
        "loop" => 5,
        _ => return None,
    })
}

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\n' => o.push_str("&#10;"),
            '\r' => {}
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o
}

/// (VOLUME, DIR, FILE) of a Windows path as Traktor keeps it: "C:", "/:Users/:me/:Music/:", "a.mp3".
pub(crate) fn location(path: &str) -> (String, String, String) {
    let p = path.replace('\\', "/");
    let (vol, rest) = match p.split_once(':') {
        Some((v, r)) if v.len() == 1 => (format!("{v}:"), r.to_string()),
        _ => (String::new(), p.clone()),
    };
    let rest = rest.trim_start_matches('/');
    let mut parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    let file = parts.pop().unwrap_or_default().to_string();
    let dir = if parts.is_empty() { "/:".to_string() } else { format!("/:{}/:", parts.join("/:")) };
    (vol, dir, file)
}

/// The Traktor path (the PRIMARYKEY of a playlist entry).
pub fn key_of(path: &str) -> String {
    let (v, d, f) = location(path);
    format!("{v}{d}{f}")
}

/// 32 hex digits from a name and a number (a playlist's UUID; Traktor wants one, it need not be random).
fn uuid(name: &str, n: usize) -> String {
    use std::hash::{Hash, Hasher};
    let mut a = std::collections::hash_map::DefaultHasher::new();
    (name, n, 1u8).hash(&mut a);
    let mut b = std::collections::hash_map::DefaultHasher::new();
    (name, n, 2u8).hash(&mut b);
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

fn entry(t: &Track, file: &str, cues: bool) -> String {
    let (vol, dir, name) = location(file);
    let mut s = format!("<ENTRY TITLE=\"{}\" ARTIST=\"{}\">", esc(&t.title), esc(&t.artist));
    s.push_str(&format!("<LOCATION DIR=\"{}\" FILE=\"{}\" VOLUME=\"{}\"></LOCATION>\n", esc(&dir), esc(&name), esc(&vol)));
    if !t.album.is_empty() {
        s.push_str(&format!("<ALBUM TITLE=\"{}\"></ALBUM>\n", esc(&t.album)));
    }
    let mut info = String::new();
    if !t.genre.is_empty() {
        info.push_str(&format!(" GENRE=\"{}\"", esc(&t.genre)));
    }
    if !t.comment.is_empty() {
        info.push_str(&format!(" COMMENT=\"{}\"", esc(&t.comment)));
    }
    if !t.key.is_empty() {
        info.push_str(&format!(" KEY=\"{}\"", esc(&t.key)));
    }
    if let Some(r) = t.rating.filter(|r| (1..=5).contains(r)) {
        info.push_str(&format!(" RANKING=\"{}\"", r * 51));
    }
    if let Some(x) = t.secs.filter(|x| *x > 0.0) {
        info.push_str(&format!(" PLAYTIME=\"{}\" PLAYTIME_FLOAT=\"{x:.6}\"", x.round() as i64));
    }
    if !info.is_empty() {
        s.push_str(&format!("<INFO{info}></INFO>\n"));
    }
    if let Some(b) = t.bpm.filter(|b| *b > 0.0) {
        s.push_str(&format!("<TEMPO BPM=\"{b:.6}\" BPM_QUALITY=\"100.000000\"></TEMPO>\n"));
    }
    if cues {
        for c in &t.cues {
            let name = if c.name.is_empty() { "n.n.".to_string() } else { esc(&c.name) };
            s.push_str(&format!("<CUE_V2 NAME=\"{name}\" DISPL_ORDER=\"0\" TYPE=\"{}\" START=\"{:.6}\" LEN=\"{:.6}\" REPEATS=\"-1\" HOTCUE=\"{}\">", c.kind, c.start_ms, c.len_ms, c.hotcue));
            if c.kind == 4 {
                if let Some(b) = t.bpm.filter(|b| *b > 0.0) {
                    s.push_str(&format!("<GRID BPM=\"{b:.6}\"></GRID>"));
                }
            }
            s.push_str("</CUE_V2>\n");
        }
    }
    s.push_str("</ENTRY>\n");
    s
}

fn playlist(name: &str, n: usize, l: &Plist, file_of: &HashMap<String, String>) -> String {
    let mut s = format!("<NODE TYPE=\"PLAYLIST\" NAME=\"{}\"><PLAYLIST ENTRIES=\"{}\" TYPE=\"LIST\" UUID=\"{}\">", esc(name), l.tracks.len(), uuid(name, n));
    for t in &l.tracks {
        let p = file_of.get(&t.path).map(String::as_str).unwrap_or(&t.path);
        s.push_str(&format!("<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\"></PRIMARYKEY></ENTRY>\n", esc(&key_of(p))));
    }
    s.push_str("</PLAYLIST>\n</NODE>\n");
    s
}

/// The NML text for `plan`. `file_of` maps a track's own path to the file the entry points at (its copy, with copying on; a track not in it points at its own path).
pub fn build(plan: &Plan, file_of: &HashMap<String, String>) -> String {
    // every track once, in the order the lists give them
    let mut seen = std::collections::HashSet::new();
    let lists = || plan.gigs.iter().flat_map(|g| g.lists.iter().map(|l| &l.1)).chain(plan.playlists.iter());
    let mut entries = String::new();
    let mut count = 0;
    for t in lists().flat_map(|l| l.tracks.iter()) {
        if t.path.is_empty() || !seen.insert(t.path.clone()) {
            continue;
        }
        entries.push_str(&entry(t, file_of.get(&t.path).map(String::as_str).unwrap_or(&t.path), plan.cues));
        count += 1;
    }
    let mut nodes = String::new();
    let mut top = 0;
    let mut n = 0;
    for g in &plan.gigs {
        let mut inner = String::new();
        for (num, l) in &g.lists {
            n += 1;
            inner.push_str(&playlist(&format!("{num:02} {}", l.name), n, l, file_of));
        }
        nodes.push_str(&format!("<NODE TYPE=\"FOLDER\" NAME=\"{}\"><SUBNODES COUNT=\"{}\">\n{inner}</SUBNODES>\n</NODE>\n", esc(&g.root), g.lists.len()));
        top += 1;
    }
    for l in &plan.playlists {
        n += 1;
        nodes.push_str(&playlist(&l.name, n, l, file_of));
        top += 1;
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<NML VERSION=\"19\"><HEAD COMPANY=\"www.native-instruments.com\" PROGRAM=\"Traktor\"></HEAD>\n<COLLECTION ENTRIES=\"{count}\">{entries}</COLLECTION>\n<PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"{top}\">\n{nodes}</SUBNODES>\n</NODE>\n</PLAYLISTS>\n</NML>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_write::GigOut;
    use crate::nml::reader::{read_nml, NodeKind};

    fn t(title: &str, path: &str) -> Track {
        Track { title: title.into(), artist: "A & B".into(), secs: Some(200.5), path: path.into(), bpm: Some(124.0), key: "8A".into(), genre: "House".into(), comment: "a \"c\"\nb".into(), rating: Some(4), album: "Al".into(), ..Default::default() }
    }

    #[test]
    fn paths_become_traktor_paths() {
        assert_eq!(key_of("C:\\Users\\me\\Music\\a b.mp3"), "C:/:Users/:me/:Music/:a b.mp3");
        assert_eq!(location("D:/x.mp3"), ("D:".into(), "/:".into(), "x.mp3".into()));
        assert_eq!(traktor_type("loop"), Some(5));
        assert_eq!(traktor_type("memory"), None);
    }

    #[test]
    fn the_file_reads_back_with_our_own_reader_tracks_cues_and_the_gig_folder_in_order() {
        let mut a = t("One", "C:/Music/a.mp3");
        a.cues = vec![Cue { name: "Drop".into(), kind: 0, start_ms: 1500.25, len_ms: 0.0, hotcue: 2 }, Cue { name: String::new(), kind: 4, start_ms: 40.0, len_ms: 0.0, hotcue: -1 }];
        let b = t("Two <x>", "C:/Music/sub/b.mp3");
        let plan = Plan {
            gigs: vec![GigOut { root: "Wedding, 6 Dec".into(), lists: vec![(1, Plist { name: "Doors".into(), times: String::new(), tracks: vec![a.clone(), b.clone()] }), (3, Plist { name: "Party".into(), times: String::new(), tracks: vec![b.clone()] })] }],
            playlists: vec![Plist { name: "Warm-up".into(), times: String::new(), tracks: vec![a.clone()] }],
            cues: true,
            ..Default::default()
        };
        let mut copies = HashMap::new();
        copies.insert("C:/Music/a.mp3".to_string(), "E:/Crate export/Music/0001 a.mp3".to_string());
        let text = build(&plan, &copies);
        let mut got = Vec::new();
        let (tree, rep) = read_nml(text.as_bytes(), |x| got.push(x));
        assert_eq!((rep.error.clone(), rep.tracks, rep.duplicates), (None, 2, 0));
        // the entry points at the copy; the other at its own path
        assert_eq!(got[0].path, "E:\\Crate export\\Music\\0001 a.mp3");
        assert_eq!(got[1].path, "C:\\Music\\sub\\b.mp3");
        assert_eq!((got[0].title.as_str(), got[0].artist.as_str(), got[0].stars, got[0].bpm), ("One", "A & B", 4, Some(124.0)));
        assert_eq!(got[1].title, "Two <x>");
        assert_eq!(got[0].comment, "a \"c\"\nb");
        assert_eq!(got[0].cues.len(), 2);
        assert_eq!((got[0].cues[0].hotcue, got[0].cues[0].start_ms, got[0].cues[0].name.as_str()), (2, 1500.25, "Drop"));
        // the tree: $ROOT > [gig folder > "01 Doors", "03 Party"], "Warm-up"
        let root = &tree[0];
        assert_eq!(root.children.len(), 2);
        let gig = &root.children[0];
        assert_eq!((gig.name.as_str(), gig.kind.clone()), ("Wedding, 6 Dec", NodeKind::Folder));
        assert_eq!(gig.children.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["01 Doors", "03 Party"]);
        assert_eq!(gig.children[0].tracks.len(), 2);
        assert_eq!(gig.children[0].tracks[0], "E:/:Crate export/:Music/:0001 a.mp3");
        assert_eq!(root.children[1].name, "Warm-up");
    }

    #[test]
    fn with_cues_off_no_cue_is_written() {
        let mut a = t("One", "C:/Music/a.mp3");
        a.cues = vec![Cue { kind: 0, start_ms: 5.0, hotcue: 0, ..Default::default() }];
        let plan = Plan { playlists: vec![Plist { name: "P".into(), times: String::new(), tracks: vec![a] }], cues: false, ..Default::default() };
        assert!(!build(&plan, &HashMap::new()).contains("CUE_V2"));
    }
}
