//! Read-only Traktor collection.nml reader on a streaming XML parser: one pass, one track at a time, the raw entry kept per track,
//! never a panic on a damaged file (an error is reported and what was read stays). It only reads the stream it is given.
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};
use std::collections::BTreeMap;
use std::io::BufRead;

const MAX_DEPTH: usize = 256;
const MAX_VALUE: usize = 1 << 20;
const MAX_RAW: usize = 4 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NmlCue {
    pub name: String,
    /// Traktor's TYPE: 0 cue, 1 fade-in, 2 fade-out, 3 load, 4 grid, 5 loop
    pub kind: i64,
    pub start_ms: f64,
    pub len_ms: f64,
    /// -1 (memory cue) or the button 0..7
    pub hotcue: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NmlTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub label: String,
    pub comment: String,
    pub remixer: String,
    pub producer: String,
    pub lyrics: String,
    pub key_text: String,
    pub musical_key: Option<u8>,
    pub stars: u8,
    pub play_count: u32,
    pub last_played: String,
    pub import_date: String,
    pub release_date: String,
    pub seconds: Option<f64>,
    pub bitrate: u32,
    pub bpm: Option<f64>,
    pub bpm_locked: bool,
    pub perceived_db: Option<f64>,
    pub analyzed_db: Option<f64>,
    pub cues: Vec<NmlCue>,
    /// the path as Traktor wrote it (VOLUME + DIR + FILE, "/:" separating folders)
    pub traktor_path: String,
    /// the same as a Windows path
    pub path: String,
    /// every attribute of ENTRY, LOCATION, INFO, TEMPO, ... by "ELEMENT.ATTRIBUTE", so nothing Traktor wrote is lost
    pub attrs: BTreeMap<String, String>,
    /// the entry as it stood in the file
    pub raw: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Folder,
    List,
    Smart,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NmlNode {
    pub name: String,
    pub kind: NodeKind,
    /// Traktor paths of the tracks, in order (lists)
    pub tracks: Vec<String>,
    /// smart lists: the search expression, kept as text
    pub expression: Option<String>,
    pub children: Vec<NmlNode>,
}

#[derive(Clone, Debug, Default)]
pub struct NmlReport {
    pub version: Option<String>,
    pub declared_entries: Option<u64>,
    pub tracks: u64,
    /// ENTRY elements without a LOCATION (not tracks)
    pub without_location: u64,
    /// the same path twice: the later one is dropped
    pub duplicates: u64,
    pub playlists: u64,
    pub folders: u64,
    /// set when the file was damaged or too deep: what was read before it stays
    pub error: Option<String>,
}

pub fn traktor_to_windows(p: &str) -> String {
    p.replace("/:", "\\")
}

fn attrs_of(e: &BytesStart<'_>) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for a in e.attributes().with_checks(false).flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
        let mut val = match a.unescape_value() {
            Ok(s) => s.to_string(),
            Err(_) => String::from_utf8_lossy(&a.value).to_string(),
        };
        if val.len() > MAX_VALUE {
            let mut n = MAX_VALUE;
            while !val.is_char_boundary(n) {
                n -= 1;
            }
            val.truncate(n);
        }
        v.push((k, val));
    }
    v
}

fn get<'a>(a: &'a [(String, String)], k: &str) -> &'a str {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str()).unwrap_or("")
}

fn num(a: &[(String, String)], k: &str) -> Option<f64> {
    get(a, k).trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// "2026/10/19" as "2026-10-19".
fn date(s: &str) -> String {
    let p: Vec<&str> = s.trim().split('/').collect();
    match p.as_slice() {
        [y, m, d] => match (m.parse::<u32>(), d.parse::<u32>()) {
            (Ok(m), Ok(d)) => format!("{y}-{m:02}-{d:02}"),
            _ => s.trim().to_string(),
        },
        _ => s.trim().to_string(),
    }
}

/// RANKING 0..255 in steps of 51, or RATING 0..5 (or 0..100).
fn stars(info: &[(String, String)]) -> u8 {
    if let Ok(r) = get(info, "RANKING").parse::<u32>() {
        return ((r + 25) / 51).min(5) as u8;
    }
    get(info, "RATING").parse::<u32>().ok().map(|r| (if r > 5 { (r / 20).min(5) } else { r }) as u8).unwrap_or(0)
}

struct Pending {
    t: NmlTrack,
    located: bool,
    raw: Writer<Vec<u8>>,
}

impl Pending {
    fn new() -> Self {
        Pending { t: NmlTrack::default(), located: false, raw: Writer::new(Vec::new()) }
    }
}

fn attach(stack: &mut [NmlNode], roots: &mut Vec<NmlNode>, n: NmlNode, rep: &mut NmlReport) {
    match n.kind {
        NodeKind::Folder => rep.folders += 1,
        _ => rep.playlists += 1,
    }
    match stack.last_mut() {
        Some(p) => p.children.push(n),
        None => roots.push(n),
    }
}

fn fill_track(t: &mut NmlTrack, located: &mut bool, name: &str, a: &[(String, String)]) {
    match name {
        "LOCATION" => {
            let raw = format!("{}{}{}", get(a, "VOLUME"), get(a, "DIR"), get(a, "FILE"));
            t.path = traktor_to_windows(&raw);
            t.traktor_path = raw;
            *located = true;
        }
        "ALBUM" => t.album = get(a, "TITLE").to_string(),
        "INFO" => {
            t.genre = get(a, "GENRE").into();
            t.label = get(a, "LABEL").into();
            t.comment = get(a, "COMMENT").into();
            t.remixer = get(a, "REMIXER").into();
            t.producer = get(a, "PRODUCER").into();
            t.lyrics = get(a, "KEY_LYRICS").into();
            t.key_text = get(a, "KEY").into();
            t.stars = stars(a);
            t.play_count = num(a, "PLAYCOUNT").unwrap_or(0.0) as u32;
            t.last_played = date(get(a, "LAST_PLAYED"));
            t.import_date = date(get(a, "IMPORT_DATE"));
            t.release_date = date(get(a, "RELEASE_DATE"));
            t.seconds = num(a, "PLAYTIME_FLOAT").or_else(|| num(a, "PLAYTIME")).filter(|s| *s > 0.0);
            t.bitrate = num(a, "BITRATE").map(|b| if b >= 1000.0 { (b / 1000.0).round() as u32 } else { b as u32 }).unwrap_or(0);
        }
        "TEMPO" => t.bpm = num(a, "BPM").filter(|b| *b > 0.0),
        "LOUDNESS" => {
            t.perceived_db = num(a, "PERCEIVED_DB");
            t.analyzed_db = num(a, "ANALYZED_DB");
        }
        "MUSICAL_KEY" => t.musical_key = num(a, "VALUE").filter(|v| (0.0..24.0).contains(v)).map(|v| v as u8),
        "CUE_V2" => {
            if let Ok(kind) = get(a, "TYPE").trim().parse::<i64>() {
                t.cues.push(NmlCue {
                    name: get(a, "NAME").into(),
                    kind,
                    start_ms: num(a, "START").unwrap_or(0.0),
                    len_ms: num(a, "LEN").unwrap_or(0.0),
                    hotcue: get(a, "HOTCUE").trim().parse().unwrap_or(-1),
                });
            }
        }
        _ => {}
    }
}

/// Read a collection. `on_track` gets each track once (the first of a repeated path); the playlist tree is returned. Never panics.
pub fn read_nml<R: BufRead>(src: R, mut on_track: impl FnMut(NmlTrack)) -> (Vec<NmlNode>, NmlReport) {
    let mut rd = Reader::from_reader(src);
    rd.config_mut().check_end_names = false;
    let mut rep = NmlReport::default();
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut in_collection = false;
    let mut in_playlists = false;
    let mut in_list_entry = false;
    let mut pend: Option<Pending> = None;
    let mut seen = std::collections::HashSet::<String>::new();
    let mut stack: Vec<NmlNode> = Vec::new();
    let mut roots: Vec<NmlNode> = Vec::new();

    loop {
        buf.clear();
        let ev = match rd.read_event_into(&mut buf) {
            Ok(e) => e,
            Err(e) => {
                rep.error = Some(format!("the file is damaged near byte {}: {e}", rd.buffer_position()));
                break;
            }
        };
        let is_start = matches!(ev, Event::Start(_));
        let is_empty = matches!(ev, Event::Empty(_));
        let is_end = matches!(ev, Event::End(_));
        if matches!(ev, Event::Eof) {
            break;
        }
        if is_start {
            depth += 1;
            if depth > MAX_DEPTH {
                rep.error = Some(format!("nesting deeper than {MAX_DEPTH} levels near byte {}", rd.buffer_position()));
                break;
            }
        }
        // keep the entry as written (capped)
        if let Some(p) = pend.as_mut() {
            if p.raw.get_ref().len() <= MAX_RAW {
                let _ = p.raw.write_event(ev.borrow());
            }
        }
        if is_start || is_empty {
            let e = match &ev {
                Event::Start(e) | Event::Empty(e) => e,
                _ => continue,
            };
            let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
            let a = attrs_of(e);
            match name.as_str() {
                "NML" => rep.version = Some(get(&a, "VERSION").to_string()).filter(|v| !v.is_empty()),
                "COLLECTION" => {
                    in_collection = true;
                    rep.declared_entries = num(&a, "ENTRIES").map(|v| v as u64);
                }
                "PLAYLISTS" => in_playlists = true,
                "ENTRY" if in_collection && pend.is_none() => {
                    let mut p = Pending::new();
                    p.t.title = get(&a, "TITLE").to_string();
                    p.t.artist = get(&a, "ARTIST").to_string();
                    p.t.bpm_locked = get(&a, "LOCK") == "1";
                    for (k, v) in &a {
                        p.t.attrs.insert(format!("ENTRY.{k}"), v.clone());
                    }
                    let _ = p.raw.write_event(ev.borrow());
                    if is_empty {
                        rep.without_location += 1;
                    } else {
                        pend = Some(p);
                    }
                }
                "ENTRY" if in_playlists => in_list_entry = true,
                "PRIMARYKEY" if in_playlists && in_list_entry => {
                    if let Some(n) = stack.last_mut() {
                        n.tracks.push(get(&a, "KEY").to_string());
                    }
                }
                "NODE" if in_playlists => {
                    let kind = match get(&a, "TYPE") {
                        "FOLDER" => NodeKind::Folder,
                        "SMARTLIST" => NodeKind::Smart,
                        _ => NodeKind::List,
                    };
                    let node = NmlNode { name: get(&a, "NAME").to_string(), kind, tracks: Vec::new(), expression: None, children: Vec::new() };
                    if is_empty {
                        attach(&mut stack, &mut roots, node, &mut rep);
                    } else {
                        stack.push(node);
                    }
                }
                "SEARCH_EXPRESSION" if in_playlists => {
                    if let Some(n) = stack.last_mut() {
                        let text = a.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
                        n.expression = Some(text);
                    }
                }
                _ => {}
            }
            if let Some(p) = pend.as_mut() {
                if name != "ENTRY" {
                    for (k, v) in &a {
                        p.t.attrs.insert(format!("{name}.{k}"), v.clone());
                    }
                    fill_track(&mut p.t, &mut p.located, &name, &a);
                }
            }
        }
        if is_end {
            depth = depth.saturating_sub(1);
            let name = match &ev {
                Event::End(e) => String::from_utf8_lossy(e.name().as_ref()).to_string(),
                _ => String::new(),
            };
            match name.as_str() {
                "ENTRY" => {
                    if let Some(mut p) = pend.take() {
                        if p.located {
                            p.t.raw = p.raw.into_inner();
                            if seen.insert(p.t.path.clone()) {
                                rep.tracks += 1;
                                on_track(p.t);
                            } else {
                                rep.duplicates += 1;
                            }
                        } else {
                            rep.without_location += 1;
                        }
                    }
                    in_list_entry = false;
                }
                "COLLECTION" => in_collection = false,
                "PLAYLISTS" => in_playlists = false,
                "NODE" if in_playlists => {
                    if let Some(n) = stack.pop() {
                        attach(&mut stack, &mut roots, n, &mut rep);
                    }
                }
                _ => {}
            }
        }
    }
    // a damaged file may leave open nodes: keep them
    while let Some(n) = stack.pop() {
        attach(&mut stack, &mut roots, n, &mut rep);
    }
    (roots, rep)
}
