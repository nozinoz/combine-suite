//! rekordbox XML reader (read side only) and gap report.
//!
//! Sources: the public rekordbox XML format description (attribute names, the cue `Type` values and
//! `Num` convention) and the user's own export from the 2026-11-26 research window (rekordbox 7.2.20).
//! Nothing here is copied from another program. Where a meaning comes only from the public format
//! description and the window file does not prove it, the value is flagged `inferred`.
//!
//! The reader streams (quick-xml, one pass) and never opens a music file. It produces neutral staged
//! records; matching to library records is the identity path's job (crate_identity), using `location`.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::BTreeMap;
use std::fmt;
use std::io::BufRead;
use std::path::Path;

#[derive(Debug)]
pub enum RbError {
    Io(String),
    Xml(String),
    /// The file ended with elements still open (a cut file).
    Truncated,
    NotRekordbox,
}

impl fmt::Display for RbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RbError::Io(s) => write!(f, "cannot read the file: {s}"),
            RbError::Xml(s) => write!(f, "the XML is damaged: {s}"),
            RbError::Truncated => write!(f, "the file ends early (it looks cut off)"),
            RbError::NotRekordbox => write!(f, "this is not a rekordbox XML file (no DJ_PLAYLISTS root)"),
        }
    }
}
impl std::error::Error for RbError {}

/// Cue kinds from the public format description (`POSITION_MARK Type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueKind {
    Cue,
    FadeIn,
    FadeOut,
    Load,
    Loop,
    Other(i32),
}

impl CueKind {
    fn from_type(t: i32) -> CueKind {
        match t {
            0 => CueKind::Cue,
            1 => CueKind::FadeIn,
            2 => CueKind::FadeOut,
            3 => CueKind::Load,
            4 => CueKind::Loop,
            o => CueKind::Other(o),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: CueKind,
    /// -1 is a memory cue; 0 and up is a hot cue slot (public description; window shows 0..=6).
    pub num: i32,
    pub start_s: f64,
    pub end_s: Option<f64>,
    pub name: String,
    pub rgb: Option<(u8, u8, u8)>,
}

impl Mark {
    pub fn is_memory(&self) -> bool {
        self.num < 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TempoPoint {
    pub start_s: f64,
    pub bpm: f64,
    pub metro: String,
    pub beat: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub comments: String,
    pub remixer: String,
    pub label: String,
    pub composer: String,
    pub grouping: String,
    pub mix: String,
    pub kind: String,
    /// Key as text (rekordbox `Tonality`); empty when not analysed.
    pub key_text: String,
    pub total_time_s: Option<u32>,
    pub average_bpm: Option<f64>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub rating_raw: Option<u32>,
    pub play_count: Option<u32>,
    pub size_bytes: Option<u64>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub date_added: String,
    /// Decoded path (Windows form when the URI had a drive letter). `None` if it could not be decoded.
    pub location: Option<String>,
    /// The raw `Location` text, always kept.
    pub location_raw: String,
    pub marks: Vec<Mark>,
    pub tempo: Vec<TempoPoint>,
    /// Attributes the reader does not model, exactly as read (name, value), so nothing it does not
    /// understand is lost. The modelled attributes live in the typed fields above; which attributes
    /// appeared at all is counted in `Collection::track_attr_seen`.
    pub extra: Vec<(String, String)>,
}

impl Track {
    /// Stars 0..=5 from the raw 0..=255 rating (public description: steps of 51; rounding for others).
    pub fn rating_stars(&self) -> Option<u8> {
        self.rating_raw.map(|r| ((r as f64 / 51.0).round() as u8).min(5))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Folder,
    List,
    Other(i32),
}

#[derive(Clone, Debug)]
pub struct PlaylistNode {
    pub name: String,
    pub kind: NodeKind,
    /// 0 = entries are TrackIDs, 1 = entries are locations (public description).
    pub key_type: i32,
    pub declared_entries: Option<usize>,
    pub children: Vec<PlaylistNode>,
    /// Track keys in order (TrackID or location, per `key_type`).
    pub entries: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Collection {
    /// Track attribute name -> number of tracks that carried it (counted while reading).
    pub track_attr_seen: BTreeMap<String, usize>,
    pub product_name: String,
    pub product_version: String,
    pub declared_tracks: Option<usize>,
    pub tracks: Vec<Track>,
    pub root: Option<PlaylistNode>,
    /// Plain-language things the reader noticed (never silent).
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Location decoding

/// `file://localhost/C:/Users/x/My%20Song.wav` -> `C:\Users\x\My Song.wav`. Unix-style URIs keep `/`.
pub fn decode_location(uri: &str) -> Option<String> {
    let rest = uri
        .strip_prefix("file://localhost/")
        .map(|s| format!("/{s}"))
        .or_else(|| uri.strip_prefix("file:///").map(|s| format!("/{s}")))
        .or_else(|| uri.strip_prefix("file://").map(|s| s.to_string()))?;
    let bytes = rest.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            // a short or non-hex escape makes the whole location undecodable (the raw text is kept)
            let hex = rest.get(i + 1..i + 3)?;
            let v = u8::from_str_radix(hex, 16).ok()?;
            out.push(v);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(out).ok()?;
    // "/C:/Users/..." -> "C:\Users\..."
    let b = s.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        Some(s[1..].replace('/', "\\"))
    } else {
        Some(s)
    }
}

// ---------------------------------------------------------------------------------------------
// Reader

fn attrs(e: &BytesStart) -> Result<BTreeMap<String, String>, RbError> {
    let mut m = BTreeMap::new();
    for a in e.attributes() {
        let a = a.map_err(|x| RbError::Xml(x.to_string()))?;
        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let v = a
            .unescape_value()
            .map_err(|x| RbError::Xml(x.to_string()))?
            .into_owned();
        m.insert(k, v);
    }
    Ok(m)
}

fn num<T: std::str::FromStr>(m: &BTreeMap<String, String>, k: &str) -> Option<T> {
    m.get(k).and_then(|s| s.trim().parse().ok())
}

fn s(m: &BTreeMap<String, String>, k: &str) -> String {
    m.get(k).cloned().unwrap_or_default()
}

fn take(m: &mut BTreeMap<String, String>, k: &str) -> String {
    m.remove(k).unwrap_or_default()
}

fn track_from(mut m: BTreeMap<String, String>) -> Track {
    // numbers first (read, not moved), then the text fields are moved out of the map
    let total_time_s = num(&m, "TotalTime");
    let average_bpm = num(&m, "AverageBpm");
    let year = num(&m, "Year");
    let track_number = num(&m, "TrackNumber");
    let disc_number = num(&m, "DiscNumber");
    let rating_raw = num(&m, "Rating");
    let play_count = num(&m, "PlayCount");
    let size_bytes = num(&m, "Size");
    let bitrate = num(&m, "BitRate");
    let sample_rate = num(&m, "SampleRate");
    let loc_raw = take(&mut m, "Location");
    let mut t = Track {
        id: take(&mut m, "TrackID"),
        name: take(&mut m, "Name"),
        artist: take(&mut m, "Artist"),
        album: take(&mut m, "Album"),
        genre: take(&mut m, "Genre"),
        comments: take(&mut m, "Comments"),
        remixer: take(&mut m, "Remixer"),
        label: take(&mut m, "Label"),
        composer: take(&mut m, "Composer"),
        grouping: take(&mut m, "Grouping"),
        mix: take(&mut m, "Mix"),
        kind: take(&mut m, "Kind"),
        key_text: take(&mut m, "Tonality"),
        total_time_s,
        average_bpm,
        year,
        track_number,
        disc_number,
        rating_raw,
        play_count,
        size_bytes,
        bitrate,
        sample_rate,
        date_added: take(&mut m, "DateAdded"),
        location: decode_location(&loc_raw),
        location_raw: loc_raw,
        marks: Vec::new(),
        tempo: Vec::new(),
        extra: Vec::new(),
    };
    // what is left, minus the modelled numeric attributes, is kept as it was read
    m.retain(|k, _| !KNOWN_ATTRS.contains(&k.as_str()));
    t.extra = m.into_iter().collect();
    t
}

fn mark_from(m: &BTreeMap<String, String>) -> Option<Mark> {
    let start_s: f64 = num(m, "Start")?;
    let rgb = match (num::<u8>(m, "Red"), num::<u8>(m, "Green"), num::<u8>(m, "Blue")) {
        (Some(r), Some(g), Some(b)) => Some((r, g, b)),
        _ => None,
    };
    Some(Mark {
        kind: CueKind::from_type(num(m, "Type").unwrap_or(0)),
        num: num(m, "Num").unwrap_or(-1),
        start_s,
        end_s: num(m, "End"),
        name: s(m, "Name"),
        rgb,
    })
}

fn tempo_from(m: &BTreeMap<String, String>) -> Option<TempoPoint> {
    Some(TempoPoint {
        start_s: num(m, "Inizio")?,
        bpm: num(m, "Bpm")?,
        metro: s(m, "Metro"),
        beat: num(m, "Battito").unwrap_or(1),
    })
}

/// Read a rekordbox XML file.
pub fn read_file(path: &Path) -> Result<Collection, RbError> {
    let f = std::fs::File::open(path).map_err(|e| RbError::Io(e.to_string()))?;
    read(std::io::BufReader::new(f))
}

/// Read rekordbox XML from any buffered reader (one streaming pass).
pub fn read<R: BufRead>(src: R) -> Result<Collection, RbError> {
    let mut rd = Reader::from_reader(src);
    rd.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut col = Collection::default();
    let mut seen_root = false;
    let mut depth: i64 = 0;
    let mut in_collection = false;
    let mut cur: Option<Track> = None;
    // Open playlist nodes, innermost last.
    let mut stack: Vec<PlaylistNode> = Vec::new();

    loop {
        let ev = rd
            .read_event_into(&mut buf)
            .map_err(|e| RbError::Xml(e.to_string()))?;
        let (is_empty, start): (bool, Option<&BytesStart>) = match &ev {
            Event::Start(e) => (false, Some(e)),
            Event::Empty(e) => (true, Some(e)),
            _ => (false, None),
        };
        if let Some(e) = start {
            let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
            if !is_empty {
                depth += 1;
            }
            match name.as_str() {
                "DJ_PLAYLISTS" => seen_root = true,
                "PRODUCT" => {
                    let m = attrs(e)?;
                    col.product_name = s(&m, "Name");
                    col.product_version = s(&m, "Version");
                }
                "COLLECTION" => {
                    let m = attrs(e)?;
                    col.declared_tracks = num(&m, "Entries");
                    in_collection = !is_empty;
                }
                "TRACK" if in_collection => {
                    let m = attrs(e)?;
                    for k in m.keys() {
                        match col.track_attr_seen.get_mut(k) {
                            Some(c) => *c += 1,
                            None => {
                                col.track_attr_seen.insert(k.clone(), 1);
                            }
                        }
                    }
                    let t = track_from(m);
                    if is_empty {
                        col.tracks.push(t);
                    } else {
                        cur = Some(t);
                    }
                }
                "TRACK" => {
                    // inside a playlist node: a reference by TrackID or location
                    let m = attrs(e)?;
                    if let Some(n) = stack.last_mut() {
                        n.entries.push(s(&m, "Key"));
                    }
                }
                "POSITION_MARK" => {
                    let m = attrs(e)?;
                    match (mark_from(&m), cur.as_mut()) {
                        (Some(mk), Some(t)) => t.marks.push(mk),
                        (None, _) => col.warnings.push("a POSITION_MARK without a usable Start was skipped".into()),
                        _ => {}
                    }
                }
                "TEMPO" => {
                    let m = attrs(e)?;
                    match (tempo_from(&m), cur.as_mut()) {
                        (Some(tp), Some(t)) => t.tempo.push(tp),
                        (None, _) => col.warnings.push("a TEMPO without Inizio/Bpm was skipped".into()),
                        _ => {}
                    }
                }
                "NODE" => {
                    let m = attrs(e)?;
                    let kind = match num::<i32>(&m, "Type").unwrap_or(1) {
                        0 => NodeKind::Folder,
                        1 => NodeKind::List,
                        o => NodeKind::Other(o),
                    };
                    let node = PlaylistNode {
                        name: s(&m, "Name"),
                        kind,
                        key_type: num(&m, "KeyType").unwrap_or(0),
                        declared_entries: num(&m, "Entries").or_else(|| num(&m, "Count")),
                        children: Vec::new(),
                        entries: Vec::new(),
                    };
                    if is_empty {
                        close_node(&mut stack, &mut col, node);
                    } else {
                        stack.push(node);
                    }
                }
                _ => {}
            }
        }
        match ev {
            Event::End(e) => {
                depth -= 1;
                match e.name().as_ref() {
                    b"COLLECTION" => in_collection = false,
                    b"TRACK" if in_collection => {
                        if let Some(t) = cur.take() {
                            col.tracks.push(t);
                        }
                    }
                    b"NODE" => {
                        if let Some(n) = stack.pop() {
                            close_node(&mut stack, &mut col, n);
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !seen_root {
        return Err(RbError::NotRekordbox);
    }
    if depth != 0 || cur.is_some() || !stack.is_empty() {
        return Err(RbError::Truncated);
    }
    if let Some(n) = col.declared_tracks {
        if n != col.tracks.len() {
            col.warnings.push(format!(
                "COLLECTION says {n} tracks but {} were read",
                col.tracks.len()
            ));
        }
    }
    check_playlists(&mut col);
    Ok(col)
}

fn close_node(stack: &mut Vec<PlaylistNode>, col: &mut Collection, n: PlaylistNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(n);
    } else {
        col.root = Some(n);
    }
}

fn check_playlists(col: &mut Collection) {
    let ids: std::collections::HashSet<&str> = col.tracks.iter().map(|t| t.id.as_str()).collect();
    let locs: std::collections::HashSet<&str> =
        col.tracks.iter().map(|t| t.location_raw.as_str()).collect();
    let mut warn = Vec::new();
    fn walk(n: &PlaylistNode, ids: &std::collections::HashSet<&str>, locs: &std::collections::HashSet<&str>, warn: &mut Vec<String>) {
        if let Some(d) = n.declared_entries {
            if n.kind == NodeKind::List && d != n.entries.len() {
                warn.push(format!("playlist '{}' says {d} entries but has {}", n.name, n.entries.len()));
            }
        }
        let missing = n
            .entries
            .iter()
            .filter(|k| if n.key_type == 1 { !locs.contains(k.as_str()) } else { !ids.contains(k.as_str()) })
            .count();
        if missing > 0 {
            warn.push(format!("playlist '{}' lists {missing} tracks that are not in the collection", n.name));
        }
        for c in &n.children {
            walk(c, ids, locs, warn);
        }
    }
    if let Some(r) = &col.root {
        walk(r, &ids, &locs, &mut warn);
    }
    col.warnings.extend(warn);
}

// ---------------------------------------------------------------------------------------------
// Gap report

/// How a rekordbox column (from the window's column picker) reaches Crate through the XML.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    /// Present in the XML and read.
    Read,
    /// Not in the XML at all (the user must use another route, or it is lost).
    AbsentInXml,
    /// Derived from another attribute.
    Derived,
}

/// One row per column in the rekordbox column picker seen in the window (screenshot 72CBA8F3...).
/// `xml` is the attribute or element that carries it.
pub const COLUMN_MAP: &[(&str, &str, Carry)] = &[
    ("Track Title", "TRACK@Name", Carry::Read),
    ("Artist", "TRACK@Artist", Carry::Read),
    ("Album", "TRACK@Album", Carry::Read),
    ("Genre", "TRACK@Genre", Carry::Read),
    ("Comments", "TRACK@Comments", Carry::Read),
    ("Size", "TRACK@Size", Carry::Read),
    ("Disc number", "TRACK@DiscNumber", Carry::Read),
    ("Track number", "TRACK@TrackNumber", Carry::Read),
    ("BPM", "TRACK@AverageBpm + TEMPO", Carry::Read),
    ("Rating", "TRACK@Rating", Carry::Read),
    ("Composer", "TRACK@Composer", Carry::Read),
    ("Time", "TRACK@TotalTime", Carry::Read),
    ("Year", "TRACK@Year", Carry::Read),
    ("Mix Name", "TRACK@Mix", Carry::Read),
    ("Remixer", "TRACK@Remixer", Carry::Read),
    ("Label", "TRACK@Label", Carry::Read),
    ("Key", "TRACK@Tonality", Carry::Read),
    ("Sample Rate", "TRACK@SampleRate", Carry::Read),
    ("Bitrate", "TRACK@BitRate", Carry::Read),
    ("Location", "TRACK@Location", Carry::Read),
    ("File Name", "TRACK@Location (last part)", Carry::Derived),
    ("Date Added", "TRACK@DateAdded", Carry::Read),
    ("DJ Play Count", "TRACK@PlayCount", Carry::Read),
    ("Hot Cue", "POSITION_MARK", Carry::Read),
    ("File Type", "TRACK@Kind", Carry::Read),
    ("Original Artist", "-", Carry::AbsentInXml),
    ("Album Artist", "-", Carry::AbsentInXml),
    ("Lyricist", "-", Carry::AbsentInXml),
    ("Release Date", "-", Carry::AbsentInXml),
    ("Date Created", "-", Carry::AbsentInXml),
    ("Bitpitch", "-", Carry::AbsentInXml),
    ("Color", "-", Carry::AbsentInXml),
    ("Message", "-", Carry::AbsentInXml),
    ("Publish track information", "-", Carry::AbsentInXml),
    ("My Tag", "-", Carry::AbsentInXml),
    ("Attribute / Preview / Artwork", "-", Carry::AbsentInXml),
];

#[derive(Debug, Default)]
pub struct GapReport {
    pub product: String,
    pub tracks: usize,
    pub tracks_with_marks: usize,
    pub marks_by_kind: BTreeMap<String, usize>,
    pub memory_cues: usize,
    pub hot_cues: usize,
    pub tracks_with_key: usize,
    pub tempo_points: usize,
    pub tracks_with_multi_tempo: usize,
    /// Attribute name -> tracks where it was present at all.
    pub track_attr_seen: BTreeMap<String, usize>,
    /// Attributes that were present on tracks and not understood by the reader (kept raw).
    pub unknown_track_attrs: Vec<String>,
    pub playlists: Vec<(String, usize, bool)>, // name, entries, looks-like-smart-lost
    pub my_tag_mentions: usize,
    pub warnings: Vec<String>,
}

const KNOWN_ATTRS: &[&str] = &[
    "TrackID", "Name", "Artist", "Composer", "Album", "Grouping", "Genre", "Kind", "Size", "TotalTime",
    "DiscNumber", "TrackNumber", "Year", "AverageBpm", "DateAdded", "BitRate", "SampleRate", "Comments",
    "PlayCount", "Rating", "Location", "Remixer", "Tonality", "Label", "Mix",
];

pub fn gap_report(col: &Collection, xml_text_for_mytag_scan: Option<&str>) -> GapReport {
    let mut r = GapReport {
        product: format!("{} {}", col.product_name, col.product_version),
        tracks: col.tracks.len(),
        warnings: col.warnings.clone(),
        ..Default::default()
    };
    let mut unknown = std::collections::BTreeSet::new();
    for t in &col.tracks {
        if !t.marks.is_empty() {
            r.tracks_with_marks += 1;
        }
        if !t.key_text.is_empty() {
            r.tracks_with_key += 1;
        }
        r.tempo_points += t.tempo.len();
        if t.tempo.len() > 1 {
            r.tracks_with_multi_tempo += 1;
        }
        for m in &t.marks {
            *r.marks_by_kind.entry(format!("{:?}", m.kind)).or_default() += 1;
            if m.is_memory() {
                r.memory_cues += 1;
            } else {
                r.hot_cues += 1;
            }
        }
    }
    r.track_attr_seen = col.track_attr_seen.clone();
    for k in col.track_attr_seen.keys() {
        if !KNOWN_ATTRS.contains(&k.as_str()) {
            unknown.insert(k.clone());
        }
    }
    r.unknown_track_attrs = unknown.into_iter().collect();
    fn walk(n: &PlaylistNode, out: &mut Vec<(String, usize, bool)>) {
        if n.kind == NodeKind::List {
            // The XML carries only the resulting track list: a smart list's rule is never in it.
            out.push((n.name.clone(), n.entries.len(), n.name.to_lowercase().contains("intelligent")));
        }
        for c in &n.children {
            walk(c, out);
        }
    }
    if let Some(root) = &col.root {
        walk(root, &mut r.playlists);
    }
    if let Some(text) = xml_text_for_mytag_scan {
        r.my_tag_mentions = text.to_lowercase().matches("mytag").count();
    }
    r
}

impl GapReport {
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        o.push_str(&format!("rekordbox XML gap report ({})\n", self.product));
        o.push_str(&format!("tracks read: {}\n", self.tracks));
        o.push_str(&format!(
            "tracks with cue/loop marks: {} (hot {}, memory {}); by kind: {:?}\n",
            self.tracks_with_marks, self.hot_cues, self.memory_cues, self.marks_by_kind
        ));
        o.push_str(&format!(
            "tracks with a key: {}; tempo points: {} ({} tracks with more than one)\n",
            self.tracks_with_key, self.tempo_points, self.tracks_with_multi_tempo
        ));
        o.push_str("playlists:\n");
        for (n, e, smart) in &self.playlists {
            o.push_str(&format!(
                "  '{n}': {e} entries{}\n",
                if *smart { " (named like a smart list; the XML holds the result only, the rule is NOT in the file: import as a static list and say so)" } else { "" }
            ));
        }
        o.push_str(&format!("MyTag mentions in the file: {} (0 = MyTag is not exported to XML)\n", self.my_tag_mentions));
        o.push_str("related tracks: no element or attribute exists for them in the XML (absent)\n");
        o.push_str("column carry (rekordbox column picker -> XML):\n");
        for (col, xml, c) in COLUMN_MAP {
            o.push_str(&format!("  {col:34} {xml:30} {c:?}\n"));
        }
        if !self.unknown_track_attrs.is_empty() {
            o.push_str(&format!("track attributes kept raw, not understood: {:?}\n", self.unknown_track_attrs));
        }
        for w in &self.warnings {
            o.push_str(&format!("warning: {w}\n"));
        }
        o
    }
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const FIX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<DJ_PLAYLISTS Version="1.0.0">
  <PRODUCT Name="rekordbox" Version="7.2.20" Company="X"/>
  <COLLECTION Entries="3">
    <TRACK TrackID="1" Name="A &amp; B" Artist="Z" Genre="House" TotalTime="60" AverageBpm="128.00" Rating="204" Tonality="1m" PlayCount="2" Size="10" Location="file://localhost/C:/Music/My%20Song.wav" Extra="x">
      <TEMPO Inizio="0.025" Bpm="128.00" Metro="4/4" Battito="1"/>
      <TEMPO Inizio="30.000" Bpm="130.00" Metro="4/4" Battito="1"/>
      <POSITION_MARK Name="" Type="0" Start="14.520" Num="0" Red="255" Green="55" Blue="111"/>
      <POSITION_MARK Name="in" Type="0" Start="1.000" Num="-1"/>
      <POSITION_MARK Name="" Type="4" Start="29.003" End="31.761" Num="6" Red="255" Green="140" Blue="0"/>
    </TRACK>
    <TRACK TrackID="2" Name="Two" Location="file://localhost/C:/Music/b.wav"/>
    <TRACK TrackID="3" Name="Three" Location="file://localhost/D:/x/c.mp3"/>
  </COLLECTION>
  <PLAYLISTS>
    <NODE Type="0" Name="ROOT" Count="2">
      <NODE Name="Untitled Intelligent List" Type="1" KeyType="0" Entries="2">
        <TRACK Key="1"/>
        <TRACK Key="2"/>
      </NODE>
      <NODE Name="P" Type="1" KeyType="0" Entries="2">
        <TRACK Key="3"/>
        <TRACK Key="99"/>
      </NODE>
    </NODE>
  </PLAYLISTS>
</DJ_PLAYLISTS>"#;

    fn fix() -> Collection {
        read(FIX.as_bytes()).unwrap()
    }

    #[test]
    fn reads_tracks_marks_tempo_and_playlists() {
        let c = fix();
        assert_eq!(c.tracks.len(), 3);
        assert_eq!(c.product_version, "7.2.20");
        let t = &c.tracks[0];
        assert_eq!(t.name, "A & B");
        assert_eq!(t.key_text, "1m");
        assert_eq!(t.rating_stars(), Some(4));
        assert_eq!(t.tempo.len(), 2);
        assert_eq!(t.marks.len(), 3);
        assert_eq!(t.marks[0].num, 0);
        assert_eq!(t.marks[0].rgb, Some((255, 55, 111)));
        assert!(t.marks[1].is_memory());
        assert_eq!(t.marks[1].rgb, None);
        assert_eq!(t.marks[2].kind, CueKind::Loop);
        assert_eq!(t.marks[2].end_s, Some(31.761));
        assert_eq!(t.extra, vec![("Extra".to_string(), "x".to_string())]);
        let root = c.root.as_ref().unwrap();
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.children[0].entries, vec!["1", "2"]);
    }

    #[test]
    fn a_playlist_key_that_is_not_in_the_collection_is_a_warning() {
        let c = fix();
        assert!(c.warnings.iter().any(|w| w.contains("'P'") && w.contains("not in the collection")));
    }

    #[test]
    fn location_decoding() {
        assert_eq!(
            decode_location("file://localhost/C:/Music/My%20Song.wav").as_deref(),
            Some("C:\\Music\\My Song.wav")
        );
        assert_eq!(decode_location("file://localhost/Users/x/a.mp3").as_deref(), Some("/Users/x/a.mp3"));
        assert_eq!(decode_location("not a uri"), None);
        assert_eq!(decode_location("file://localhost/C:/a%2"), None); // cut escape
        assert_eq!(decode_location("file://localhost/C:/a%zz.wav"), None);
        assert_eq!(
            decode_location("file://localhost/C:/%C3%A9.wav").as_deref(),
            Some("C:\\\u{e9}.wav")
        );
    }

    #[test]
    fn rating_steps() {
        let mut t = Track::default();
        for (raw, stars) in [(0u32, 0u8), (51, 1), (102, 2), (153, 3), (204, 4), (255, 5)] {
            t.rating_raw = Some(raw);
            assert_eq!(t.rating_stars(), Some(stars));
        }
    }

    #[test]
    fn a_cut_file_is_refused_not_half_read() {
        let cut = &FIX[..FIX.find("<TRACK TrackID=\"2\"").unwrap()];
        assert!(matches!(read(cut.as_bytes()), Err(RbError::Truncated)));
    }

    #[test]
    fn not_rekordbox_is_refused() {
        assert!(matches!(read("<a><b/></a>".as_bytes()), Err(RbError::NotRekordbox)));
        assert!(read("".as_bytes()).is_err());
    }

    #[test]
    fn declared_count_mismatch_is_a_warning() {
        let bad = FIX.replace("Entries=\"3\"", "Entries=\"5\"");
        let c = read(bad.as_bytes()).unwrap();
        assert!(c.warnings.iter().any(|w| w.contains("says 5 tracks")));
    }

    #[test]
    fn the_gap_report_says_the_smart_rule_and_mytag_are_not_in_the_file() {
        let c = fix();
        let r = gap_report(&c, Some(FIX));
        assert_eq!(r.hot_cues, 2);
        assert_eq!(r.memory_cues, 1);
        assert_eq!(r.tracks_with_multi_tempo, 1);
        assert_eq!(r.my_tag_mentions, 0);
        assert_eq!(r.unknown_track_attrs, vec!["Extra".to_string()]);
        let txt = r.to_text();
        assert!(txt.contains("rule is NOT in the file"));
        assert!(txt.contains("related tracks: no element"));
    }

    #[test]
    fn garbage_bytes_do_not_panic() {
        for n in 0..FIX.len().min(1200) {
            let _ = read(FIX[..n].as_bytes());
        }
        let _ = read(&b"\xff\xfe<DJ_PLAYLISTS"[..]);
    }

    /// The user's own export from the research window. Set COMBINE_RBXML_WINDOW to its path; the test
    /// is skipped when the variable is absent (the file holds personal paths and is never committed).
    #[test]
    fn the_window_export_reads_as_recorded() {
        let Ok(p) = std::env::var("COMBINE_RBXML_WINDOW") else {
            eprintln!("skipped: COMBINE_RBXML_WINDOW not set");
            return;
        };
        let c = read_file(Path::new(&p)).unwrap();
        assert_eq!(c.tracks.len(), 270);
        assert_eq!(c.product_version, "7.2.20");
        let marks: usize = c.tracks.iter().map(|t| t.marks.len()).sum();
        assert_eq!(marks, 40);
        let root = c.root.as_ref().unwrap();
        // ROOT holds three lists: the Intelligent list (4), a playlist (25), and an empty
        // "CUE Analysis Playlist (1)" that rekordbox adds itself.
        assert_eq!(root.children.len(), 3);
        assert_eq!(root.children[0].entries.len(), 4);
        assert_eq!(root.children[1].entries.len(), 25);
        assert_eq!(root.children[2].entries.len(), 0);
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        let text = std::fs::read_to_string(&p).unwrap();
        let rep = gap_report(&c, Some(&text));
        assert_eq!(rep.my_tag_mentions, 0);
        eprintln!("{}", rep.to_text());
    }
}
