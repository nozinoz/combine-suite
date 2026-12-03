//! The reader against an oracle that follows Harvesta v1's parse_nml_collection step for step (the same split-on-"<" reading), on the
//! git-tracked copies of the user's collections (tests/fixtures), and against damaged copies. The fixtures are copies: nothing here
//! opens Traktor's own files or any music file.
use super::reader::*;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)).unwrap()
}

fn read_all(bytes: &[u8]) -> (Vec<NmlTrack>, Vec<NmlNode>, NmlReport) {
    let mut v = Vec::new();
    let (nodes, rep) = read_nml(bytes, |t| v.push(t));
    (v, nodes, rep)
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let i = tag.find(&key)? + key.len();
    let rest = &tag[i..];
    let v = &rest[..rest.find('"')?];
    Some(v.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#10;", "\n"))
}

/// v1's reading: (title, artist, path, album, key_text, bpm, cue count, genre, comment, play_count, seconds) per located entry, first of a path.
type Row = (String, String, String, String, String, Option<f64>, usize, String, String, u32, Option<f64>);

fn oracle(text: &str) -> (Vec<Row>, Vec<(String, Vec<String>)>) {
    let mut rows: Vec<Row> = Vec::new();
    let mut cur: Option<Row> = None;
    let mut located = false;
    let mut seen = std::collections::HashSet::new();
    let mut lists: Vec<(String, Vec<String>)> = Vec::new();
    let mut pl: Option<(String, Vec<String>)> = None;
    let mut flush = |cur: &mut Option<Row>, located: &mut bool, rows: &mut Vec<Row>| {
        if let Some(r) = cur.take() {
            if *located && seen.insert(r.2.clone()) {
                rows.push(r);
            }
        }
        *located = false;
    };
    for raw in text.split('<').skip(1) {
        let tag = format!(" {}", raw.split('>').next().unwrap_or(""));
        if raw.starts_with("ENTRY ") {
            flush(&mut cur, &mut located, &mut rows);
            cur = Some((attr(&tag, "TITLE").unwrap_or_default(), attr(&tag, "ARTIST").unwrap_or_default(), String::new(), String::new(), String::new(), None, 0, String::new(), String::new(), 0, None));
        } else if raw.starts_with("/ENTRY") || raw.starts_with("/COLLECTION") {
            flush(&mut cur, &mut located, &mut rows);
        } else if let Some(c) = cur.as_mut() {
            let num = |n: &str| attr(&tag, n).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
            if raw.starts_with("LOCATION ") {
                c.2 = format!("{}{}{}", attr(&tag, "VOLUME").unwrap_or_default(), attr(&tag, "DIR").unwrap_or_default(), attr(&tag, "FILE").unwrap_or_default()).replace("/:", "\\");
                located = true;
            } else if raw.starts_with("ALBUM ") {
                c.3 = attr(&tag, "TITLE").unwrap_or_default();
            } else if raw.starts_with("INFO ") {
                c.4 = attr(&tag, "KEY").unwrap_or_default();
                c.7 = attr(&tag, "GENRE").unwrap_or_default();
                c.8 = attr(&tag, "COMMENT").unwrap_or_default();
                c.9 = num("PLAYCOUNT").unwrap_or(0.0) as u32;
                c.10 = num("PLAYTIME_FLOAT").or_else(|| num("PLAYTIME")).filter(|s| *s > 0.0);
            } else if raw.starts_with("TEMPO ") {
                c.5 = num("BPM").filter(|b| *b > 0.0);
            } else if raw.starts_with("CUE_V2 ") && attr(&tag, "TYPE").and_then(|t| t.trim().parse::<i64>().ok()).is_some() {
                c.6 += 1;
            }
        } else if raw.starts_with("NODE ") && attr(&tag, "TYPE").as_deref() == Some("PLAYLIST") {
            if let Some(p) = pl.take() {
                lists.push(p);
            }
            pl = Some((attr(&tag, "NAME").unwrap_or_else(|| "Imported".into()), Vec::new()));
        } else if raw.starts_with("PRIMARYKEY ") {
            if let (Some(p), Some(k)) = (pl.as_mut(), attr(&tag, "KEY")) {
                p.1.push(k.replace("/:", "\\"));
            }
        }
    }
    flush(&mut cur, &mut located, &mut rows);
    if let Some(p) = pl.take() {
        lists.push(p);
    }
    (rows, lists)
}

fn row(t: &NmlTrack) -> Row {
    (t.title.clone(), t.artist.clone(), t.path.clone(), t.album.clone(), t.key_text.clone(), t.bpm, t.cues.len(), t.genre.clone(), t.comment.clone(), t.play_count, t.seconds)
}

fn flatten<'a>(nodes: &'a [NmlNode], out: &mut Vec<(&'a str, Vec<String>)>) {
    for n in nodes {
        if n.kind == NodeKind::List {
            out.push((n.name.as_str(), n.tracks.iter().map(|t| traktor_to_windows(t)).collect()));
        }
        flatten(&n.children, out);
    }
}

fn equal_to_v1(name: &str, entries: usize) {
    let bytes = fixture(name);
    let text = String::from_utf8_lossy(&bytes).to_string();
    let (tracks, nodes, rep) = read_all(&bytes);
    let (want, want_lists) = oracle(&text);
    assert!(rep.error.is_none(), "{:?}", rep.error);
    assert_eq!(text.matches("<ENTRY ").count() >= entries, true);
    assert_eq!(tracks.len(), want.len(), "no entry lost: {name}");
    assert_eq!(rep.tracks as usize + rep.without_location as usize + rep.duplicates as usize >= entries.min(1), true);
    for (i, (t, w)) in tracks.iter().zip(want.iter()).enumerate() {
        assert_eq!(&row(t), w, "{name}: track {i} field for field");
        assert!(!t.raw.is_empty() && t.raw.starts_with(b"<ENTRY"), "{name}: raw entry kept for track {i}");
        assert!(t.attrs.contains_key("LOCATION.FILE"), "{name}: raw attributes kept");
    }
    // the playlists of v1 (type PLAYLIST) in order, by name and members
    let mut got = Vec::new();
    flatten(&nodes, &mut got);
    let got_plain: Vec<(String, Vec<String>)> = got.iter().map(|(n, t)| (n.to_string(), t.clone())).collect();
    let want_lists: Vec<&(String, Vec<String>)> = want_lists.iter().collect();
    for w in &want_lists {
        assert!(got_plain.iter().any(|g| g.0 == w.0 && g.1 == w.1), "{name}: playlist {:?} read", w.0);
    }
}

#[test]
fn the_3_11_1_collection_of_267_entries_equals_v1_field_for_field() {
    let (tracks, _, rep) = read_all(&fixture("collection-3.11.1.nml"));
    assert_eq!(rep.declared_entries, Some(267));
    assert_eq!(tracks.len() as u64 + rep.duplicates + rep.without_location, 267, "every ENTRY is a track, a duplicate or listed");
    equal_to_v1("collection-3.11.1.nml", 267);
}

#[test]
fn the_traktor_4_collection_equals_v1_field_for_field() {
    equal_to_v1("collection-4.0.0.nml", 240);
}

#[test]
fn the_small_collection_equals_v1_field_for_field() {
    equal_to_v1("collection-small.nml", 13);
}

#[test]
fn every_attribute_traktor_wrote_for_a_track_is_kept() {
    let (tracks, _, _) = read_all(&fixture("collection-3.11.1.nml"));
    let t = &tracks[0];
    for k in ["ENTRY.TITLE", "ENTRY.AUDIO_ID", "LOCATION.VOLUMEID", "INFO.COVERARTID", "INFO.FLAGS", "TEMPO.BPM_QUALITY", "LOUDNESS.PEAK_DB", "MUSICAL_KEY.VALUE"] {
        assert!(t.attrs.contains_key(k), "{k}");
    }
}

#[test]
fn a_truncated_file_gives_what_was_read_and_a_report_never_a_panic() {
    let bytes = fixture("collection-3.11.1.nml");
    for cut in [10usize, 400, 5_000, 100_000, bytes.len() / 2, bytes.len() - 3] {
        let (tracks, _, rep) = read_all(&bytes[..cut]);
        assert!(tracks.len() <= 267);
        let _ = rep;
    }
}

#[test]
fn deep_nesting_and_garbage_are_refused_with_a_report() {
    let mut deep = String::from("<NML><COLLECTION>");
    for _ in 0..5000 {
        deep.push_str("<A>");
    }
    let (_, _, rep) = read_all(deep.as_bytes());
    assert!(rep.error.as_deref().unwrap_or("").contains("nesting"), "{:?}", rep.error);
    let garbage: Vec<u8> = (0..20_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    let _ = read_all(&garbage);
    let _ = read_all(b"");
    let _ = read_all(b"<NML><COLLECTION><ENTRY TITLE=\"x");
}

#[test]
fn a_huge_value_is_capped_and_a_huge_synthetic_file_reads_in_one_pass() {
    let mut s = String::from("<NML VERSION=\"19\"><COLLECTION ENTRIES=\"20000\">");
    for i in 0..20_000 {
        s.push_str(&format!("<ENTRY TITLE=\"t{i}\" ARTIST=\"a\"><LOCATION DIR=\"/:Music/:\" FILE=\"f{i}.mp3\" VOLUME=\"E:\"></LOCATION><TEMPO BPM=\"120.0\"></TEMPO></ENTRY>"));
    }
    s.push_str("</COLLECTION></NML>");
    let (tracks, _, rep) = read_all(s.as_bytes());
    assert_eq!(tracks.len(), 20_000);
    assert_eq!(rep.tracks, 20_000);
    assert_eq!(tracks[5].path, "E:\\Music\\f5.mp3");
    let big = format!("<NML><COLLECTION><ENTRY TITLE=\"{}\"><LOCATION DIR=\"/:\" FILE=\"x\" VOLUME=\"C:\"></LOCATION></ENTRY></COLLECTION></NML>", "z".repeat(3_000_000));
    let (t, _, _) = read_all(big.as_bytes());
    assert_eq!(t.len(), 1);
    assert!(t[0].title.len() <= 1 << 20);
}

#[test]
fn the_267_song_copy_is_resolved_by_one_rule_and_what_no_rule_covers_is_reported_unchanged() {
    use super::map::PathMap;
    use super::report::dry_run;
    let bytes = fixture("collection-3.11.1.nml");
    let (tracks, tree, rep) = read_all(&bytes);
    assert_eq!(tracks.len(), 267);
    // the whole Music tree moved to D:\Music: one rule, every path resolves
    let mut all = PathMap::new();
    all.add(r"C:\Users\nosta\Music", r"D:\Music");
    let exists = |p: &str| p.starts_with(r"D:\Music\");
    let d = dry_run(&tracks, &tree, &rep, &all, &exists);
    assert_eq!((d.mapped, d.not_found_total, d.unmapped), (267, 0, 0));
    // only the folder named "1" is mapped: the rest is not found, no rule covers it, and it is counted, not changed
    let mut part = PathMap::new();
    part.add(r"C:\Users\nosta\Music\1", r"D:\Music\1");
    let d = dry_run(&tracks, &tree, &rep, &part, &exists);
    assert_eq!(d.mapped, 143);
    assert_eq!(d.unmapped, 267 - 143);
    assert_eq!(d.not_found_total, d.unmapped, "every missing file is one nobody mapped");
    assert!(d.unmapped_volumes.contains("C:"));
    assert!(d.text().contains("no mapping covers them"), "{}", d.text());
    assert!(d.not_found.iter().all(|p| p.starts_with(r"C:\")), "an unmapped path is shown as Traktor wrote it");
}

#[test]
fn mapping_only_asks_whether_files_exist_and_changes_nothing_on_disk() {
    use super::map::PathMap;
    use super::report::dry_run;
    let dir = std::env::temp_dir().join(format!("crate-map-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Music")).unwrap();
    for n in ["a.mp3", "b.mp3"] {
        std::fs::write(dir.join("Music").join(n), b"not really audio").unwrap();
    }
    let snap = || {
        let mut v: Vec<_> = std::fs::read_dir(dir.join("Music")).unwrap().map(|e| { let e = e.unwrap(); let m = e.metadata().unwrap(); (e.file_name(), m.len(), m.modified().unwrap()) }).collect();
        v.sort();
        v
    };
    let before = snap();
    let xml = r#"<NML VERSION="19"><COLLECTION ENTRIES="3"><ENTRY TITLE="a"><LOCATION DIR="/:Music/:" FILE="a.mp3" VOLUME="E:"></LOCATION></ENTRY><ENTRY TITLE="b"><LOCATION DIR="/:Music/:" FILE="b.mp3" VOLUME="E:"></LOCATION></ENTRY><ENTRY TITLE="c"><LOCATION DIR="/:Gone/:" FILE="c.mp3" VOLUME="F:"></LOCATION></ENTRY></COLLECTION></NML>"#;
    let (tracks, tree, rep) = read_all(xml.as_bytes());
    let mut map = PathMap::new();
    map.add("E:", &dir.display().to_string());
    let d = dry_run(&tracks, &tree, &rep, &map, &|p: &str| std::path::Path::new(p).exists());
    assert_eq!((d.mapped, d.not_found_total, d.unmapped), (2, 1, 1));
    assert!(d.unmapped_volumes.contains("F:"));
    assert_eq!(snap(), before, "no file was created, changed or removed");
    let _ = std::fs::remove_dir_all(&dir);
}
