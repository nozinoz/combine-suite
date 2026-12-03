//! Q-38: the rekordbox exchange file (rekordbox XML, `DJ_PLAYLISTS`) Export writes: a NEW file `rekordbox.xml` in the new export folder (and in the stick or the folder
//! of the "stick and a folder" choice). The user imports it in rekordbox (it never touches rekordbox's own `master.db`, which Export never writes), then exports to a stick
//! from rekordbox. The CDJ stick itself (`PIONEER/rekordbox/export.pdb` and the ANLZ analysis files) is NOT written: no verified spec and no way to test it on a CDJ here.
//! Layout from the public format page (pyrekordbox, "XML Database Format"): COLLECTION > TRACK (Location mandatory; TEMPO for the grid, POSITION_MARK for cues, seconds),
//! PLAYLISTS > NODE ROOT > a folder NODE (Type 0) per gig holding its numbered playlists (Type 1, KeyType 0 = TrackID). Rating 0..255 in steps of 51.

use crate::export_nml::esc;
use crate::export_write::{Plan, Track};
use std::collections::HashMap;

/// Percent-encoding of a path for the Location URI: letters, digits and "-_.~/:" stay, everything else is %XX of its UTF-8 bytes.
fn encode(p: &str) -> String {
    let mut o = String::new();
    for b in p.replace('\\', "/").bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/:".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// "file://localhost/C:/Users/me/Music/a%20b.mp3".
pub fn location(path: &str) -> String {
    let p = path.replace('\\', "/");
    format!("file://localhost/{}", encode(p.trim_start_matches('/')))
}

/// rekordbox's POSITION_MARK Type for a Traktor-numbered cue kind (0 cue, 1 fade-in, 2 fade-out, 3 load, 5 loop); None for the grid (a TEMPO instead).
fn mark_type(kind: i64) -> Option<i64> {
    match kind {
        0 => Some(0),
        1 => Some(1),
        2 => Some(2),
        3 => Some(3),
        5 => Some(4),
        _ => None,
    }
}

fn track(id: usize, t: &Track, file: &str, cues: bool) -> String {
    let mut a = format!("TrackID=\"{id}\" Name=\"{}\" Artist=\"{}\"", esc(&t.title), esc(&t.artist));
    if !t.album.is_empty() {
        a.push_str(&format!(" Album=\"{}\"", esc(&t.album)));
    }
    if !t.genre.is_empty() {
        a.push_str(&format!(" Genre=\"{}\"", esc(&t.genre)));
    }
    if let Some(x) = t.secs.filter(|x| *x > 0.0) {
        a.push_str(&format!(" TotalTime=\"{}\"", x.round() as i64));
    }
    if let Some(b) = t.bpm.filter(|b| *b > 0.0) {
        a.push_str(&format!(" AverageBpm=\"{b:.2}\""));
    }
    if !t.comment.is_empty() {
        a.push_str(&format!(" Comments=\"{}\"", esc(&t.comment)));
    }
    if let Some(r) = t.rating.filter(|r| (1..=5).contains(r)) {
        a.push_str(&format!(" Rating=\"{}\"", r * 51));
    }
    if !t.key.is_empty() {
        a.push_str(&format!(" Tonality=\"{}\"", esc(&t.key)));
    }
    a.push_str(&format!(" Location=\"{}\"", esc(&location(file))));
    let mut inner = String::new();
    if cues {
        if let (Some(g), Some(b)) = (t.cues.iter().find(|c| c.kind == 4), t.bpm.filter(|b| *b > 0.0)) {
            inner.push_str(&format!("<TEMPO Inizio=\"{:.3}\" Bpm=\"{b:.2}\" Metro=\"4/4\" Battito=\"1\"/>", g.start_ms / 1000.0));
        }
        for c in &t.cues {
            let Some(ty) = mark_type(c.kind) else { continue };
            let end = if ty == 4 { format!(" End=\"{:.3}\"", (c.start_ms + c.len_ms) / 1000.0) } else { String::new() };
            inner.push_str(&format!("<POSITION_MARK Name=\"{}\" Type=\"{ty}\" Start=\"{:.3}\"{end} Num=\"{}\"/>", esc(&c.name), c.start_ms / 1000.0, c.hotcue));
        }
    }
    if inner.is_empty() { format!("<TRACK {a}/>\n") } else { format!("<TRACK {a}>{inner}</TRACK>\n") }
}

fn playlist(name: &str, ids: &[usize]) -> String {
    let mut s = format!("<NODE Name=\"{}\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">\n", esc(name), ids.len());
    for i in ids {
        s.push_str(&format!("<TRACK Key=\"{i}\"/>\n"));
    }
    s.push_str("</NODE>\n");
    s
}

/// The XML text for `plan`. `file_of` maps a track's own path to the file its entry points at (its copy, with copying on).
pub fn build(plan: &Plan, file_of: &HashMap<String, String>) -> String {
    let lists = || plan.gigs.iter().flat_map(|g| g.lists.iter().map(|l| &l.1)).chain(plan.playlists.iter());
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut collection = String::new();
    for t in lists().flat_map(|l| l.tracks.iter()) {
        if t.path.is_empty() || ids.contains_key(&t.path) {
            continue;
        }
        let id = ids.len() + 1;
        ids.insert(t.path.clone(), id);
        collection.push_str(&track(id, t, file_of.get(&t.path).map(String::as_str).unwrap_or(&t.path), plan.cues));
    }
    let keys = |l: &crate::export_write::Plist| -> Vec<usize> { l.tracks.iter().filter_map(|t| ids.get(&t.path).copied()).collect() };
    let mut nodes = String::new();
    let mut top = 0;
    for g in &plan.gigs {
        let mut inner = String::new();
        for (num, l) in &g.lists {
            inner.push_str(&playlist(&format!("{num:02} {}", l.name), &keys(l)));
        }
        nodes.push_str(&format!("<NODE Name=\"{}\" Type=\"0\" Count=\"{}\">\n{inner}</NODE>\n", esc(&g.root), g.lists.len()));
        top += 1;
    }
    for l in &plan.playlists {
        nodes.push_str(&playlist(&l.name, &keys(l)));
        top += 1;
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<DJ_PLAYLISTS Version=\"1.0.0\">\n<PRODUCT Name=\"rekordbox\" Version=\"6.0.0\" Company=\"AlphaTheta\"/>\n<COLLECTION Entries=\"{}\">\n{collection}</COLLECTION>\n<PLAYLISTS>\n<NODE Type=\"0\" Name=\"ROOT\" Count=\"{top}\">\n{nodes}</NODE>\n</PLAYLISTS>\n</DJ_PLAYLISTS>\n",
        ids.len()
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::export_nml::Cue;
    use crate::export_write::{GigOut, Plist};
    use quick_xml::events::Event;

    /// Every element with its attributes, in document order.
    pub fn elements(xml: &str) -> Vec<(String, Vec<(String, String)>)> {
        let mut r = quick_xml::Reader::from_str(xml);
        let mut out = Vec::new();
        loop {
            match r.read_event().unwrap() {
                Event::Start(e) | Event::Empty(e) => {
                    let attrs = e.attributes().flatten().map(|a| (String::from_utf8_lossy(a.key.as_ref()).to_string(), a.unescape_value().unwrap().to_string())).collect();
                    out.push((String::from_utf8_lossy(e.name().as_ref()).to_string(), attrs));
                }
                Event::Eof => break,
                _ => {}
            }
        }
        out
    }

    fn get<'a>(e: &'a (String, Vec<(String, String)>), k: &str) -> &'a str {
        e.1.iter().find(|a| a.0 == k).map(|a| a.1.as_str()).unwrap_or("")
    }

    #[test]
    fn locations_are_file_uris_with_encoded_names() {
        assert_eq!(location("C:\\Users\\me\\Music\\a b&c.mp3"), "file://localhost/C:/Users/me/Music/a%20b%26c.mp3");
        assert_eq!(location("E:/Crate export/Music/0001 é.flac"), "file://localhost/E:/Crate%20export/Music/0001%20%C3%A9.flac");
    }

    #[test]
    fn the_xml_reads_back_with_tracks_marks_the_grid_and_the_gig_folder_in_order() {
        let mut a = Track { title: "One <1>".into(), artist: "A & B".into(), secs: Some(200.4), path: "C:/Music/a.mp3".into(), bpm: Some(124.0), key: "8A".into(), rating: Some(4), ..Default::default() };
        a.cues = vec![
            Cue { name: "Drop".into(), kind: 0, start_ms: 1500.0, len_ms: 0.0, hotcue: 2 },
            Cue { name: String::new(), kind: 5, start_ms: 4000.0, len_ms: 2000.0, hotcue: -1 },
            Cue { name: "AutoGrid".into(), kind: 4, start_ms: 40.0, len_ms: 0.0, hotcue: -1 },
        ];
        let b = Track { title: "Two".into(), path: "C:/Music/b.mp3".into(), ..Default::default() };
        let plan = Plan {
            gigs: vec![GigOut { root: "Wedding, 6 Dec".into(), lists: vec![(1, Plist { name: "Doors".into(), times: String::new(), tracks: vec![a.clone(), b.clone()] }), (3, Plist { name: "Party".into(), times: String::new(), tracks: vec![b.clone(), a.clone()] })] }],
            playlists: vec![Plist { name: "Warm-up".into(), times: String::new(), tracks: vec![a.clone()] }],
            cues: true,
            ..Default::default()
        };
        let mut copies = HashMap::new();
        copies.insert("C:/Music/a.mp3".to_string(), "E:/Crate export/Music/0001 a.mp3".to_string());
        let xml = build(&plan, &copies);
        let el = elements(&xml);
        let names: Vec<&str> = el.iter().map(|e| e.0.as_str()).collect();
        assert_eq!(&names[..4], ["DJ_PLAYLISTS", "PRODUCT", "COLLECTION", "TRACK"]);
        let coll = el.iter().find(|e| e.0 == "COLLECTION").unwrap();
        assert_eq!(get(coll, "Entries"), "2");
        let t1 = &el[3];
        assert_eq!((get(t1, "TrackID"), get(t1, "Name"), get(t1, "Artist"), get(t1, "TotalTime"), get(t1, "AverageBpm"), get(t1, "Rating")), ("1", "One <1>", "A & B", "200", "124.00", "204"));
        assert_eq!(get(t1, "Location"), "file://localhost/E:/Crate%20export/Music/0001%20a.mp3");
        // the grid is a TEMPO (seconds), the cue and the loop are POSITION_MARKs with their Type, Start, End and Num
        let tempo = el.iter().find(|e| e.0 == "TEMPO").unwrap();
        assert_eq!((get(tempo, "Inizio"), get(tempo, "Bpm"), get(tempo, "Metro"), get(tempo, "Battito")), ("0.040", "124.00", "4/4", "1"));
        let marks: Vec<_> = el.iter().filter(|e| e.0 == "POSITION_MARK").collect();
        assert_eq!(marks.len(), 2);
        assert_eq!((get(marks[0], "Type"), get(marks[0], "Start"), get(marks[0], "Num"), get(marks[0], "Name")), ("0", "1.500", "2", "Drop"));
        assert_eq!((get(marks[1], "Type"), get(marks[1], "Start"), get(marks[1], "End"), get(marks[1], "Num")), ("4", "4.000", "6.000", "-1"));
        // the tree: ROOT > gig folder (Type 0) > "01 Doors" and "03 Party" (Type 1, KeyType 0) in order, then the library playlist
        let nodes: Vec<_> = el.iter().filter(|e| e.0 == "NODE").collect();
        assert_eq!(nodes.iter().map(|n| (get(n, "Name"), get(n, "Type"))).collect::<Vec<_>>(), [("ROOT", "0"), ("Wedding, 6 Dec", "0"), ("01 Doors", "1"), ("03 Party", "1"), ("Warm-up", "1")]);
        assert_eq!((get(nodes[1], "Count"), get(nodes[2], "KeyType"), get(nodes[2], "Entries")), ("2", "0", "2"));
        let keys: Vec<&str> = el.iter().skip_while(|e| get(e, "Name") != "03 Party").skip(1).take(2).map(|e| get(e, "Key")).collect();
        assert_eq!(keys, ["2", "1"], "03 Party lists Two, then One");
    }

    #[test]
    fn with_cues_off_no_mark_or_grid_is_written() {
        let mut a = Track { title: "One".into(), path: "C:/Music/a.mp3".into(), bpm: Some(120.0), ..Default::default() };
        a.cues = vec![Cue { kind: 0, start_ms: 5.0, hotcue: 0, ..Default::default() }, Cue { kind: 4, start_ms: 1.0, hotcue: -1, ..Default::default() }];
        let plan = Plan { playlists: vec![Plist { name: "P".into(), times: String::new(), tracks: vec![a] }], cues: false, ..Default::default() };
        let xml = build(&plan, &HashMap::new());
        assert!(!xml.contains("POSITION_MARK") && !xml.contains("TEMPO"));
    }
}
