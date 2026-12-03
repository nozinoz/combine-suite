//! V2-C2 / Crate T12: a Harvesta 1 library reader and its dry-run report.
//!
//! Reads a COPY of a Harvesta 1 data folder (never the live one) and says, for every song, cue,
//! grid, playlist, smartlist, play, stripe, analysis file and stem cache, what would map into a
//! Crate library (crate-record.md section 6) and what would be lost. Nothing is written except
//! the report. Audio files the collection points at are only opened for reading, to look at
//! their header (sample rate, MP3 Info frame and LAME tag); they are never changed.
//!
//! An independent reader written from the format description, not Harvesta 1's code.
//!
//! v1_reader <data folder copy> <out folder> [--no-probe]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};

// ---- text helpers -------------------------------------------------------------------------------

/// v1's unescape: \\ \t \n \r \s (= ';'); any other \x is x; a lone trailing \ is dropped.
fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            o.push(c);
            continue;
        }
        match it.next() {
            Some('t') => o.push('\t'),
            Some('n') => o.push('\n'),
            Some('r') => o.push('\r'),
            Some('s') => o.push(';'),
            Some(x) => o.push(x),
            None => {}
        }
    }
    o
}

fn pct_decode(s: &str) -> String {
    s.replace("%3B", ";").replace("%2C", ",").replace("%25", "%")
}

/// 64-bit FNV-1a over the UTF-8 bytes, 16 hex digits (v1's file-name hash).
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn esc_cell(s: &str) -> String {
    s.replace('\t', " ").replace('\n', " ").replace('\r', " ")
}

// ---- the collection -----------------------------------------------------------------------------

#[derive(Default, Clone)]
struct Track {
    line: usize,
    fields: Vec<(String, String)>,
}
impl Track {
    fn get(&self, k: &str) -> Option<&str> {
        self.fields.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn r#ref(&self) -> String {
        self.get("ref").unwrap_or("").to_string()
    }
}

#[derive(Clone)]
struct Node {
    id: String,
    parent: String,
    kind: char,
    name: String,
}

#[derive(Default)]
struct Collection {
    version: u32,
    source: String,
    tracks: Vec<Track>,
    nodes: Vec<Node>,
    items: Vec<(String, String)>,
    smart_mode: HashMap<String, String>,
    rules: Vec<(String, String, String, String)>,
    prep: Option<String>,
    unknown: Vec<(usize, String)>,
    end: Option<usize>,
    raw_len: usize,
}

const KNOWN_TRACK_KEYS: &[&str] = &[
    "ref", "title", "artist", "album", "label", "genre", "comment", "comment2", "remixer", "producer", "mix", "catno", "date", "lyrics", "keytext",
    "imported", "lastplayed", "trackno", "bitrate", "rating", "color", "plays", "bpm", "secs", "key", "grid", "gain", "gridm", "cues", "cover", "flags",
];
const RULE_FIELDS: &[&str] = &[
    "Analysis Lock", "Analyzed status", "Artist", "BPM", "Bitrate", "Catalog No.", "Color", "Comment", "Comment2", "Content Type", "File Availability",
    "File Name", "File Path", "Genre", "Import Date", "Key", "Key Text", "Label", "Last Played Date", "Lyrics", "Media Source", "Mix", "Play Count",
    "Played This Session", "Producer", "Rating", "Release", "Release Date", "Remixer", "Time", "Title",
];
const RULE_OPS: &[&str] = &[
    "contains", "does not contain", "is", "is not", "starts with", "ends with", "is less than", "is greater than", "is in range", "yes", "no",
    "is before", "is after", "in the last (days)",
];

/// Parse; Err says why the text is not a whole v1 collection.
fn parse_collection(text: &str) -> Result<Collection, String> {
    let mut c = Collection { raw_len: text.len(), ..Default::default() };
    let mut lines = text.split('\n');
    let head = lines.next().unwrap_or("").trim_end_matches('\r');
    let v = head.strip_prefix("#HARVESTA-COLLECTION ").ok_or("no #HARVESTA-COLLECTION header")?;
    c.version = v.trim().parse().map_err(|_| format!("bad version '{v}'"))?;
    for (i, raw) in text.split('\n').enumerate().skip(1) {
        let l = raw.trim_end_matches('\r');
        if l.is_empty() {
            continue;
        }
        let p: Vec<&str> = l.split('\t').collect();
        match p[0] {
            "T" => {
                let mut t = Track { line: i + 1, ..Default::default() };
                for f in &p[1..] {
                    if let Some((k, v)) = f.split_once('=') {
                        t.fields.push((k.to_string(), unescape(v)));
                    }
                }
                c.tracks.push(t);
            }
            "N" if p.len() >= 5 => c.nodes.push(Node { id: p[1].into(), parent: p[2].into(), kind: p[3].chars().next().unwrap_or('P'), name: unescape(p[4]) }),
            "I" if p.len() >= 3 => c.items.push((p[1].into(), unescape(p[2]))),
            "M" if p.len() >= 3 => {
                c.smart_mode.insert(p[1].into(), p[2].into());
            }
            "R" if p.len() >= 5 => c.rules.push((p[1].into(), p[2].into(), p[3].into(), unescape(p[4]))),
            "PREP" if p.len() >= 2 => c.prep = Some(p[1].into()),
            x if x.starts_with("END ") => c.end = x[4..].trim().parse().ok(),
            _ => c.unknown.push((i + 1, l.chars().take(120).collect())),
        }
    }
    if c.version >= 2 {
        if !text.ends_with('\n') {
            return Err("version 2 file does not end in a newline (truncated)".into());
        }
        match c.end {
            Some(k) if k == c.tracks.len() => {}
            Some(k) => return Err(format!("END says {k} tracks, the file has {}", c.tracks.len())),
            None => return Err("version 2 file has no END line (truncated)".into()),
        }
    }
    Ok(c)
}

/// v1's recovery order: the file, a complete .tmp, then .bak.
fn load_collection(dir: &Path, notes: &mut Vec<String>) -> Option<Collection> {
    for name in ["collection.txt", "collection.txt.tmp", "collection.txt.bak"] {
        let p = dir.join(name);
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        match parse_collection(&text) {
            Ok(mut c) => {
                c.source = name.to_string();
                return Some(c);
            }
            Err(e) => notes.push(format!("{name}: not used: {e}")),
        }
    }
    None
}

// ---- cues and grid --------------------------------------------------------------------------------

#[derive(Clone)]
struct Cue {
    kind: u8,
    pos: f64,
    len: f64,
    slot: i32,
    name: String,
}
const CUE_KIND: [&str; 6] = ["Cue", "Fade-In", "Fade-Out", "Load", "Grid", "Loop"];

fn parse_cues(v: &str, bad: &mut Vec<String>) -> Vec<Cue> {
    let mut out = Vec::new();
    for it in v.split(';').filter(|s| !s.is_empty()) {
        let p: Vec<&str> = it.splitn(5, ',').collect();
        let ok = p.len() == 5;
        let kind = p.first().and_then(|x| x.parse::<u8>().ok());
        match (ok, kind) {
            (true, Some(k)) if k <= 5 => out.push(Cue {
                kind: k,
                pos: p[1].parse().unwrap_or(0.0),
                len: p[2].parse().unwrap_or(0.0),
                slot: p[3].parse().unwrap_or(-1),
                name: pct_decode(p[4]),
            }),
            _ => bad.push(it.to_string()),
        }
    }
    out
}

fn parse_gridm(v: &str) -> Vec<(f64, f64)> {
    v.split(';').filter_map(|m| m.split_once('@')).filter_map(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).collect()
}

// ---- audio file headers (read only) -----------------------------------------------------------

#[derive(Clone, Default)]
struct Probe {
    exists: bool,
    readable: bool,
    format: String,
    rate: Option<u32>,
    /// MP3: a (no Info frame), b (Info with a valid LAME tag), c (Info without, or a bad tag).
    mp3_class: Option<char>,
    lame_delay: Option<u32>,
    lame_pad: Option<u32>,
    encoder: String,
    size: u64,
    note: String,
}

fn crc16_arc(d: &[u8]) -> u16 {
    let mut c: u16 = 0;
    for &b in d {
        c ^= b as u16;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 };
        }
    }
    c
}

fn probe(path: &Path) -> Probe {
    let mut p = Probe::default();
    let Ok(md) = std::fs::metadata(path) else { return p };
    p.exists = true;
    p.size = md.len();
    let Ok(mut f) = std::fs::File::open(path) else {
        p.note = "cannot open".into();
        return p;
    };
    let mut buf = vec![0u8; 256 * 1024];
    let n = f.read(&mut buf).unwrap_or(0);
    buf.truncate(n);
    // an MP3's ID3v2 tag (cover art) can be larger than that: read from just after it instead
    if buf.len() > 10 && &buf[0..3] == b"ID3" {
        let sz = ((buf[6] as u64 & 0x7f) << 21) | ((buf[7] as u64 & 0x7f) << 14) | ((buf[8] as u64 & 0x7f) << 7) | (buf[9] as u64 & 0x7f);
        let end = 10 + sz + if buf[5] & 0x10 != 0 { 10 } else { 0 };
        if end + 4096 > buf.len() as u64 {
            use std::io::{Seek, SeekFrom};
            if f.seek(SeekFrom::Start(end)).is_ok() {
                let mut b2 = vec![0u8; 64 * 1024];
                let n2 = f.read(&mut b2).unwrap_or(0);
                b2.truncate(n2);
                // a fake empty tag in front, so probe_mp3 starts at the first frame
                buf = [b"ID3\x03\x00\x00\x00\x00\x00\x00".as_slice(), &b2].concat();
            }
        }
    }
    p.readable = n > 0;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    p.format = ext.clone();
    match ext.as_str() {
        "mp3" => probe_mp3(&buf, &mut p),
        "flac" => {
            if buf.len() > 42 && &buf[0..4] == b"fLaC" {
                // STREAMINFO: sample rate is 20 bits at byte 18 of the block (offset 8+10)
                let b = &buf[8 + 10..];
                p.rate = Some(((b[0] as u32) << 12) | ((b[1] as u32) << 4) | ((b[2] as u32) >> 4));
            } else {
                p.note = "no fLaC header".into();
            }
        }
        "wav" => {
            let mut i = 12;
            while i + 8 <= buf.len() {
                let len = u32::from_le_bytes([buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7]]) as usize;
                if &buf[i..i + 4] == b"fmt " && i + 16 <= buf.len() {
                    p.rate = Some(u32::from_le_bytes([buf[i + 12], buf[i + 13], buf[i + 14], buf[i + 15]]));
                    break;
                }
                i += 8 + len + (len & 1);
            }
        }
        _ => p.note = "rate not read for this format by the dry run".into(),
    }
    p
}

fn probe_mp3(b: &[u8], p: &mut Probe) {
    let mut i = 0usize;
    if b.len() > 10 && &b[0..3] == b"ID3" {
        let sz = ((b[6] as usize & 0x7f) << 21) | ((b[7] as usize & 0x7f) << 14) | ((b[8] as usize & 0x7f) << 7) | (b[9] as usize & 0x7f);
        i = 10 + sz + if b[5] & 0x10 != 0 { 10 } else { 0 };
    }
    // the first frame header
    while i + 4 < b.len() && !(b[i] == 0xff && b[i + 1] & 0xe0 == 0xe0 && (b[i + 1] >> 1) & 3 != 0 && (b[i + 2] >> 4) != 0xf && (b[i + 2] >> 2) & 3 != 3) {
        i += 1;
    }
    if i + 4 >= b.len() {
        p.note = "no MP3 frame in the first 256 KB".into();
        return;
    }
    let ver = (b[i + 1] >> 3) & 3; // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
    let sri = (b[i + 2] >> 2) & 3;
    let base = [44100u32, 48000, 32000][sri as usize];
    p.rate = Some(match ver {
        3 => base,
        2 => base / 2,
        _ => base / 4,
    });
    let mono = (b[i + 3] >> 6) == 3;
    let side = match (ver == 3, mono) {
        (true, false) => 32,
        (true, true) => 17,
        (false, false) => 17,
        (false, true) => 9,
    };
    let x = i + 4 + side;
    if x + 8 > b.len() || !(&b[x..x + 4] == b"Info" || &b[x..x + 4] == b"Xing") {
        p.mp3_class = Some('a');
        return;
    }
    // Xing flags tell which optional fields follow
    let flags = u32::from_be_bytes([b[x + 4], b[x + 5], b[x + 6], b[x + 7]]);
    let mut l = x + 8;
    if flags & 1 != 0 {
        l += 4;
    }
    if flags & 2 != 0 {
        l += 4;
    }
    if flags & 4 != 0 {
        l += 100;
    }
    if flags & 8 != 0 {
        l += 4;
    }
    if l + 36 > b.len() {
        p.mp3_class = Some('c');
        p.note = "Info frame cut short".into();
        return;
    }
    let enc: String = b[l..l + 9].iter().map(|&c| if (32..127).contains(&c) { c as char } else { '.' }).collect();
    p.encoder = enc.trim_end_matches('.').trim().to_string();
    let is_lame = enc.starts_with("LAME") || enc.starts_with("L3.99") || enc.starts_with("Lavc") || enc.starts_with("Lavf");
    // the LAME tag: delay and padding 12 bits each at +21, tag CRC over the frame's first 190 bytes at +34
    let d = &b[l + 21..l + 24];
    let delay = ((d[0] as u32) << 4) | ((d[1] as u32) >> 4);
    let pad = (((d[1] & 0x0f) as u32) << 8) | d[2] as u32;
    let crc_ok = i + 192 <= b.len() && {
        let want = u16::from_be_bytes([b[l + 34], b[l + 35]]);
        crc16_arc(&b[i..i + 190]) == want && l + 36 == i + 192
    };
    let lavc = enc.starts_with("Lavc") || enc.starts_with("Lavf");
    if is_lame {
        p.lame_delay = Some(delay);
        p.lame_pad = Some(pad);
    }
    p.mp3_class = Some(if is_lame && !lavc && crc_ok { 'b' } else { 'c' });
    if is_lame && !crc_ok {
        p.note = "LAME tag CRC does not match".into();
    }
}

// ---- other files ------------------------------------------------------------------------------

struct AnalysisFile {
    name: String,
    path: String,
    ok: bool,
    rate: Option<u32>,
    bpm: Option<f64>,
    grid_frames: Option<f64>,
    key: Option<u8>,
}

fn read_analysis(p: &Path) -> AnalysisFile {
    let text = std::fs::read_to_string(p).unwrap_or_default();
    let mut a = AnalysisFile { name: p.file_name().unwrap().to_string_lossy().into(), path: String::new(), ok: false, rate: None, bpm: None, grid_frames: None, key: None };
    let lines: Vec<&str> = text.lines().collect();
    if lines.first() != Some(&"#HARVESTA-ANALYSIS 1") || lines.last() != Some(&"#END") {
        return a;
    }
    let bits = |v: &str| u64::from_str_radix(v, 16).ok().map(f64::from_bits);
    for l in &lines {
        if let Some((k, v)) = l.split_once('=') {
            match k {
                "path" => a.path = v.to_string(),
                "rate" => a.rate = v.parse().ok(),
                "bpm" => a.bpm = bits(v),
                "grid" => a.grid_frames = bits(v),
                "key" => a.key = v.parse().ok(),
                _ => {}
            }
        }
    }
    a.ok = !a.path.is_empty() && a.bpm.is_some_and(|b| b.is_finite() && b > 0.0);
    a
}

fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.flatten().map(|e| if e.path().is_dir() { dir_size(&e.path()) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }).sum()
}

// ---- the report -------------------------------------------------------------------------------

struct Detail {
    rows: Vec<[String; 6]>,
}
impl Detail {
    /// kind, item, part, goes to, outcome (map | convert | pending | not carried | warn), note
    fn add(&mut self, kind: &str, item: &str, part: &str, to: &str, outcome: &str, note: &str) {
        self.rows.push([kind, item, part, to, outcome, note].map(|s| esc_cell(s)));
    }
}

fn field_target(k: &str) -> &'static str {
    match k {
        "ref" => "record_path.path",
        "title" | "artist" | "album" | "label" | "genre" | "comment" | "remixer" | "producer" | "mix" | "catno" | "date" | "lyrics" | "keytext" | "trackno" | "bitrate" => "record tags (effective)",
        "comment2" => "record.comment2",
        "rating" => "record.rating",
        "color" => "record.colour (v1 7-colour table with RGB)",
        "imported" => "record.first_imported",
        "lastplayed" => "record.last_played",
        "plays" => "record.play_count",
        "bpm" => "analysis tempo + record.bpm",
        "key" => "analysis key + record.key_index",
        "gain" => "analysis gain + record.gain_db",
        "secs" => "record.duration_frames (secs x rate)",
        "grid" | "gridm" => "grid + grid_anchor",
        "cues" => "cue rows",
        "cover" => "art\\",
        "flags" => "played_mark, locks, analyzed, has cover, cover_removed, state",
        _ => "",
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn SetPriorityClass(h: isize, class: u32) -> i32;
}

fn main() {
    // below-normal priority (BELOW_NORMAL_PRIORITY_CLASS), as the v2 measuring rules ask
    unsafe {
        SetPriorityClass(GetCurrentProcess(), 0x4000);
    }
    let a: Vec<String> = std::env::args().collect();
    let src = PathBuf::from(&a[1]);
    let out = PathBuf::from(&a[2]);
    let do_probe = !a.iter().any(|x| x == "--no-probe");
    std::fs::create_dir_all(&out).unwrap();
    let t0 = std::time::Instant::now();
    let mut notes: Vec<String> = Vec::new();
    let mut det = Detail { rows: Vec::new() };
    let mut warn: Vec<String> = Vec::new();
    let Some(c) = load_collection(&src, &mut notes) else {
        eprintln!("no readable collection in {}: {notes:?}", src.display());
        std::process::exit(2);
    };
    if c.version > 2 {
        warn.push(format!("collection version {} is newer than this reader knows (1, 2): read as 2 here; the real migration refuses it", c.version));
    }

    // ---- tracks
    let mut probes: HashMap<String, Probe> = HashMap::new();
    let mut demo = 0usize;
    let mut dup: HashMap<String, Vec<String>> = HashMap::new();
    let mut cue_by_kind = [0usize; 6];
    let (mut hot, mut loops, mut with_grid, mut with_gridm, mut anchors, mut grid_dupe) = (0, 0, 0, 0, 0, 0);
    let mut bad_cues = 0usize;
    let mut slot_bad = 0usize;
    let mut pending_pos = 0usize;
    let mut positions = 0usize;
    let mut unknown_keys: BTreeMap<String, usize> = BTreeMap::new();
    let mut fmt_count: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut class_count: BTreeMap<char, usize> = BTreeMap::new();
    let (mut delay_min, mut delay_max) = (u32::MAX, 0u32);
    let mut flag_count: BTreeMap<char, usize> = BTreeMap::new();
    let mut covers = 0usize;
    let mut field_count: BTreeMap<String, usize> = BTreeMap::new();
    let refs: HashSet<String> = c.tracks.iter().map(|t| t.r#ref()).collect();
    for t in &c.tracks {
        let r = t.r#ref();
        let label = if r.is_empty() { format!("line {}", t.line) } else { r.clone() };
        if r.starts_with("demo:") {
            demo += 1;
            det.add("song", &label, "whole track", "", "not carried", "built-in demo: Harvesta 2 makes its own");
            continue;
        }
        dup.entry(r.to_lowercase().replace('/', "\\")).or_default().push(r.clone());
        let pr = if do_probe { probe(Path::new(&r)) } else { Probe::default() };
        probes.insert(r.clone(), pr.clone());
        let fe = fmt_count.entry(Path::new(&r).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "?".into())).or_default();
        fe.0 += 1;
        if pr.exists {
            fe.1 += 1;
        }
        if let Some(k) = pr.mp3_class {
            *class_count.entry(k).or_default() += 1;
        }
        if let Some(d) = pr.lame_delay {
            delay_min = delay_min.min(d);
            delay_max = delay_max.max(d);
        }
        let file_note = if !do_probe {
            "file not probed".to_string()
        } else if !pr.exists {
            "file missing: positions kept as seconds, pending".to_string()
        } else {
            format!("file found, {} Hz{}{}", pr.rate.map(|x| x.to_string()).unwrap_or("?".into()), pr.mp3_class.map(|k| format!(", MP3 class {k}")).unwrap_or_default(), if pr.note.is_empty() { String::new() } else { format!(", {}", pr.note) })
        };
        det.add("song", &label, "record", "record + record_path", if pr.exists || !do_probe { "map" } else { "pending" }, &file_note);
        for (k, v) in &t.fields {
            *field_count.entry(k.clone()).or_default() += 1;
            if !KNOWN_TRACK_KEYS.contains(&k.as_str()) {
                *unknown_keys.entry(k.clone()).or_default() += 1;
                det.add("song", &label, &format!("field {k}"), "raw collection blob", "warn", "unknown field: kept in the raw blob only");
                continue;
            }
            match k.as_str() {
                "ref" | "cues" | "gridm" | "grid" | "flags" => {}
                "secs" => det.add("song", &label, "secs", field_target(k), if pr.rate.is_some() { "convert" } else { "pending" }, &format!("{v} s")),
                "cover" => {
                    covers += 1;
                    let exists = Path::new(v).exists() || src.join("Covers").join(Path::new(v).file_name().unwrap_or_default()).exists();
                    det.add("song", &label, "cover", field_target(k), if exists { "map" } else { "warn" }, if exists { "copied into art\\" } else { "cover file not found" });
                }
                _ => det.add("song", &label, k, field_target(k), "map", &v.chars().take(60).collect::<String>()),
            }
        }
        if let Some(fl) = t.get("flags") {
            for ch in fl.chars() {
                *flag_count.entry(ch).or_default() += 1;
                let (to, ok) = match ch {
                    'p' => ("played_mark", true),
                    'l' => ("grid and analysis lock", true),
                    'a' => ("record.analyzed", true),
                    'c' => ("has embedded cover", true),
                    'x' => ("cover_removed", true),
                    'f' => ("state = unreadable", true),
                    _ => ("", false),
                };
                det.add("song", &label, &format!("flag {ch}"), to, if ok { "map" } else { "warn" }, if ok { "" } else { "unknown flag letter" });
            }
        }
        let conv = if pr.rate.is_some() { "convert" } else { "pending" };
        // grid
        let gm = t.get("gridm").map(parse_gridm).unwrap_or_default();
        if let Some(g) = t.get("grid") {
            with_grid += 1;
            positions += 1;
            if pr.rate.is_none() {
                pending_pos += 1;
            }
            det.add("grid", &label, &format!("first anchor {g} s at {} BPM", t.get("bpm").unwrap_or("?")), "grid + grid_anchor (origin harvesta1-traktor)", conv, "");
        }
        if !gm.is_empty() {
            with_gridm += 1;
            for (s, b) in &gm {
                anchors += 1;
                positions += 1;
                if pr.rate.is_none() {
                    pending_pos += 1;
                }
                det.add("grid", &label, &format!("marker {s:.6} s @ {b:.4} BPM"), "grid_anchor", conv, "");
            }
        }
        // cues
        if let Some(v) = t.get("cues") {
            let mut bad = Vec::new();
            let cues = parse_cues(v, &mut bad);
            bad_cues += bad.len();
            for b in bad {
                det.add("cue", &label, &b, "origin raw only", "warn", "unreadable cue item: v1 skips it too");
            }
            for q in cues {
                cue_by_kind[q.kind as usize] += 1;
                positions += 1;
                if pr.rate.is_none() {
                    pending_pos += 1;
                }
                let (to, note) = match q.kind {
                    0 if (0..8).contains(&q.slot) => {
                        hot += 1;
                        ("cue kind hot, bank hot, slot", format!("hotcue {}", q.slot + 1))
                    }
                    0 if q.slot >= 8 => {
                        slot_bad += 1;
                        ("cue kind cue (memory)", format!("slot {} out of range: kept as a memory cue", q.slot))
                    }
                    0 => ("cue kind cue (memory)", String::new()),
                    1 => ("cue kind fade_in", String::new()),
                    2 => ("cue kind fade_out", String::new()),
                    3 => ("cue kind load", String::new()),
                    4 => {
                        let dupe = gm.iter().any(|(s, _)| (s - q.pos).abs() < 0.001) || t.get("grid").and_then(|g| g.parse::<f64>().ok()).is_some_and(|g| (g - q.pos).abs() < 0.001);
                        if dupe {
                            grid_dupe += 1;
                        }
                        ("grid_anchor", if dupe { "same as a grid anchor within 1 ms: de-duplicated, original in origin".into() } else { "a grid anchor of its own".to_string() })
                    }
                    _ => {
                        loops += 1;
                        ("cue kind loop, end = pos + len", format!("{:.3} s long{}", q.len, if (0..8).contains(&q.slot) { format!(", hot slot {}", q.slot + 1) } else { String::new() }))
                    }
                };
                det.add("cue", &label, &format!("{} at {:.6} s, \"{}\"", CUE_KIND[q.kind as usize], q.pos, q.name), to, conv, &note);
            }
        }
    }
    let dups: Vec<_> = dup.values().filter(|v| v.len() > 1).cloned().collect();
    for d in &dups {
        warn.push(format!("same file written {} ways: {}", d.len(), d.join(" | ")));
    }

    // ---- playlists
    let node_of: HashMap<&str, &Node> = c.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut kinds = [0usize; 3];
    let mut item_demo = 0;
    let mut item_orphan = 0;
    for n in &c.nodes {
        let k = match n.kind {
            'F' => 0,
            'S' => 2,
            _ => 1,
        };
        kinds[k] += 1;
        let parent_ok = n.parent == "0" || node_of.contains_key(n.parent.as_str());
        let kind = ["folder", "list", "smart"][k];
        let prep = c.prep.as_deref() == Some(n.id.as_str());
        det.add("playlist", &n.name, &format!("node {} ({kind}){}", n.id, if prep { ", Preparation" } else { "" }), &format!("playlist kind {kind}{}", if prep { ", is_prep" } else { "" }), if parent_ok { "map" } else { "warn" }, if parent_ok { "" } else { "parent not found: placed at the root, as v1 does" });
        if n.name == "Bakery playlist" {
            det.add("playlist", &n.name, "name", "renamed Legacy playlist", "map", "v1 renames it on load");
        }
    }
    for (pl, r) in &c.items {
        let name = node_of.get(pl.as_str()).map(|n| n.name.clone()).unwrap_or_else(|| format!("unknown node {pl}"));
        if r.starts_with("demo:") {
            item_demo += 1;
            det.add("playlist item", &name, r, "", "not carried", "points at a built-in demo");
        } else if !refs.contains(r) {
            item_orphan += 1;
            det.add("playlist item", &name, r, "playlist_item + placeholder record (missing)", "warn", "no track line for this path");
        } else {
            det.add("playlist item", &name, r, "playlist_item", "map", "");
        }
        if !node_of.contains_key(pl.as_str()) {
            warn.push(format!("playlist item for unknown node {pl}: {r}"));
        }
    }
    let mut rule_fields: BTreeMap<String, usize> = BTreeMap::new();
    let mut rules_bad = 0;
    for (id, f, op, v) in &c.rules {
        *rule_fields.entry(f.clone()).or_default() += 1;
        let name = node_of.get(id.as_str()).map(|n| n.name.clone()).unwrap_or_else(|| format!("unknown node {id}"));
        let ok = RULE_FIELDS.contains(&f.as_str()) && RULE_OPS.contains(&op.as_str());
        if !ok {
            rules_bad += 1;
        }
        det.add("smartlist rule", &name, &format!("{f} {op} {v} (match {})", c.smart_mode.get(id).map(|s| s.as_str()).unwrap_or("all")), "rule under one all/any group", if ok { "map" } else { "warn" }, if ok { "" } else { "unknown field or operator: kept as raw text in extra (v1 itself drops it)" });
    }
    for (l, t) in &c.unknown {
        warn.push(format!("unknown line {l}: {t}"));
        det.add("collection line", &format!("line {l}"), t, "raw collection blob", "warn", "unknown kind of line: listed, kept in the raw blob");
    }

    // ---- analysis, stripes, stems, history, covers, backups
    let hash_to_ref: HashMap<String, String> = c.tracks.iter().map(|t| (fnv(&t.r#ref()), t.r#ref())).collect();
    let mut an_total = 0;
    let mut an_match = 0;
    let mut an_bad = 0;
    if let Ok(rd) = std::fs::read_dir(src.join("Analysis")) {
        for e in rd.flatten() {
            an_total += 1;
            let af = read_analysis(&e.path());
            let stem = af.name.trim_end_matches(".analysis").to_string();
            if !af.ok {
                an_bad += 1;
                det.add("analysis file", &af.name, "", "", "warn", "not a whole v1 analysis file");
                continue;
            }
            let hash_ok = fnv(&af.path) == stem;
            let in_coll = refs.contains(&af.path);
            if in_coll {
                an_match += 1;
            }
            det.add(
                "analysis file",
                &af.path,
                &format!("auto bpm {:.3}, grid {:.0} frames @ {} Hz, key {}", af.bpm.unwrap_or(0.0), af.grid_frames.unwrap_or(0.0), af.rate.unwrap_or(0), af.key.map(|k| k.to_string()).unwrap_or("-".into())),
                if in_coll { "analysis tempo/grid_auto/key (computed)" } else { "kept for a song added later" },
                if in_coll { "map" } else { "warn" },
                &format!("{}{}", if hash_ok { "" } else { "name is not the hash of its path; " }, if in_coll { "" } else { "no song in the collection with this path" }),
            );
        }
    }
    let mut st_total = 0;
    let mut st_match = 0;
    if let Ok(rd) = std::fs::read_dir(src.join("Stripes")) {
        for e in rd.flatten() {
            st_total += 1;
            let n = e.file_name().to_string_lossy().trim_end_matches(".stripe").to_string();
            let len = e.metadata().map(|m| m.len()).unwrap_or(0);
            let r = hash_to_ref.get(&n);
            if r.is_some() {
                st_match += 1;
            }
            let ok = len % 4 == 0 && len > 0;
            det.add("stripe", r.map(|s| s.as_str()).unwrap_or(&n), &format!("{} columns", len / 4), "blob waveform_overview (v1-stripe)", if r.is_some() && ok { "map" } else { "warn" }, if r.is_none() { "no song in the collection hashes to this name" } else if !ok { "size is not a multiple of 4" } else { "" });
        }
    }
    let mut stems_n = 0;
    let mut stems_bytes = 0u64;
    let mut stems_match = 0;
    if let Ok(rd) = std::fs::read_dir(src.join("Stems")) {
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            stems_n += 1;
            let sz = dir_size(&e.path());
            stems_bytes += sz;
            let txt = std::fs::read_to_string(e.path().join("stems.txt")).unwrap_or_default();
            let path = txt.lines().find_map(|l| l.strip_prefix("path=")).unwrap_or("").to_string();
            let compact = txt.lines().any(|l| l == "format=masks");
            let m = refs.contains(&path);
            if m {
                stems_match += 1;
            }
            let part = e.file_name().to_string_lossy().contains(".part-");
            det.add("stem cache", if path.is_empty() { &txt } else { &path }, &format!("{} ({}, {:.1} MB)", e.file_name().to_string_lossy(), if compact { "compact masks" } else { "full FLAC" }, sz as f64 / 1e6), "stem_cache (external, left in place)", if part { "not carried" } else if m { "map" } else { "warn" }, if part { "unfinished separation" } else if m { "" } else { "no song in the collection with this path" });
        }
    }
    let mut plays = 0;
    let mut gigs = 0;
    let mut play_unknown = 0;
    if let Ok(rd) = std::fs::read_dir(src.join("History")) {
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        files.sort();
        for f in files {
            let nm = f.file_name().unwrap().to_string_lossy().to_string();
            let live = nm == "history_live.part";
            if !(nm.ends_with(".m3u") || live) {
                continue;
            }
            gigs += 1;
            let text = std::fs::read_to_string(&f).unwrap_or_default();
            let mut n = 0;
            for l in text.lines().map(|l| l.trim()) {
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                n += 1;
                plays += 1;
                let known = refs.contains(l);
                if !known && !l.starts_with("demo:") {
                    play_unknown += 1;
                }
                det.add("play", &nm, l, if l.starts_with("demo:") { "" } else { "play row" }, if l.starts_with("demo:") { "not carried" } else if known { "map" } else { "warn" }, if l.starts_with("demo:") { "a demo track" } else if known { "" } else { "not in the collection: play kept with a placeholder record" });
            }
            det.add("gig", &nm, &format!("{n} plays"), "gig row", "map", if live { "left by a crash: read as a gig that ended in a crash" } else { "" });
        }
    }
    let backups = std::fs::read_dir(src.join("Backup").join("Collection")).map(|r| r.count()).unwrap_or(0);
    for (f, why) in [("browser.txt", "browser layout"), ("settings.txt", "settings"), ("window.txt", "window place"), ("wave_look.txt", "waveform look")] {
        if src.join(f).exists() {
            det.add("other file", f, why, "settings migration (not this reader)", "not carried", "not library data");
        }
    }
    if src.join("analysis.tsv").exists() {
        det.add("other file", "analysis.tsv", "old format", "", "not carried", "used only when the collection is missing, as v1 does");
    }

    // ---- write the detail and the report
    let mut tsv = String::from("kind\titem\tpart\tgoes to\toutcome\tnote\n");
    for r in &det.rows {
        tsv.push_str(&r.join("\t"));
        tsv.push('\n');
    }
    std::fs::write(out.join("dry-run-detail.tsv"), tsv).unwrap();
    let mut outcome: BTreeMap<(String, String), usize> = BTreeMap::new();
    for r in &det.rows {
        *outcome.entry((r[0].clone(), r[4].clone())).or_default() += 1;
    }
    let songs = c.tracks.len() - demo;
    let found = probes.values().filter(|p| p.exists).count();
    let mut s = String::new();
    let _ = writeln!(s, "# Dry run: Harvesta 1 library into Crate\n");
    let _ = writeln!(s, "## Source\n\n| | |\n|---|---|\n| Folder (a copy) | `{}` |\n| Collection | `{}`, version {}, {} bytes, {} |\n| Read in | {:.0} ms |", src.display(), c.source, c.version, c.raw_len, if c.source == "collection.txt" { "whole" } else { "recovered" }, t0.elapsed().as_secs_f64() * 1e3);
    for n in &notes {
        let _ = writeln!(s, "| Note | {n} |");
    }
    let _ = writeln!(s, "\n## Counts\n\n| Item | Count |\n|---|---|");
    let rows: Vec<(&str, String)> = vec![
        ("Track lines", c.tracks.len().to_string()),
        ("Songs (not demos)", songs.to_string()),
        ("Built-in demos", demo.to_string()),
        ("With a grid / with grid markers (gridm) / markers", format!("{with_grid} / {with_gridm} / {anchors}")),
        ("Cues by type: Cue, Fade-In, Fade-Out, Load, Grid, Loop", format!("{:?}", cue_by_kind)),
        ("Hot cues / loops", format!("{hot} / {loops}")),
        ("Positions (grid, markers, cues) / of them pending (no rate)", format!("{positions} / {pending_pos}")),
        ("Folders, playlists, smartlists", format!("{}, {}, {}", kinds[0], kinds[1], kinds[2])),
        ("Playlist items / to demos / with no track line", format!("{} / {item_demo} / {item_orphan}", c.items.len())),
        ("Smartlist rules / by field", format!("{} / {:?}", c.rules.len(), rule_fields)),
        ("Preparation list", c.prep.clone().map(|p| format!("node {p}")).unwrap_or("none".into())),
        ("History files (gigs) / plays / plays not in the collection", format!("{gigs} / {plays} / {play_unknown}")),
        ("Covers (cover= fields)", covers.to_string()),
        ("Flags", format!("{flag_count:?}")),
        ("Analysis files / matching a song / unreadable", format!("{an_total} / {an_match} / {an_bad}")),
        ("Stripes / matching a song", format!("{st_total} / {st_match}")),
        ("Stem caches / matching a song / size", format!("{stems_n} / {stems_match} / {:.1} MB", stems_bytes as f64 / 1e6)),
        ("Collection backups in Backup\\Collection", backups.to_string()),
        ("Fields used (songs)", format!("{field_count:?}")),
    ];
    for (k, v) in rows {
        let _ = writeln!(s, "| {k} | {v} |");
    }
    let _ = writeln!(s, "\n## Files\n\n| Format | Songs | Found now |\n|---|---|---|");
    for (k, (n, f)) in &fmt_count {
        let _ = writeln!(s, "| {k} | {n} | {} |", if do_probe { f.to_string() } else { "not probed".into() });
    }
    let _ = writeln!(s, "\nFound now: {found} of {songs}. MP3 by class: {class_count:?} (a: no Info frame; b: Info with a valid LAME tag; c: Info without a valid LAME tag). LAME encoder delay seen: {}.", if delay_max == 0 && delay_min == u32::MAX { "none".to_string() } else { format!("{delay_min} to {delay_max} samples") });
    let _ = writeln!(s, "\n## Warnings\n");
    if dups.is_empty() && c.unknown.is_empty() && unknown_keys.is_empty() && bad_cues == 0 && slot_bad == 0 && rules_bad == 0 && item_orphan == 0 && warn.is_empty() {
        let _ = writeln!(s, "None.");
    }
    for w in &warn {
        let _ = writeln!(s, "- {w}");
    }
    if !unknown_keys.is_empty() {
        let _ = writeln!(s, "- unknown track fields (kept in the raw blob): {unknown_keys:?}");
    }
    if bad_cues > 0 {
        let _ = writeln!(s, "- {bad_cues} unreadable cue items");
    }
    if slot_bad > 0 {
        let _ = writeln!(s, "- {slot_bad} hot cues with a slot out of 1-8");
    }
    if rules_bad > 0 {
        let _ = writeln!(s, "- {rules_bad} smartlist rules with an unknown field or operator");
    }
    if item_orphan > 0 {
        let _ = writeln!(s, "- {item_orphan} playlist items with no track line (placeholder records, state missing)");
    }
    let _ = writeln!(s, "\n## Outcome by kind (rows of dry-run-detail.tsv)\n\n| Kind | map | convert | pending | not carried | warn |\n|---|---|---|---|---|---|");
    let kinds_all: Vec<String> = det.rows.iter().map(|r| r[0].clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    for k in kinds_all {
        let g = |o: &str| outcome.get(&(k.clone(), o.to_string())).copied().unwrap_or(0);
        let _ = writeln!(s, "| {k} | {} | {} | {} | {} | {} |", g("map"), g("convert"), g("pending"), g("not carried"), g("warn"));
    }
    let _ = writeln!(s, "\n## Not carried\n\n| Item | Count | Why |\n|---|---|---|\n| Built-in demos | {demo} | Harvesta 2 makes its own |\n| Playlist items and plays of demos | {} | as above |\n| Settings, browser layout, window | {} files | settings migration, not library data |\n| Collection backups | {backups} | stay in v1's folder; a second run can read any one |\n| Unknown lines | {} | kept in the raw collection blob |", item_demo + det.rows.iter().filter(|r| r[0] == "play" && r[4] == "not carried").count(), det.rows.iter().filter(|r| r[0] == "other file").count(), c.unknown.len());
    let verdict = if warn.is_empty() && rules_bad == 0 && item_orphan == 0 && bad_cues == 0 && slot_bad == 0 && unknown_keys.is_empty() {
        if pending_pos > 0 { format!("Safe to migrate. {pending_pos} positions wait for their file (kept in seconds until found).") } else { "Safe to migrate.".to_string() }
    } else {
        "Safe to migrate after a look at the warnings above (nothing is dropped; each warning says where the value goes).".to_string()
    };
    let _ = writeln!(s, "\n## Verdict\n\n{verdict}");
    std::fs::write(out.join("dry-run-report.md"), &s).unwrap();
    println!("{s}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_and_hash() {
        assert_eq!(unescape(r"C:\\Users\\x"), r"C:\Users\x");
        assert_eq!(unescape(r"a\sb\tc\nd\\e\q"), "a;b\tc\nd\\eq");
        assert_eq!(unescape("x\\"), "x");
        // FNV-1a of "" and "a" (known values)
        assert_eq!(fnv(""), "cbf29ce484222325");
        assert_eq!(fnv("a"), "af63dc4c8601ec8c");
        assert_eq!(pct_decode("a%2Cb%3Bc%25"), "a,b;c%");
    }

    #[test]
    fn version_2_needs_the_trailer() {
        let ok = "#HARVESTA-COLLECTION 2\nT\tref=a.mp3\nEND 1\n";
        assert!(parse_collection(ok).is_ok());
        assert!(parse_collection("#HARVESTA-COLLECTION 2\nT\tref=a.mp3\n").is_err());
        assert!(parse_collection("#HARVESTA-COLLECTION 2\nT\tref=a.mp3\nEND 2\n").is_err());
        assert!(parse_collection("#HARVESTA-COLLECTION 1\nT\tref=a.mp3\n").is_ok(), "v1 has no trailer");
        assert!(parse_collection("1\nT\tref=a.mp3\n").is_err());
    }

    #[test]
    fn cues_parse_as_v1_writes_them() {
        let mut bad = Vec::new();
        let q = parse_cues(&unescape(r"0,1.500000,0.000000,0,Drop%2C big\s5,10.0,4.0,-1,loop\s9,1,0,0,x\sbad"), &mut bad);
        assert_eq!(q.len(), 2);
        assert_eq!((q[0].kind, q[0].slot, q[0].name.as_str()), (0, 0, "Drop, big"));
        assert_eq!((q[1].kind, q[1].len, q[1].slot), (5, 4.0, -1));
        assert_eq!(bad.len(), 2);
        assert_eq!(parse_gridm("0.500000@80.000000;10.5@120"), vec![(0.5, 80.0), (10.5, 120.0)]);
    }

    #[test]
    fn crc16_arc_check_value() {
        assert_eq!(crc16_arc(b"123456789"), 0xBB3D);
    }
}
