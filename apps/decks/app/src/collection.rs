//! Playlists, playlist folders, Smartlists, the Preparation list, History and its Archive,
//! Favorites, browser preferences, and the file formats used to import and export lists
//! (M3U, NML, HTML, iTunes Library XML). (Manual: "Working with Playlists", lines 3615-4010.)

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::library::{self, Col, Entry, Source, escape, unescape};

// ---------------------------------------------------------------- browser tree views

/// What the track list shows (a node of the Browser Tree).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum View {
    /// Track Collection root: all tracks.
    Collection,
    AllTracks,
    Artists,
    Releases,
    Labels,
    Genres,
    Artist(String),
    Release(String),
    Label(String),
    Genre(String),
    Demos,
    Playlists,
    /// A playlist, Smartlist or playlist folder.
    Node(u64),
    Explorer,
    MusicFolders,
    Dir(PathBuf),
    Archive,
    ArchiveFile(PathBuf),
    Recordings,
    ITunes,
    ITunesList(usize),
    History,
    /// HV-058: Track Collection > All Remix Sets (the imported Remix Sets, one row each).
    RemixSets,
    /// Track Collection > Loops: every stored loop (ui_loops_view.rs draws it).
    Loops,
    /// HV-058: a LINK streaming service's folder (`LINK_SERVICES`) and one of its sub-folders
    /// (`LINK_FOLDERS`). Harvesta has no streaming, so they list nothing and say why.
    Link(u8),
    LinkFolder(u8, u8),
}

/// HV-058: the LINK streaming services of Traktor's browser (manual "Beatport / Beatsource LINK").
pub const LINK_SERVICES: [&str; 1] = ["Beatport (Preview)"];
/// The sub-folders of a LINK service, as the manual lists them ("Browser Modes", "Searching",
/// "Using ... My Playlists", "Syncing your Offline Library"); Traktor's own order is not checked.
pub const LINK_FOLDERS: [&str; 6] = ["Search", "Genres", "Curated Playlists", "Top 100", "My Playlists", "Offline Library"];
/// Why a LINK folder is empty in Harvesta.
pub const LINK_WHY: &str = "needs a streaming subscription and an internet connection; DECKS has no streaming (the gig laptop is offline)";

impl View {
    /// Text form used for the Favorites slots.
    pub fn spec(&self) -> String {
        match self {
            View::Collection => "collection".into(),
            View::AllTracks => "all".into(),
            View::Artists => "artists".into(),
            View::Releases => "releases".into(),
            View::Labels => "labels".into(),
            View::Genres => "genres".into(),
            View::Artist(s) => format!("artist:{s}"),
            View::Release(s) => format!("release:{s}"),
            View::Label(s) => format!("label:{s}"),
            View::Genre(s) => format!("genre:{s}"),
            View::Demos => "demos".into(),
            View::Playlists => "playlists".into(),
            View::Node(id) => format!("node:{id}"),
            View::Explorer => "explorer".into(),
            View::MusicFolders => "musicfolders".into(),
            View::Dir(p) => format!("dir:{}", p.to_string_lossy()),
            View::Archive => "archive".into(),
            View::ArchiveFile(p) => format!("archivefile:{}", p.to_string_lossy()),
            View::Recordings => "recordings".into(),
            View::ITunes => "itunes".into(),
            View::ITunesList(i) => format!("itunes:{i}"),
            View::History => "history".into(),
            View::RemixSets => "remixsets".into(),
            View::Loops => "loops".into(),
            View::Link(i) => format!("link:{i}"),
            View::LinkFolder(i, f) => format!("linkfolder:{i}:{f}"),
        }
    }
    pub fn from_spec(s: &str) -> Option<View> {
        Some(match s {
            "collection" => View::Collection,
            "all" => View::AllTracks,
            "artists" => View::Artists,
            "releases" => View::Releases,
            "labels" => View::Labels,
            "genres" => View::Genres,
            "demos" => View::Demos,
            "playlists" => View::Playlists,
            "explorer" => View::Explorer,
            "musicfolders" => View::MusicFolders,
            "archive" => View::Archive,
            "recordings" => View::Recordings,
            "itunes" => View::ITunes,
            "history" => View::History,
            "remixsets" => View::RemixSets,
            "loops" => View::Loops,
            // "prep" is resolved by the caller (the Preparation list may change)
            _ => {
                let (k, v) = s.split_once(':')?;
                match k {
                    "artist" => View::Artist(v.into()),
                    "release" => View::Release(v.into()),
                    "label" => View::Label(v.into()),
                    "genre" => View::Genre(v.into()),
                    "node" => View::Node(v.parse().ok()?),
                    "dir" => View::Dir(PathBuf::from(v)),
                    "archivefile" => View::ArchiveFile(PathBuf::from(v)),
                    "itunes" => View::ITunesList(v.parse().ok()?),
                    "link" => View::Link(v.parse().ok().filter(|i: &u8| (*i as usize) < LINK_SERVICES.len())?),
                    "linkfolder" => {
                        let (i, f) = v.split_once(':')?;
                        let (i, f): (u8, u8) = (i.parse().ok()?, f.parse().ok()?);
                        if i as usize >= LINK_SERVICES.len() || f as usize >= LINK_FOLDERS.len() {
                            return None;
                        }
                        View::LinkFolder(i, f)
                    }
                    _ => return None,
                }
            }
        })
    }
    pub fn is_history(&self) -> bool {
        matches!(self, View::History | View::ArchiveFile(_))
    }
}

// ---------------------------------------------------------------- playlists

#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    Folder(Vec<Node>),
    Playlist(Vec<String>),
    Smart(Smartlist),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: u64,
    pub name: String,
    pub kind: NodeKind,
}

/// The playlist the first start imports from earlier versions' `playlist.txt`.
pub const LEGACY_PLAYLIST: &str = "Legacy playlist";
/// HV-045: its name in the versions that imported it (kept in collections saved since).
const LEGACY_PLAYLIST_OLD_NAME: &str = "Bakery playlist";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlists {
    pub root: Vec<Node>,
    pub next_id: u64,
    /// The Preparation list (diamond icon).
    pub prep: Option<u64>,
    /// HV-058: the playlists that are Remix Sets (an imported .trak or Traktor Pak) and the file
    /// each came from; listed under Track Collection > All Remix Sets.
    pub remix_sets: Vec<(u64, PathBuf)>,
}

fn find_in(v: &[Node], id: u64) -> Option<&Node> {
    for n in v {
        if n.id == id {
            return Some(n);
        }
        if let NodeKind::Folder(c) = &n.kind {
            if let Some(f) = find_in(c, id) {
                return Some(f);
            }
        }
    }
    None
}
fn find_in_mut(v: &mut [Node], id: u64) -> Option<&mut Node> {
    for n in v.iter_mut() {
        if n.id == id {
            return Some(n);
        }
        if let NodeKind::Folder(c) = &mut n.kind {
            if let Some(f) = find_in_mut(c, id) {
                return Some(f);
            }
        }
    }
    None
}
fn remove_in(v: &mut Vec<Node>, id: u64) -> Option<Node> {
    if let Some(p) = v.iter().position(|n| n.id == id) {
        return Some(v.remove(p));
    }
    for n in v.iter_mut() {
        if let NodeKind::Folder(c) = &mut n.kind {
            if let Some(r) = remove_in(c, id) {
                return Some(r);
            }
        }
    }
    None
}
fn walk_nodes<'a>(v: &'a [Node], path: &str, out: &mut Vec<(String, &'a Node)>) {
    for n in v {
        let p = if path.is_empty() { n.name.clone() } else { format!("{path} / {}", n.name) };
        out.push((p.clone(), n));
        if let NodeKind::Folder(c) = &n.kind {
            walk_nodes(c, &p, out);
        }
    }
}
fn walk_nodes_mut(v: &mut [Node], f: &mut dyn FnMut(&mut Node)) {
    for n in v.iter_mut() {
        f(n);
        if let NodeKind::Folder(c) = &mut n.kind {
            walk_nodes_mut(c, f);
        }
    }
}

impl Playlists {
    /// The imported playlist under its old name (a top-level playlist) takes the new one.
    pub fn rename_legacy_playlist(&mut self) {
        for n in self.root.iter_mut() {
            if n.name == LEGACY_PLAYLIST_OLD_NAME && matches!(n.kind, NodeKind::Playlist(_)) {
                n.name = LEGACY_PLAYLIST.to_string();
            }
        }
    }
    pub fn find(&self, id: u64) -> Option<&Node> {
        find_in(&self.root, id)
    }
    pub fn find_mut(&mut self, id: u64) -> Option<&mut Node> {
        find_in_mut(&mut self.root, id)
    }
    pub fn items(&self, id: u64) -> Option<&Vec<String>> {
        match &self.find(id)?.kind {
            NodeKind::Playlist(v) => Some(v),
            _ => None,
        }
    }
    pub fn items_mut(&mut self, id: u64) -> Option<&mut Vec<String>> {
        match &mut self.find_mut(id)?.kind {
            NodeKind::Playlist(v) => Some(v),
            _ => None,
        }
    }
    fn children_mut(&mut self, parent: Option<u64>) -> Option<&mut Vec<Node>> {
        match parent {
            None => Some(&mut self.root),
            Some(p) => match &mut self.find_mut(p)?.kind {
                NodeKind::Folder(c) => Some(c),
                _ => None,
            },
        }
    }
    /// Add a node under the playlists root or a folder; returns its id.
    pub fn add(&mut self, parent: Option<u64>, name: &str, kind: NodeKind) -> u64 {
        self.next_id = self.next_id.max(1);
        let id = self.next_id;
        self.next_id += 1;
        let node = Node { id, name: name.to_string(), kind };
        match self.children_mut(parent) {
            Some(c) => c.push(node),
            None => self.root.push(node),
        }
        id
    }
    pub fn remove(&mut self, id: u64) -> Option<Node> {
        let n = remove_in(&mut self.root, id);
        if let Some(p) = self.prep {
            if self.find(p).is_none() {
                self.prep = None;
            }
        }
        let sets = std::mem::take(&mut self.remix_sets);
        self.remix_sets = sets.into_iter().filter(|(id, _)| self.find(*id).is_some()).collect();
        n
    }
    /// Is `id` the node `anc` or inside it?
    pub fn is_within(&self, id: u64, anc: u64) -> bool {
        if id == anc {
            return true;
        }
        match self.find(anc).map(|n| &n.kind) {
            Some(NodeKind::Folder(c)) => find_in(c, id).is_some(),
            _ => false,
        }
    }
    /// Move a node into a folder (or the root). Refuses to move a folder into itself.
    pub fn move_into(&mut self, id: u64, parent: Option<u64>) -> bool {
        if let Some(p) = parent {
            if self.is_within(p, id) || !matches!(self.find(p).map(|n| &n.kind), Some(NodeKind::Folder(_))) {
                return false;
            }
        }
        let Some(n) = remove_in(&mut self.root, id) else { return false };
        match self.children_mut(parent) {
            Some(c) => c.push(n),
            None => self.root.push(n),
        }
        true
    }
    pub fn parent_of(&self, id: u64) -> Option<u64> {
        self.all()
            .iter()
            .find(|(_, n)| matches!(&n.kind, NodeKind::Folder(c) if c.iter().any(|x| x.id == id)))
            .map(|(_, n)| n.id)
    }
    /// Every node with its path ("Folder / Playlist").
    pub fn all(&self) -> Vec<(String, &Node)> {
        let mut out = Vec::new();
        walk_nodes(&self.root, "", &mut out);
        out
    }
    /// All playlist keys inside a folder (or one playlist), in order.
    pub fn keys_under(&self, id: u64) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(n) = self.find(id) {
            let mut all = Vec::new();
            walk_nodes(std::slice::from_ref(n), "", &mut all);
            for (_, n) in all {
                if let NodeKind::Playlist(v) = &n.kind {
                    out.extend(v.iter().cloned());
                }
            }
        }
        out
    }
    /// Change a track's key in every playlist (after Relocate).
    pub fn rekey(&mut self, old: &str, new: &str) {
        walk_nodes_mut(&mut self.root, &mut |n| {
            if let NodeKind::Playlist(v) = &mut n.kind {
                for k in v.iter_mut() {
                    if k == old {
                        *k = new.to_string();
                    }
                }
            }
        });
    }
    /// Remove tracks from every playlist (Delete from Collection).
    pub fn remove_keys(&mut self, keys: &HashSet<String>) {
        walk_nodes_mut(&mut self.root, &mut |n| {
            if let NodeKind::Playlist(v) = &mut n.kind {
                v.retain(|k| !keys.contains(k));
            }
        });
    }
    /// Names of the playlists containing a key (Search in Playlists).
    pub fn containing(&self, key: &str) -> Vec<String> {
        self.all()
            .into_iter()
            .filter(|(_, n)| matches!(&n.kind, NodeKind::Playlist(v) if v.iter().any(|k| k == key)))
            .map(|(p, _)| p)
            .collect()
    }
    /// A name not used by another node ("Name", "Name 2", ...).
    pub fn unique_name(&self, base: &str) -> String {
        let names: HashSet<String> = self.all().iter().map(|(_, n)| n.name.clone()).collect();
        if !names.contains(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !names.contains(n)).unwrap_or_else(|| base.to_string())
    }
    /// HV-058: the name for an imported Remix Set, and whether one of that name already exists.
    /// Traktor then asks for a new name ("...contains a Remix Set that already exists in your
    /// Collection. Please provide a new name..."); Harvesta gives it the next free one and says so.
    pub fn remix_set_name(&self, want: &str) -> (String, bool) {
        let exists = self.remix_sets.iter().any(|(id, _)| self.find(*id).is_some_and(|n| n.name == want));
        (self.unique_name(want), exists)
    }
}

/// Insert keys at a position (drop at the orange insert line).
pub fn insert_at(items: &mut Vec<String>, pos: usize, new: &[String]) {
    let pos = pos.min(items.len());
    for (k, n) in new.iter().enumerate() {
        items.insert(pos + k, n.clone());
    }
}

/// Remove entries at the given positions (Delete in a playlist).
pub fn remove_positions(items: &mut Vec<String>, pos: &HashSet<usize>) {
    let mut i = 0;
    items.retain(|_| {
        let keep = !pos.contains(&i);
        i += 1;
        keep
    });
}

/// Remove Duplicates: keep the first of each track. Returns how many were removed.
pub fn remove_duplicates(items: &mut Vec<String>) -> usize {
    let mut seen = HashSet::new();
    let n = items.len();
    items.retain(|k| seen.insert(k.clone()));
    n - items.len()
}

/// Move the entries at `pos` so they sit before position `to` of the original list
/// (drag in original order). Returns the new positions of the moved entries.
pub fn move_positions(items: &mut Vec<String>, pos: &[usize], to: usize) -> Vec<usize> {
    let mut sorted: Vec<usize> = pos.iter().copied().filter(|&p| p < items.len()).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let moving: Vec<String> = sorted.iter().map(|&p| items[p].clone()).collect();
    let before = sorted.iter().filter(|&&p| p < to).count();
    let set: HashSet<usize> = sorted.iter().copied().collect();
    remove_positions(items, &set);
    let at = to.saturating_sub(before).min(items.len());
    insert_at(items, at, &moving);
    (at..at + moving.len()).collect()
}

/// Add as Next to Preparation Playlist: after the last loaded track, or at the top when that
/// track is not in the list (estimated).
pub fn add_as_next(items: &mut Vec<String>, last_loaded: Option<&str>, new: &[String]) {
    let pos = last_loaded.and_then(|l| items.iter().rposition(|k| k == l)).map(|p| p + 1).unwrap_or(0);
    insert_at(items, pos, new);
}

// ---------------------------------------------------------------- smartlists

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SKind {
    Text,
    Number,
    Bool,
    Date,
    Key,
    Color,
}

/// The Smartlist filters of the manual (lines 3666-3706), in its order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SField {
    AnalysisLock,
    Analyzed,
    Artist,
    Bpm,
    Bitrate,
    CatalogNo,
    Color,
    Comment,
    Comment2,
    ContentType,
    FileAvailability,
    FileName,
    FilePath,
    Genre,
    ImportDate,
    Key,
    KeyText,
    Label,
    LastPlayed,
    Lyrics,
    MediaSource,
    Mix,
    PlayCount,
    PlayedThisSession,
    Producer,
    Rating,
    Release,
    ReleaseDate,
    Remixer,
    Time,
    Title,
}
pub const SFIELDS: [SField; 31] = [
    SField::AnalysisLock,
    SField::Analyzed,
    SField::Artist,
    SField::Bpm,
    SField::Bitrate,
    SField::CatalogNo,
    SField::Color,
    SField::Comment,
    SField::Comment2,
    SField::ContentType,
    SField::FileAvailability,
    SField::FileName,
    SField::FilePath,
    SField::Genre,
    SField::ImportDate,
    SField::Key,
    SField::KeyText,
    SField::Label,
    SField::LastPlayed,
    SField::Lyrics,
    SField::MediaSource,
    SField::Mix,
    SField::PlayCount,
    SField::PlayedThisSession,
    SField::Producer,
    SField::Rating,
    SField::Release,
    SField::ReleaseDate,
    SField::Remixer,
    SField::Time,
    SField::Title,
];

impl SField {
    pub fn name(self) -> &'static str {
        match self {
            SField::AnalysisLock => "Analysis Lock",
            SField::Analyzed => "Analyzed status",
            SField::Artist => "Artist",
            SField::Bpm => "BPM",
            SField::Bitrate => "Bitrate",
            SField::CatalogNo => "Catalog No.",
            SField::Color => "Color",
            SField::Comment => "Comment",
            SField::Comment2 => "Comment2",
            SField::ContentType => "Content Type",
            SField::FileAvailability => "File Availability",
            SField::FileName => "File Name",
            SField::FilePath => "File Path",
            SField::Genre => "Genre",
            SField::ImportDate => "Import Date",
            SField::Key => "Key",
            SField::KeyText => "Key Text",
            SField::Label => "Label",
            SField::LastPlayed => "Last Played Date",
            SField::Lyrics => "Lyrics",
            SField::MediaSource => "Media Source",
            SField::Mix => "Mix",
            SField::PlayCount => "Play Count",
            SField::PlayedThisSession => "Played This Session",
            SField::Producer => "Producer",
            SField::Rating => "Rating",
            SField::Release => "Release",
            SField::ReleaseDate => "Release Date",
            SField::Remixer => "Remixer",
            SField::Time => "Time",
            SField::Title => "Title",
        }
    }
    pub fn kind(self) -> SKind {
        match self {
            SField::AnalysisLock | SField::Analyzed | SField::FileAvailability | SField::PlayedThisSession => SKind::Bool,
            SField::Bpm | SField::Bitrate | SField::PlayCount | SField::Rating | SField::Time => SKind::Number,
            SField::ImportDate | SField::LastPlayed => SKind::Date,
            SField::Key => SKind::Key,
            SField::Color => SKind::Color,
            _ => SKind::Text,
        }
    }
    /// Hint shown for filters whose data is fixed in this app.
    pub fn note(self) -> Option<&'static str> {
        match self {
            SField::ContentType => Some("always \"Track\" (no Remix Sets or samples here)"),
            SField::MediaSource => Some("\"Local\" or \"Demo\" (no streaming services here)"),
            _ => None,
        }
    }
    pub fn from_name(s: &str) -> Option<SField> {
        SFIELDS.iter().copied().find(|f| f.name() == s)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SOp {
    Contains,
    NotContains,
    Is,
    IsNot,
    StartsWith,
    EndsWith,
    Less,
    Greater,
    InRange,
    Yes,
    No,
    Before,
    After,
    InLastDays,
}
impl SOp {
    pub fn name(self) -> &'static str {
        match self {
            SOp::Contains => "contains",
            SOp::NotContains => "does not contain",
            SOp::Is => "is",
            SOp::IsNot => "is not",
            SOp::StartsWith => "starts with",
            SOp::EndsWith => "ends with",
            SOp::Less => "is less than",
            SOp::Greater => "is greater than",
            SOp::InRange => "is in range",
            SOp::Yes => "yes",
            SOp::No => "no",
            SOp::Before => "is before",
            SOp::After => "is after",
            SOp::InLastDays => "in the last (days)",
        }
    }
    pub fn from_name(s: &str) -> Option<SOp> {
        ALL_OPS.iter().copied().find(|o| o.name() == s)
    }
    pub fn needs_value(self) -> bool {
        !matches!(self, SOp::Yes | SOp::No)
    }
}
const ALL_OPS: [SOp; 14] = [
    SOp::Contains,
    SOp::NotContains,
    SOp::Is,
    SOp::IsNot,
    SOp::StartsWith,
    SOp::EndsWith,
    SOp::Less,
    SOp::Greater,
    SOp::InRange,
    SOp::Yes,
    SOp::No,
    SOp::Before,
    SOp::After,
    SOp::InLastDays,
];
pub fn ops_for(k: SKind) -> &'static [SOp] {
    match k {
        SKind::Text => &[SOp::Contains, SOp::NotContains, SOp::Is, SOp::IsNot, SOp::StartsWith, SOp::EndsWith],
        SKind::Number => &[SOp::Is, SOp::IsNot, SOp::Less, SOp::Greater, SOp::InRange],
        SKind::Bool => &[SOp::Yes, SOp::No],
        SKind::Date => &[SOp::Is, SOp::Before, SOp::After, SOp::InLastDays],
        SKind::Key | SKind::Color => &[SOp::Is, SOp::IsNot],
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub field: SField,
    pub op: SOp,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Smartlist {
    pub match_all: bool,
    pub rules: Vec<Rule>,
}
impl Default for Smartlist {
    fn default() -> Self {
        Smartlist { match_all: true, rules: vec![Rule { field: SField::Genre, op: SOp::Contains, value: String::new() }] }
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn day_number(s: &str) -> Option<i64> {
    let mut it = s.trim().split(['-', '/', '.']);
    let y = it.next()?.parse().ok()?;
    let m = it.next().and_then(|x| x.parse().ok()).unwrap_or(1);
    let d = it.next().and_then(|x| x.parse().ok()).unwrap_or(1);
    Some(days_from_civil(y, m, d))
}

/// "3:30" or "210" -> seconds; plain numbers otherwise.
fn parse_num(f: SField, s: &str) -> Option<f64> {
    let s = s.trim();
    if f == SField::Time {
        if let Some((m, sec)) = s.split_once(':') {
            return Some(m.trim().parse::<f64>().ok()? * 60.0 + sec.trim().parse::<f64>().ok()?);
        }
    }
    s.parse().ok()
}

fn text_of(e: &Entry, f: SField) -> String {
    match f {
        SField::Artist => e.artist.clone(),
        SField::CatalogNo => e.catalog_no.clone(),
        SField::Comment => e.comment.clone(),
        SField::Comment2 => e.comment2.clone(),
        SField::ContentType => "Track".into(),
        SField::FileName => e.file_name(),
        SField::FilePath => e.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        SField::Genre => e.genre.clone(),
        SField::KeyText => e.key_text.clone(),
        SField::Label => e.label.clone(),
        SField::Lyrics => e.lyrics.clone(),
        SField::MediaSource => if matches!(e.source, Source::Demo(_)) { "Demo".into() } else { "Local".into() },
        SField::Mix => e.mix.clone(),
        SField::Producer => e.producer.clone(),
        SField::Release => e.album.clone(),
        SField::ReleaseDate => e.release_date.clone(),
        SField::Remixer => e.remixer.clone(),
        SField::Title => e.title.clone(),
        SField::ImportDate => e.import_date.clone(),
        SField::LastPlayed => e.last_played.clone(),
        _ => String::new(),
    }
}

/// Does an entry pass one Smartlist rule? `today` is the day number of today.
pub fn rule_matches(e: &Entry, r: &Rule, today: i64) -> bool {
    let v = r.value.trim();
    match r.field.kind() {
        SKind::Bool => {
            let b = match r.field {
                SField::AnalysisLock => e.bpm_locked,
                SField::Analyzed => e.analyzed,
                SField::FileAvailability => !e.missing,
                _ => e.played_session,
            };
            if r.op == SOp::No { !b } else { b }
        }
        SKind::Number => {
            let n = match r.field {
                SField::Bpm => e.bpm,
                SField::Bitrate => (e.bitrate > 0).then_some(e.bitrate as f64),
                SField::PlayCount => Some(e.play_count as f64),
                SField::Rating => Some(e.rating as f64),
                _ => e.seconds,
            };
            let Some(n) = n else { return r.op == SOp::IsNot };
            match r.op {
                SOp::InRange => {
                    let (a, b) = v.split_once('-').unwrap_or((v, v));
                    match (parse_num(r.field, a), parse_num(r.field, b)) {
                        (Some(a), Some(b)) => n >= a.min(b) && n <= a.max(b),
                        _ => false,
                    }
                }
                op => {
                    let Some(x) = parse_num(r.field, v) else { return false };
                    // BPM and time compare to within a rounding step
                    let tol = if matches!(r.field, SField::Bpm | SField::Time) { 0.5 } else { 1e-9 };
                    match op {
                        SOp::Is => (n - x).abs() < tol,
                        SOp::IsNot => (n - x).abs() >= tol,
                        SOp::Less => n < x,
                        SOp::Greater => n > x,
                        _ => false,
                    }
                }
            }
        }
        SKind::Date => {
            let d = day_number(&text_of(e, r.field));
            match (r.op, d) {
                (_, None) => false,
                (SOp::InLastDays, Some(d)) => v.parse::<i64>().map(|n| today - d <= n && d <= today).unwrap_or(false),
                (op, Some(d)) => match day_number(v) {
                    Some(x) => match op {
                        SOp::Is => d == x,
                        SOp::Before => d < x,
                        SOp::After => d > x,
                        _ => false,
                    },
                    None => false,
                },
            }
        }
        SKind::Key => {
            let same = match (e.key, crate::track::parse_key(v)) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            };
            if r.op == SOp::IsNot { !same } else { same }
        }
        SKind::Color => {
            let same = library::color_name(e.color).eq_ignore_ascii_case(v) || (v.eq_ignore_ascii_case("none") && e.color == 0);
            if r.op == SOp::IsNot { !same } else { same }
        }
        SKind::Text => {
            let t = text_of(e, r.field).to_lowercase();
            let q = v.to_lowercase();
            match r.op {
                SOp::Contains => t.contains(&q),
                SOp::NotContains => !t.contains(&q),
                SOp::Is => t == q,
                SOp::IsNot => t != q,
                SOp::StartsWith => t.starts_with(&q),
                SOp::EndsWith => t.ends_with(&q),
                _ => false,
            }
        }
    }
}

impl Smartlist {
    pub fn matches(&self, e: &Entry, today: i64) -> bool {
        if self.rules.is_empty() {
            return false;
        }
        if self.match_all {
            self.rules.iter().all(|r| rule_matches(e, r, today))
        } else {
            self.rules.iter().any(|r| rule_matches(e, r, today))
        }
    }
}

pub fn today_number() -> i64 {
    day_number(&library::today()).unwrap_or(0)
}
// ---- HV-112: what a song needs before it is ready to play --------------------------------------

/// Not analysed: no BPM, beatgrid, key or gain yet.
pub const NEED_ANALYSIS: u8 = 1;
/// Missing tags: no title or artist.
pub const NEED_TAGS: u8 = 2;

/// What a collection song still needs (NEED_* bits). Only songs in the collection whose file is
/// there count (a missing file is Relocate's, a demo track needs nothing).
pub fn entry_needs(e: &Entry) -> u8 {
    if !e.in_collection || e.missing || !matches!(e.source, library::Source::File) {
        return 0;
    }
    let mut n = 0;
    if !e.analyzed || e.bpm.is_none() || e.grid_markers.is_empty() || e.key.is_none() || e.gain_db.is_none() {
        n |= NEED_ANALYSIS;
    }
    if e.title.trim().is_empty() || e.artist.trim().is_empty() {
        n |= NEED_TAGS;
    }
    n
}

/// The words for a song's needs: "not analysed: key, gain", "missing tags: artist".
pub fn need_words(e: &Entry) -> Option<String> {
    let n = entry_needs(e);
    let mut parts = Vec::new();
    if n & NEED_ANALYSIS != 0 {
        let what: Vec<&str> = [(e.bpm.is_none(), "BPM"), (e.grid_markers.is_empty(), "grid"), (e.key.is_none(), "key"), (e.gain_db.is_none(), "gain")].iter().filter(|x| x.0).map(|x| x.1).collect();
        parts.push(if what.is_empty() { "not analysed".to_string() } else { format!("not analysed: {}", what.join(", ")) });
    }
    if n & NEED_TAGS != 0 {
        let what: Vec<&str> = [(e.title.trim().is_empty(), "title"), (e.artist.trim().is_empty(), "artist")].iter().filter(|x| x.0).map(|x| x.1).collect();
        parts.push(format!("missing tags: {}", what.join(", ")));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// The collection's needs, kept up to date without a full scan per frame: rebuilt when the
/// collection's generation (or size) changes, else `STEP` songs a frame are looked at again in
/// turn, so a change that did not bump the generation is seen within a few frames.
#[derive(Clone, Debug, Default)]
pub struct NeedsIndex {
    generation: Option<u64>,
    flags: Vec<u8>,
    cursor: usize,
    /// Bumped whenever a song's needs change (the track list's cache key).
    pub version: u64,
}

impl NeedsIndex {
    pub const STEP: usize = 512;
    /// Bring the index up to date for `entries` at collection generation `generation`.
    pub fn refresh(&mut self, entries: &[Entry], generation: u64) {
        if self.generation != Some(generation) || self.flags.len() != entries.len() {
            let flags: Vec<u8> = entries.iter().map(entry_needs).collect();
            if flags != self.flags {
                self.version += 1;
            }
            self.flags = flags;
            self.generation = Some(generation);
            self.cursor = 0;
            return;
        }
        let n = entries.len();
        for k in 0..Self::STEP.min(n) {
            let i = (self.cursor + k) % n;
            let f = entry_needs(&entries[i]);
            if self.flags[i] != f {
                self.flags[i] = f;
                self.version += 1;
            }
        }
        if n > 0 {
            self.cursor = (self.cursor + Self::STEP) % n;
        }
    }
    /// Look at one song again now (after its analysis or tags changed).
    pub fn touch(&mut self, entries: &[Entry], i: usize) {
        if let (Some(f), Some(e)) = (self.flags.get_mut(i), entries.get(i)) {
            let n = entry_needs(e);
            if *f != n {
                *f = n;
                self.version += 1;
            }
        }
    }
    /// The songs with this need, in collection order.
    pub fn with(&self, need: u8) -> Vec<usize> {
        self.flags.iter().enumerate().filter(|(_, f)| **f & need != 0).map(|(i, _)| i).collect()
    }
    pub fn count(&self, need: u8) -> usize {
        self.flags.iter().filter(|f| **f & need != 0).count()
    }
}


/// Collection tracks that pass a Smartlist, in collection order.
pub fn smartlist_rows(entries: &[Entry], s: &Smartlist) -> Vec<usize> {
    let t = today_number();
    (0..entries.len()).filter(|&i| entries[i].in_collection && s.matches(&entries[i], t)).collect()
}

// ---------------------------------------------------------------- collection file

pub fn collection_text(entries: &[Entry], tree: &Playlists) -> String {
    // version 2 ends in an `END <entries>` line: a file that stops anywhere before it is not whole
    let mut o = String::from("#DECKS-COLLECTION 2\n");
    let mut count = 0usize;
    for e in entries.iter().filter(|e| e.in_collection) {
        o.push_str(&library::entry_line(e));
        o.push('\n');
        count += 1;
    }
    fn nodes(o: &mut String, v: &[Node], parent: u64) {
        for n in v {
            let k = match &n.kind {
                NodeKind::Folder(_) => "F",
                NodeKind::Playlist(_) => "P",
                NodeKind::Smart(_) => "S",
            };
            o.push_str(&format!("N\t{}\t{parent}\t{k}\t{}\n", n.id, escape(&n.name)));
            match &n.kind {
                NodeKind::Folder(c) => nodes(o, c, n.id),
                NodeKind::Playlist(items) => {
                    for it in items {
                        o.push_str(&format!("I\t{}\t{}\n", n.id, escape(it)));
                    }
                }
                NodeKind::Smart(s) => {
                    o.push_str(&format!("M\t{}\t{}\n", n.id, if s.match_all { "all" } else { "any" }));
                    for r in &s.rules {
                        o.push_str(&format!("R\t{}\t{}\t{}\t{}\n", n.id, r.field.name(), r.op.name(), escape(&r.value)));
                    }
                }
            }
        }
    }
    nodes(&mut o, &tree.root, 0);
    if let Some(p) = tree.prep {
        o.push_str(&format!("PREP\t{p}\n"));
    }
    for (id, f) in &tree.remix_sets {
        o.push_str(&format!("RSET\t{id}\t{}\n", escape(&f.to_string_lossy())));
    }
    o.push_str(&format!("END {count}\n"));
    o
}

/// The format version in the first line (`#DECKS-COLLECTION <n>` or legacy `#HARVESTA-COLLECTION <n>`);
/// None if it is not a collection file. Version 1 files (before the trailer) have no `END` line.
fn collection_version(text: &str) -> Option<u32> {
    let first = text.lines().next()?;
    let head = first
        .strip_prefix("#DECKS-COLLECTION")
        .or_else(|| first.strip_prefix("#HARVESTA-COLLECTION"))?;
    // a header cut short before its number is not a version 1 file
    head.trim().parse().ok()
}

/// Is this an older collection file, without the `END` trailer? It loads once and is then
/// rewritten with the trailer.
pub fn is_legacy_text(text: &str) -> bool {
    collection_version(text).is_some_and(|v| v < 2)
}

/// Does the text end in a matching `END <entries>` line (a whole version 2 file)? A legacy file
/// has none and fails this.
pub fn has_valid_trailer(text: &str) -> bool {
    if collection_version(text).is_none_or(|v| v < 2) || !text.ends_with('\n') {
        return false;
    }
    let mut body: Vec<&str> = text.lines().collect();
    let Some(n) = body.pop().and_then(|l| l.strip_prefix("END ")).and_then(|n| n.parse::<usize>().ok()) else { return false };
    body.iter().filter(|l| l.split('\t').next() == Some("T")).count() == n
}

pub fn parse_collection(text: &str) -> Option<(Vec<Entry>, Playlists)> {
    let v = collection_version(text)?;
    if v >= 2 && !has_valid_trailer(text) {
        // cut short (a crash or a full disk): not to be trusted, the caller falls back
        return None;
    }
    let mut lines = text.lines();
    lines.next();
    let mut entries = Vec::new();
    let mut tree = Playlists::default();
    let mut ids: HashMap<u64, u64> = HashMap::new(); // file id -> new id
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "T" => entries.extend(library::parse_entry_line(line)),
            "N" if f.len() >= 5 => {
                let (Ok(id), Ok(parent)) = (f[1].parse::<u64>(), f[2].parse::<u64>()) else { continue };
                let kind = match f[3] {
                    "F" => NodeKind::Folder(Vec::new()),
                    "S" => NodeKind::Smart(Smartlist { match_all: true, rules: Vec::new() }),
                    _ => NodeKind::Playlist(Vec::new()),
                };
                let p = if parent == 0 { None } else { ids.get(&parent).copied() };
                let nid = tree.add(p, &unescape(f[4]), kind);
                ids.insert(id, nid);
            }
            "I" if f.len() >= 3 => {
                if let Some(v) = f[1].parse().ok().and_then(|id: u64| ids.get(&id).copied()).and_then(|id| tree.items_mut(id)) {
                    v.push(unescape(f[2]));
                }
            }
            "M" | "R" => {
                let Some(id) = f.get(1).and_then(|x| x.parse::<u64>().ok()).and_then(|id| ids.get(&id).copied()) else { continue };
                if let Some(Node { kind: NodeKind::Smart(s), .. }) = tree.find_mut(id) {
                    if f[0] == "M" {
                        s.match_all = f.get(2) != Some(&"any");
                    } else if f.len() >= 5 {
                        if let (Some(field), Some(op)) = (SField::from_name(f[2]), SOp::from_name(f[3])) {
                            s.rules.push(Rule { field, op, value: unescape(f[4]) });
                        }
                    }
                }
            }
            "PREP" => tree.prep = f.get(1).and_then(|x| x.parse().ok()).and_then(|id: u64| ids.get(&id).copied()),
            "RSET" if f.len() >= 3 => {
                if let Some(id) = f[1].parse().ok().and_then(|id: u64| ids.get(&id).copied()) {
                    tree.remix_sets.push((id, PathBuf::from(unescape(f[2]))));
                }
            }
            _ => {}
        }
    }
    Some((entries, tree))
}

pub fn collection_file() -> PathBuf {
    library::data_file("collection.txt")
}
pub fn backup_dir() -> PathBuf {
    library::data_dir().join("Backup").join("Collection")
}
pub fn history_dir() -> PathBuf {
    library::data_dir().join("History")
}

/// Save the collection (to a temporary file first, so a crash cannot leave half a file).
pub fn save_collection(entries: &[Entry], tree: &Playlists) -> Result<(), String> {
    let seq = next_seq();
    write_collection_text(&collection_text(entries, tree), seq)
}

/// The number of a collection text being made: later texts have higher numbers.
static NEXT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// The highest number written to the collection file so far.
static WRITTEN_SEQ: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

pub fn next_seq() -> u64 {
    NEXT_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

/// Write already-serialised collection text (atomic; the previous file stays as `.bak`). `seq` is
/// from `next_seq`, taken when the text was made: a text older than one already written (an
/// autosave thread that was slow to get the disk, behind the save on closing) is dropped, not
/// written over the newer one.
pub fn write_collection_text(text: &str, seq: u64) -> Result<(), String> {
    write_collection_to(&collection_file(), text, seq)
}

fn write_collection_to(path: &Path, text: &str, seq: u64) -> Result<(), String> {
    let mut written = WRITTEN_SEQ.lock().unwrap_or_else(|e| e.into_inner());
    if seq < *written {
        return Ok(());
    }
    crate::safe_write::write_atomic(path, text.as_bytes(), true).map_err(|e| e.to_string())?;
    *written = seq;
    Ok(())
}

/// The collection file's text, falling back to a finished temp file or the `.bak` copy when the
/// file itself is missing or damaged. The order is the file (a whole version 2 file, or an older
/// one without a trailer that parses), then the temp file (only with a valid trailer: it is a
/// write that may have stopped anywhere), then the `.bak`.
pub fn read_collection_text() -> Option<String> {
    read_collection_from(&collection_file())
}

fn read_collection_from(path: &Path) -> Option<String> {
    crate::safe_write::read_recovering_strict(path, &|t| parse_collection(t).is_some(), &|t| has_valid_trailer(t) && parse_collection(t).is_some())
}

/// The running session's History, rewritten while playing (turned into a normal archive entry
/// on a clean close, or at the next start after a crash).
pub fn history_live_file() -> PathBuf {
    history_dir().join("history_live.part")
}

/// After a crash: turn the leftover live History into a normal archive session. True if found.
pub fn promote_live_history() -> bool {
    promote_live_history_in(&history_dir())
}

fn promote_live_history_in(dir: &Path) -> bool {
    let live = dir.join("history_live.part");
    let Ok(text) = std::fs::read_to_string(&live) else { return false };
    let keep = !parse_history(&text).is_empty();
    if keep {
        let _ = std::fs::rename(&live, dir.join(format!("history_{}.m3u", library::stamp_now())));
    } else {
        let _ = std::fs::remove_file(&live);
    }
    keep
}

/// Automatic backup when the app closes after the collection changed; the newest 20 are kept
/// (count estimated).
pub fn backup_collection() {
    let src = collection_file();
    if !src.exists() {
        return;
    }
    let dir = backup_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::copy(&src, dir.join(format!("collection_{}.txt", library::stamp_now())));
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "txt").unwrap_or(false)).collect();
        files.sort();
        while files.len() > 20 {
            let old = files.remove(0);
            let _ = std::fs::remove_file(old);
        }
    }
}

// ---------------------------------------------------------------- history

#[derive(Clone, Debug, PartialEq)]
pub struct HistItem {
    pub key: String,
    pub date: String,
    pub start: String,
    pub duration: f64,
    pub deck: usize,
}

/// History as an M3U file with a time stamp line per track.
pub fn history_text(items: &[HistItem], entries: &[Entry], index: &HashMap<String, usize>) -> String {
    let mut o = String::from("#EXTM3U\n");
    for h in items {
        o.push_str(&format!("#DECKS-HISTORY\t{}\t{}\t{:.1}\t{}\n", h.date, h.start, h.duration, h.deck));
        let e = index.get(&h.key).map(|&i| &entries[i]);
        let secs = e.and_then(|e| e.seconds).unwrap_or(-1.0);
        let name = e.map(|e| if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) }).unwrap_or_default();
        o.push_str(&format!("#EXTINF:{},{}\n{}\n", secs.round() as i64, name, h.key));
    }
    o
}

pub fn parse_history(text: &str) -> Vec<HistItem> {
    let mut out = Vec::new();
    let mut cur: Option<HistItem> = None;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line
            .strip_prefix("#DECKS-HISTORY\t")
            .or_else(|| line.strip_prefix("#HARVESTA-HISTORY\t"))
        {
            let f: Vec<&str> = rest.split('\t').collect();
            cur = Some(HistItem {
                key: String::new(),
                date: f.first().unwrap_or(&"").to_string(),
                start: f.get(1).unwrap_or(&"").to_string(),
                duration: f.get(2).and_then(|x| x.parse().ok()).unwrap_or(0.0),
                deck: f.get(3).and_then(|x| x.parse().ok()).unwrap_or(0),
            });
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            let mut h = cur.take().unwrap_or(HistItem { key: String::new(), date: String::new(), start: String::new(), duration: 0.0, deck: 0 });
            h.key = line.trim().to_string();
            out.push(h);
        }
    }
    out
}

/// Saved History sessions (Explorer > Archive), newest first.
pub fn archive_files() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(history_dir())
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "m3u").unwrap_or(false)).collect())
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

// ---------------------------------------------------------------- M3U / NML / HTML

/// M3U text. With `base`, paths inside it are written relative to it. `paths` overrides the
/// entries' own paths (exported copies).
pub fn m3u_text(list: &[&Entry], base: Option<&Path>, paths: Option<&[PathBuf]>) -> String {
    let mut o = String::from("#EXTM3U\n");
    for (k, e) in list.iter().enumerate() {
        let p = paths.and_then(|p| p.get(k).cloned()).or_else(|| e.path.clone());
        let Some(p) = p else { continue };
        let secs = e.seconds.map(|s| s.round() as i64).unwrap_or(-1);
        let name = if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) };
        let shown = match base.and_then(|b| p.strip_prefix(b).ok()) {
            Some(rel) => rel.to_string_lossy().to_string(),
            None => p.to_string_lossy().to_string(),
        };
        o.push_str(&format!("#EXTINF:{secs},{name}\n{shown}\n"));
    }
    o
}

/// Paths in an M3U / M3U8 / PLS list, resolved against the list's folder.
pub fn parse_m3u(text: &str, dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim().trim_start_matches('\u{feff}');
        if l.is_empty() || l.starts_with('#') || l.starts_with('[') {
            continue;
        }
        let l = if l.starts_with("File") { l.split_once('=').map(|x| x.1).unwrap_or(l) } else { l };
        if l.contains('=') && !l.contains('\\') && !l.contains('/') {
            continue; // other PLS lines
        }
        let p = if let Some(u) = l.strip_prefix("file://") {
            let u = url_decode(u.trim_start_matches("localhost"));
            PathBuf::from(if u.len() > 3 && u.as_bytes()[2] == b':' { u[1..].to_string() } else { u })
        } else {
            PathBuf::from(l)
        };
        let abs = p.is_absolute() || l.starts_with('/') || l.starts_with('\\') || l.get(1..3) == Some(":\\") || l.get(1..3) == Some(":/");
        out.push(if abs { p } else { dir.join(p) });
    }
    out
}

pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn xml_unesc(s: &str) -> String {
    let s = s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
    // numeric references (Traktor writes line breaks in comments as &#xA;)
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find("&#") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 2..];
        let ch = tail.find(';').filter(|&j| j <= 8).and_then(|j| {
            let num = &tail[..j];
            let v = match num.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => num.parse().ok()?,
            };
            Some((char::from_u32(v)?, j))
        });
        match ch {
            Some((c, j)) => {
                out.push(c);
                rest = &tail[j + 1..];
            }
            None => {
                out.push_str("&#");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&")
}

/// NML-style key for a path: "C:/:Music/:a.mp3".
fn nml_key(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/:")
}
fn nml_path(key: &str) -> PathBuf {
    PathBuf::from(key.replace("/:", "\\"))
}

/// A path as rekordbox writes a Location: `file://localhost/C:/Music/a%20b.mp3`.
fn rekordbox_location(p: &Path) -> String {
    let t = p.to_string_lossy().replace('\\', "/");
    let mut o = String::from("file://localhost/");
    for b in t.trim_start_matches('/').bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// A playlist as rekordbox XML (the format Pioneer documents for importing into rekordbox, which
/// then puts the tracks on a USB stick for CDJs): the tracks with their tags, BPM, key, beatgrid
/// (TEMPO), hot cues (POSITION_MARK with Num 0 to 7), memory cues (Num -1) and loops (Type 4),
/// and one playlist. Only reads the music files' sizes; nothing is written to them.
pub fn rekordbox_xml(name: &str, list: &[&Entry], paths: Option<&[PathBuf]>) -> String {
    rekordbox_xml_in(crate::track::key_export_mode(), name, list, paths)
}

/// `rekordbox_xml` with the key export notation `key_mode` (an index into `track::KEY_MODES`):
/// "Key Text" writes each track's own key text (Camelot when it has none).
fn rekordbox_xml_in(key_mode: u8, name: &str, list: &[&Entry], paths: Option<&[PathBuf]>) -> String {
    let rows: Vec<(PathBuf, &Entry)> = list
        .iter()
        .enumerate()
        .filter_map(|(k, e)| paths.and_then(|p| p.get(k).cloned()).or_else(|| e.path.clone()).map(|p| (p, *e)))
        .collect();
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DJ_PLAYLISTS Version=\"1.0.0\">\n<PRODUCT Name=\"DECKS\" Version=\"1.0.0\" Company=\"\"/>\n");
    o.push_str(&format!("<COLLECTION Entries=\"{}\">\n", rows.len()));
    for (k, (p, e)) in rows.iter().enumerate() {
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = match ext.as_str() {
            "mp3" => "MP3 File",
            "wav" => "WAV File",
            "aif" | "aiff" => "AIFF File",
            "flac" => "FLAC File",
            "m4a" | "mp4" | "aac" => "M4A File",
            _ => "Audio File",
        };
        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let year = e.release_date.get(..4).filter(|y| y.chars().all(|c| c.is_ascii_digit())).unwrap_or("0");
        let bpm = e.bpm.unwrap_or(0.0);
        o.push_str(&format!(
            "<TRACK TrackID=\"{}\" Name=\"{}\" Artist=\"{}\" Album=\"{}\" Genre=\"{}\" Kind=\"{kind}\" Size=\"{size}\" TotalTime=\"{}\" TrackNumber=\"{}\" Year=\"{year}\" AverageBpm=\"{bpm:.2}\" BitRate=\"{}\" Comments=\"{}\" PlayCount=\"{}\" Rating=\"{}\" Location=\"{}\" Remixer=\"{}\" Tonality=\"{}\" Label=\"{}\" Mix=\"{}\">\n",
            k + 1,
            xml_esc(&e.title),
            xml_esc(&e.artist),
            xml_esc(&e.album),
            xml_esc(&e.genre),
            e.seconds.map(|s| s.round() as i64).unwrap_or(0),
            e.track_no,
            e.bitrate,
            xml_esc(&e.comment),
            e.play_count,
            e.rating.min(5) as u32 * 51,
            xml_esc(&rekordbox_location(p)),
            xml_esc(&e.remixer),
            xml_esc(&e.key.map(|k| crate::track::key_label_traktor(crate::track::traktor_export_value(key_mode), k, &e.key_text)).unwrap_or_default()),
            xml_esc(&e.label),
            xml_esc(&e.mix),
        ));
        // the beatgrid: one TEMPO per tempo zone, else the first grid marker and the track's BPM
        if !e.grid_markers.is_empty() {
            for (secs, b) in &e.grid_markers {
                o.push_str(&format!("<TEMPO Inizio=\"{secs:.3}\" Bpm=\"{b:.2}\" Metro=\"4/4\" Battito=\"1\"/>\n"));
            }
        } else if let (Some(g), Some(b)) = (e.grid_secs, e.bpm) {
            o.push_str(&format!("<TEMPO Inizio=\"{g:.3}\" Bpm=\"{b:.2}\" Metro=\"4/4\" Battito=\"1\"/>\n"));
        }
        for c in &e.cues {
            use crate::grid::CueType;
            let nm = xml_esc(&c.name);
            match (c.kind, c.hotcue) {
                (CueType::Loop, h) => o.push_str(&format!("<POSITION_MARK Name=\"{nm}\" Type=\"4\" Start=\"{:.3}\" End=\"{:.3}\" Num=\"{}\"/>\n", c.pos, c.pos + c.len, h.map(|h| h as i32).unwrap_or(-1))),
                (CueType::Grid | CueType::Load, None) => {}
                (_, Some(h)) => o.push_str(&format!("<POSITION_MARK Name=\"{nm}\" Type=\"0\" Start=\"{:.3}\" Num=\"{h}\"/>\n", c.pos)),
                (CueType::Cue, None) => o.push_str(&format!("<POSITION_MARK Name=\"{nm}\" Type=\"0\" Start=\"{:.3}\" Num=\"-1\"/>\n", c.pos)),
                (CueType::FadeIn, None) => o.push_str(&format!("<POSITION_MARK Name=\"{nm}\" Type=\"1\" Start=\"{:.3}\" Num=\"-1\"/>\n", c.pos)),
                (CueType::FadeOut, None) => o.push_str(&format!("<POSITION_MARK Name=\"{nm}\" Type=\"2\" Start=\"{:.3}\" Num=\"-1\"/>\n", c.pos)),
                _ => {}
            }
        }
        o.push_str("</TRACK>\n");
    }
    o.push_str("</COLLECTION>\n<PLAYLISTS>\n<NODE Type=\"0\" Name=\"ROOT\" Count=\"1\">\n");
    o.push_str(&format!("<NODE Name=\"{}\" Type=\"1\" KeyType=\"0\" Entries=\"{}\">\n", xml_esc(name), rows.len()));
    for k in 0..rows.len() {
        o.push_str(&format!("<TRACK Key=\"{}\"/>\n", k + 1));
    }
    o.push_str("</NODE>\n</NODE>\n</PLAYLISTS>\n</DJ_PLAYLISTS>\n");
    o
}

/// A small NML playlist file (collection entries plus one playlist).
pub fn nml_text(name: &str, list: &[&Entry], paths: Option<&[PathBuf]>) -> String {
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<NML VERSION=\"19\"><HEAD PROGRAM=\"DECKS\"></HEAD>\n");
    let rows: Vec<(PathBuf, &Entry)> = list
        .iter()
        .enumerate()
        .filter_map(|(k, e)| paths.and_then(|p| p.get(k).cloned()).or_else(|| e.path.clone()).map(|p| (p, *e)))
        .collect();
    o.push_str(&format!("<COLLECTION ENTRIES=\"{}\">\n", rows.len()));
    for (p, e) in &rows {
        let dir = p.parent().map(|d| d.to_string_lossy().replace('\\', "/:")).unwrap_or_default();
        let (vol, dir) = match dir.split_once("/:") {
            Some((v, rest)) => (v.to_string(), format!("/:{rest}/:")),
            None => (dir.clone(), "/:".to_string()),
        };
        o.push_str(&format!(
            "<ENTRY TITLE=\"{}\" ARTIST=\"{}\"><LOCATION DIR=\"{}\" FILE=\"{}\" VOLUME=\"{}\"></LOCATION><ALBUM TITLE=\"{}\"></ALBUM><INFO GENRE=\"{}\" LABEL=\"{}\" COMMENT=\"{}\" PLAYTIME=\"{}\"></INFO>{}</ENTRY>\n",
            xml_esc(&e.title),
            xml_esc(&e.artist),
            xml_esc(&dir),
            xml_esc(&p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
            xml_esc(&vol),
            xml_esc(&e.album),
            xml_esc(&e.genre),
            xml_esc(&e.label),
            xml_esc(&e.comment),
            e.seconds.map(|s| s.round() as i64).unwrap_or(0),
            e.bpm.map(|b| format!("<TEMPO BPM=\"{b:.6}\" BPM_QUALITY=\"100\"></TEMPO>")).unwrap_or_default(),
        ));
    }
    o.push_str("</COLLECTION>\n<PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"1\">\n");
    o.push_str(&format!("<NODE TYPE=\"PLAYLIST\" NAME=\"{}\"><PLAYLIST ENTRIES=\"{}\" TYPE=\"LIST\">\n", xml_esc(name), rows.len()));
    for (p, _) in &rows {
        o.push_str(&format!("<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\"></PRIMARYKEY></ENTRY>\n", xml_esc(&nml_key(p))));
    }
    o.push_str("</PLAYLIST></NODE>\n</SUBNODES></NODE></PLAYLISTS></NML>\n");
    o
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let pat = format!(" {name}=\"");
    let i = tag.find(&pat)? + pat.len();
    let j = tag[i..].find('"')? + i;
    Some(xml_unesc(&tag[i..j]))
}

/// Everything Harvesta takes from an NML file: the collection entries and the playlists.
#[derive(Clone, Debug, Default)]
pub struct NmlImport {
    /// One Entry per `<ENTRY>` of the `<COLLECTION>` (tags, BPM, key, gain, beatgrid, cues).
    pub tracks: Vec<Entry>,
    /// Playlists as (name, track paths), every PLAYLIST node in file order, flattened.
    pub playlists: Vec<(String, Vec<PathBuf>)>,
    /// HV-058: streaming entries (Beatport / Beatsource: `LOCATION WEBADDRESS=` or
    /// `INFO BEATPORT_ID=`). They have no local file, so they never become collection entries,
    /// are not counted as missing and are never exported.
    pub streaming: Vec<StreamTrack>,
    /// HV-058: the playlist tree under `$ROOT`, with its folders and Smartlists.
    pub tree: Vec<NmlNode>,
}

/// A streaming track of an NML, shown as "streaming, no local file".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamTrack {
    pub title: String,
    pub artist: String,
    /// LOCATION's WEBADDRESS (empty when only BEATPORT_ID marked it).
    pub web: String,
    pub beatport_id: String,
}

/// What an NML playlist entry points at.
#[derive(Clone, Debug, PartialEq)]
pub enum NmlItem {
    File(PathBuf),
    /// A streaming track, by the key the playlist holds.
    Streaming(String),
}

/// A node of the NML playlist tree (NODE TYPE FOLDER, PLAYLIST or SMARTLIST).
#[derive(Clone, Debug, PartialEq)]
pub enum NmlNode {
    Folder(String, Vec<NmlNode>),
    Playlist(String, Vec<NmlItem>),
    /// A Smartlist: its name, its rules when the query could be read, and the query as written.
    Smart(String, Option<Smartlist>, String),
}

/// How a streaming track is described.
pub const STREAMING_NO_FILE: &str = "streaming, no local file";

/// A Traktor Smartlist query (`SEARCH_EXPRESSION QUERY=`) as Harvesta rules. Only the plain form
/// is read: `$FIELD OP value` clauses joined all by AND or all by OR, with `%` contains, `!%` does
/// not contain, `==` is, `!=` is not, `<` less and `>` greater. Anything else gives None, and the
/// list comes in empty with its query kept. The syntax comes from Traktor's string table only
/// (HV-058 trace); it is not checked against a Traktor-written file.
pub fn smart_from_query(q: &str) -> Option<Smartlist> {
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    let (parts, match_all): (Vec<&str>, bool) = if q.contains(" OR ") {
        if q.contains(" AND ") {
            return None;
        }
        (q.split(" OR ").collect(), false)
    } else {
        (q.split(" AND ").collect(), true)
    };
    let mut rules = Vec::new();
    for p in parts {
        let p = p.trim().trim_start_matches('(').trim_end_matches(')').trim();
        let rest = p.strip_prefix('$')?;
        let (name, rest) = rest.split_once(' ')?;
        let field = match name.to_ascii_uppercase().as_str() {
            "ARTIST" => SField::Artist,
            "TITLE" => SField::Title,
            "GENRE" => SField::Genre,
            "LABEL" => SField::Label,
            "COMMENT" => SField::Comment,
            "COMMENT2" => SField::Comment2,
            "REMIXER" => SField::Remixer,
            "PRODUCER" => SField::Producer,
            "MIX" => SField::Mix,
            "RELEASE" | "ALBUM" => SField::Release,
            "BPM" => SField::Bpm,
            "PLAYCOUNT" => SField::PlayCount,
            "KEY" | "KEY_TEXT" => SField::KeyText,
            _ => return None,
        };
        let rest = rest.trim();
        let (op, val) = ["!%", "==", "!=", "%", "<", ">"].iter().find_map(|o| rest.strip_prefix(*o).map(|v| (*o, v.trim())))?;
        let op = match op {
            "%" => SOp::Contains,
            "!%" => SOp::NotContains,
            "==" => SOp::Is,
            "!=" => SOp::IsNot,
            "<" => SOp::Less,
            _ => SOp::Greater,
        };
        let numeric = matches!(field, SField::Bpm | SField::PlayCount);
        let compare = matches!(op, SOp::Less | SOp::Greater);
        if compare && !numeric || numeric && matches!(op, SOp::Contains | SOp::NotContains) {
            return None;
        }
        let value = val.trim_matches('"').to_string();
        if value.is_empty() || (numeric && value.parse::<f64>().is_err()) {
            return None;
        }
        rules.push(Rule { field, op, value });
    }
    Some(Smartlist { match_all, rules })
}

/// The open NODEs while the playlist tree is read: type, name, children, items, query.
type OpenNode = (String, String, Vec<NmlNode>, Vec<NmlItem>, String);

/// Close the innermost open NODE: it joins its parent's children, or the top of the tree. The
/// `$ROOT` folder itself is not kept: its children are the top level.
fn close_node(stack: &mut Vec<OpenNode>, tree: &mut Vec<NmlNode>) {
    let Some((typ, name, kids, items, query)) = stack.pop() else {
        return;
    };
    let node = match typ.as_str() {
        "FOLDER" if name == "$ROOT" && stack.is_empty() => {
            tree.extend(kids);
            return;
        }
        "FOLDER" => NmlNode::Folder(name, kids),
        "PLAYLIST" => NmlNode::Playlist(name, items),
        "SMARTLIST" => NmlNode::Smart(name, smart_from_query(&query), query),
        // SEARCH RESULTS and anything else are not file content
        _ => return,
    };
    match stack.last_mut() {
        Some(parent) => parent.2.push(node),
        None => tree.push(node),
    }
}

/// An NML date ("2026/10/19", year/month/day without padding) as "2026-10-19".
fn nml_date(s: &str) -> String {
    let p: Vec<&str> = s.trim().split('/').collect();
    match p.as_slice() {
        [y, m, d] => match (m.parse::<u32>(), d.parse::<u32>()) {
            (Ok(m), Ok(d)) => format!("{y}-{m:02}-{d:02}"),
            _ => s.trim().to_string(),
        },
        _ => s.trim().to_string(),
    }
}

/// Traktor's RANKING is 0..255 in steps of 51 (one star each); RATING, when present, is 0..5.
fn nml_stars(info: &str) -> u8 {
    if let Some(r) = attr(info, "RANKING").and_then(|v| v.parse::<u32>().ok()) {
        return ((r + 25) / 51).min(5) as u8;
    }
    attr(info, "RATING").and_then(|v| v.parse::<u32>().ok()).map(|r| (if r > 5 { (r / 20).min(5) } else { r }) as u8).unwrap_or(0)
}

/// A `<CUE_V2>`: START and LEN are milliseconds, HOTCUE -1 or the button 0..7.
fn nml_cue(tag: &str) -> Option<crate::grid::CuePoint> {
    let kind = crate::grid::CueType::from_index(attr(tag, "TYPE")?.trim().parse().ok()?)?;
    let ms = |n: &str| attr(tag, n).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0);
    let hot: i64 = attr(tag, "HOTCUE").and_then(|v| v.trim().parse().ok()).unwrap_or(-1);
    Some(crate::grid::CuePoint {
        kind,
        pos: ms("START") / 1000.0,
        len: ms("LEN") / 1000.0,
        name: attr(tag, "NAME").unwrap_or_default(),
        hotcue: (0..8).contains(&hot).then_some(hot as usize),
    })
}

/// An `<ENTRY>` while its child elements are being read.
#[derive(Default)]
struct NmlPending {
    e: Entry,
    located: bool,
    /// HV-058: a streaming entry's web address and Beatport ID.
    web: Option<String>,
    beatport_id: Option<String>,
    bpm: Option<f64>,
    perceived_db: Option<f32>,
    analyzed_db: Option<f32>,
    musical_key: Option<u8>,
}

fn finish_nml(p: NmlPending) -> Option<Entry> {
    if !p.located {
        return None;
    }
    let mut e = p.e;
    if e.title.is_empty() {
        e.title = library::names_from_file(e.path.as_deref()?).1;
    }
    // Traktor's MUSICAL_KEY (0..23: C, Db ... B, Cm, C#m ... Bm) is Harvesta's key index
    e.key = p.musical_key.or_else(|| crate::track::parse_key(&e.key_text));
    // the gain Traktor applies on load (Gain column); the analysed value if there is none
    // HV-051: Traktor writes -1e8 (or another huge or non-finite value) for "not analysed"
    e.gain_db = p.perceived_db.or(p.analyzed_db).filter(|g| valid_gain_db(*g));
    // the grid markers carry the track's BPM; the first one is the Grid Marker
    e.cues.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let grid: Vec<f64> = e.cues.iter().filter(|c| c.kind == crate::grid::CueType::Grid).map(|c| c.pos).collect();
    e.bpm = p.bpm;
    if let Some(&g) = grid.first() {
        e.grid_secs = Some(g);
        if let Some(b) = p.bpm {
            let mut seen: Vec<f64> = Vec::new();
            for g in grid {
                if !seen.iter().any(|s| (s - g).abs() < 1e-6) {
                    seen.push(g);
                    e.grid_markers.push((g, b));
                }
            }
        }
    }
    e.analyzed = e.bpm.is_some() && !e.grid_markers.is_empty();
    // HV-177: an imported grid is the user's only when it is locked or has more than one marker
    e.grid_user = e.bpm_locked || e.grid_markers.len() > 1;
    e.missing = e.path.as_ref().map(|p| !p.exists()).unwrap_or(true);
    Some(e)
}

/// Read a Traktor collection (collection.nml): tracks with tags, BPM, key, gain, beatgrid, cue
/// points, hotcues and loops, plus the playlists. A track whose file is not at its location
/// stays in the list with everything it has, marked `missing`, so it can be relocated later.
pub fn parse_nml_collection(text: &str) -> NmlImport {
    let mut out = NmlImport::default();
    let mut cur: Option<(String, Vec<PathBuf>)> = None;
    let mut pend: Option<NmlPending> = None;
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut streaming: Vec<StreamTrack> = Vec::new();
    let mut stack: Vec<OpenNode> = Vec::new();
    let mut flush = |pend: &mut Option<NmlPending>, tracks: &mut Vec<Entry>, streaming: &mut Vec<StreamTrack>| {
        if pend.as_ref().is_some_and(|p| p.web.is_some() || p.beatport_id.is_some()) {
            // HV-058: a streaming entry, kept apart (no local file)
            let p = pend.take().unwrap();
            streaming.push(StreamTrack { title: p.e.title, artist: p.e.artist, web: p.web.unwrap_or_default(), beatport_id: p.beatport_id.unwrap_or_default() });
            return;
        }
        if let Some(e) = pend.take().and_then(finish_nml) {
            if let Some(p) = e.path.clone() {
                if seen.insert(p) {
                    tracks.push(e);
                }
            }
        }
    };
    for raw in text.split('<').skip(1) {
        let tag = format!(" {}", raw.split('>').next().unwrap_or(""));
        if raw.starts_with("ENTRY ") {
            flush(&mut pend, &mut out.tracks, &mut streaming);
            let mut p = NmlPending::default();
            p.e = Entry {
                title: attr(&tag, "TITLE").unwrap_or_default(),
                artist: attr(&tag, "ARTIST").unwrap_or_default(),
                bpm_locked: attr(&tag, "LOCK").as_deref() == Some("1"),
                in_collection: true,
                ..Default::default()
            };
            pend = Some(p);
        } else if raw.starts_with("/ENTRY") || raw.starts_with("/COLLECTION") {
            flush(&mut pend, &mut out.tracks, &mut streaming);
        } else if let Some(p) = pend.as_mut() {
            let num = |n: &str| attr(&tag, n).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
            if raw.starts_with("LOCATION ") && attr(&tag, "WEBADDRESS").is_some_and(|w| !w.trim().is_empty()) {
                // HV-058: LOCATION's web form, a streaming track
                p.web = attr(&tag, "WEBADDRESS");
            } else if raw.starts_with("LOCATION ") {
                // VOLUME + DIR + FILE, "/:" is the folder separator
                let path = format!(
                    "{}{}{}",
                    attr(&tag, "VOLUME").unwrap_or_default(),
                    attr(&tag, "DIR").unwrap_or_default(),
                    attr(&tag, "FILE").unwrap_or_default()
                );
                p.e.path = Some(nml_path(&path));
                p.located = true;
            } else if raw.starts_with("ALBUM ") {
                p.e.album = attr(&tag, "TITLE").unwrap_or_default();
            } else if raw.starts_with("INFO ") {
                let text = |n: &str| attr(&tag, n).unwrap_or_default();
                if let Some(id) = attr(&tag, "BEATPORT_ID").filter(|v| !v.trim().is_empty()) {
                    // HV-058: a Beatport / Beatsource track
                    p.beatport_id = Some(id);
                }
                let e = &mut p.e;
                e.genre = text("GENRE");
                e.label = text("LABEL");
                e.comment = text("COMMENT");
                e.remixer = text("REMIXER");
                e.producer = text("PRODUCER");
                e.lyrics = text("KEY_LYRICS");
                e.key_text = text("KEY");
                e.rating = nml_stars(&tag);
                e.play_count = num("PLAYCOUNT").unwrap_or(0.0) as u32;
                e.last_played = nml_date(&text("LAST_PLAYED"));
                e.import_date = nml_date(&text("IMPORT_DATE"));
                e.release_date = nml_date(&text("RELEASE_DATE"));
                e.seconds = num("PLAYTIME_FLOAT").or_else(|| num("PLAYTIME")).filter(|s| *s > 0.0);
                // bits per second
                e.bitrate = num("BITRATE").map(|b| if b >= 1000.0 { (b / 1000.0).round() as u32 } else { b as u32 }).unwrap_or(0);
            } else if raw.starts_with("TEMPO ") {
                p.bpm = num("BPM").filter(|b| *b > 0.0);
            } else if raw.starts_with("LOUDNESS ") {
                p.perceived_db = num("PERCEIVED_DB").map(|v| v as f32);
                p.analyzed_db = num("ANALYZED_DB").map(|v| v as f32);
            } else if raw.starts_with("MUSICAL_KEY ") {
                p.musical_key = num("VALUE").filter(|v| (0.0..24.0).contains(v)).map(|v| v as u8);
            } else if raw.starts_with("CUE_V2 ") {
                if let Some(c) = nml_cue(&tag) {
                    p.e.cues.push(c);
                }
            }
        } else if raw.starts_with("NODE ") {
            let typ = attr(&tag, "TYPE").unwrap_or_default();
            let name = attr(&tag, "NAME").unwrap_or_else(|| "Imported".into());
            if typ == "PLAYLIST" {
                if let Some(c) = cur.take() {
                    out.playlists.push(c);
                }
                cur = Some((name.clone(), Vec::new()));
            }
            stack.push((typ, name, Vec::new(), Vec::new(), String::new()));
            if tag.trim_end().ends_with('/') {
                close_node(&mut stack, &mut out.tree);
            }
        } else if raw.starts_with("/NODE") {
            close_node(&mut stack, &mut out.tree);
        } else if raw.starts_with("SEARCH_EXPRESSION ") {
            if let Some(top) = stack.last_mut() {
                top.4 = attr(&tag, "QUERY").unwrap_or_default();
            }
        } else if raw.starts_with("PRIMARYKEY ") {
            if let Some(k) = attr(&tag, "KEY") {
                // a streaming track's key is its web address, not a volume path
                if k.contains("://") || streaming.iter().any(|t| !t.web.is_empty() && t.web == k) {
                    if let Some(top) = stack.last_mut() {
                        top.3.push(NmlItem::Streaming(k));
                    }
                } else {
                    let p = nml_path(&k);
                    if let Some(c) = cur.as_mut() {
                        c.1.push(p.clone());
                    }
                    if let Some(top) = stack.last_mut() {
                        top.3.push(NmlItem::File(p));
                    }
                }
            }
        }
    }
    flush(&mut pend, &mut out.tracks, &mut streaming);
    if let Some(c) = cur.take() {
        out.playlists.push(c);
    }
    while !stack.is_empty() {
        close_node(&mut stack, &mut out.tree);
    }
    out.streaming = streaming;
    out
}

/// A Remix Set (.trak): the sample files it points at, in order, each once. Read only: the
/// file is searched for `<LOCATION VOLUME= DIR= FILE=>` references the way an NML is, and
/// the loop and slot layout is not imported (HV-058).
pub fn parse_trak(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for raw in text.split('<').skip(1) {
        if !raw.starts_with("LOCATION ") {
            continue;
        }
        let tag = format!(" {}", raw.split('>').next().unwrap_or(""));
        let file = attr(&tag, "FILE").unwrap_or_default();
        if file.is_empty() {
            continue;
        }
        let p = nml_path(&format!("{}{}{}", attr(&tag, "VOLUME").unwrap_or_default(), attr(&tag, "DIR").unwrap_or_default(), file));
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Playlists in an NML file: (name, track paths), plus title and artist of its entries.
pub fn parse_nml(text: &str) -> (Vec<(String, Vec<PathBuf>)>, HashMap<PathBuf, (String, String)>) {
    let imp = parse_nml_collection(text);
    let meta = imp.tracks.iter().filter_map(|e| Some((e.path.clone()?, (e.title.clone(), e.artist.clone())))).collect();
    (imp.playlists, meta)
}

/// Put an imported NML entry onto the collection entry for the same file. Tags fill empty
/// fields; BPM, key, gain, beatgrid and cues are taken from Traktor unless the entry already
/// has its own beatgrid, cues or a BPM Lock.
pub fn merge_nml_entry(dst: &mut Entry, src: &Entry) {
    let fill = |d: &mut String, s: &String| {
        if d.trim().is_empty() && !s.is_empty() {
            *d = s.clone();
        }
    };
    if !src.title.is_empty() {
        dst.title = src.title.clone();
    }
    if !src.artist.is_empty() {
        dst.artist = src.artist.clone();
    }
    fill(&mut dst.album, &src.album);
    fill(&mut dst.label, &src.label);
    fill(&mut dst.genre, &src.genre);
    fill(&mut dst.comment, &src.comment);
    fill(&mut dst.remixer, &src.remixer);
    fill(&mut dst.producer, &src.producer);
    fill(&mut dst.lyrics, &src.lyrics);
    fill(&mut dst.key_text, &src.key_text);
    fill(&mut dst.release_date, &src.release_date);
    fill(&mut dst.import_date, &src.import_date);
    fill(&mut dst.last_played, &src.last_played);
    if dst.rating == 0 {
        dst.rating = src.rating;
    }
    dst.play_count = dst.play_count.max(src.play_count);
    if dst.bitrate == 0 {
        dst.bitrate = src.bitrate;
    }
    if src.seconds.is_some() {
        dst.seconds = src.seconds;
    }
    dst.missing = src.missing;
    dst.in_collection = true;
    if dst.bpm_locked || dst.grid_user || !dst.cues.is_empty() || !dst.grid_markers.is_empty() {
        // its own grid and cues stay (a second import never doubles them); what it lacks is filled
        if dst.key.is_none() {
            dst.key = src.key;
        }
        if dst.gain_db.is_none() {
            dst.gain_db = src.gain_db;
        }
        if dst.bpm.is_none() && dst.grid_markers.is_empty() {
            dst.bpm = src.bpm;
        }
        return;
    }
    dst.bpm = src.bpm;
    dst.key = src.key;
    dst.gain_db = src.gain_db;
    dst.grid_secs = src.grid_secs;
    dst.grid_markers = src.grid_markers.clone();
    dst.cues = src.cues.clone();
    dst.analyzed = src.analyzed;
    dst.bpm_locked = src.bpm_locked;
    dst.grid_user = src.grid_user;
}

/// Save as Webpage: an HTML table with the chosen columns.
pub fn html_text(title: &str, list: &[&Entry], cols: &[Col]) -> String {
    let mut o = format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{t}</title>\n<style>body{{font-family:sans-serif;background:#1e1e1e;color:#ddd}}table{{border-collapse:collapse}}td,th{{padding:3px 10px;border-bottom:1px solid #333;text-align:left}}th{{color:#aaa}}</style></head>\n<body><h2>{t}</h2>\n<table>\n<tr>",
        t = xml_esc(title)
    );
    for c in cols {
        o.push_str(&format!("<th>{}</th>", xml_esc(c.name())));
    }
    o.push_str("</tr>\n");
    for (k, e) in list.iter().enumerate() {
        o.push_str("<tr>");
        for c in cols {
            let v = if *c == Col::Index { (k + 1).to_string() } else { library::cell_text(e, *c) };
            o.push_str(&format!("<td>{}</td>", xml_esc(&v)));
        }
        o.push_str("</tr>\n");
    }
    o.push_str(&format!("</table>\n<p>Made with DECKS v{}</p></body></html>\n", crate::version()));
    o
}

/// File Management > File structure mode (manual lines 7527-7533).
pub const FILE_STRUCTURES: [&str; 4] = ["None", "Flat", "Artist", "Label"];

fn clean_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { "Unknown".into() } else { t }
}

/// Where an exported file goes inside the export folder.
pub fn export_rel_path(e: &Entry, number: usize, mode: usize) -> PathBuf {
    let file = e.file_name();
    let ext = e.path.as_ref().and_then(|p| p.extension()).map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "wav".into());
    match mode {
        1 => PathBuf::from(clean_name(&format!("{number:02} {} - {}.{ext}", e.artist, e.title))),
        2 => PathBuf::from(clean_name(&e.artist)).join(clean_name(&file)),
        3 => PathBuf::from(clean_name(&e.label)).join(clean_name(&file)),
        _ => PathBuf::from(clean_name(&file)),
    }
}

/// Export Playlist / Export the Collection: a folder `<dest>/<name>` with the list file and, if
/// asked, copies of the tracks. Refuses a destination inside a music folder (HV-050) before
/// anything is created; copies never overwrite. Returns the status line.
pub fn run_export(name: &str, list: &[Entry], dest: &Path, fmt: usize, copy: bool, mode: usize, folders: &[PathBuf], progress: &mut dyn FnMut(String)) -> String {
    if let Err(m) = library::check_outside(dest, folders) {
        return m;
    }
    let folder = dest.join(name);
    if let Err(e) = std::fs::create_dir_all(&folder) {
        return format!("Could not create {}: {e}", folder.to_string_lossy());
    }
    let mut paths = Vec::new();
    let mut errs = 0;
    for (k, e) in list.iter().enumerate() {
        let src = e.path.clone().unwrap_or_default();
        if copy {
            let dst = folder.join(export_rel_path(e, k + 1, mode));
            if let Some(d) = dst.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if !dst.exists() && std::fs::copy(&src, &dst).is_err() {
                errs += 1;
            }
            paths.push(dst);
            if k % 10 == 0 {
                progress(format!("Exporting… {} of {}", k + 1, list.len()));
            }
        } else {
            paths.push(src);
        }
    }
    let refs: Vec<&Entry> = list.iter().collect();
    let (text, ext) = match fmt {
        1 => (nml_text(name, &refs, Some(&paths)), "nml"),
        2 => (rekordbox_xml(name, &refs, Some(&paths)), "xml"),
        _ => (m3u_text(&refs, Some(&folder), Some(&paths)), "m3u"),
    };
    let file = folder.join(format!("{name}.{ext}"));
    match std::fs::write(&file, text) {
        Ok(()) => format!("Exported {} tracks to {}{}", list.len(), file.to_string_lossy(), if errs > 0 { format!(" ({errs} files could not be copied)") } else { String::new() }),
        Err(e) => format!("Could not write the playlist file: {e}"),
    }
}

/// Save as Webpage: `<dest>/<name>.html`; refused inside a music folder.
pub fn save_webpage(dest: &Path, name: &str, title: &str, list: &[&Entry], cols: &[Col], folders: &[PathBuf]) -> String {
    if let Err(m) = library::check_outside(dest, folders) {
        return m;
    }
    let file = dest.join(format!("{name}.html"));
    match std::fs::write(&file, html_text(title, list, cols)) {
        Ok(()) => format!("Saved {} tracks as {}", list.len(), file.to_string_lossy()),
        Err(e) => format!("Could not save the webpage: {e}"),
    }
}

// ---------------------------------------------------------------- the user's Traktor set-up (HV-061)

/// What a Traktor settings folder (`Documents\Native Instruments\Traktor 3.11.1`) offers to
/// bring in. Everything here is read-only: Traktor's files are never opened for writing.
#[derive(Clone, Debug, PartialEq)]
pub struct TraktorSetup {
    pub folder: PathBuf,
    pub collection: Option<PathBuf>,
    pub tsi: Option<PathBuf>,
    pub tracks: usize,
    pub playlists: usize,
    /// The .tsi holds Kontrol X1 settings or mappings.
    pub x1: bool,
}

impl TraktorSetup {
    /// The lines of the offer: what would come in.
    pub fn lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.collection.is_some() {
            v.push(format!("{} tracks with their cue points, loops, beat grids, keys and gain, and {} playlists", self.tracks, self.playlists));
        }
        if self.x1 {
            v.push("the controller settings and mappings".to_string());
        }
        v
    }
}

/// Version numbers of a folder name like "Traktor 3.11.1", for ordering.
fn traktor_version(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect()
}

/// Look in `ni` (Documents\Native Instruments) for the newest `Traktor x.y.z` folder that has a
/// collection or a settings file; None when there is nothing to bring in.
pub fn find_traktor_setup(ni: &Path) -> Option<TraktorSetup> {
    let mut dirs: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(ni)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.to_ascii_lowercase().starts_with("traktor").then(|| (traktor_version(&n), e.path()))
        })
        .collect();
    dirs.sort();
    for (_, folder) in dirs.into_iter().rev() {
        let collection = Some(folder.join("collection.nml")).filter(|p| p.is_file());
        let tsi = Some(folder.join("Traktor Settings.tsi")).filter(|p| p.is_file());
        if collection.is_none() && tsi.is_none() {
            continue;
        }
        let (mut tracks, mut playlists) = (0, 0);
        if let Some(text) = collection.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            // a collection entry is `<ENTRY ` with attributes; playlist entries are `<ENTRY>`
            tracks = text.matches("<ENTRY ").count();
            playlists = text.matches("<NODE TYPE=\"PLAYLIST\"").count();
        }
        let x1 = tsi
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| {
                let i = crate::x1::import_tsi(&t);
                !i.maps.is_empty() || i.shift_mode.is_some()
            })
            .unwrap_or(false);
        return Some(TraktorSetup { folder, collection, tsi, tracks, playlists, x1 });
    }
    None
}

// ---------------------------------------------------------------- iTunes Library XML

#[derive(Clone, Debug, Default)]
pub struct ITunesLib {
    pub tracks: Vec<ITunesTrack>,
    pub playlists: Vec<(String, Vec<usize>)>,
}
#[derive(Clone, Debug, Default)]
pub struct ITunesTrack {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub bpm: Option<f64>,
    pub seconds: Option<f64>,
    /// 0..5 stars (iTunes keeps 0..100, 20 per star)
    pub rating: u8,
    pub play_count: u32,
    pub comment: String,
    /// iTunes' Grouping; Harvesta keeps it in Comment 2
    pub grouping: String,
    /// "2026-10-19"
    pub last_played: String,
    pub date_added: String,
    pub track_no: u32,
    pub release_date: String,
}

/// "2026-10-19T03:04:05Z" as "2026-10-19".
fn itunes_date(s: &str) -> String {
    s.trim().get(..10).filter(|d| d.as_bytes().get(4) == Some(&b'-') && d.as_bytes().get(7) == Some(&b'-')).unwrap_or("").to_string()
}

/// Put an iTunes track's metadata on the entry for the same file. Nothing the entry already
/// holds is overwritten (a rating or comment set here wins); only music-file-free fields change.
pub fn apply_itunes(e: &mut Entry, t: &ITunesTrack) {
    let fill = |d: &mut String, s: &String| {
        if d.trim().is_empty() && !s.is_empty() {
            *d = s.clone();
        }
    };
    fill(&mut e.title, &t.title);
    fill(&mut e.artist, &t.artist);
    fill(&mut e.album, &t.album);
    fill(&mut e.genre, &t.genre);
    fill(&mut e.comment, &t.comment);
    fill(&mut e.comment2, &t.grouping);
    fill(&mut e.last_played, &t.last_played);
    fill(&mut e.import_date, &t.date_added);
    fill(&mut e.release_date, &t.release_date);
    if e.rating == 0 {
        e.rating = t.rating;
    }
    e.play_count = e.play_count.max(t.play_count);
    if e.track_no == 0 {
        e.track_no = t.track_no;
    }
    e.bpm = e.bpm.or(t.bpm);
    e.seconds = e.seconds.or(t.seconds);
}

#[derive(Debug)]
enum PVal {
    Str(String),
    Int(i64),
    Dict(Vec<(String, PVal)>),
    Arr(Vec<PVal>),
    Other,
}

fn plist_val(t: &[(String, String)], i: &mut usize) -> Option<PVal> {
    while *i < t.len() {
        let tag = t[*i].0.trim().to_string();
        let text = t[*i].1.clone();
        *i += 1;
        match tag.as_str() {
            "dict" => {
                let mut v = Vec::new();
                loop {
                    if *i >= t.len() {
                        return Some(PVal::Dict(v));
                    }
                    let tg = t[*i].0.trim();
                    if tg == "/dict" {
                        *i += 1;
                        return Some(PVal::Dict(v));
                    }
                    if tg == "key" {
                        let k = xml_unesc(&t[*i].1);
                        *i += 2; // <key>, </key>
                        let x = plist_val(t, i)?;
                        v.push((k, x));
                    } else {
                        *i += 1;
                    }
                }
            }
            "array" => {
                let mut v = Vec::new();
                loop {
                    if *i >= t.len() {
                        return Some(PVal::Arr(v));
                    }
                    if t[*i].0.trim() == "/array" {
                        *i += 1;
                        return Some(PVal::Arr(v));
                    }
                    v.push(plist_val(t, i)?);
                }
            }
            "dict/" => return Some(PVal::Dict(Vec::new())),
            "array/" => return Some(PVal::Arr(Vec::new())),
            "string" => {
                *i += 1;
                return Some(PVal::Str(xml_unesc(&text)));
            }
            "integer" | "real" => {
                *i += 1;
                return Some(PVal::Int(text.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0)));
            }
            "date" => {
                *i += 1;
                return Some(PVal::Str(text));
            }
            "data" => {
                *i += 1;
                return Some(PVal::Other);
            }
            "true/" | "false/" => return Some(PVal::Other),
            _ => {}
        }
    }
    None
}

fn plist_parse(s: &str) -> Option<PVal> {
    let toks: Vec<(String, String)> = s
        .split('<')
        .skip(1)
        .map(|part| {
            let (tag, text) = part.split_once('>').unwrap_or((part, ""));
            (tag.to_string(), text.to_string())
        })
        .collect();
    let mut i = toks.iter().position(|t| t.0.trim() == "dict")?;
    plist_val(&toks, &mut i)
}

fn dget<'a>(d: &'a [(String, PVal)], k: &str) -> Option<&'a PVal> {
    d.iter().find(|(x, _)| x == k).map(|(_, v)| v)
}
fn dstr(d: &[(String, PVal)], k: &str) -> String {
    match dget(d, k) {
        Some(PVal::Str(s)) => s.clone(),
        _ => String::new(),
    }
}
fn dint(d: &[(String, PVal)], k: &str) -> Option<i64> {
    match dget(d, k) {
        Some(PVal::Int(n)) => Some(*n),
        _ => None,
    }
}

pub fn parse_itunes(text: &str) -> Option<ITunesLib> {
    let PVal::Dict(top) = plist_parse(text)? else { return None };
    let mut lib = ITunesLib::default();
    let mut by_id: HashMap<i64, usize> = HashMap::new();
    if let Some(PVal::Dict(tracks)) = dget(&top, "Tracks") {
        for (_, t) in tracks {
            let PVal::Dict(t) = t else { continue };
            let loc = dstr(t, "Location");
            let Some(rest) = loc.strip_prefix("file://") else { continue };
            let p = url_decode(rest.trim_start_matches("localhost"));
            let p = if p.len() > 3 && p.as_bytes()[2] == b':' { p[1..].replace('/', "\\") } else { p };
            by_id.insert(dint(t, "Track ID").unwrap_or(-1), lib.tracks.len());
            lib.tracks.push(ITunesTrack {
                path: PathBuf::from(p),
                title: dstr(t, "Name"),
                artist: dstr(t, "Artist"),
                album: dstr(t, "Album"),
                genre: dstr(t, "Genre"),
                bpm: dint(t, "BPM").map(|b| b as f64),
                seconds: dint(t, "Total Time").map(|ms| ms as f64 / 1000.0),
                rating: dint(t, "Rating").map(|r| ((r + 10) / 20).clamp(0, 5) as u8).unwrap_or(0),
                play_count: dint(t, "Play Count").unwrap_or(0).max(0) as u32,
                comment: dstr(t, "Comments"),
                grouping: dstr(t, "Grouping"),
                last_played: itunes_date(&dstr(t, "Play Date UTC")),
                date_added: itunes_date(&dstr(t, "Date Added")),
                track_no: dint(t, "Track Number").unwrap_or(0).max(0) as u32,
                release_date: dint(t, "Year").filter(|y| *y > 0).map(|y| format!("{y}-01-01")).unwrap_or_default(),
            });
        }
    }
    if let Some(PVal::Arr(pls)) = dget(&top, "Playlists") {
        for p in pls {
            let PVal::Dict(p) = p else { continue };
            if dget(p, "Master").is_some() || dget(p, "Distinguished Kind").is_some() {
                continue;
            }
            let mut items = Vec::new();
            if let Some(PVal::Arr(its)) = dget(p, "Playlist Items") {
                for it in its {
                    if let PVal::Dict(it) = it {
                        if let Some(&k) = dint(it, "Track ID").and_then(|id| by_id.get(&id)) {
                            items.push(k);
                        }
                    }
                }
            }
            lib.playlists.push((dstr(p, "Name"), items));
        }
    }
    Some(lib)
}

/// The iTunes Library XML: the chosen file, or the usual places in the Music folder.
pub fn itunes_xml_path(custom: Option<&Path>) -> Option<PathBuf> {
    if let Some(c) = custom {
        return c.is_file().then(|| c.to_path_buf());
    }
    let music = library::default_music_folder()?;
    ["iTunes/iTunes Music Library.xml", "iTunes/iTunes Library.xml", "Music/Library.xml"].iter().map(|r| music.join(r)).find(|p| p.is_file())
}

// ---------------------------------------------------------------- consistency check

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub total: usize,
    pub missing: Vec<usize>,
    pub not_analyzed: usize,
    pub missing_stripe: usize,
    pub to_analyze: Vec<usize>,
}

/// Check Consistency (manual lines 4290-4345). `entries[i].missing` must be up to date.
pub fn consistency(entries: &[Entry]) -> Report {
    let mut r = Report::default();
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| e.in_collection) {
        r.total += 1;
        if e.missing {
            r.missing.push(i);
            continue;
        }
        if e.source != Source::File {
            continue;
        }
        let no_stripe = e.analyzed && !e.has_stripe;
        if !e.analyzed {
            r.not_analyzed += 1;
        }
        if no_stripe {
            r.missing_stripe += 1;
        }
        if !e.analyzed || no_stripe {
            r.to_analyze.push(i);
        }
    }
    r
}

/// HV-085: what a search for moved music found.
#[derive(Default, Debug, PartialEq)]
pub struct Relinked {
    /// Entry and the file it now points to.
    pub found: Vec<(usize, PathBuf)>,
    /// A file of the same name but another length (another version of the song): left alone.
    pub differs: Vec<usize>,
    /// Several files of the same name fit: left for Relocate by hand.
    pub ambiguous: Vec<usize>,
}

/// Seconds of difference a moved file's length may have from the collection's (the header
/// estimate of a VBR MP3 is not exact).
const RELINK_SECONDS: f64 = 1.5;

/// HV-085, music on a new drive or path: below `folder`, each missing entry's file by its name,
/// checked by its length (`seconds_of`, from the file's header) when the collection knows it.
/// Only reads: no file is moved, renamed, written or deleted.
pub fn relink(entries: &[Entry], idxs: &[usize], folder: &Path, seconds_of: &dyn Fn(&Path) -> Option<f64>) -> Relinked {
    let mut files = Vec::new();
    library::walk(folder, &mut files, 0);
    let mut by_name: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for f in files {
        if let Some(n) = f.file_name() {
            by_name.entry(n.to_string_lossy().to_lowercase()).or_default().push(f);
        }
    }
    let mut out = Relinked::default();
    for &i in idxs {
        let Some(cands) = by_name.get(&entries[i].file_name().to_lowercase()) else { continue };
        let fits: Vec<&PathBuf> = match entries[i].seconds {
            Some(want) if want > 0.0 => {
                let known: Vec<(&PathBuf, Option<f64>)> = cands.iter().map(|p| (p, seconds_of(p))).collect();
                let same: Vec<&PathBuf> = known.iter().filter(|(_, s)| s.is_some_and(|s| (s - want).abs() <= RELINK_SECONDS)).map(|(p, _)| *p).collect();
                if !same.is_empty() {
                    same
                } else if known.iter().all(|(_, s)| s.is_some()) {
                    out.differs.push(i);
                    continue;
                } else {
                    // a header that does not say: the name decides
                    known.iter().filter(|(_, s)| s.is_none()).map(|(p, _)| *p).collect()
                }
            }
            _ => cands.iter().collect(),
        };
        match fits.as_slice() {
            [one] => out.found.push((i, (*one).clone())),
            [] => {}
            _ => out.ambiguous.push(i),
        }
    }
    // one file for two entries (two tracks of the same name and no length): neither is guessed
    let mut twice: Vec<PathBuf> = Vec::new();
    for (k, (_, p)) in out.found.iter().enumerate() {
        if out.found[..k].iter().any(|(_, q)| q == p) && !twice.contains(p) {
            twice.push(p.clone());
        }
    }
    let (keep, dup): (Vec<_>, Vec<_>) = out.found.drain(..).partition(|(_, p)| !twice.contains(p));
    out.found = keep;
    out.ambiguous.extend(dup.into_iter().map(|(i, _)| i));
    out.ambiguous.sort_unstable();
    out
}

/// Relocate: find missing files by file name below a folder. Returns (entry, new path).
pub fn relocate(entries: &[Entry], idxs: &[usize], folder: &Path) -> Vec<(usize, PathBuf)> {
    let mut files = Vec::new();
    library::walk(folder, &mut files, 0);
    let mut by_name: HashMap<String, PathBuf> = HashMap::new();
    for f in files {
        if let Some(n) = f.file_name() {
            by_name.entry(n.to_string_lossy().to_lowercase()).or_insert(f);
        }
    }
    idxs.iter().filter_map(|&i| by_name.get(&entries[i].file_name().to_lowercase()).map(|p| (i, p.clone()))).collect()
}

// ---------------------------------------------------------------- browser preferences

pub const FAV_SLOTS: usize = 12;

/// Preferences > Browser Details, File Management and Analyze Options (manual lines 7397-7602).
#[derive(Clone, Debug, PartialEq)]
pub struct BrowserPrefs {
    pub inline_edit: bool,
    pub font_size: f32,
    /// Browser font face (a name from `browser_logic::FONT_CHOICES`); empty = the default font.
    pub font_face: String,
    pub row_height: f32,
    pub show_preview: bool,
    pub show_cover: bool,
    pub show_favorites: bool,
    pub show_track_info: bool,
    pub show_status: bool,
    /// 0 do not color, 1 only matching (default), 2 also adjacent, 3 all keys
    pub key_highlight: u8,
    /// Reference deck for key highlighting: focused deck (true) or master deck.
    pub key_ref_focus: bool,
    pub import_at_startup: bool,
    pub read_time: bool,
    pub analyze_on_import: bool,
    pub analyze_on_load: bool,
    pub consistency_on_startup: bool,
    pub file_structure: usize,
    /// Key format 0 Musical, 1 Musical (all sharps), 2 Open Key, 3 Key Text (kept for exports; no music file is ever written, HV-050)
    pub key_tag_mode: u8,
    pub itunes_xml: Option<PathBuf>,
    pub music_folders: Vec<PathBuf>,
    /// 0 No Markers, 1 Only Grid Marker (default), 2 Grid Marker and Cue Point
    pub auto_markers: u8,
    pub columns: Vec<Col>,
    pub favorites: Vec<Option<String>>,
}

/// Traktor Pro 4's default list: status, #, lock, deck letter, cover art, title, artist, BPM,
/// key, rating, comment, label, genre.
pub const DEFAULT_COLS: [Col; 13] = [
    Col::Status,
    Col::Index,
    Col::Lock,
    Col::DeckLetter,
    Col::Cover,
    Col::Title,
    Col::Artist,
    Col::Bpm,
    Col::Key,
    Col::Rating,
    Col::Comment,
    Col::Label,
    Col::Genre,
];

/// The default list before the Traktor 4 layout (settings saved by older builds hold it).
const LEGACY_COLS: [Col; 13] = [
    Col::Index,
    Col::Status,
    Col::Cover,
    Col::Title,
    Col::Artist,
    Col::Release,
    Col::Genre,
    Col::Bpm,
    Col::Key,
    Col::Time,
    Col::Rating,
    Col::Color,
    Col::Comment,
];

/// Traktor 4's list rows are 40 px apart at the 3840 px capture (browser-empty.png) with text of 10 px cap
/// height; in Harvesta's font that is a size of 15 (HV-057). The row height follows the font size
/// (`row_for_font`), so a larger size gets a taller row and a smaller one more rows on screen.
pub const DEFAULT_ROW_HEIGHT: f32 = 40.0;
pub const DEFAULT_FONT_SIZE: f32 = 15.0;
/// The font sizes Preferences > Browser Details offers.
pub const FONT_SIZES: [f32; 9] = [9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 18.0];
/// The size the default row height belongs to before HV-057 (layout 3).
const LAYOUT3_FONT_SIZE: f32 = 16.0;

/// The row height that goes with a font size changed from `old` to `new`: it scales with the text.
pub fn row_for_font(row: f32, old: f32, new: f32) -> f32 {
    if old <= 0.0 {
        return row;
    }
    (row * new / old).round().clamp(14.0, 64.0)
}
const LEGACY_ROW_HEIGHT: f32 = 16.0;
const LEGACY_FONT_SIZE: f32 = 12.0;
/// Version of the list layout defaults written to browser.txt (`list_layout`); 0 = not present.
pub const LIST_LAYOUT: u32 = 4;
/// Version of the File Management defaults written to browser.txt (`file_defaults`); 0 = not
/// present: the file was saved when track-time was on and importing did not analyze, and keeps
/// those for any line it does not state.
pub const FILE_DEFAULTS: u32 = 1;

impl Default for BrowserPrefs {
    fn default() -> Self {
        let mut favorites = vec![None; FAV_SLOTS];
        for (i, s) in ["prep", "history", "collection", "all", "demos"].iter().enumerate() {
            favorites[i] = Some(s.to_string());
        }
        BrowserPrefs {
            inline_edit: true,
            font_size: DEFAULT_FONT_SIZE,
            font_face: String::new(),
            row_height: DEFAULT_ROW_HEIGHT,
            show_preview: false,
            show_cover: false,
            show_favorites: true,
            show_track_info: false,
            show_status: true,
            key_highlight: 1,
            key_ref_focus: false,
            import_at_startup: false,
            // File Management as in Traktor Pro 4.4.1: track-time off. HV-150: analysis on import is OFF for new settings
            // (a whole-library job: turning it on shows its cost first); tracks still analyse on load and on request
            read_time: false,
            analyze_on_import: false,
            analyze_on_load: true,
            consistency_on_startup: false,
            file_structure: 0,
            // Analyze Options > Written to File Tags: Open Key, as in Traktor Pro 4.4.1
            key_tag_mode: 2,
            itunes_xml: None,
            music_folders: Vec::new(),
            auto_markers: 1,
            columns: DEFAULT_COLS.to_vec(),
            favorites,
        }
    }
}

impl BrowserPrefs {
    pub fn text(&self) -> String {
        let b = |v: bool| if v { "1" } else { "0" };
        let mut o = String::new();
        let mut kv = |k: &str, v: String| o.push_str(&format!("{k}={}\n", escape(&v)));
        kv("inline_edit", b(self.inline_edit).into());
        kv("list_layout", LIST_LAYOUT.to_string());
        kv("file_defaults", FILE_DEFAULTS.to_string());
        kv("font_size", self.font_size.to_string());
        kv("font_face", self.font_face.clone());
        kv("row_height", self.row_height.to_string());
        kv("show_preview", b(self.show_preview).into());
        kv("show_cover", b(self.show_cover).into());
        kv("show_favorites", b(self.show_favorites).into());
        kv("show_track_info", b(self.show_track_info).into());
        kv("show_status", b(self.show_status).into());
        kv("key_highlight", self.key_highlight.to_string());
        kv("key_ref_focus", b(self.key_ref_focus).into());
        kv("import_at_startup", b(self.import_at_startup).into());
        kv("read_time", b(self.read_time).into());
        kv("analyze_on_import", b(self.analyze_on_import).into());
        kv("analyze_on_load", b(self.analyze_on_load).into());
        kv("consistency_on_startup", b(self.consistency_on_startup).into());
        kv("file_structure", self.file_structure.to_string());
        kv("key_tag_mode", self.key_tag_mode.to_string());
        kv("itunes_xml", self.itunes_xml.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
        for f in &self.music_folders {
            kv("music_folder", f.to_string_lossy().to_string());
        }
        kv("auto_markers", self.auto_markers.to_string());
        kv("columns", self.columns.iter().map(|c| c.key()).collect::<Vec<_>>().join(","));
        for (i, f) in self.favorites.iter().enumerate() {
            kv(&format!("fav{i}"), f.clone().unwrap_or_default());
        }
        let (lo, hi) = crate::track::bpm_custom();
        kv("bpm_min", lo.to_string());
        kv("bpm_max", hi.to_string());
        kv("key_mode", crate::track::key_mode().to_string());
        kv("key_export_mode", crate::track::key_export_mode().to_string());
        o
    }
    /// Read the preferences; also sets the custom BPM range and key display mode.
    pub fn parse(text: &str) -> BrowserPrefs {
        let mut p = BrowserPrefs::default();
        if !text.trim().is_empty() && !text.lines().any(|l| l.starts_with("file_defaults=")) {
            p.read_time = true;
            p.analyze_on_import = false;
            p.key_tag_mode = 0;
        }
        let mut folders = Vec::new();
        let (mut lo, mut hi) = crate::track::bpm_custom();
        let mut layout = 0u32;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = unescape(v);
            let on = v == "1";
            match k {
                "inline_edit" => p.inline_edit = on,
                "list_layout" => layout = v.parse().unwrap_or(0),
                "font_face" => p.font_face = v.clone(),
                "font_size" => p.font_size = v.parse().unwrap_or(DEFAULT_FONT_SIZE).clamp(8.0, 20.0),
                "row_height" => p.row_height = v.parse().unwrap_or(DEFAULT_ROW_HEIGHT).clamp(14.0, 64.0),
                "show_preview" => p.show_preview = on,
                "show_cover" => p.show_cover = on,
                "show_favorites" => p.show_favorites = on,
                "show_track_info" => p.show_track_info = on,
                "show_status" => p.show_status = on,
                "key_highlight" => p.key_highlight = v.parse().unwrap_or(1u8).min(3),
                "key_ref_focus" => p.key_ref_focus = on,
                "import_at_startup" => p.import_at_startup = on,
                "read_time" => p.read_time = on,
                "analyze_on_import" => p.analyze_on_import = on,
                "analyze_on_load" => p.analyze_on_load = on,
                "consistency_on_startup" => p.consistency_on_startup = on,
                "file_structure" => p.file_structure = v.parse().unwrap_or(0usize).min(3),
                "key_tag_mode" => p.key_tag_mode = v.parse().unwrap_or(0u8).min(3),
                "itunes_xml" if !v.is_empty() => p.itunes_xml = Some(PathBuf::from(v)),
                "music_folder" if !v.is_empty() => folders.push(PathBuf::from(v)),
                "auto_markers" => p.auto_markers = v.parse().unwrap_or(1u8).min(2),
                "columns" => {
                    let c: Vec<Col> = v.split(',').filter_map(Col::from_key).collect();
                    if !c.is_empty() {
                        p.columns = c;
                    }
                }
                "bpm_min" => lo = v.parse().unwrap_or(lo),
                "bpm_max" => hi = v.parse().unwrap_or(hi),
                "key_mode" => crate::track::set_key_mode(v.parse().unwrap_or(0)),
                "key_export_mode" => crate::track::set_key_export_mode(v.parse().unwrap_or(2)),
                _ => {
                    if let Some(i) = k.strip_prefix("fav").and_then(|i| i.parse::<usize>().ok()) {
                        if i < FAV_SLOTS {
                            p.favorites[i] = (!v.is_empty()).then_some(v);
                        }
                    }
                }
            }
        }
        p.music_folders = folders;
        crate::track::set_bpm_custom(lo, hi);
        p.migrate_list_layout(layout);
        p
    }
    /// Settings saved before the Traktor 4 list layout hold the old defaults (16 px rows, 12 pt
    /// text, the old column set, the cover pane). Values that still equal the old defaults move to
    /// the new ones; anything the user changed is kept. A custom column list keeps what it shows:
    /// the lock and deck letters used to be part of the Status column, so they follow it.
    fn migrate_list_layout(&mut self, saved: u32) {
        if saved >= LIST_LAYOUT {
            return;
        }
        if saved == 3 {
            // layout 3 wrote its default text size (16); the new default is Traktor's smaller one (HV-057)
            if (self.font_size - LAYOUT3_FONT_SIZE).abs() < 0.5 {
                self.font_size = DEFAULT_FONT_SIZE;
            }
            return;
        }
        // Traktor 4's Browser Details defaults: inline editing on, Preview Player and Track Info off
        // (layout 3). Settings written before only held the old defaults or the user's own choice.
        self.inline_edit = true;
        self.show_preview = false;
        self.show_track_info = false;
        if saved >= 2 {
            return;
        }
        if (self.row_height - LEGACY_ROW_HEIGHT).abs() < 0.5 {
            self.row_height = DEFAULT_ROW_HEIGHT;
        }
        if (self.font_size - LEGACY_FONT_SIZE).abs() < 0.5 {
            self.font_size = DEFAULT_FONT_SIZE;
        }
        if self.columns == LEGACY_COLS {
            self.columns = DEFAULT_COLS.to_vec();
        } else if let Some(at) = self.columns.iter().position(|c| *c == Col::Status) {
            for (k, c) in [Col::Lock, Col::DeckLetter].into_iter().enumerate() {
                if !self.columns.contains(&c) {
                    self.columns.insert(at + 1 + k, c);
                }
            }
        }
        // the cover pane under the tree was on by default; Traktor's layout has it off
        self.show_cover = false;
    }
    pub fn load() -> Option<BrowserPrefs> {
        std::fs::read_to_string(library::data_file("browser.txt")).ok().map(|t| Self::parse(&t))
    }
    pub fn save(&self) {
        if !crate::app::saving_allowed() {
            return;
        }
        library::write_data("browser.txt", &self.text());
    }
}

/// Key Highlighting: should a track key be coloured against the reference key?
/// Matching = same key, +/-1 on the Open Key wheel, or the relative major/minor.
pub fn key_highlighted(mode: u8, key: u8, reference: Option<u8>) -> bool {
    let compatible = |a: u8, b: u8| {
        let (na, ma) = crate::track::open_key_number(a);
        let (nb, mb) = crate::track::open_key_number(b);
        let d = (na as i32 - nb as i32).rem_euclid(12);
        (ma == mb && (d == 0 || d == 1 || d == 11)) || (ma != mb && d == 0)
    };
    match mode {
        0 => false,
        3 => true,
        _ => {
            let Some(r) = reference else { return false };
            if compatible(key, r) {
                return true;
            }
            if mode == 2 {
                // one semitone up or down from the reference
                let up = if r < 12 { (r + 1) % 12 } else { 12 + (r - 12 + 1) % 12 };
                let down = if r < 12 { (r + 11) % 12 } else { 12 + (r - 12 + 11) % 12 };
                return compatible(key, up) || compatible(key, down);
            }
            false
        }
    }
}

/// A loudness value in dB that means something: Traktor stores "not analysed" as -1e8 (and a
/// file can carry NaN or a huge number); real values lie within a few hundred dB of zero.
pub fn valid_gain_db(g: f32) -> bool {
    g.is_finite() && g.abs() < 200.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HV-058: an NML with a local track, two streaming tracks (one marked by LOCATION
    /// WEBADDRESS, one only by INFO BEATPORT_ID), nested folders, a playlist mixing local and
    /// streaming entries and two Smartlists (one readable, one not).
    const NML_HV058: &str = concat!(
        "<NML VERSION=\"19\"><COLLECTION ENTRIES=\"3\">",
        "<ENTRY TITLE=\"Local\" ARTIST=\"A\"><LOCATION DIR=\"/:m/:\" FILE=\"local.mp3\" VOLUME=\"C:\"></LOCATION><INFO GENRE=\"House\"></INFO></ENTRY>",
        "<ENTRY TITLE=\"Streamed\" ARTIST=\"B\"><LOCATION WEBADDRESS=\"streaming://beatport/track/123\"></LOCATION><INFO BEATPORT_ID=\"123\"></INFO></ENTRY>",
        "<ENTRY TITLE=\"Id only\" ARTIST=\"C\"><LOCATION DIR=\"\" FILE=\"\" VOLUME=\"\"></LOCATION><INFO BEATPORT_ID=\"456\"></INFO></ENTRY>",
        "</COLLECTION><PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"2\">",
        "<NODE TYPE=\"FOLDER\" NAME=\"Sets\"><SUBNODES COUNT=\"2\">",
        "<NODE TYPE=\"FOLDER\" NAME=\"2026\"><SUBNODES COUNT=\"1\">",
        "<NODE TYPE=\"PLAYLIST\" NAME=\"Friday\"><PLAYLIST ENTRIES=\"2\" TYPE=\"LIST\" UUID=\"x\">",
        "<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"C:/:m/:local.mp3\"></PRIMARYKEY></ENTRY>",
        "<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"streaming://beatport/track/123\"></PRIMARYKEY></ENTRY>",
        "</PLAYLIST></NODE></SUBNODES></NODE>",
        "<NODE TYPE=\"SMARTLIST\" NAME=\"Fast house\"><SMARTLIST UUID=\"y\"><SEARCH_EXPRESSION VERSION=\"1\" QUERY=\"$GENRE % &quot;House&quot; AND $BPM &gt; 125\"></SEARCH_EXPRESSION></SMARTLIST></NODE>",
        "</SUBNODES></NODE>",
        "<NODE TYPE=\"SMARTLIST\" NAME=\"Odd\"><SMARTLIST UUID=\"z\"><SEARCH_EXPRESSION VERSION=\"1\" QUERY=\"$RANKING &gt;= 3 AND ($ARTIST % a OR $TITLE % b)\"></SEARCH_EXPRESSION></SMARTLIST></NODE>",
        "<NODE TYPE=\"SEARCH RESULTS\" NAME=\"_SEARCH\"></NODE>",
        "</SUBNODES></NODE></PLAYLISTS></NML>"
    );

    #[test]
    fn nml_streaming_entries_have_no_local_file_and_are_never_exported() {
        let imp = parse_nml_collection(NML_HV058);
        assert_eq!(imp.tracks.len(), 1, "only the local track is a collection entry");
        assert_eq!(imp.tracks[0].title, "Local");
        assert_eq!(imp.streaming.len(), 2);
        assert_eq!(imp.streaming[0], StreamTrack { title: "Streamed".into(), artist: "B".into(), web: "streaming://beatport/track/123".into(), beatport_id: "123".into() });
        assert_eq!((imp.streaming[1].title.as_str(), imp.streaming[1].web.as_str(), imp.streaming[1].beatport_id.as_str()), ("Id only", "", "456"));
        assert_eq!(imp.tracks.iter().filter(|t| t.missing).count(), imp.tracks.iter().filter(|t| t.path.as_ref().is_some_and(|p| !p.exists())).count(), "streaming tracks are not counted as missing");
        // the flat playlist list keeps only files
        assert_eq!(imp.playlists, vec![("Friday".to_string(), vec![nml_path("C:/:m/:local.mp3")])]);
        // export: what was imported goes out, with no streaming entry in it
        let list: Vec<&Entry> = imp.tracks.iter().collect();
        let out = nml_text("Friday", &list, None);
        assert!(!out.contains("WEBADDRESS") && !out.contains("streaming://") && !out.contains("BEATPORT_ID"));
        assert_eq!(out.matches("<ENTRY TITLE=").count(), 1);
        assert_eq!(STREAMING_NO_FILE, "streaming, no local file");
    }

    #[test]
    fn nml_playlist_folders_nest_and_smartlists_come_with_their_rules() {
        let imp = parse_nml_collection(NML_HV058);
        // $ROOT is not kept; SEARCH RESULTS is left out
        assert_eq!(imp.tree.len(), 2, "{:#?}", imp.tree);
        let NmlNode::Folder(sets, kids) = &imp.tree[0] else { panic!("{:?}", imp.tree[0]) };
        assert_eq!((sets.as_str(), kids.len()), ("Sets", 2));
        let NmlNode::Folder(year, inner) = &kids[0] else { panic!() };
        assert_eq!(year, "2026");
        assert_eq!(inner, &vec![NmlNode::Playlist("Friday".into(), vec![NmlItem::File(nml_path("C:/:m/:local.mp3")), NmlItem::Streaming("streaming://beatport/track/123".into())])]);
        let NmlNode::Smart(name, Some(s), q) = &kids[1] else { panic!("{:?}", kids[1]) };
        assert_eq!((name.as_str(), q.as_str()), ("Fast house", "$GENRE % \"House\" AND $BPM > 125"));
        assert!(s.match_all);
        assert_eq!(s.rules, vec![Rule { field: SField::Genre, op: SOp::Contains, value: "House".into() }, Rule { field: SField::Bpm, op: SOp::Greater, value: "125".into() }]);
        // a query outside the plain form comes in without rules, its text kept
        let NmlNode::Smart(odd, None, oq) = &imp.tree[1] else { panic!("{:?}", imp.tree[1]) };
        assert_eq!(odd, "Odd");
        assert!(oq.starts_with("$RANKING"));
    }

    #[test]
    fn remix_sets_are_kept_with_the_collection_and_go_with_their_playlist() {
        let mut t = Playlists::default();
        let a = t.add(None, "Set A", NodeKind::Playlist(vec!["k1".into()]));
        let b = t.add(None, "Set B", NodeKind::Playlist(Vec::new()));
        t.add(None, "Plain", NodeKind::Playlist(Vec::new()));
        t.remix_sets.push((a, PathBuf::from(r"C:\sets\a b.trak")));
        t.remix_sets.push((b, PathBuf::from(r"C:\sets\pack.bin")));
        let (_, back) = parse_collection(&collection_text(&[], &t)).unwrap();
        let names: Vec<(String, PathBuf)> = back.remix_sets.iter().map(|(id, f)| (back.find(*id).unwrap().name.clone(), f.clone())).collect();
        assert_eq!(names, vec![("Set A".to_string(), PathBuf::from(r"C:\sets\a b.trak")), ("Set B".to_string(), PathBuf::from(r"C:\sets\pack.bin"))]);
        // deleting a set's playlist takes it off All Remix Sets
        t.remove(a);
        assert_eq!(t.remix_sets.len(), 1);
        assert_eq!(View::from_spec(&View::RemixSets.spec()), Some(View::RemixSets));
    }

    #[test]
    fn traktor_smartlist_queries_in_the_plain_form_become_rules() {
        let s = smart_from_query("$ARTIST % \"Daft\" OR $TITLE == \"One More Time\"").unwrap();
        assert!(!s.match_all);
        assert_eq!(s.rules[1], Rule { field: SField::Title, op: SOp::Is, value: "One More Time".into() });
        assert_eq!(smart_from_query("$LABEL !% Defected").unwrap().rules[0].op, SOp::NotContains);
        assert_eq!(smart_from_query("$PLAYCOUNT < 3").unwrap().rules[0], Rule { field: SField::PlayCount, op: SOp::Less, value: "3".into() });
        for bad in ["", "GENRE % house", "$GENRE > house", "$BPM % 12", "$BPM > fast", "$A % x AND $B % y OR $C % z", "$COLOR == 2", "$GENRE %"] {
            assert_eq!(smart_from_query(bad), None, "{bad}");
        }
    }

    fn keys(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn moved_music_is_found_by_name_and_length_without_touching_it() {
        let root = std::env::temp_dir().join(format!("hv085-relink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let new = root.join("new drive");
        std::fs::create_dir_all(new.join("House")).unwrap();
        std::fs::create_dir_all(new.join("Edits")).unwrap();
        for (p, b) in [("House/Song A.mp3", "a"), ("House/Song B.mp3", "b"), ("Edits/Song B.mp3", "b2"), ("House/Song C.mp3", "c"), ("House/Song D.mp3", "d")] {
            std::fs::write(new.join(p), b).unwrap();
        }
        let old = |n: &str, secs: Option<f64>| {
            let mut e = Entry::new_file(&root.join("old drive").join(n));
            e.seconds = secs;
            e.missing = true;
            e
        };
        let entries = vec![
            old("Song A.mp3", Some(300.0)), // one file, same length: found
            old("Song B.mp3", Some(240.0)), // two files: the one with the right length
            old("Song C.mp3", Some(200.0)), // same name, another length: another version, left alone
            old("Song D.mp3", None),        // the collection has no length: the name decides
            old("Song E.mp3", Some(100.0)), // not there
        ];
        let secs = |p: &Path| -> Option<f64> {
            let s = p.to_string_lossy().replace('\\', "/");
            Some(if s.ends_with("House/Song A.mp3") {
                300.4
            } else if s.ends_with("House/Song B.mp3") {
                180.0
            } else if s.ends_with("Edits/Song B.mp3") {
                240.9
            } else if s.ends_with("Song C.mp3") {
                260.0
            } else {
                99.0
            })
        };
        let before: Vec<(PathBuf, Vec<u8>)> = { let mut v = Vec::new(); library::walk(&new, &mut v, 0); v.sort(); v }.into_iter().map(|p| (p.clone(), std::fs::read(&p).unwrap())).collect();
        let r = relink(&entries, &[0, 1, 2, 3, 4], &new, &secs);
        assert_eq!(r.found, vec![(0, new.join("House").join("Song A.mp3")), (1, new.join("Edits").join("Song B.mp3")), (3, new.join("House").join("Song D.mp3"))]);
        assert_eq!(r.differs, vec![2]);
        assert!(r.ambiguous.is_empty());
        // two files of the right length: left for Relocate by hand
        let both = |_: &Path| Some(240.0);
        assert_eq!(relink(&entries, &[1], &new, &both).ambiguous, vec![1]);
        // the music is exactly as it was
        let after: Vec<(PathBuf, Vec<u8>)> = { let mut v = Vec::new(); library::walk(&new, &mut v, 0); v.sort(); v }.into_iter().map(|p| (p.clone(), std::fs::read(&p).unwrap())).collect();
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn playlist_operations() {
        let mut pl = Playlists::default();
        let folder = pl.add(None, "Sets", NodeKind::Folder(Vec::new()));
        let a = pl.add(Some(folder), "Friday", NodeKind::Playlist(keys(&["x", "y"])));
        let b = pl.add(None, "Saturday", NodeKind::Playlist(Vec::new()));
        assert_eq!(pl.parent_of(a), Some(folder));
        // append, insert at the orange line, remove duplicates
        pl.items_mut(b).unwrap().extend(keys(&["y", "z"]));
        insert_at(pl.items_mut(b).unwrap(), 1, &keys(&["y", "q"]));
        assert_eq!(pl.items(b).unwrap(), &keys(&["y", "y", "q", "z"]));
        assert_eq!(remove_duplicates(pl.items_mut(b).unwrap()), 1);
        assert_eq!(pl.items(b).unwrap(), &keys(&["y", "q", "z"]));
        // drag reorder: move "z" before "y", then back to the end
        let moved = move_positions(pl.items_mut(b).unwrap(), &[2], 0);
        assert_eq!(pl.items(b).unwrap(), &keys(&["z", "y", "q"]));
        assert_eq!(moved, vec![0]);
        move_positions(pl.items_mut(b).unwrap(), &[0], 3);
        assert_eq!(pl.items(b).unwrap(), &keys(&["y", "q", "z"]));
        // Delete (playlist entry)
        remove_positions(pl.items_mut(b).unwrap(), &[1].into_iter().collect());
        assert_eq!(pl.items(b).unwrap(), &keys(&["y", "z"]));
        // Search in Playlists, relocate keys, delete from collection
        assert_eq!(pl.containing("y"), vec!["Sets / Friday".to_string(), "Saturday".to_string()]);
        pl.rekey("y", "y2");
        assert_eq!(pl.items(a).unwrap(), &keys(&["x", "y2"]));
        pl.remove_keys(&["y2".to_string()].into_iter().collect());
        assert_eq!(pl.items(a).unwrap(), &keys(&["x"]));
        // a folder can't go into itself; a playlist can move into a folder
        assert!(!pl.move_into(folder, Some(folder)));
        assert!(pl.move_into(b, Some(folder)));
        assert_eq!(pl.keys_under(folder), keys(&["x", "z"]));
        // the Preparation list goes with its playlist
        pl.prep = Some(a);
        pl.remove(a);
        assert_eq!(pl.prep, None);
        assert_eq!(pl.unique_name("Saturday"), "Saturday 2");
        // collection file round trip keeps the tree
        let text = collection_text(&[], &pl);
        let (_, back) = parse_collection(&text).unwrap();
        assert_eq!(back.all().len(), pl.all().len());
        assert_eq!(back.keys_under(back.root[0].id), keys(&["z"]));
    }

    fn trailer_sample() -> (Vec<Entry>, Playlists) {
        let dir = std::env::temp_dir().join("harvesta_trailer_never_written");
        let entries: Vec<Entry> = ["a", "b", "c"]
            .iter()
            .map(|n| {
                let mut e = Entry::new_file(&dir.join(format!("{n}.mp3")));
                e.in_collection = true;
                e
            })
            .collect();
        let mut pl = Playlists::default();
        let a = pl.add(None, "Friday", NodeKind::Playlist(Vec::new()));
        pl.items_mut(a).unwrap().extend(keys(&["x", "y"]));
        (entries, pl)
    }

    #[test]
    fn a_saved_collection_ends_in_a_trailer_and_round_trips() {
        let (entries, pl) = trailer_sample();
        let text = collection_text(&entries, &pl);
        assert!(text.starts_with("#DECKS-COLLECTION 2\n") && text.ends_with("\nEND 3\n"), "{text}");
        assert!(has_valid_trailer(&text) && !is_legacy_text(&text));
        let (back, tree) = parse_collection(&text).unwrap();
        assert_eq!(back.len(), 3);
        assert_eq!(tree.all().len(), 1);
        assert_eq!(collection_text(&back, &tree), text, "a second save is the same text");
    }

    #[test]
    fn a_collection_cut_short_at_any_offset_is_rejected() {
        let (entries, pl) = trailer_sample();
        let text = collection_text(&entries, &pl);
        for cut in (0..text.len()).filter(|&c| text.is_char_boundary(c)) {
            assert!(parse_collection(&text[..cut]).is_none(), "accepted a file cut at {cut} of {}: {:?}", text.len(), &text[..cut]);
        }
        // a count that does not match is rejected too
        assert!(parse_collection(&text.replace("END 3", "END 2")).is_none());
        assert!(parse_collection(&text).is_some());
    }

    #[test]
    fn a_legacy_collection_without_a_trailer_loads_once() {
        let (entries, pl) = trailer_sample();
        let new = collection_text(&entries, &pl);
        // older Harvesta v1 collections still load cleanly via read-only fallback
        let old = new.replacen("#DECKS-COLLECTION 2", "#HARVESTA-COLLECTION 1", 1).replace("END 3\n", "");
        assert!(is_legacy_text(&old) && !has_valid_trailer(&old));
        let (back, tree) = parse_collection(&old).expect("an older file still loads");
        assert_eq!(back.len(), 3);
        // saved again, it upgrades cleanly to #DECKS-COLLECTION 2 with trailer
        assert!(has_valid_trailer(&collection_text(&back, &tree)));
    }

    #[test]
    fn a_cut_main_file_or_temp_file_falls_back_to_the_whole_copy() {
        let (entries, pl) = trailer_sample();
        let whole = collection_text(&entries, &pl);
        let mut more = entries.clone();
        more.truncate(2);
        let newer = collection_text(&more, &pl);
        let dir = std::env::temp_dir().join(format!("harvesta_trailer_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("collection.txt");
        let tmp = dir.join("collection.txt.tmp");
        let bak = dir.join("collection.txt.bak");
        // main missing, a half-written .tmp (header and entries valid, no trailer) and a whole .bak
        let cut = &newer[..newer.rfind("END").unwrap()];
        std::fs::write(&tmp, cut).unwrap();
        std::fs::write(&bak, &whole).unwrap();
        assert_eq!(read_collection_from(&f).unwrap(), whole, "the half-written .tmp must not beat the .bak");
        // the same cut at other offsets
        for at in [30, newer.len() / 2, newer.len() - 3] {
            std::fs::write(&tmp, &newer[..at]).unwrap();
            assert_eq!(read_collection_from(&f).unwrap(), whole, "cut at {at}");
        }
        // a whole .tmp (the write finished, the rename did not) is used
        std::fs::write(&tmp, &newer).unwrap();
        assert_eq!(read_collection_from(&f).unwrap(), newer);
        // a truncated main file is passed over
        std::fs::write(&f, &whole[..whole.len() - 6]).unwrap();
        assert_eq!(read_collection_from(&f).unwrap(), newer);
        std::fs::remove_file(&tmp).unwrap();
        assert_eq!(read_collection_from(&f).unwrap(), whole);
        // a legacy main file loads, and a legacy .tmp is never trusted
        let old = whole.replacen("#DECKS-COLLECTION 2", "#HARVESTA-COLLECTION 1", 1).replace("END 3\n", "");
        std::fs::write(&f, &old).unwrap();
        assert_eq!(read_collection_from(&f).unwrap(), old);
        std::fs::remove_file(&f).unwrap();
        std::fs::write(&tmp, &old).unwrap();
        assert_eq!(read_collection_from(&f).unwrap(), whole);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_as_next_goes_after_last_loaded() {
        let mut v = keys(&["a", "b", "c"]);
        add_as_next(&mut v, Some("b"), &keys(&["n"]));
        assert_eq!(v, keys(&["a", "b", "n", "c"]));
        add_as_next(&mut v, Some("zz"), &keys(&["m"]));
        assert_eq!(v[0], "m");
    }

    #[test]
    fn smartlist_filtering() {
        let mk = |t: &str, g: &str, bpm: f64| Entry { title: t.into(), genre: g.into(), bpm: Some(bpm), in_collection: true, ..Default::default() };
        let mut es = vec![mk("One", "House", 122.0), mk("Two", "Deep House", 118.0), mk("Three", "Techno", 130.0)];
        es[2].color = 1;
        es[1].played_session = true;
        let s = Smartlist {
            match_all: true,
            rules: vec![
                Rule { field: SField::Genre, op: SOp::Contains, value: "house".into() },
                Rule { field: SField::Bpm, op: SOp::InRange, value: "120-125".into() },
            ],
        };
        assert_eq!(smartlist_rows(&es, &s), vec![0]);
        let any = Smartlist { match_all: false, ..s.clone() };
        assert_eq!(smartlist_rows(&es, &any), vec![0, 1]);
        let red = Smartlist { match_all: true, rules: vec![Rule { field: SField::Color, op: SOp::Is, value: "Red".into() }] };
        assert_eq!(smartlist_rows(&es, &red), vec![2]);
        let played = Smartlist { match_all: true, rules: vec![Rule { field: SField::PlayedThisSession, op: SOp::Yes, value: String::new() }] };
        assert_eq!(smartlist_rows(&es, &played), vec![1]);
        // auto-updating: a new matching track shows up without editing the list
        es.push(mk("Four", "House", 124.0));
        assert_eq!(smartlist_rows(&es, &s), vec![0, 3]);
        let t = Smartlist { match_all: true, rules: vec![Rule { field: SField::Time, op: SOp::Greater, value: "3:00".into() }] };
        es[0].seconds = Some(200.0);
        assert_eq!(smartlist_rows(&es, &t), vec![0]);
        let d = Smartlist { match_all: true, rules: vec![Rule { field: SField::ImportDate, op: SOp::After, value: "2026-01-01".into() }] };
        es[3].import_date = "2026-05-02".into();
        assert_eq!(smartlist_rows(&es, &d), vec![3]);
        // rules survive the collection file
        let mut pl = Playlists::default();
        pl.add(None, "Smart", NodeKind::Smart(s.clone()));
        let (_, back) = parse_collection(&collection_text(&[], &pl)).unwrap();
        assert_eq!(back.root[0].kind, NodeKind::Smart(s));
    }

    #[test]
    fn the_legacy_playlist_keeps_importing_under_its_new_name() {
        // a collection saved by a version that imported `playlist.txt` under the old name
        let mut t = Playlists::default();
        let id = t.add(None, LEGACY_PLAYLIST_OLD_NAME, NodeKind::Playlist(vec![r"C:\m\a.mp3".into(), "demo:1".into()]));
        let f = t.add(None, "Folder", NodeKind::Folder(Vec::new()));
        t.add(Some(f), "Mine", NodeKind::Playlist(Vec::new()));
        let (_, mut back) = parse_collection(&collection_text(&[], &t)).expect("parses");
        back.rename_legacy_playlist();
        let n = back.find(id).expect("still there");
        assert_eq!(n.name, LEGACY_PLAYLIST);
        assert_eq!(n.kind, NodeKind::Playlist(vec![r"C:\m\a.mp3".into(), "demo:1".into()]));
        assert!(back.root.iter().all(|n| n.name != LEGACY_PLAYLIST_OLD_NAME));
        assert!(back.root.iter().any(|n| n.name == "Folder"));
        // the old versions' playlist.txt is still read (one track per line, blank lines skipped)
        let old = std::env::temp_dir().join(format!("harvesta_legacy_playlist_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&old);
        std::fs::write(old.join("playlist.txt"), "C:\\m\\a.mp3\n\ndemo:1\n").unwrap();
        assert_eq!(library::read_old_playlist(&old.join("playlist.txt")), vec![r"C:\m\a.mp3".to_string(), "demo:1".to_string()]);
        let _ = std::fs::remove_dir_all(&old);
    }

    #[test]
    fn m3u_export_and_import() {
        let dir = std::env::temp_dir().join("harvesta_m3u_test");
        let a = Entry { title: "Song".into(), artist: "Artist".into(), seconds: Some(61.4), path: Some(dir.join("Artist").join("a.mp3")), ..Default::default() };
        let b = Entry { title: "Other".into(), path: Some(PathBuf::from(r"D:\x\b.flac")), ..Default::default() };
        let text = m3u_text(&[&a, &b], Some(&dir), None);
        assert!(text.starts_with("#EXTM3U"));
        assert!(text.contains("#EXTINF:61,Artist - Song"));
        let back = parse_m3u(&text, &dir);
        assert_eq!(back[0], dir.join("Artist").join("a.mp3"));
        assert_eq!(back[1], PathBuf::from(r"D:\x\b.flac"));
        // file:// URLs and relative lines
        let back = parse_m3u("file:///C:/Music/My%20Song.mp3\nsub/c.mp3\n", Path::new(r"E:\lists"));
        assert_eq!(back[0], PathBuf::from("C:/Music/My Song.mp3"));
        assert_eq!(back[1], Path::new(r"E:\lists").join("sub/c.mp3"));
        // file structure modes
        let mut c = a.clone();
        c.label = "Harvesta Records".into();
        assert_eq!(export_rel_path(&c, 1, 1), PathBuf::from("01 Artist - Song.mp3"));
        assert_eq!(export_rel_path(&c, 1, 2), PathBuf::from("Artist").join("a.mp3"));
        assert_eq!(export_rel_path(&c, 1, 3), PathBuf::from("Harvesta Records").join("a.mp3"));
        assert_eq!(export_rel_path(&c, 1, 0), PathBuf::from("a.mp3"));
    }

    #[test]
    fn leftover_live_history_becomes_an_archive_session() {
        let dir = std::env::temp_dir().join(format!("harvesta_live_hist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let h = vec![HistItem { key: r"C:\m\a.mp3".into(), date: "2026-11-08".into(), start: "20:15".into(), duration: 61.0, deck: 1 }];
        let text = history_text(&h, &[], &HashMap::new());
        crate::safe_write::write_atomic(&dir.join("history_live.part"), text.as_bytes(), false).unwrap();
        assert!(promote_live_history_in(&dir));
        assert!(!dir.join("history_live.part").exists());
        let found: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "m3u").unwrap_or(false)).collect();
        assert_eq!(found.len(), 1);
        assert_eq!(parse_history(&std::fs::read_to_string(&found[0]).unwrap()), h);
        // nothing left: nothing to promote
        assert!(!promote_live_history_in(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nml_html_and_history() {
        let a = Entry { title: "T & U".into(), artist: "A".into(), path: Some(PathBuf::from(r"C:\Music\x\a.mp3")), ..Default::default() };
        let text = nml_text("List", &[&a], None);
        let (lists, meta) = parse_nml(&text);
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].0, "List");
        assert_eq!(lists[0].1, vec![PathBuf::from(r"C:\Music\x\a.mp3")]);
        assert_eq!(meta.get(&PathBuf::from(r"C:\Music\x\a.mp3")).map(|m| m.0.as_str()), Some("T & U"));
        let h = vec![HistItem { key: r"C:\a.mp3".into(), date: "2026-11-03".into(), start: "20:01:02".into(), duration: 95.5, deck: 1 }];
        let back = parse_history(&history_text(&h, &[], &HashMap::new()));
        assert_eq!(back, h);
        let html = html_text("Set <1>", &[&a], &[Col::Index, Col::Title]);
        assert!(html.contains("<td>1</td><td>T &amp; U</td>") && html.contains("Set &lt;1&gt;"));
    }

    #[test]
    fn rekordbox_xml_carries_tags_grid_cues_and_the_playlist() {
        use crate::grid::{CuePoint, CueType};
        let mut hot = CuePoint::new(CueType::Cue, 12.5, 0.0);
        hot.hotcue = Some(2);
        hot.name = "Drop & go".into();
        let mem = CuePoint::new(CueType::Cue, 30.0, 0.0);
        let lp = CuePoint::new(CueType::Loop, 40.0, 4.0);
        let a = Entry {
            title: "T & U".into(),
            artist: "A".into(),
            path: Some(PathBuf::from(r"C:\Music\my x\a.mp3")),
            bpm: Some(128.0),
            grid_secs: Some(0.25),
            seconds: Some(200.4),
            key: Some(0),
            rating: 4,
            cues: vec![hot, mem, lp],
            ..Default::default()
        };
        let x = rekordbox_xml("Set <1>", &[&a], None);
        // the key in each export notation; Key Text writes the track's own text (HV-101)
        let with_text = Entry { key_text: "Am/C & co".into(), ..a.clone() };
        let tone = |mode: u8, e: &Entry| {
            let x = rekordbox_xml_in(mode, "k", &[e], None);
            x.split("Tonality=\"").nth(1).and_then(|t| t.split('"').next()).unwrap_or("").to_string()
        };
        assert_eq!(tone(3, &with_text), "Am/C &amp; co");
        assert_eq!(tone(3, &a), crate::track::key_label_traktor(crate::track::traktor_export_value(3), 0, ""), "no text: the fallback");
        assert_eq!(tone(0, &with_text), crate::track::key_label_traktor(crate::track::traktor_export_value(0), 0, ""), "Open Key ignores the text");
        assert!(x.contains("<DJ_PLAYLISTS Version=\"1.0.0\">") && x.contains("<COLLECTION Entries=\"1\">"), "{x}");
        assert!(x.contains("Name=\"T &amp; U\"") && x.contains("AverageBpm=\"128.00\"") && x.contains("TotalTime=\"200\"") && x.contains("Rating=\"204\""), "{x}");
        assert!(x.contains("Location=\"file://localhost/C:/Music/my%20x/a.mp3\""), "{x}");
        assert!(x.contains("<TEMPO Inizio=\"0.250\" Bpm=\"128.00\" Metro=\"4/4\" Battito=\"1\"/>"), "{x}");
        assert!(x.contains("Type=\"0\" Start=\"12.500\" Num=\"2\"") && x.contains("Type=\"0\" Start=\"30.000\" Num=\"-1\""), "{x}");
        assert!(x.contains("Type=\"4\" Start=\"40.000\" End=\"44.000\""), "{x}");
        assert!(x.contains("<NODE Name=\"Set &lt;1&gt;\" Type=\"1\" KeyType=\"0\" Entries=\"1\">") && x.contains("<TRACK Key=\"1\"/>"), "{x}");
        // every element that opens also closes
        for tag in ["DJ_PLAYLISTS", "COLLECTION", "PLAYLISTS", "NODE"] {
            assert_eq!(x.matches(&format!("<{tag} ")).count() + x.matches(&format!("<{tag}>")).count(), x.matches(&format!("</{tag}>")).count(), "{tag}");
        }
        assert_eq!(x.matches("<TRACK ").count() - x.matches("<TRACK Key").count(), x.matches("</TRACK>").count());
    }

    #[test]
    fn itunes_xml_reading() {
        let xml = r#"<?xml version="1.0"?><plist version="1.0"><dict><key>Tracks</key><dict>
<key>11</key><dict><key>Track ID</key><integer>11</integer><key>Name</key><string>Rise &amp; Shine</string><key>Artist</key><string>Baker</string><key>Total Time</key><integer>200000</integer><key>Location</key><string>file://localhost/C:/Music/Rise%20Shine.mp3</string></dict>
</dict><key>Playlists</key><array><dict><key>Name</key><string>Library</string><key>Master</key><true/></dict><dict><key>Name</key><string>Morning</string><key>Playlist Items</key><array><dict><key>Track ID</key><integer>11</integer></dict></array></dict></array></dict></plist>"#;
        let lib = parse_itunes(xml).unwrap();
        assert_eq!(lib.tracks.len(), 1);
        assert_eq!(lib.tracks[0].title, "Rise & Shine");
        assert_eq!(lib.tracks[0].path, PathBuf::from(r"C:\Music\Rise Shine.mp3"));
        assert_eq!(lib.tracks[0].seconds, Some(200.0));
        assert_eq!(lib.playlists, vec![("Morning".to_string(), vec![0])]);
    }

    #[test]
    fn prefs_round_trip_and_keys() {
        let mut p = BrowserPrefs::default();
        p.inline_edit = true;
        p.music_folders = vec![PathBuf::from(r"C:\Music"), PathBuf::from(r"D:\DJ")];
        p.columns = vec![Col::Index, Col::Title, Col::Label];
        p.favorites[7] = Some("node:4".into());
        let q = BrowserPrefs::parse(&p.text());
        assert_eq!(q, p);
        // Am (1m) matches Am, Em (2m), Dm (12m) and C (1d), not F#m
        let am = crate::track::parse_key("Am").unwrap();
        for k in ["Am", "Em", "Dm", "C"] {
            assert!(key_highlighted(1, crate::track::parse_key(k).unwrap(), Some(am)), "{k}");
        }
        assert!(!key_highlighted(1, crate::track::parse_key("F#m").unwrap(), Some(am)));
        assert!(key_highlighted(2, crate::track::parse_key("Bbm").unwrap(), Some(am)));
        assert!(!key_highlighted(0, am, Some(am)));
    }

    #[test]
    fn browser_defaults_follow_traktor() {
        let p = BrowserPrefs::default();
        assert_eq!(p.row_height, 40.0);
        assert!(!p.show_cover);
        // Preferences > Browser Details: inline editing on; Preview Player, Cover Art, Track Info off
        assert!(p.inline_edit);
        assert!(!p.show_preview);
        assert!(!p.show_track_info);
        assert!(p.show_favorites && p.show_status);
        assert_eq!(
            p.columns,
            [Col::Status, Col::Index, Col::Lock, Col::DeckLetter, Col::Cover, Col::Title, Col::Artist, Col::Bpm, Col::Key, Col::Rating, Col::Comment, Col::Label, Col::Genre]
        );
        // new settings carry the layout version and no migration touches them
        let text = p.text();
        assert!(text.contains("list_layout=4
"));
        assert_eq!(BrowserPrefs::parse(&text), p);
        // an empty file gives the same defaults
        assert_eq!(BrowserPrefs::parse(""), p);
        // every column key round-trips (the new Lock and Deck Letter included)
        for c in library::ALL_COLS {
            assert_eq!(Col::from_key(c.key()), Some(c), "{c:?}");
        }
    }

    /// What older builds wrote: all keys present, no `list_layout`.
    fn legacy_text(row: &str, font: &str, cols: &str) -> String {
        format!("font_size={font}
row_height={row}
show_cover=1
show_preview=1
columns={cols}
fav0=prep
")
    }

    #[test]
    fn old_default_settings_move_to_the_new_defaults() {
        let old_cols = "index,status,cover,title,artist,release,genre,bpm,key,time,rating,color,comment";
        let p = BrowserPrefs::parse(&legacy_text("16", "12", old_cols));
        assert_eq!(p.row_height, 40.0);
        assert_eq!(p.font_size, DEFAULT_FONT_SIZE);
        assert_eq!(p.columns, DEFAULT_COLS.to_vec());
        assert!(!p.show_cover);
        assert_eq!(p.favorites[0].as_deref(), Some("prep"));
    }

    #[test]
    fn layout_three_default_font_moves_to_traktors_size() {
        let p = BrowserPrefs::parse("list_layout=3\nfont_size=16\nrow_height=40\n");
        assert_eq!(p.font_size, DEFAULT_FONT_SIZE);
        assert_eq!(p.row_height, 40.0);
        // an own choice stays, and the new version keeps 16 as the user's choice
        assert_eq!(BrowserPrefs::parse("list_layout=3\nfont_size=13\n").font_size, 13.0);
        let mut q = BrowserPrefs::default();
        q.font_size = 16.0;
        assert_eq!(BrowserPrefs::parse(&q.text()).font_size, 16.0);
    }

    #[test]
    fn the_row_height_scales_with_the_font_size() {
        assert_eq!(row_for_font(40.0, DEFAULT_FONT_SIZE, DEFAULT_FONT_SIZE), 40.0);
        assert!(row_for_font(40.0, DEFAULT_FONT_SIZE, 18.0) > 40.0);
        assert!(row_for_font(40.0, DEFAULT_FONT_SIZE, 10.0) < 40.0);
        assert_eq!(row_for_font(40.0, 10.0, 20.0), 64.0, "capped");
        assert_eq!(row_for_font(16.0, 12.0, 9.0), 14.0, "floored");
    }

    #[test]
    fn layout_two_settings_move_to_the_layout_three_defaults() {
        // saved with layout 2: the old browser chrome defaults (preview player, track info, no inline editing)
        let text = "list_layout=2
inline_edit=0
show_preview=1
show_track_info=1
row_height=30
show_cover=0
";
        let p = BrowserPrefs::parse(text);
        assert!(p.inline_edit && !p.show_preview && !p.show_track_info);
        assert_eq!(p.row_height, 30.0, "the user's own row height stays");
        // saved with layout 3: the user's choice stays
        let mut q = BrowserPrefs::default();
        q.inline_edit = false;
        q.show_preview = true;
        q.show_track_info = true;
        assert_eq!(BrowserPrefs::parse(&q.text()), q);
    }

    #[test]
    fn customised_settings_survive_the_migration() {
        // own row height and font size are kept; a custom column list keeps what it showed
        let p = BrowserPrefs::parse(&legacy_text("22", "14", "index,status,title,bpm"));
        assert_eq!(p.row_height, 22.0);
        assert_eq!(p.font_size, 14.0);
        assert_eq!(p.columns, vec![Col::Index, Col::Status, Col::Lock, Col::DeckLetter, Col::Title, Col::Bpm]);
        // no Status column: nothing is added
        let q = BrowserPrefs::parse(&legacy_text("16", "12", "index,title,label"));
        assert_eq!(q.columns, vec![Col::Index, Col::Title, Col::Label]);
        assert_eq!(q.row_height, 40.0);
        // saved with the new version: values equal to the old defaults are the user's choice
        let mut r = BrowserPrefs::default();
        r.row_height = 16.0;
        r.font_size = 12.0;
        r.show_cover = true;
        r.columns = LEGACY_COLS.to_vec();
        assert_eq!(BrowserPrefs::parse(&r.text()), r);
    }

    #[test]
    fn browser_font_face_is_saved() {
        // HV-057: the choice stays after a restart; the default is "no face chosen"
        assert_eq!(BrowserPrefs::default().font_face, "");
        let mut p = BrowserPrefs::default();
        p.font_face = "Segoe UI".into();
        assert_eq!(BrowserPrefs::parse(&p.text()).font_face, "Segoe UI");
        assert_eq!(BrowserPrefs::parse(&BrowserPrefs::default().text()).font_face, "");
    }

    // ---- Traktor NML import (the user's real Traktor Pro 3.11.1 collection)

    const REAL_NML: &str = include_str!("../../reference/baseline/laptop/traktor-3.11.1/collection.nml");
    const OLDER_NML: &str = include_str!("../../reference/baseline/laptop/traktor-4.0.0/collection.nml");

    fn user_hotcues(e: &Entry) -> Vec<&crate::grid::CuePoint> {
        e.cues.iter().filter(|c| c.hotcue.is_some() && c.kind != crate::grid::CueType::Grid).collect()
    }

    #[test]
    fn nml_real_collection_counts() {
        let imp = parse_nml_collection(REAL_NML);
        assert_eq!(imp.tracks.len(), 267);
        // 217 tracks were analysed: BPM, key, gain and one Grid Marker each
        assert_eq!(imp.tracks.iter().filter(|e| e.bpm.is_some()).count(), 217);
        assert_eq!(imp.tracks.iter().filter(|e| e.analyzed && e.grid_secs.is_some() && !e.grid_markers.is_empty()).count(), 217);
        assert_eq!(imp.tracks.iter().filter(|e| e.key.is_some()).count(), 217);
        assert_eq!(imp.tracks.iter().filter(|e| e.gain_db.is_some()).count(), 217);
        // hotcue buttons in use: 217 tracks (the AutoGrid on button 1 counts), 19 with real cues or loops
        assert_eq!(imp.tracks.iter().filter(|e| e.cues.iter().any(|c| c.hotcue.is_some())).count(), 217);
        assert_eq!(imp.tracks.iter().filter(|e| !user_hotcues(e).is_empty()).count(), 19);
        let all: Vec<_> = imp.tracks.iter().flat_map(|e| e.cues.iter()).collect();
        assert_eq!(all.len(), 244);
        assert_eq!(all.iter().filter(|c| c.kind == crate::grid::CueType::Loop).count(), 16);
        assert!(all.iter().filter(|c| c.kind == crate::grid::CueType::Loop).all(|c| c.len > 0.0));
        assert_eq!(all.iter().filter(|c| c.kind == crate::grid::CueType::Grid).count(), 217);
        // Traktor's key text (Open Key, like "9m") mostly agrees with the key index we store from
        // MUSICAL_KEY; the file's own key tag can differ (36 carry a website name, a few an old
        // tag such as "G#M")
        let texts: Vec<_> = imp.tracks.iter().filter(|e| e.key.is_some() && crate::track::parse_key(&e.key_text).is_some()).collect();
        let agree = texts.iter().filter(|e| crate::track::parse_key(&e.key_text) == e.key).count();
        assert!(texts.len() >= 150 && texts.len() - agree <= 10, "{agree} of {}", texts.len());
        // locations are rebuilt from VOLUME + DIR + FILE; the audio is not on this machine
        for e in &imp.tracks {
            let p = e.path.as_ref().unwrap();
            assert!(p.starts_with(r"C:\Users\nosta\Music"), "{p:?}");
            assert_eq!(e.missing, !p.exists());
        }
        // the older collection reads too
        assert_eq!(parse_nml_collection(OLDER_NML).tracks.len(), 240);
    }

    #[test]
    fn nml_real_track_marea() {
        let imp = parse_nml_collection(REAL_NML);
        let e = imp.tracks.iter().find(|e| e.file_name().starts_with("Fred again.., The Blessed Madonna - Marea")).expect("Marea");
        let dir = Path::new(r"C:\Users\nosta\Music\Beatport Top 100 Deep House December 2022");
        assert_eq!(e.path, Some(dir.join(e.file_name())));
        assert_eq!(e.artist, "Fred again.., The Blessed Madonna");
        assert!((e.bpm.unwrap() - 123.000031).abs() < 1e-6);
        assert!((e.grid_secs.unwrap() - 1.005495544).abs() < 1e-9);
        assert_eq!(e.grid_markers.len(), 1);
        assert!((e.grid_markers[0].0 - 1.005495544).abs() < 1e-9 && (e.grid_markers[0].1 - 123.000031).abs() < 1e-6);
        // Traktor MUSICAL_KEY 17 = F minor = 9m in Open Key
        assert_eq!(e.key, Some(17));
        assert_eq!(e.key_text, "9m");
        assert_eq!(crate::track::key_name_musical(17), "Fm");
        assert_eq!(e.genre, "Deep House");
        assert_eq!((e.rating, e.play_count, e.bitrate), (5, 2, 320));
        assert_eq!(e.last_played, "2025-04-13");
        assert_eq!(e.import_date, "2022-12-27");
        assert!((e.seconds.unwrap() - 285.44).abs() < 1e-4);
        assert_eq!(e.gain_db, Some(0.0));
        // 7 stored cues: AutoGrid on button 1, cues on 4 and 8, loops on 2, 3, 5 and 6
        assert_eq!(e.cues.len(), 7);
        assert_eq!(e.cues.iter().filter(|c| c.hotcue.is_some()).count(), 7);
        assert_eq!(user_hotcues(e).len(), 6);
        let slot = |h: usize| e.cues.iter().find(|c| c.hotcue == Some(h)).unwrap();
        assert_eq!(slot(0).kind, crate::grid::CueType::Grid);
        assert_eq!(slot(0).name, "AutoGrid");
        assert_eq!(slot(3).kind, crate::grid::CueType::Cue);
        assert!((slot(3).pos - 1.005495544).abs() < 1e-9);
        assert_eq!(slot(7).kind, crate::grid::CueType::Cue);
        assert!((slot(7).pos - 16.615247769).abs() < 1e-9);
        assert_eq!(slot(2).kind, crate::grid::CueType::Loop);
        assert!((slot(2).pos - 2.956714572).abs() < 1e-9 && (slot(2).len - 1.951219028).abs() < 1e-9);
        assert!((slot(5).len - 0.975609514).abs() < 1e-9);
        assert_eq!(slot(2).name, "n.n.");
    }

    #[test]
    fn nml_real_playlists_resolve_to_tracks() {
        let imp = parse_nml_collection(REAL_NML);
        let known: HashSet<&PathBuf> = imp.tracks.iter().filter_map(|e| e.path.as_ref()).collect();
        let names: Vec<&str> = imp.playlists.iter().map(|p| p.0.as_str()).collect();
        assert!(names.contains(&"afro") && names.contains(&"_RECORDINGS"), "{names:?}");
        let afro = imp.playlists.iter().find(|p| p.0 == "afro").unwrap();
        assert_eq!(afro.1.len(), 143);
        for (name, files) in &imp.playlists {
            for f in files {
                assert!(known.contains(f), "{name}: {f:?} is not a collection entry");
            }
        }
        // the old reader sees the same lists and the same titles
        let (lists, meta) = parse_nml(REAL_NML);
        assert_eq!(lists, imp.playlists);
        assert_eq!(meta.len(), 267);
    }

    #[test]
    fn nml_non_ascii_paths_and_text() {
        // the real collection has accents and typographic apostrophes in file names
        let imp = parse_nml_collection(REAL_NML);
        let na: Vec<_> = imp.tracks.iter().filter(|e| !e.file_name().is_ascii()).collect();
        assert_eq!(na.len(), 7);
        assert!(na.iter().any(|e| e.file_name().starts_with("Chlo\u{e9} Caillet - NYWTF")));
        assert!(na.iter().any(|e| e.file_name().contains('\u{2019}')));
        // synthetic: CJK, Cyrillic and umlaut folders, escapes and a line break in the comment
        let nml = "<NML><COLLECTION ENTRIES=\"1\"><ENTRY TITLE=\"Caf\u{e9} &amp; Co\" ARTIST=\"\u{41a}\u{438}\u{43d}\u{43e}\"><LOCATION DIR=\"/:Musik/:\u{97f3}\u{697d}/:K\u{f6}ln/:\" FILE=\"\u{41a}\u{438}\u{43d}\u{43e} - Caf\u{e9}.mp3\" VOLUME=\"D:\"></LOCATION><INFO COMMENT=\"a&#xA;b &quot;c&quot;\"></INFO></ENTRY></COLLECTION><PLAYLISTS><NODE TYPE=\"PLAYLIST\" NAME=\"Z\"><PLAYLIST ENTRIES=\"1\" TYPE=\"LIST\"><ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"D:/:Musik/:\u{97f3}\u{697d}/:K\u{f6}ln/:\u{41a}\u{438}\u{43d}\u{43e} - Caf\u{e9}.mp3\"></PRIMARYKEY></ENTRY></PLAYLIST></NODE></PLAYLISTS></NML>";
        let imp = parse_nml_collection(nml);
        let want = PathBuf::from("D:\\Musik\\\u{97f3}\u{697d}\\K\u{f6}ln\\\u{41a}\u{438}\u{43d}\u{43e} - Caf\u{e9}.mp3");
        assert_eq!(imp.tracks[0].path.as_ref(), Some(&want));
        assert_eq!(imp.tracks[0].title, "Caf\u{e9} & Co");
        assert_eq!(imp.tracks[0].comment, "a\nb \"c\"");
        assert_eq!(imp.playlists[0].1, vec![want]);
    }

    #[test]
    fn nml_missing_files_keep_everything_and_relocate() {
        let nml = "<NML><COLLECTION ENTRIES=\"1\"><ENTRY LOCK=\"1\" TITLE=\"Gone\" ARTIST=\"A\"><LOCATION DIR=\"/:no/:such/:dir/:\" FILE=\"gone track.mp3\" VOLUME=\"Z:\"></LOCATION><INFO GENRE=\"House\" RANKING=\"102\" PLAYCOUNT=\"7\"></INFO><TEMPO BPM=\"128.5\" BPM_QUALITY=\"100\"></TEMPO><LOUDNESS PEAK_DB=\"-1\" PERCEIVED_DB=\"-2.5\" ANALYZED_DB=\"-2.5\"></LOUDNESS><MUSICAL_KEY VALUE=\"21\"></MUSICAL_KEY><CUE_V2 NAME=\"AutoGrid\" TYPE=\"4\" START=\"250.5\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"0\"></CUE_V2><CUE_V2 NAME=\"Drop\" TYPE=\"0\" START=\"30000\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"2\"></CUE_V2><CUE_V2 NAME=\"n.n.\" TYPE=\"5\" START=\"60000\" LEN=\"7500\" REPEATS=\"-1\" HOTCUE=\"-1\"></CUE_V2><CUE_V2 NAME=\"Fade\" TYPE=\"2\" START=\"200000\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"-1\"></CUE_V2><CUE_V2 NAME=\"Load\" TYPE=\"3\" START=\"1000\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"-1\"></CUE_V2></ENTRY></COLLECTION></NML>";
        let imp = parse_nml_collection(nml);
        assert_eq!(imp.tracks.len(), 1);
        let e = &imp.tracks[0];
        assert!(e.missing && e.in_collection);
        assert_eq!((e.rating, e.play_count, e.bpm_locked), (2, 7, true));
        assert_eq!(e.gain_db, Some(-2.5));
        // HV-051: "not analysed" is -1e8 in Traktor's file: no gain, not a -1e8 dB gain
        let none = nml.replace("PERCEIVED_DB=\"-2.5\" ANALYZED_DB=\"-2.5\"", "PERCEIVED_DB=\"-100000000\" ANALYZED_DB=\"-100000000\"");
        let imp = parse_nml_collection(&none);
        assert_eq!(imp.tracks[0].gain_db, None);
        assert!(valid_gain_db(-2.5) && valid_gain_db(0.0) && !valid_gain_db(-1e8) && !valid_gain_db(f32::NAN));
        assert_eq!(e.key, Some(21));
        assert_eq!(e.cues.len(), 5);
        let cue = |k: crate::grid::CueType| e.cues.iter().find(|c| c.kind == k).unwrap();
        assert_eq!(cue(crate::grid::CueType::Cue).hotcue, Some(2));
        assert_eq!(cue(crate::grid::CueType::Cue).name, "Drop");
        assert_eq!(cue(crate::grid::CueType::Loop).hotcue, None);
        assert!((cue(crate::grid::CueType::Loop).len - 7.5).abs() < 1e-9);
        assert!((cue(crate::grid::CueType::FadeOut).pos - 200.0).abs() < 1e-9);
        assert!((cue(crate::grid::CueType::Load).pos - 1.0).abs() < 1e-9);
        // the collection file keeps all of it
        let back = library::parse_entry_line(&library::entry_line(e)).unwrap();
        assert_eq!(back.cues, e.cues);
        assert_eq!(back.grid_markers, e.grid_markers);
        assert_eq!((back.bpm, back.key, back.gain_db), (e.bpm, e.key, e.gain_db));
        // Relocate finds the file by name under a new folder; the cues stay with the entry
        let dir = std::env::temp_dir().join(format!("harvesta_nml_reloc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("moved")).unwrap();
        std::fs::write(dir.join("moved").join("gone track.mp3"), b"x").unwrap();
        let found = relocate(&imp.tracks, &[0], &dir);
        assert_eq!(found, vec![(0, dir.join("moved").join("gone track.mp3"))]);
        let mut dst = imp.tracks[0].clone();
        dst.path = Some(found[0].1.clone());
        let mut again = imp.tracks[0].clone();
        again.path = dst.path.clone();
        again.missing = !again.path.as_ref().unwrap().exists();
        merge_nml_entry(&mut dst, &again);
        assert!(!dst.missing);
        assert_eq!(dst.cues.len(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-177: an imported grid counts as the user's only when it is LOCKed or has more than one marker.
    #[test]
    fn hv177_nml_user_grid_only_when_locked_or_several_markers() {
        let one = |lock: &str| {
            format!(
                "<NML><COLLECTION ENTRIES=\"1\"><ENTRY TITLE=\"G\" ARTIST=\"\" {lock}><LOCATION DIR=\"/:m/:\" FILE=\"g.mp3\" VOLUME=\"C:\"></LOCATION><TEMPO BPM=\"120\" BPM_QUALITY=\"100\"></TEMPO><CUE_V2 NAME=\"AutoGrid\" TYPE=\"4\" START=\"500\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"0\"></CUE_V2></ENTRY></COLLECTION></NML>"
            )
        };
        let plain = parse_nml_collection(&one("")).tracks.remove(0);
        assert_eq!((plain.grid_markers.len(), plain.bpm_locked, plain.grid_user), (1, false, false), "one AutoGrid marker: not the user's");
        let locked = parse_nml_collection(&one("LOCK=\"1\"")).tracks.remove(0);
        assert!(locked.bpm_locked && locked.grid_user, "LOCKed: the user's");
    }

    #[test]
    fn nml_grid_markers_and_merge_rules() {
        let nml = "<NML><COLLECTION ENTRIES=\"1\"><ENTRY TITLE=\"G\" ARTIST=\"\"><LOCATION DIR=\"/:m/:\" FILE=\"g.mp3\" VOLUME=\"C:\"></LOCATION><TEMPO BPM=\"120\" BPM_QUALITY=\"100\"></TEMPO><CUE_V2 NAME=\"b\" TYPE=\"4\" START=\"60000\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"-1\"></CUE_V2><CUE_V2 NAME=\"a\" TYPE=\"4\" START=\"500\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"0\"></CUE_V2><CUE_V2 NAME=\"x\" TYPE=\"9\" START=\"1\" LEN=\"0\" HOTCUE=\"9\"></CUE_V2></ENTRY></COLLECTION></NML>";
        let e = parse_nml_collection(nml).tracks.remove(0);
        // the first Grid Marker gives the offset, extra markers keep the track's BPM
        assert_eq!(e.grid_secs, Some(0.5));
        assert_eq!(e.grid_markers, vec![(0.5, 120.0), (60.0, 120.0)]);
        assert_eq!(e.title, "G");
        assert_eq!(e.cues.len(), 2);
        // a track the user already edited here keeps its own grid and cues
        let mut own = Entry { path: e.path.clone(), cues: vec![crate::grid::CuePoint::new(crate::grid::CueType::Cue, 9.0, 0.0)], bpm: Some(99.0), ..Default::default() };
        merge_nml_entry(&mut own, &e);
        assert_eq!((own.bpm, own.cues.len()), (Some(99.0), 1));
        let mut fresh = Entry { path: e.path.clone(), genre: "Mine".into(), ..Default::default() };
        merge_nml_entry(&mut fresh, &e);
        assert_eq!((fresh.bpm, fresh.cues.len(), fresh.grid_markers.len()), (Some(120.0), 2, 2));
        // HV-177: an import with more than one grid marker is the user's grid, and stays so in the merge
        assert!(e.grid_user && fresh.grid_user);
    }

    // ---- HV-050: nothing is ever written into a music folder

    /// Every file under a folder with its size, to prove a folder was left alone.
    fn tree_listing(d: &Path) -> Vec<(String, u64)> {
        let mut out = Vec::new();
        fn go(d: &Path, out: &mut Vec<(String, u64)>) {
            if let Ok(rd) = std::fs::read_dir(d) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        out.push((format!("{}/", p.to_string_lossy()), 0));
                        go(&p, out);
                    } else {
                        out.push((p.to_string_lossy().to_string(), e.metadata().map(|m| m.len()).unwrap_or(0)));
                    }
                }
            }
        }
        go(d, &mut out);
        out.sort();
        out
    }

    fn music_setup(tag: &str) -> (PathBuf, PathBuf, PathBuf, Vec<Entry>) {
        let root = std::env::temp_dir().join(format!("harvesta_hv050_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let music = root.join("Music");
        let album = root.join("Elsewhere").join("Album");
        let out = root.join("Documents");
        for d in [&music, &album, &out] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(music.join("a.mp3"), b"AAAA").unwrap();
        std::fs::write(album.join("b.mp3"), b"BBBBBB").unwrap();
        let entries = vec![Entry::new_file(&music.join("a.mp3")), Entry::new_file(&album.join("b.mp3"))];
        (root, music, out, entries)
    }

    #[test]
    fn music_folders_include_music_and_every_track_folder() {
        let (root, music, out, entries) = music_setup("folders");
        let folders = library::music_folders(&entries, &music);
        assert_eq!(folders.len(), 2, "{folders:?}");
        // the folder itself, below it, and below a track folder are inside; case and ".." do not matter
        assert!(library::inside_music_folder(&music, &folders).is_some());
        assert!(library::inside_music_folder(&music.join("new").join("deeper"), &folders).is_some());
        assert!(library::inside_music_folder(&root.join("Elsewhere").join("Album").join("x"), &folders).is_some());
        assert!(library::inside_music_folder(&root.join("elsewhere").join("ALBUM"), &folders).is_some());
        assert!(library::inside_music_folder(&out.join("..").join("Music").join("sub"), &folders).is_some());
        // outside: Documents, a sibling with the same prefix, the parent of a track folder
        assert!(library::inside_music_folder(&out, &folders).is_none());
        assert!(library::inside_music_folder(&root.join("Music2"), &folders).is_none());
        assert!(library::inside_music_folder(&root.join("Elsewhere"), &folders).is_none());
        let msg = library::check_outside(&music.join("Mixes"), &folders).unwrap_err();
        assert!(msg.contains("never writes into your music folders"), "{msg}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_older_collection_text_never_overwrites_a_newer_one() {
        let dir = std::env::temp_dir().join(format!("harvesta_collseq_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("collection.txt");
        // the autosave made its text first, the save on closing made a newer one
        let (old, new) = (next_seq(), next_seq());
        write_collection_to(&f, "#HARVESTA-COLLECTION
new
", new).unwrap();
        write_collection_to(&f, "#HARVESTA-COLLECTION
old
", old).unwrap();
        assert!(std::fs::read_to_string(&f).unwrap().ends_with("new
"), "the stale autosave overwrote the close");
        let newer = next_seq();
        write_collection_to(&f, "#HARVESTA-COLLECTION
newer
", newer).unwrap();
        assert!(std::fs::read_to_string(&f).unwrap().ends_with("newer
"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_into_a_music_folder_is_refused_and_writes_nothing() {
        let (root, music, out, entries) = music_setup("export");
        let folders = library::music_folders(&entries, &music);
        let before = tree_listing(&root);
        for dest in [music.clone(), music.join("Exports"), root.join("Elsewhere").join("Album")] {
            for (nml, copy) in [(false, false), (false, true), (true, true)] {
                let msg = run_export("Set", &entries, &dest, nml as usize, copy, 0, &folders, &mut |_| {});
                assert!(msg.contains("never writes into your music folders"), "{msg}");
            }
            let msg = save_webpage(&dest, "Set", "Set", &entries.iter().collect::<Vec<_>>(), &[], &folders);
            assert!(msg.contains("never writes into your music folders"), "{msg}");
        }
        assert_eq!(tree_listing(&root), before, "a refused export must leave every folder as it was");
        // outside the music folders it works, and the music folders are still untouched
        let music_before = (tree_listing(&music), tree_listing(&root.join("Elsewhere")));
        let msg = run_export("Set", &entries, &out, 0, true, 0, &folders, &mut |_| {});
        assert!(msg.starts_with("Exported 2 tracks"), "{msg}");
        assert!(out.join("Set").join("a.mp3").exists() && out.join("Set").join("Set.m3u").exists());
        let msg = save_webpage(&out, "Set", "Set", &entries.iter().collect::<Vec<_>>(), &[], &folders);
        assert!(msg.starts_with("Saved 2 tracks"), "{msg}");
        assert_eq!((tree_listing(&music), tree_listing(&root.join("Elsewhere"))), music_before);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_code_path_can_write_a_music_file() {
        // tag writing, Recycle Bin and file deletion are gone: the sources do not contain them
        let tags = include_str!("tags.rs");
        for bad in ["fs::write", "fs::rename", "fs::remove", "File::create", "harvesta-tmp"] {
            assert!(!tags.contains(bad), "tags.rs still has {bad}");
        }
        let logic = include_str!("browser_logic.rs");
        for bad in ["SendToRecycleBin", "tags::write", "fn recycle"] {
            assert!(!logic.contains(bad), "browser_logic.rs still has {bad}");
        }
        // an old settings file naming a tag mode: ignored, never saved again
        let p = BrowserPrefs::parse("tag_mode=all
");
        assert!(!p.text().lines().any(|l| l.starts_with("tag_mode=")));
    }

    #[test]
    fn nml_import_twice_keeps_one_set_of_cues() {
        let imp = parse_nml_collection(REAL_NML);
        let mut have: Vec<Entry> = Vec::new();
        for _ in 0..2 {
            for t in &imp.tracks {
                match have.iter_mut().find(|e| e.path == t.path) {
                    Some(e) => merge_nml_entry(e, t),
                    None => {
                        let mut e = Entry { path: t.path.clone(), ..Default::default() };
                        merge_nml_entry(&mut e, t);
                        have.push(e);
                    }
                }
            }
        }
        assert_eq!(have.len(), 267);
        let all: usize = have.iter().map(|e| e.cues.len()).sum();
        assert_eq!(all, 244);
        // the same hot cues, grid anchor, BPM, key and gain as in the file, for every track
        for (h, t) in have.iter().zip(&imp.tracks) {
            assert_eq!((&h.cues, &h.grid_markers, h.bpm, h.key, h.gain_db, h.grid_secs), (&t.cues, &t.grid_markers, t.bpm, t.key, t.gain_db, t.grid_secs));
        }
        // a track with none of it imports as before: no cues, grid, key or gain
        let plain = have.iter().find(|e| e.cues.is_empty()).expect("a track without cues");
        assert!(plain.grid_markers.is_empty() && plain.key.is_none() && plain.gain_db.is_none());
        // a track that kept its cues but lost its key gets it from the next import
        let mut own = Entry { path: imp.tracks[0].path.clone(), cues: vec![crate::grid::CuePoint::new(crate::grid::CueType::Cue, 9.0, 0.0)], ..Default::default() };
        let marea = imp.tracks.iter().find(|t| t.key.is_some()).unwrap();
        merge_nml_entry(&mut own, marea);
        assert_eq!((own.cues.len(), own.key, own.gain_db), (1, marea.key, marea.gain_db));
    }

    #[test]
    fn traktor_setup_is_found_read_only_and_listed() {
        let root = std::env::temp_dir().join(format!("harvesta_hv061_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ni = root.join("Native Instruments");
        for v in ["Traktor 3.4.0", "Traktor 3.11.1", "Maschine 2"] {
            std::fs::create_dir_all(ni.join(v)).unwrap();
        }
        // nothing to bring in yet
        assert_eq!(find_traktor_setup(&ni), None);
        let new = ni.join("Traktor 3.11.1");
        std::fs::write(new.join("collection.nml"), REAL_NML).unwrap();
        let tsi = Path::new(env!("CARGO_MANIFEST_DIR")).join("../reference/baseline/laptop/traktor-3.11.1/Traktor Settings.tsi");
        if let Ok(t) = std::fs::read(&tsi) {
            std::fs::write(new.join("Traktor Settings.tsi"), t).unwrap();
        }
        let stat = |f: &str| std::fs::metadata(new.join(f)).ok().map(|m| (m.len(), m.modified().ok()));
        let before = (stat("collection.nml"), stat("Traktor Settings.tsi"));
        let s = find_traktor_setup(&ni).expect("found");
        assert_eq!(s.folder, new, "the newest Traktor folder wins over 3.4.0");
        assert_eq!((s.tracks, s.playlists), (267, 6));
        assert_eq!(s.x1, tsi.is_file());
        assert!(s.lines()[0].starts_with("267 tracks"));
        // the scan wrote nothing
        assert_eq!(before, (stat("collection.nml"), stat("Traktor Settings.tsi")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn itunes_metadata_import() {
        let xml = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Tracks</key><dict>\
<key>10</key><dict><key>Track ID</key><integer>10</integer><key>Name</key><string>One</string><key>Artist</key><string>A &amp; B</string><key>Genre</key><string>House</string><key>Comments</key><string>nice</string><key>Grouping</key><string>warm-up</string><key>Rating</key><integer>80</integer><key>Album Rating</key><integer>20</integer><key>Play Count</key><integer>7</integer><key>Play Date UTC</key><date>2026-10-19T03:04:05Z</date><key>Date Added</key><date>2021-11-03T01:00:00Z</date><key>Track Number</key><integer>3</integer><key>Year</key><integer>2020</integer><key>BPM</key><integer>124</integer><key>Total Time</key><integer>300000</integer><key>Location</key><string>file://localhost/C:/Users/x/Music/one.mp3</string></dict>\
<key>11</key><dict><key>Track ID</key><integer>11</integer><key>Name</key><string>Two</string><key>Location</key><string>file://localhost/C:/Users/x/Music/two.mp3</string></dict>\
<key>12</key><dict><key>Track ID</key><integer>12</integer><key>Name</key><string>Three</string><key>Location</key><string>file://localhost/C:/Users/x/Music/three.mp3</string></dict>\
</dict><key>Playlists</key><array><dict><key>Name</key><string>Library</string><key>Master</key><true/></dict>\
<dict><key>Name</key><string>Friday</string><key>Playlist Items</key><array><dict><key>Track ID</key><integer>12</integer></dict><dict><key>Track ID</key><integer>10</integer></dict><dict><key>Track ID</key><integer>11</integer></dict></array></dict></array></dict></plist>";
        let lib = parse_itunes(xml).expect("parsed");
        assert_eq!(lib.tracks.len(), 3);
        let t = &lib.tracks[0];
        assert_eq!((t.rating, t.play_count, t.track_no), (4, 7, 3));
        assert_eq!((t.comment.as_str(), t.grouping.as_str(), t.genre.as_str(), t.artist.as_str()), ("nice", "warm-up", "House", "A & B"));
        assert_eq!((t.last_played.as_str(), t.date_added.as_str(), t.release_date.as_str()), ("2026-10-19", "2021-11-03", "2020-01-01"));
        assert_eq!(lib.tracks[1].rating, 0);
        // playlists keep their order, the master list is left out
        assert_eq!(lib.playlists, vec![("Friday".to_string(), vec![2, 0, 1])]);
        // applying: empty fields fill, what the entry already has stays
        let mut e = Entry { path: Some(t.path.clone()), comment: "mine".into(), rating: 0, play_count: 9, ..Default::default() };
        apply_itunes(&mut e, t);
        assert_eq!((e.rating, e.play_count, e.comment.as_str(), e.comment2.as_str(), e.genre.as_str()), (4, 9, "mine", "warm-up", "House"));
        assert_eq!((e.last_played.as_str(), e.import_date.as_str(), e.track_no, e.bpm), ("2026-10-19", "2021-11-03", 3, Some(124.0)));
        let mut rated = Entry { rating: 2, ..Default::default() };
        apply_itunes(&mut rated, t);
        assert_eq!(rated.rating, 2);
    }

    #[test]
    fn trak_remix_set_and_stem_files() {
        let t = "<NML VERSION=\"19\"><REMIXSET><DECK><SLOT><LOCATION DIR=\"/:Users/:x/:Music/:\" FILE=\"loop a.wav\" VOLUME=\"C:\"></LOCATION></SLOT><SLOT><LOCATION DIR=\"/:Users/:x/:Music/:\" FILE=\"loop b.wav\" VOLUME=\"C:\"></LOCATION></SLOT><SLOT><LOCATION DIR=\"/:Users/:x/:Music/:\" FILE=\"loop a.wav\" VOLUME=\"C:\"></LOCATION></SLOT></DECK></REMIXSET></NML>";
        assert_eq!(parse_trak(t), vec![PathBuf::from(r"C:\Users\x\Music\loop a.wav"), PathBuf::from(r"C:\Users\x\Music\loop b.wav")]);
        assert!(parse_trak("not xml").is_empty());
        assert!(library::is_audio(Path::new(r"C:\m\Song.STEM.mp4")) && library::is_stem_file(Path::new("a.stem.m4a")));
        assert!(!library::is_stem_file(Path::new("a.mp4")) && !library::is_audio(Path::new("a.mp4")));
    }
}
