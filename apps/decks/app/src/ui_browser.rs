//! The browser, laid out like the original's (manual lines 1598-1635): Preview Player, search
//! field, Browser Tree and cover artwork on the left; Favorites, the track list, the track info
//! bar and the status bar on the right. Drag and drop, context menus and inline editing work as
//! the manual's "Working with Playlists" and "Managing Your Track Collection" chapters describe.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use eframe::egui::{self, Align2, Color32, CornerRadius, Id, LayerId, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::app::{App, View, deck_name};
use crate::collection::{self as coll, FAV_SLOTS, NodeKind};
use crate::dropin::{self, DropOn};
use crate::engine::{Engine, NDECKS};
use crate::library::{self, COLORS, Col, Source};
use crate::ui_dialogs::{Confirm, FileReq, NameAction};
use crate::wave::fmt_time;
use crate::widgets::*;

/// The orange line that shows where dropped tracks go (manual line 3650).
pub const INSERT_ORANGE: Color32 = Color32::from_rgb(240, 140, 20);
const TREE_W: f32 = 228.0;
/// The tree column with its margins (Traktor x 3-246), and the black line after it (247-248).
const TREE_COL_W: f32 = 244.0;
const COL_LINE: f32 = 2.0;
/// The black frame of the window round the browser.
const FRAME: f32 = 3.0;
/// Under the browser the black frame is 9 px (Traktor 2111-2119 in a 2120 px window).
const FRAME_BOTTOM: f32 = 9.0;
/// Tree and favorites text (#c4c4c4).
const TREE_TEXT: Color32 = Color32::from_rgb(0xc4, 0xc4, 0xc4);
const STATUS_FONT: f32 = 14.0;
const STATUS_TEXT: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
/// Browser background, and the status bar under the list (Traktor: 32 px under a #060606 line).
const BROWSER_BG: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
const STATUS_H: f32 = 33.0;
/// Tree rows are 26 px high with coloured icons.
const TREE_ROW: f32 = 26.0;
/// Favorites: two rows of six slots, 26 px each. Search field above the tree: 28 px.
const FAV_ROW: f32 = 26.0;
const SEARCH_H: f32 = 28.0;
const PREVIEW_H: f32 = 42.0;
/// Selected row of the track list (#253b5b), its header row (20 px, #262626) and header text (#8a8a8a).
const LIST_SELECT: Color32 = Color32::from_rgb(37, 59, 91);
const HEAD_H: f32 = 20.0;
const HEAD_BG: u8 = 38;
const HEAD_TEXT: u8 = 138;
/// Row text and header text sizes: cap heights of about 11 px and 8 px.
const HEAD_FONT: f32 = 11.0;
/// Resolution of the list's cover thumbnails (decoded on the cover worker, cached as textures).
const LIST_COVER_PX: u32 = 128;

/// Traktor's track menu, top to bottom ("-" is a separator). Harvesta's own items follow in
/// `TRACK_MENU_EXTRAS`.
pub const TRACK_MENU: &[&str] = &[
    "Edit",
    "Color",
    "-",
    "Load into Track Deck A",
    "Load into Track Deck B",
    "Load into Track Deck C",
    "Load into Track Deck D",
    "-",
    "Generate Stems",
    "Remove Stems",
    "-",
    "Set Type To Track",
    "Set Type To One-Shot Sample",
    "Set Type To Looped Sample",
    "-",
    "Reset Played-State",
    "-",
    "Import Cover",
    "Delete Cover",
    "-",
    "Relocate",
    "Analyze",
    "Enable Analysis Lock",
    "Disable Analysis Lock",
    "-",
    "Show Track In Explorer",
    "-",
    "Search in Playlists",
    "-",
    "Check Consistency",
    "-",
    "Delete from Collection",
    "-",
    "Append to Preparation List",
    "Add as Next to Preparation List",
];

/// Items Traktor's track menu does not have; shown below its items.
pub const TRACK_MENU_EXTRAS: &[&str] = &["Preview", "Restore AutoGain", "BPM Lock", "BPM Unlock", "Import to Collection", "Delete from Playlist", "Select All"];

/// Menu of the Track Collection node.
pub const COLLECTION_MENU: &[&str] = &[
    "Save Collection",
    "-",
    "Check Consistency",
    "-",
    "Import Music Folders",
    "Import another Collection…",
    "Add Music Folder…",
    "Import Playlist…",
    "-",
    "Export the Collection…",
    "Save as Webpage…",
    "-",
    "Reset Played-State",
    "Analyze",
    "Enable Analysis Lock",
    "Disable Analysis Lock",
    "-",
    "Select All",
    "-",
    "Find Moved Music…",
    "Clear Collection…",
];

/// Menu of a playlist: Traktor's order; Restore AutoGain is Harvesta's own.
pub const PLAYLIST_MENU: &[&str] = &[
    "Rename Playlist",
    "Duplicate Playlist",
    "-",
    "Consolidate Playlist",
    "Remove Duplicates from Playlist",
    "-",
    "Export Playlist…",
    "Save as Webpage…",
    "-",
    "Clear Playlist",
    "Delete Playlist",
    "-",
    "Select as Preparation List",
    "-",
    "Reset Played-State",
    "Analyze",
    "Select All",
    "-",
    "Restore AutoGain",
    "Make stems for this playlist",
    "Export Stems…",
];

/// What decides which items of the track menu show.
#[derive(Clone, Copy, Debug)]
pub struct TrackMenuState {
    /// Decks that get a "Load into Track Deck" item (2 or 4).
    pub decks: usize,
    pub in_playlist: bool,
    pub any_unlocked: bool,
    pub any_locked: bool,
    /// Some selected track is not in the Track Collection yet.
    pub any_outside: bool,
}

/// The visible items of the track menu, separators included (none doubled, first or last).
pub fn track_menu_items(st: &TrackMenuState) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let push = |out: &mut Vec<&'static str>, it: &'static str| {
        if it == "-" && matches!(out.last(), None | Some(&"-")) {
            return;
        }
        out.push(it);
    };
    for &it in TRACK_MENU {
        let deck = it.strip_prefix("Load into Track Deck ").and_then(|l| l.bytes().next()).map(|b| (b - b'A') as usize);
        if deck.map(|d| d >= st.decks).unwrap_or(false) {
            continue;
        }
        push(&mut out, it);
    }
    push(&mut out, "-");
    for &it in TRACK_MENU_EXTRAS {
        let show = match it {
            "BPM Lock" => st.any_unlocked,
            "BPM Unlock" => st.any_locked,
            "Import to Collection" => st.any_outside,
            "Delete from Playlist" => st.in_playlist,
            _ => true,
        };
        if show {
            push(&mut out, it);
        }
    }
    while out.last() == Some(&"-") {
        out.pop();
    }
    out
}

/// Columns of the header menu in Traktor's order: alphabetical by menu name. Lock and Deck
/// Letter belong to "Icons"; Gain and the History columns are not Traktor menu entries.
pub fn column_menu_cols() -> Vec<Col> {
    let mut v: Vec<Col> = library::ALL_COLS.iter().copied().filter(|c| !c.history_only() && !matches!(c, Col::Lock | Col::DeckLetter | Col::Gain)).collect();
    v.sort_by(|a, b| a.menu_name().cmp(b.menu_name()));
    v
}

/// What is being dragged inside the browser.
#[derive(Clone, Debug)]
pub enum Drag {
    /// Tracks from the list, and the list they came from.
    Tracks(Vec<usize>, View),
    /// A Browser Tree item (onto a Favorite slot, or a playlist onto a folder).
    Tree(View),
}

/// Places something can be dropped on.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Tree(View),
    Fav(usize),
    /// Insert before this row of the track list.
    List(usize),
    Deck(usize),
    Preview,
}

/// Drawing state of the browser.
#[derive(Default)]
pub struct BrowserUi {
    pub drag: Option<Drag>,
    targets: Vec<(Rect, Target)>,
    /// Deck areas of this frame (drop a track on a deck to load it); set by the deck drawing.
    pub deck_rects: [Option<Rect>; NDECKS],
    subdirs: HashMap<PathBuf, Vec<PathBuf>>,
    drives: Option<Vec<PathBuf>>,
    /// Artists, releases, labels and genres of the collection (with the generation they are for).
    groups: Option<(u64, [Vec<String>; 4])>,
    archive: Option<Vec<PathBuf>>,
    inline_focus: bool,
    /// List > Search (HV-054): the search field takes the keyboard on the next frame.
    pub search_focus: bool,
    select_all: bool,
    /// Sideways scroll of the track list in pixels (columns keep their widths, as in Traktor).
    list_hscroll: f32,
    /// Overview stripes shown in the list's PREVIEW column (by entry key).
    list_stripes: HashMap<String, Option<Vec<[u8; 4]>>>,
    /// Total file size of the listed tracks, for the status bar: (key of the list, megabytes).
    size_cache: Option<(u64, f64)>,
    /// rc.40: the sum being worked out on a worker thread (key of the list, the answer).
    size_job: Option<(u64, std::sync::mpsc::Receiver<f64>)>,
    /// The previewed track's overview stripe.
    pub preview_stripe: Option<(usize, Vec<[u8; 4]>)>,
    /// The Preview Player starts playing when its track has loaded.
    pub preview_autoplay: bool,
    /// Selected row of Preferences > File Management > Music Folders.
    pub music_folder_sel: Option<usize>,
    /// Browser font face installed in the context (HV-057): the name asked for and whether it loaded.
    face_loaded: Option<(String, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Collection,
    Folder,
    Playlist,
    Prep,
    Smart,
    History,
    Explorer,
    Drive,
    Recordings,
    ITunes,
    Archive,
    Tag,
    Demo,
}

pub(crate) struct TItem {
    depth: usize,
    label: String,
    pub(crate) view: View,
    icon: Icon,
    /// Key in `lib.expanded` when the item can be opened.
    pub(crate) exp: Option<String>,
}

/// What the Browser Tree is built from: the open folders and the cached lists (`tree_items`).
pub(crate) struct TreeSrc<'a> {
    pub expanded: &'a HashSet<String>,
    pub tree: &'a coll::Playlists,
    /// Artists, releases, labels and genres.
    pub groups: &'a [Vec<String>; 4],
    pub music_folders: &'a [PathBuf],
    pub drives: &'a [PathBuf],
    pub archive: &'a [PathBuf],
    /// iTunes' playlist names.
    pub itunes: &'a [String],
}

/// A folder's sub-folders (hidden and system ones left out), read once and cached.
fn subdirs_cached(cache: &mut HashMap<PathBuf, Vec<PathBuf>>, p: &std::path::Path) -> Vec<PathBuf> {
    if let Some(v) = cache.get(p) {
        return v.clone();
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(p)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|x| x.is_dir())
                .filter(|x| x.file_name().map(|n| !n.to_string_lossy().starts_with(['.', '$'])).unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|x| x.to_string_lossy().to_lowercase());
    cache.insert(p.to_path_buf(), v.clone());
    v
}

type Subdirs<'a> = dyn FnMut(&std::path::Path) -> Vec<PathBuf> + 'a;

fn push_dir(v: &mut Vec<TItem>, src: &TreeSrc, subdirs: &mut Subdirs, p: PathBuf, depth: usize, drive: bool) {
    let key = format!("dir:{}", p.to_string_lossy());
    let label = if drive { p.to_string_lossy().to_string() } else { p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string_lossy().to_string()) };
    let open = src.expanded.contains(&key);
    v.push(TItem { depth, label, view: View::Dir(p.clone()), icon: if drive { Icon::Drive } else { Icon::Folder }, exp: Some(key) });
    if open && depth < 14 {
        for s in subdirs(&p) {
            push_dir(v, src, subdirs, s, depth + 1, false);
        }
    }
}

fn push_nodes(v: &mut Vec<TItem>, src: &TreeSrc, nodes: &[coll::Node], depth: usize) {
    for n in nodes {
        let (icon, exp) = match &n.kind {
            NodeKind::Folder(_) => (Icon::Folder, Some(format!("node:{}", n.id))),
            NodeKind::Smart(_) => (Icon::Smart, None),
            NodeKind::Playlist(_) if Some(n.id) == src.tree.prep => (Icon::Prep, None),
            NodeKind::Playlist(_) => (Icon::Playlist, None),
        };
        let open = exp.as_ref().map(|k| src.expanded.contains(k)).unwrap_or(false);
        v.push(TItem { depth, label: n.name.clone(), view: View::Node(n.id), icon, exp });
        if let (true, NodeKind::Folder(c)) = (open, &n.kind) {
            push_nodes(v, src, c, depth + 1);
        }
    }
}

/// The Browser Tree's rows, top to bottom, as the tree draws them (`subdirs` lists a folder).
pub(crate) fn tree_items(src: &TreeSrc, subdirs: &mut Subdirs) -> Vec<TItem> {
    let mut v = Vec::new();
    let ex = |k: &str| src.expanded.contains(k);
    let item = |depth: usize, label: &str, view: View, icon: Icon, exp: Option<&str>| TItem { depth, label: label.to_string(), view, icon, exp: exp.map(|s| s.to_string()) };
    v.push(item(0, "Track Collection", View::Collection, Icon::Collection, Some("collection")));
    if ex("collection") {
        v.push(item(1, "All Tracks", View::AllTracks, Icon::Playlist, None));
        // HV-058: as Traktor's (manual: Track Collection > All Remix Sets, after All Tracks)
        v.push(item(1, "All Remix Sets", View::RemixSets, Icon::Folder, None));
        v.push(item(1, "Loops", View::Loops, Icon::Folder, None));
        let names = ["Artists", "Releases", "Labels", "Genres"];
        let views = [View::Artists, View::Releases, View::Labels, View::Genres];
        for g in 0..4 {
            let key = names[g].to_lowercase();
            v.push(item(1, names[g], views[g].clone(), Icon::Folder, Some(&key)));
            if ex(&key) {
                for s in &src.groups[g] {
                    let view = match g {
                        0 => View::Artist(s.clone()),
                        1 => View::Release(s.clone()),
                        2 => View::Label(s.clone()),
                        _ => View::Genre(s.clone()),
                    };
                    v.push(TItem { depth: 2, label: s.clone(), view, icon: Icon::Tag, exp: None });
                }
            }
        }
        v.push(item(1, "Demo Tracks", View::Demos, Icon::Demo, None));
    }
    v.push(item(0, "Playlists", View::Playlists, Icon::Folder, Some("playlists")));
    if ex("playlists") {
        push_nodes(&mut v, src, &src.tree.root, 1);
    }
    // HV-058: the streaming node, where Traktor 4.4.1 puts it (signed out: "Beatport (Preview)", between
    // Playlists and the Explorer; reference/visual/review.md 4.V8) with the manual's sub-folders; they
    // stay empty here
    for (i, name) in coll::LINK_SERVICES.iter().enumerate() {
        let key = format!("link{i}");
        v.push(item(0, name, View::Link(i as u8), Icon::Folder, Some(&key)));
        if ex(&key) {
            for (f, sub) in coll::LINK_FOLDERS.iter().enumerate() {
                v.push(item(1, sub, View::LinkFolder(i as u8, f as u8), Icon::Playlist, None));
            }
        }
    }
    v.push(item(0, "Explorer", View::Explorer, Icon::Explorer, Some("explorer")));
    if ex("explorer") {
        v.push(item(1, "Music Folders", View::MusicFolders, Icon::Folder, Some("musicfolders")));
        if ex("musicfolders") {
            for f in src.music_folders {
                push_dir(&mut v, src, subdirs, f.clone(), 2, false);
            }
        }
        for d in src.drives {
            push_dir(&mut v, src, subdirs, d.clone(), 1, true);
        }
        v.push(item(1, "Archive", View::Archive, Icon::Archive, Some("archive")));
        if ex("archive") {
            for f in src.archive {
                v.push(TItem { depth: 2, label: archive_label(f), view: View::ArchiveFile(f.clone()), icon: Icon::History, exp: None });
            }
        }
    }
    v.push(item(0, "Audio Recordings", View::Recordings, Icon::Recordings, None));
    v.push(item(0, "iTunes", View::ITunes, Icon::ITunes, Some("itunes")));
    if ex("itunes") {
        for (i, n) in src.itunes.iter().enumerate() {
            v.push(TItem { depth: 1, label: n.clone(), view: View::ITunesList(i), icon: Icon::Playlist, exp: None });
        }
    }
    v.push(item(0, "History", View::History, Icon::History, None));
    v
}

/// Does the status bar's right side (the library summary, analysis and stems progress) show next to a message? A message
/// (`has_message`, `left_w` wide) has priority: when it and the summary (`right_w`) do not both fit in `width`, the summary
/// is left out while the message shows. Without a message the summary always shows.
/// `text` cut to fit `max_w` (as `measure` sizes it): whole words and a "…", never a word cut in two (unless
/// the first word alone is wider than the room); `text` itself when it fits.
pub fn fit_status(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let ends: Vec<usize> = text.match_indices(' ').map(|(i, _)| i).collect();
    for &e in ends.iter().rev() {
        let head = text[..e].trim_end_matches([',', ';', ':', '.', ' ']);
        let cand = format!("{head}…");
        if !head.is_empty() && measure(&cand) <= max_w {
            return cand;
        }
    }
    // not even the first word fits: letters, as the last resort
    let mut out: String = text.chars().take(1).collect();
    for c in text.chars().skip(1) {
        let cand = format!("{out}{c}…");
        if measure(&cand) > max_w {
            break;
        }
        out.push(c);
    }
    format!("{out}…")
}

pub fn status_shows_summary(width: f32, left_w: f32, right_w: f32, has_message: bool) -> bool {
    !has_message || left_w + right_w + 24.0 <= width
}

/// Right side of the status bar, Traktor's wording: "13 songs, 29.7 mins, 64.1 MB".
pub fn status_counts(songs: usize, seconds: f64, megabytes: Option<f64>) -> String {
    let mut s = format!("{songs} {}, {:.1} mins", if songs == 1 { "song" } else { "songs" }, seconds / 60.0);
    if let Some(mb) = megabytes {
        s.push_str(&format!(", {mb:.1} MB"));
    }
    s
}

/// Per-row data for drawing cells.
struct RowInfo {
    i: usize,
    k: usize,
    pos: Option<usize>,
    tc: Color32,
    fs: f32,
    letters: Vec<(usize, bool)>,
    in_prep: bool,
    hist: bool,
    ref_key: Option<u8>,
    hovered: bool,
    /// The row is selected: its text is drawn bold.
    bold: bool,
}

/// Width of a text column in Traktor's default list (reference/visual/traktor-4.4.1/05-layouts/
/// essential.png: title 253, artist 235, comment 220, label 161, genre 150, including the 1 px
/// line after each). The list never stretches past these; a narrower list shrinks them.
fn col_full(c: Col) -> f32 {
    match c {
        Col::Title => 253.0,
        Col::Artist => 235.0,
        Col::Comment | Col::Release | Col::FileName => 220.0,
        Col::Label => 161.0,
        Col::Genre => 150.0,
        Col::FilePath => 300.0,
        Col::Lyrics => 200.0,
        _ => 150.0,
    }
}

/// Width (or minimum width) and share of the free space for each column.
fn col_spec(c: Col, row_h: f32) -> (f32, f32) {
    match c {
        Col::Status => (41.0, 0.0),
        Col::Index => (35.0, 0.0),
        Col::Lock => (26.0, 0.0),
        Col::DeckLetter => (76.0, 0.0),
        Col::Cover => (cover_w(row_h) + 6.0, 0.0),
        Col::Title => (80.0, 2.5),
        Col::Artist => (70.0, 2.3),
        Col::Release | Col::Comment | Col::FileName => (60.0, 2.0),
        Col::Label => (50.0, 1.5),
        Col::Genre => (50.0, 1.4),
        Col::Mix | Col::Remixer | Col::Producer | Col::Comment2 => (50.0, 1.2),
        Col::CatalogNo | Col::ReleaseDate | Col::LastPlayed | Col::ImportDate => (78.0, 0.0),
        Col::TrackNo | Col::PlayCount | Col::Deck => (44.0, 0.0),
        Col::Bpm => (59.0, 0.0),
        Col::Key => (41.0, 0.0),
        Col::KeyText => (60.0, 0.0),
        Col::Time => (48.0, 0.0),
        Col::Rating => (74.0, 0.0),
        Col::Color => (46.0, 0.0),
        Col::Analyzed => (80.0, 0.0),
        Col::FilePath => (80.0, 2.0),
        Col::Lyrics => (80.0, 1.5),
        Col::Preview => (150.0, 0.0),
        Col::Bitrate => (66.0, 0.0),
        Col::Gain => (58.0, 0.0),
        Col::StartTime => (64.0, 0.0),
        Col::Duration => (58.0, 0.0),
    }
}

/// Width of the cover art in a list row: 75 px at Traktor's 40 px rows, in proportion otherwise.
fn cover_w(row_h: f32) -> f32 {
    (row_h * 75.0 / 40.0).round().max(8.0)
}

/// Where a column goes when it is switched on: Traktor's default order first, then the others.
fn col_rank(c: Col) -> usize {
    coll::DEFAULT_COLS
        .iter()
        .position(|d| *d == c)
        .or_else(|| library::ALL_COLS.iter().position(|d| *d == c).map(|p| p + coll::DEFAULT_COLS.len()))
        .unwrap_or(usize::MAX)
}

/// The part of a `tex`-sized picture that fills a `target`-sized rectangle without stretching
/// (scaled to cover, centred, the overflow cropped), as UV coordinates.
fn cover_uv(tex: egui::Vec2, target: egui::Vec2) -> Rect {
    if tex.x <= 0.0 || tex.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let (ta, ra) = (tex.x / tex.y, target.x / target.y);
    if ra > ta {
        // target is wider than the picture: crop top and bottom
        let h = ta / ra;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    } else {
        let w = ra / ta;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    }
}

/// Column x offsets and widths. Like Traktor the columns keep their widths whatever the list's
/// width: a wide list leaves the rest empty, a narrow one scrolls sideways.
fn layout_cols(cols: &[Col], row_h: f32) -> Vec<(f32, f32)> {
    let mut x = 0.0;
    cols.iter()
        .map(|c| {
            let (min, f) = col_spec(*c, row_h);
            let wd = if f > 0.0 { col_full(*c).max(min) } else { min };
            let r = (x, wd);
            x += wd;
            r
        })
        .collect()
}

pub fn mi(ui: &mut Ui, text: &str) -> bool {
    let c = ui.button(text).clicked();
    if c {
        ui.close();
    }
    c
}

fn mi_on(ui: &mut Ui, on: bool, text: &str) -> bool {
    let c = ui.add_enabled(on, egui::Button::new(text)).clicked();
    if c {
        ui.close();
    }
    c
}

fn draw_tree_icon(p: &egui::Painter, c: Pos2, icon: Icon, col: Color32) {
    let s = Stroke::new(1.0, col);
    match icon {
        Icon::Collection => {
            // Traktor: a stack of three layers, 6, 10 and 12 px wide (the lower two 1 px and 8 px tall)
            p.rect_filled(Rect::from_min_size(c + vec2(-3.0, -6.0), vec2(6.0, 1.0)), CornerRadius::ZERO, col);
            p.rect_filled(Rect::from_min_size(c + vec2(-5.0, -4.0), vec2(10.0, 1.0)), CornerRadius::ZERO, col);
            p.rect_filled(Rect::from_min_size(c + vec2(-6.0, -2.0), vec2(12.0, 8.0)), CornerRadius::ZERO, col);
        }
        Icon::Folder | Icon::Archive => {
            p.rect_stroke(Rect::from_center_size(c + vec2(0.0, 1.0), vec2(12.0, 8.0)), CornerRadius::from(1.0), s, StrokeKind::Inside);
            p.rect_filled(Rect::from_min_size(c + vec2(-6.0, -5.0), vec2(5.0, 2.0)), CornerRadius::ZERO, col);
            if icon == Icon::Archive {
                p.line_segment([c + vec2(-3.0, 1.0), c + vec2(3.0, 1.0)], s);
            }
        }
        Icon::Playlist | Icon::Smart => {
            for k in 0..3 {
                let y = c.y - 3.0 + k as f32 * 3.0;
                p.line_segment([pos2(c.x - 5.0, y), pos2(c.x + if icon == Icon::Smart && k == 2 { 1.0 } else { 5.0 }, y)], s);
            }
            if icon == Icon::Smart {
                p.circle_stroke(c + vec2(4.0, 3.0), 2.2, s);
            }
        }
        Icon::Prep => draw_diamond(p, c, 5.0, PRELISTEN),
        Icon::History => {
            p.circle_stroke(c, 5.0, s);
            p.line_segment([c, c + vec2(0.0, -3.5)], s);
            p.line_segment([c, c + vec2(2.5, 0.0)], s);
        }
        Icon::Explorer | Icon::Drive => {
            p.rect_stroke(Rect::from_center_size(c, vec2(12.0, 8.0)), CornerRadius::from(1.0), s, StrokeKind::Inside);
            if icon == Icon::Drive {
                p.circle_filled(c + vec2(3.5, 1.5), 1.0, col);
            } else {
                p.line_segment([c + vec2(-3.0, 5.0), c + vec2(3.0, 5.0)], s);
            }
        }
        Icon::Recordings => {
            p.circle_stroke(c, 5.0, s);
            p.circle_filled(c, 2.5, Color32::from_rgb(220, 40, 40));
        }
        Icon::ITunes => {
            p.circle_filled(c + vec2(-2.0, 3.0), 2.2, col);
            p.line_segment([c + vec2(0.0, 3.0), c + vec2(0.0, -5.0)], s);
            p.line_segment([c + vec2(0.0, -5.0), c + vec2(4.0, -3.0)], s);
        }
        Icon::Tag => {
            p.circle_filled(c, 2.0, col);
        }
        Icon::Demo => {
            let pts = vec![c + vec2(-3.0, -4.5), c + vec2(4.5, 0.0), c + vec2(-3.0, 4.5)];
            p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
    }
}

/// Tree icon colours: folders and the Explorer in blue, the rest light grey.
fn icon_color(icon: Icon) -> Color32 {
    match icon {
        Icon::Folder | Icon::Archive | Icon::Demo | Icon::Drive => Color32::from_rgb(62, 140, 222),
        Icon::Explorer | Icon::ITunes => Color32::from_rgb(70, 150, 230),
        Icon::Prep => PRELISTEN,
        Icon::Tag => grey(130),
        Icon::Collection => grey(215),
        _ => grey(170),
    }
}

/// A ring made of dots (the "not assigned" Favorites placeholder).
fn draw_dotted_ring(p: &egui::Painter, c: Pos2, r: f32, col: Color32) {
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        p.circle_filled(c + vec2(a.cos(), a.sin()) * r, 0.9, col);
    }
}

fn draw_check(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    p.line_segment([c + vec2(-3.5, 0.0), c + vec2(-1.0, 3.0)], s);
    p.line_segment([c + vec2(-1.0, 3.0), c + vec2(4.0, -3.5)], s);
}

/// HV-081: four short bars, the stems mark of a song whose stems are ready.
/// HV-098: what the track list draws for a song's stems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StemCell {
    /// The stems mark.
    Ready,
    /// A hollow mark and its place in the queue (1 = next).
    Queued(usize),
    /// A progress bar and its share done (0..1).
    Running(f32),
}

pub(crate) fn stem_cell(s: &crate::stemjobs::StemStatus) -> Option<StemCell> {
    use crate::stemjobs::StemStatus;
    match *s {
        StemStatus::None => None,
        StemStatus::Ready => Some(StemCell::Ready),
        StemStatus::Queued { position } => Some(StemCell::Queued(position.max(1))),
        StemStatus::Running { pct, .. } => Some(StemCell::Running(if pct.is_finite() { pct.clamp(0.0, 1.0) } else { 0.0 })),
    }
}

fn draw_stems_mark(p: &egui::Painter, c: Pos2, bright: bool) {
    for (k, col) in crate::stemdeck::STEM_COLORS.iter().enumerate() {
        let x = c.x - 4.5 + k as f32 * 3.0;
        let col = if bright { *col } else { col.gamma_multiply(0.75) };
        p.line_segment([pos2(x, c.y - 4.0), pos2(x, c.y + 4.0)], Stroke::new(1.6, col));
    }
}

fn draw_lock(p: &egui::Painter, c: Pos2, col: Color32) {
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, 1.5), vec2(7.0, 5.0)), CornerRadius::from(1.0), col);
    p.circle_stroke(c + vec2(0.0, -1.5), 2.3, Stroke::new(1.2, col));
}

pub fn draw_diamond(p: &egui::Painter, c: Pos2, r: f32, col: Color32) {
    let pts = vec![c + vec2(0.0, -r), c + vec2(r, 0.0), c + vec2(0.0, r), c + vec2(-r, 0.0)];
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

fn draw_magnifier(p: &egui::Painter, c: Pos2, col: Color32) {
    // Traktor's lens sits up and right of the handle, which runs down and to the left
    p.circle_stroke(c, 3.8, Stroke::new(1.5, col));
    p.line_segment([c + vec2(-3.3, 3.3), c + vec2(-8.5, 8.8)], Stroke::new(1.5, col));
}

/// "history_2026-11-03_20-15-07.m3u" -> "2026-11-03 20:15:07".
fn archive_label(p: &std::path::Path) -> String {
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match stem.strip_prefix("history_").and_then(|s| s.split_once('_')) {
        Some((d, t)) => format!("{d} {}", t.replace('-', ":")),
        None => stem,
    }
}

fn unique(v: Vec<usize>) -> Vec<usize> {
    let mut seen = HashSet::new();
    v.into_iter().filter(|i| seen.insert(*i)).collect()
}

impl App {
    // ------------------------------------------------------------ views

    /// Select a Browser Tree item.
    pub fn set_view(&mut self, v: View) {
        // HV-112: opening Preparation counts the songs with an older analysis again
        if matches!(v, View::Node(id) if self.lib.tree.prep == Some(id)) && self.lib.reanalyse.progress.is_none() {
            self.lib.reanalyse.count = None;
            if self.lib.reanalyse.waves.is_none() {
                self.lib.reanalyse.waves_missing = None;
            }
        }
        if v == View::Recordings {
            self.refresh_recordings();
        }
        if v == View::MusicFolders && !self.scanning && !self.lib.prefs.music_folders.is_empty() {
            // selecting Music Folders scans them for new files (manual line 4018)
            let dirs = self.lib.prefs.music_folders.clone();
            let ctx = self.ctx.clone();
            self.import_folders(dirs, &ctx);
        }
        if self.lib.sort.0.history_only() && !v.is_history() {
            self.lib.sort = (Col::Index, true);
        }
        if self.view != v {
            self.lib.sel.clear();
            self.lib.anchor = None;
            self.lib.inline = None;
        }
        self.view = v;
    }

    pub fn view_name(&self, v: &View) -> String {
        match v {
            View::Collection => "Track Collection".into(),
            View::AllTracks => "All Tracks".into(),
            View::Artists => "Artists".into(),
            View::Releases => "Releases".into(),
            View::Labels => "Labels".into(),
            View::Genres => "Genres".into(),
            View::Artist(s) | View::Release(s) | View::Label(s) | View::Genre(s) => s.clone(),
            View::Demos => "Demo Tracks".into(),
            View::Playlists => "Playlists".into(),
            View::Node(id) => {
                let name = self.lib.tree.find(*id).map(|n| n.name.clone()).unwrap_or_default();
                if self.lib.tree.prep != Some(*id) {
                    return name;
                }
                // HV-112: how many songs need what
                let counts = [(self.stem_job_files().len(), "stems"), (self.lib.needs.count(coll::NEED_ANALYSIS), "not analysed"), (self.lib.needs.count(coll::NEED_TAGS), "missing tags")];
                let parts: Vec<String> = counts.iter().filter(|c| c.0 > 0).map(|c| format!("{} {}", c.0, c.1)).collect();
                if parts.is_empty() { name } else { format!("{name} ({})", parts.join(" · ")) }
            }
            View::Explorer => "Explorer".into(),
            View::MusicFolders => "Music Folders".into(),
            View::Dir(p) => p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string_lossy().to_string()),
            View::Archive => "Archive".into(),
            View::ArchiveFile(p) => archive_label(p),
            View::Recordings => "Audio Recordings".into(),
            View::ITunes => "iTunes".into(),
            View::ITunesList(i) => self.lib.itunes.as_ref().and_then(|l| l.playlists.get(*i)).map(|p| p.0.clone()).unwrap_or_else(|| "iTunes playlist".into()),
            View::History => "History".into(),
            View::RemixSets => "All Remix Sets".into(),
            View::Loops => "Loops".into(),
            View::Link(i) => coll::LINK_SERVICES[*i as usize].into(),
            View::LinkFolder(_, f) => coll::LINK_FOLDERS[*f as usize].into(),
        }
    }

    /// The view a Favorites slot points at ("prep" follows the Preparation list).
    pub fn fav_view(&self, slot: usize) -> Option<View> {
        let s = self.lib.prefs.favorites.get(slot)?.as_ref()?;
        let v = if s == "prep" { View::Node(self.lib.tree.prep?) } else { View::from_spec(s)? };
        match &v {
            View::Node(id) if self.lib.tree.find(*id).is_none() => None,
            _ => Some(v),
        }
    }

    fn fav_spec(&self, v: &View) -> String {
        match v {
            View::Node(id) if Some(*id) == self.lib.tree.prep => "prep".to_string(),
            v => v.spec(),
        }
    }

    /// Entries shown by a view (duplicates kept, in list order).
    pub fn view_tracks(&mut self, v: &View) -> Vec<usize> {
        self.rows_for(v).into_iter().map(|r| r.0).collect()
    }

    pub fn collection_tracks(&self) -> Vec<usize> {
        (0..self.entries.len()).filter(|&i| self.entries[i].in_collection).collect()
    }

    // ------------------------------------------------------------ track actions

    pub fn set_color(&mut self, idxs: &[usize], c: u8) {
        for &i in idxs {
            self.ensure_in_collection(i);
            self.entries[i].color = c;
        }
        self.mark_dirty();
        self.write_tags(idxs, None);
    }

    pub fn set_lock(&mut self, idxs: &[usize], lock: bool) {
        for &i in idxs {
            self.ensure_in_collection(i);
            self.entries[i].bpm_locked = lock;
        }
        self.mark_dirty();
        self.write_tags(idxs, None);
        self.message = format!("BPM {} for {} tracks.", if lock { "locked" } else { "unlocked" }, idxs.len());
    }

    /// Restore AutoGain: decks holding these tracks get the gain found by the analysis.
    pub fn restore_autogain(&mut self, idxs: &[usize], eng: &mut Engine) {
        let mut n = 0;
        for d in 0..NDECKS {
            let Some(i) = eng.decks[d].lib_idx.filter(|i| idxs.contains(i)) else { continue };
            if let Some(g) = self.entries.get(i).and_then(|e| e.gain_db) {
                // the gain knob is 4 x^2 (0 dB in the middle)
                eng.decks[d].gain = crate::mixer::gain_knob_for_db(g);
                eng.decks[d].auto_gain_db = Some(g);
                n += 1;
            }
        }
        self.message = if n > 0 { format!("Auto-gain restored on {n} deck(s).") } else { "Load an analysed track into a deck to restore its auto-gain.".into() };
    }

    /// The Preview Player: preview an entry (its stripe shows; it plays when `autoplay`).
    pub fn start_preview(&mut self, i: usize, autoplay: bool, eng: &mut Engine) {
        eng.preview_playing = false;
        self.preview_load = Some((i, self.spawn_track_load(i)));
        self.preview_idx = Some(i);
        self.lib.ui.preview_autoplay = autoplay;
        self.message = if eng.routing == crate::engine::Routing::Off {
            "The Preview Player plays in the headphones: choose Output Monitor in Preferences > Output Routing.".into()
        } else {
            format!("Preview: \"{}\"", self.entries[i].title)
        };
    }

    /// Play button of the Preview Player.
    fn preview_play_button(&mut self, eng: &mut Engine) {
        if self.preview_load.is_some() {
            self.lib.ui.preview_autoplay = !self.lib.ui.preview_autoplay;
            return;
        }
        if eng.preview.is_some() && self.preview_idx.is_some() {
            if eng.preview_playing {
                eng.preview_playing = false;
            } else {
                if let Some(t) = &eng.preview {
                    if eng.preview_pos as usize >= t.frames {
                        eng.preview_pos = 0.0;
                    }
                }
                eng.preview_playing = true;
            }
        } else if let Some(i) = self.selected {
            self.start_preview(i, true, eng);
        }
    }

    // ------------------------------------------------------------ drawing

    pub fn browser(&mut self, ui: &mut Ui, eng: &mut Engine) {
        self.sync_browser_font(ui.ctx());
        let r = ui.max_rect();
        // Traktor's browser (reference/visual/traktor-4.4.1/05-layouts/essential.png): #181818
        // inside the 3 px black window frame; the tree column (search field, tree) and the list
        // column (favorites, list, status bar) are split by a 2 px black line
        ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
        let inner = Rect::from_min_max(pos2(r.left() + FRAME, r.top()), pos2(r.right() - FRAME, r.bottom() - FRAME_BOTTOM));
        ui.painter().rect_filled(inner, CornerRadius::ZERO, BROWSER_BG);
        self.lib.ui.targets.clear();
        let show_preview = self.lib.prefs.show_preview;
        let show_fav = self.lib.prefs.show_favorites;
        let show_cover = self.lib.prefs.show_cover;
        let show_status = self.lib.prefs.show_status;
        let show_info = self.lib.prefs.show_track_info;
        let status_h = if show_status { STATUS_H } else { 0.0 };
        let fav_h = if show_fav { FAV_ROW * 2.0 } else { 0.0 };
        let gap = 3.0;
        let bottom = inner.bottom() - gap;
        // ---- left column: search field, Browser Tree, Preview Player and cover artwork
        let col = Rect::from_min_max(inner.min, pos2(inner.left() + TREE_COL_W, inner.bottom()));
        ui.painter().rect_filled(Rect::from_min_max(pos2(col.right(), inner.top()), pos2(col.right() + COL_LINE, inner.bottom())), CornerRadius::ZERO, Color32::BLACK);
        let (lx, tw) = (col.left() + 10.0, TREE_W);
        let mut y = inner.top() + 6.0;
        self.search_field(ui, Rect::from_min_size(pos2(lx, y), vec2(tw, SEARCH_H)));
        y += SEARCH_H + 8.0;
        let cover_h = if show_cover { tw.min(((bottom - y) * 0.45).max(0.0)).min(170.0) } else { 0.0 };
        let mut below = bottom;
        if cover_h > 0.0 {
            self.cover_panel(ui, Rect::from_min_max(pos2(lx, bottom - cover_h), pos2(lx + tw, bottom)));
            below -= cover_h + gap;
        }
        if show_preview {
            let pr = Rect::from_min_max(pos2(lx, (below - PREVIEW_H).max(y)), pos2(lx + tw, below));
            self.preview_player(ui, pr, eng);
            below = pr.top() - gap;
        }
        let tree = Rect::from_min_max(pos2(lx, y), pos2(lx + tw, below.max(y)));
        self.draw_tree(ui, tree, eng);
        // ---- right column: Favorites, list, track info, status bar
        let rx = col.right() + COL_LINE;
        let rr = inner.right();
        let mut ry = inner.top();
        if show_fav {
            self.favorites(ui, Rect::from_min_max(pos2(rx, ry), pos2(rr, ry + fav_h)));
            ry += fav_h + 2.0;
        }
        let info_h = if show_info { 18.0 } else { 0.0 };
        let lb = inner.bottom() - status_h;
        let list = Rect::from_min_max(pos2(rx, ry), pos2(rr, lb - info_h - if info_h > 0.0 { 1.0 } else { 0.0 }));
        if self.view == View::Loops {
            self.loops_view(ui, list, eng);
        } else {
            self.track_list(ui, list, eng);
        }
        if show_info {
            self.track_info(ui, Rect::from_min_max(pos2(rx, lb - info_h), pos2(rr, lb)));
        }
        if show_status {
            self.status_bar(ui, Rect::from_min_max(pos2(rx, lb), pos2(rr, inner.bottom())), eng);
        }
        self.finish_drag(ui, eng);
        self.browser_keys(ui);
        self.files_dropped(ui);
        // deck areas are recorded again by the next frame's deck drawing
        self.lib.ui.deck_rects = [None; NDECKS];
    }

    /// Where a drop from Explorer landed, in window points. Windows sends no pointer moves while
    /// something is dragged in, so the pointer is read from Windows; egui's last position is the
    /// fallback.
    fn drop_point(ui: &Ui) -> Option<Pos2> {
        let screen = ui.ctx().content_rect();
        ui.input(|i| {
            let ppp = i.pixels_per_point();
            let os = crate::sys::cursor_px().zip(i.viewport().inner_rect).map(|((x, y), r)| pos2(x / ppp, y / ppp) - r.min.to_vec2());
            os.filter(|p| screen.contains(*p)).or(i.pointer.latest_pos())
        })
    }

    /// HV-087: what songs dropped at this point go to: a deck, a playlist (in the tree, a
    /// Favorite, or the open playlist's list), a disk folder of the tree, or elsewhere.
    fn drop_on_at(&self, at: Option<Pos2>) -> DropOn {
        let Some(p) = at else { return DropOn::Elsewhere };
        if let Some(d) = (0..NDECKS).find(|&d| self.lib.ui.deck_rects[d].map(|r| r.contains(p)).unwrap_or(false)) {
            return DropOn::Deck(d);
        }
        let playlist = |id: u64| if self.lib.tree.items(id).is_some() { DropOn::Playlist(id) } else { DropOn::Elsewhere };
        match self.lib.ui.targets.iter().rev().find(|(r, _)| r.contains(p)).map(|t| t.1.clone()) {
            Some(Target::Tree(View::Node(id))) => playlist(id),
            Some(Target::Tree(View::Dir(dir))) => DropOn::Folder(dir),
            Some(Target::Fav(s)) => match self.fav_view(s) {
                Some(View::Node(id)) => playlist(id),
                Some(View::Dir(dir)) => DropOn::Folder(dir),
                _ => DropOn::Elsewhere,
            },
            Some(Target::List(_)) => self.current_playlist().map(playlist).unwrap_or(DropOn::Elsewhere),
            _ => DropOn::Elsewhere,
        }
    }

    /// Files dropped from the computer. Songs (audio files) are copied into the Harvesta Inbox
    /// or the disk folder dropped on, and go to the deck or playlist they were dropped on
    /// (HV-087, browser_logic.rs `drop_songs`). Folders are imported in place and playlist files
    /// become playlists (inside the playlist folder under the pointer), as before.
    fn files_dropped(&mut self, ui: &mut Ui) {
        let dropped: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if dropped.is_empty() {
            return;
        }
        let at = Self::drop_point(ui);
        let under = at.and_then(|p| self.lib.ui.targets.iter().rev().find(|(r, _)| r.contains(p)).map(|t| t.1.clone()));
        let parent = match under {
            Some(Target::Tree(View::Node(id))) if matches!(self.lib.tree.find(id).map(|n| &n.kind), Some(NodeKind::Folder(_))) => Some(id),
            _ => None,
        };
        let ctx = ui.ctx().clone();
        let total = dropped.len();
        let (songs, dropped) = dropin::split_drop(dropped);
        let on = self.drop_on_at(at);
        // (the songs' outcome is logged once their copies are made: browser_logic.rs drop_finished)
        if !dropped.is_empty() {
            crate::health::event("files_dropped", &format!("{total} file(s) on {}: {} folder(s) or playlist file(s) imported as before", on.describe(), dropped.len()));
        }
        if !songs.is_empty() {
            self.drop_songs(on, songs);
        }
        let (lists, rest): (Vec<PathBuf>, Vec<PathBuf>) = dropped.into_iter().partition(|p| {
            let e = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            ["m3u", "m3u8", "pls", "nml"].contains(&e.as_str())
        });
        for l in lists {
            self.import_playlist_file(&l, parent);
        }
        if !rest.is_empty() {
            self.import_dropped(rest, &ctx);
        }
    }

    /// The search field above the tree: magnifier with its drop-down arrow, the text, and a
    /// clear button (x) at the right.
    fn search_field(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, CornerRadius::ZERO, grey(0x32));
        let mag = Rect::from_min_size(r.min, vec2(36.0, r.height()));
        let mresp = ui.interact(mag, ui.scope_id().with("search_scope"), Sense::click());
        let mc = if mresp.hovered() { Color32::WHITE } else { grey(190) };
        draw_magnifier(ui.painter(), pos2(r.left() + 14.25, r.center().y - 2.65), mc);
        let ac = pos2(r.left() + 27.0, r.center().y + 0.4);
        ui.painter().add(egui::Shape::line(vec![ac + vec2(-2.7, -1.5), ac + vec2(0.0, 1.5), ac + vec2(2.7, -1.5)], Stroke::new(1.5, mc)));
        egui::Popup::menu(&mresp).show(|ui| {
            if mi(ui, "Search the Track Collection") && !self.search.trim().is_empty() {
                let s = self.search.clone();
                self.set_view(View::AllTracks);
                self.search = s;
            }
            if mi(ui, "Clear the search") {
                self.search.clear();
            }
        });
        let te = egui::TextEdit::singleline(&mut self.search)
            .frame(egui::Frame::NONE)
            .font(font(13.0))
            .align(egui::Align2::LEFT_CENTER)
            .margin(egui::Margin::symmetric(2, 0))
            .desired_width(r.width() - 62.0);
        let resp = ui.put(Rect::from_min_max(pos2(r.left() + 38.0, r.top()), pos2(r.right() - 24.0, r.bottom())), te);
        if std::mem::take(&mut self.lib.ui.search_focus) {
            resp.request_focus();
        }
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        resp.on_hover_text("Live search in the current list (all text tags). Press Enter to search the whole Track Collection.");
        if enter && !self.search.trim().is_empty() && !matches!(self.view, View::Collection | View::AllTracks) {
            // Enter searches the whole Track Collection (manual line 1871)
            let s = self.search.clone();
            self.set_view(View::AllTracks);
            self.search = s;
        }
        let xr = Rect::from_min_max(pos2(r.right() - 24.0, r.top()), r.max);
        let xresp = ui.interact(xr, ui.scope_id().with("search_clear"), Sense::click());
        {
            let xc = if xresp.hovered() && !self.search.is_empty() { Color32::WHITE } else { grey(88) };
            let c = xr.center() - vec2(1.5, 0.25);
            let st = Stroke::new(1.8, xc);
            ui.painter().line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], st);
            ui.painter().line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], st);
            if xresp.on_hover_text("Clear the search").clicked() && !self.search.is_empty() {
                self.search.clear();
            }
        }
    }

    // ------------------------------------------------------------ Preview Player

    fn preview_player(&mut self, ui: &mut Ui, r: Rect, eng: &mut Engine) {
        let p = ui.painter().clone();
        p.rect_filled(r, CornerRadius::ZERO, grey(14));
        self.lib.ui.targets.push((r, Target::Preview));
        let br = Rect::from_min_size(r.min + vec2(4.0, 6.0), vec2(28.0, r.height() - 12.0));
        let playing = eng.preview_playing || (self.preview_load.is_some() && self.lib.ui.preview_autoplay);
        let resp = ui.interact(br, ui.scope_id().with("pv_play"), Sense::click());
        p.rect_filled(br, CornerRadius::from(2.0), if resp.hovered() { grey(48) } else { grey(34) });
        draw_icon(ui, br.center(), 5.0, if playing { "pause" } else { "play" }, if playing { PRELISTEN } else { TEXT });
        if resp.on_hover_text("Preview Player: play or stop (headphones only; drag a track here)").clicked() {
            self.preview_play_button(eng);
        }
        let sx = br.right() + 6.0;
        let title_r = Rect::from_min_max(pos2(sx, r.top() + 2.0), pos2(r.right() - 4.0, r.top() + 15.0));
        let stripe_r = Rect::from_min_max(pos2(sx, r.top() + 17.0), pos2(r.right() - 4.0, r.bottom() - 4.0));
        p.rect_filled(stripe_r, CornerRadius::ZERO, grey(8));
        let Some(i) = self.preview_idx.filter(|&i| i < self.entries.len()) else {
            p.with_clip_rect(title_r).text(title_r.left_center(), Align2::LEFT_CENTER, "Preview Player", font(10.0), TEXT_DIM);
            return;
        };
        let name = {
            let e = &self.entries[i];
            if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) }
        };
        p.with_clip_rect(title_r).text(title_r.left_center(), Align2::LEFT_CENTER, name, font(10.0), PRELISTEN);
        // the stripe: the saved one, or made from the loaded preview track
        if self.lib.ui.preview_stripe.as_ref().map(|s| s.0 != i).unwrap_or(true) {
            let s = self.stripe_of(i).or_else(|| if self.preview_load.is_none() { eng.preview.as_ref().map(|t| library::make_stripe(t)) } else { None });
            self.lib.ui.preview_stripe = s.map(|s| (i, s));
        }
        if let Some((_, s)) = &self.lib.ui.preview_stripe {
            let n = s.len().max(1);
            let w = stripe_r.width().max(1.0) as usize;
            let mid = stripe_r.center().y;
            let hh = stripe_r.height() * 0.5;
            for x in 0..w {
                let c = s[(x * n / w).min(n - 1)];
                let h = (c[3] as f32 / 255.0).max(0.04) * hh;
                let col = spectrum_color(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
                let xx = stripe_r.left() + x as f32 + 0.5;
                p.line_segment([pos2(xx, mid - h), pos2(xx, mid + h)], Stroke::new(1.0, col.gamma_multiply(0.85)));
            }
        }
        if let (Some(t), None) = (&eng.preview, &self.preview_load) {
            let frames = t.frames.max(1) as f64;
            let f = (eng.preview_pos / frames).clamp(0.0, 1.0) as f32;
            let x = stripe_r.left() + f * stripe_r.width();
            p.line_segment([pos2(x, stripe_r.top()), pos2(x, stripe_r.bottom())], Stroke::new(1.5, Color32::from_rgb(255, 0, 0)));
            // click inside the stripe to skip (manual line 1890)
            let sresp = ui.interact(stripe_r, ui.scope_id().with("pv_stripe"), Sense::click_and_drag());
            if sresp.clicked() || sresp.dragged() {
                if let Some(pp) = sresp.interact_pointer_pos() {
                    let f = ((pp.x - stripe_r.left()) / stripe_r.width()).clamp(0.0, 1.0) as f64;
                    eng.preview_pos = f * frames;
                }
            }
        }
    }

    // ------------------------------------------------------------ cover artwork

    fn cover_panel(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, CornerRadius::ZERO, grey(14));
        let side = r.width().min(r.height()) - 8.0;
        let cr = Rect::from_center_size(r.center(), vec2(side, side));
        let Some(i) = self.selected.filter(|&i| i < self.entries.len()) else { return };
        match self.cover_texture(i, 256) {
            Some(t) => {
                ui.painter().image(t.id(), cr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None if matches!(self.entries[i].source, Source::Demo(_)) => cover(ui, cr, i as u64 * 31 + 3),
            None => {
                ui.painter().rect_filled(cr, CornerRadius::from(2.0), grey(24));
                label(ui, cr.center(), Align2::CENTER_CENTER, "No Cover", 11.0, TEXT_DIM);
            }
        }
    }

    /// A small cover for the deck header and the list (pattern for demos, grey without art).
    pub fn draw_cover(&mut self, ui: &Ui, rect: Rect, idx: Option<usize>) {
        let Some(i) = idx.filter(|&i| i < self.entries.len()) else {
            ui.painter().rect_filled(rect, CornerRadius::from(2.0), grey(30));
            return;
        };
        match self.cover_texture(i, 64) {
            Some(t) => {
                ui.painter().image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None if matches!(self.entries[i].source, Source::Demo(_)) => cover(ui, rect, i as u64 * 31 + 3),
            None => {
                ui.painter().rect_filled(rect, CornerRadius::from(1.0), grey(28));
                ui.painter().circle_stroke(rect.center(), rect.width() * 0.25, Stroke::new(1.0, grey(50)));
            }
        }
    }

    /// The list's cover art: the thumbnail scaled to fill `rect` and cropped at the edges (like
    /// Traktor's 75 x 40 px COVER ART column). The thumbnail is decoded on the cover worker and
    /// cached by `cover_texture`; until it arrives the cell shows a flat placeholder, so scrolling
    /// never waits for a file. Tracks without art leave the cell empty.
    fn draw_cover_crop(&mut self, ui: &Ui, rect: Rect, i: usize) {
        let Some(e) = self.entries.get(i) else { return };
        let demo = matches!(e.source, Source::Demo(_));
        let art = (e.has_cover && !e.cover_removed) || e.cover_file.is_some();
        if !art && !demo {
            return;
        }
        match self.cover_texture(i, LIST_COVER_PX) {
            Some(t) => {
                let uv = cover_uv(t.size_vec2(), rect.size());
                ui.painter().image(t.id(), rect, uv, Color32::WHITE);
            }
            None if demo => cover(ui, rect, i as u64 * 31 + 3),
            None => {
                ui.painter().rect_filled(rect, CornerRadius::ZERO, grey(34));
            }
        }
    }

    // ------------------------------------------------------------ Favorites

    /// The icon of a Browser Tree item (Favorites show it beside the name).
    fn view_icon(&self, v: &View) -> Icon {
        match v {
            View::Collection => Icon::Collection,
            View::AllTracks | View::ITunesList(_) => Icon::Playlist,
            View::Node(id) => match self.lib.tree.find(*id).map(|n| &n.kind) {
                Some(NodeKind::Folder(_)) => Icon::Folder,
                Some(NodeKind::Smart(_)) => Icon::Smart,
                _ if self.lib.tree.prep == Some(*id) => Icon::Prep,
                _ => Icon::Playlist,
            },
            View::Demos => Icon::Demo,
            View::History | View::ArchiveFile(_) => Icon::History,
            View::Explorer => Icon::Explorer,
            View::Dir(p) if p.parent().is_none() => Icon::Drive,
            View::Archive => Icon::Archive,
            View::Recordings => Icon::Recordings,
            View::ITunes => Icon::ITunes,
            View::Artist(_) | View::Release(_) | View::Label(_) | View::Genre(_) => Icon::Tag,
            _ => Icon::Folder,
        }
    }

    fn favorites(&mut self, ui: &mut Ui, r: Rect) {
        // Traktor: 2 rows of 6 on the browser background, filled column by column
        let per_row = FAV_SLOTS / 2;
        let w = r.width() / per_row as f32;
        let h = r.height() / 2.0;
        let pointer = ui.input(|i| i.pointer.latest_pos());
        for s in 0..FAV_SLOTS {
            let (row, col) = (s % 2, s / 2);
            let sr = Rect::from_min_size(pos2(r.left() + col as f32 * w, r.top() + row as f32 * h), vec2(w - 2.0, h - 1.0));
            self.lib.ui.targets.push((sr, Target::Fav(s)));
            let v = self.fav_view(s);
            let resp = ui.interact(sr, ui.scope_id().with(("fav", s)), Sense::click());
            let sel = v.as_ref() == Some(&self.view);
            let hover_drop = self.lib.ui.drag.is_some() && pointer.map(|p| sr.contains(p)).unwrap_or(false);
            let fill = if sel { Some(SELECT_BLUE) } else if hover_drop { Some(grey(60)) } else if resp.hovered() { Some(grey(36)) } else { None };
            if let Some(f) = fill {
                ui.painter().rect_filled(sr, CornerRadius::ZERO, f);
            }
            let ic = pos2(sr.left() + 13.0, sr.center().y);
            let clip = ui.painter().with_clip_rect(sr.shrink(2.0));
            match &v {
                Some(v) => {
                    let name = self.view_name(v);
                    let icon = self.view_icon(v);
                    let col = if sel { Color32::WHITE } else { icon_color(icon) };
                    draw_tree_icon(&clip, ic, icon, col);
                    clip.text(pos2(sr.left() + 29.0, sr.center().y), Align2::LEFT_CENTER, name, font(15.0), if sel { Color32::WHITE } else { TREE_TEXT });
                }
                None => {
                    // "not assigned": a dotted placeholder icon and a dim label
                    draw_dotted_ring(&clip, ic, 5.0, grey(80));
                    clip.text(pos2(sr.left() + 29.0, sr.center().y), Align2::LEFT_CENTER, "not assigned", font(15.0), TREE_TEXT);
                }
            }
            if resp.clicked() {
                if let Some(v) = v.clone() {
                    self.set_view(v);
                }
            }
            resp.context_menu(|ui| {
                if mi(ui, "Assign the selected tree item") {
                    let spec = self.fav_spec(&self.view.clone());
                    self.lib.prefs.favorites[s] = Some(spec);
                    self.save_browser_prefs();
                }
                if mi_on(ui, v.is_some(), "Remove from Favorites") {
                    self.lib.prefs.favorites[s] = None;
                    self.save_browser_prefs();
                }
            });
        }
    }

    // ------------------------------------------------------------ Browser Tree

    fn ensure_groups(&mut self) {
        let g = self.lib.generation;
        if self.lib.ui.groups.as_ref().map(|x| x.0) == Some(g) {
            return;
        }
        let mut sets: [Vec<String>; 4] = Default::default();
        for (k, set) in sets.iter_mut().enumerate() {
            let mut seen = HashSet::new();
            for e in self.entries.iter().filter(|e| e.in_collection) {
                let v = match k {
                    0 => &e.artist,
                    1 => &e.album,
                    2 => &e.label,
                    _ => &e.genre,
                };
                if !v.trim().is_empty() && seen.insert(v.to_lowercase()) {
                    set.push(v.clone());
                }
            }
            set.sort_by_key(|a| a.to_lowercase());
        }
        self.lib.ui.groups = Some((g, sets));
    }

    fn drives(&mut self) -> Vec<PathBuf> {
        if self.lib.ui.drives.is_none() {
            #[cfg(windows)]
            let d: Vec<PathBuf> = ('C'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))).filter(|p| p.exists()).collect();
            #[cfg(not(windows))]
            let d: Vec<PathBuf> = vec![PathBuf::from("/")];
            self.lib.ui.drives = Some(d);
        }
        self.lib.ui.drives.clone().unwrap_or_default()
    }

    /// The Browser Tree's rows as drawn: its open folders, the tag groups' members, the
    /// Explorer's folders, the archive and iTunes' playlists. The tree draws these and the Tree
    /// commands (Select Up / Down, Expand / Collapse) walk them (HV-054).
    pub(crate) fn build_tree(&mut self) -> Vec<TItem> {
        let ex = |s: &App, k: &str| s.lib.expanded.contains(k);
        // the cached parts, read only for open folders
        let groups = if ex(self, "collection") {
            self.ensure_groups();
            self.lib.ui.groups.as_ref().map(|x| x.1.clone()).unwrap_or_default()
        } else {
            Default::default()
        };
        let drives = if ex(self, "explorer") { self.drives() } else { Vec::new() };
        if ex(self, "explorer") && ex(self, "archive") && self.lib.ui.archive.is_none() {
            self.lib.ui.archive = Some(coll::archive_files());
        }
        let archive = self.lib.ui.archive.clone().unwrap_or_default();
        if ex(self, "itunes") {
            self.load_itunes();
        }
        let itunes: Vec<String> = self.lib.itunes.as_ref().map(|l| l.playlists.iter().map(|p| p.0.clone()).collect()).unwrap_or_default();
        let mut cache = std::mem::take(&mut self.lib.ui.subdirs);
        let src = TreeSrc {
            expanded: &self.lib.expanded,
            tree: &self.lib.tree,
            groups: &groups,
            music_folders: &self.lib.prefs.music_folders,
            drives: &drives,
            archive: &archive,
            itunes: &itunes,
        };
        let v = tree_items(&src, &mut |p| subdirs_cached(&mut cache, p));
        self.lib.ui.subdirs = cache;
        v
    }

    pub(crate) fn toggle_expand(&mut self, key: &str) {
        if !self.lib.expanded.remove(key) {
            self.lib.expanded.insert(key.to_string());
            if key == "archive" {
                self.lib.ui.archive = None;
            }
        }
    }

    fn draw_tree(&mut self, ui: &mut Ui, rect: Rect, eng: &mut Engine) {
        let fam = self.browser_family();
        let font = |s: f32| egui::FontId::new(s, fam.clone());
        let items = self.build_tree();
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let dragging = self.lib.ui.drag.is_some();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
        egui::ScrollArea::vertical().id_salt("browser_tree").auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for it in &items {
                let (r, resp) = ui.allocate_exact_size(vec2(rect.width(), TREE_ROW), Sense::click_and_drag());
                self.lib.ui.targets.push((r.intersect(rect), Target::Tree(it.view.clone())));
                let sel = self.view == it.view;
                let over = dragging && pointer.map(|p| r.contains(p) && rect.contains(p)).unwrap_or(false);
                if sel {
                    ui.painter().rect_filled(r, CornerRadius::ZERO, SELECT_BLUE);
                } else if over {
                    ui.painter().rect_filled(r, CornerRadius::ZERO, grey(60));
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::ZERO, grey(30));
                }
                // Traktor: triangle centred 11.5 px in, icon at 30, text at 46, 10 px per level
                let x0 = r.left() + 6.0 + it.depth as f32 * 10.0;
                let tri = Rect::from_min_size(pos2(x0, r.top()), vec2(11.0, TREE_ROW));
                let col = if sel { grey(225) } else { icon_color(it.icon) };
                if let Some(key) = &it.exp {
                    let open = self.lib.expanded.contains(key);
                    let c = tri.center();
                    let pts = if open {
                        vec![c + vec2(-3.5, -2.0), c + vec2(3.5, -2.0), c + vec2(0.0, 2.5)]
                    } else {
                        vec![c + vec2(-2.0, -3.5), c + vec2(2.5, 0.0), c + vec2(-2.0, 3.5)]
                    };
                    ui.painter().add(egui::Shape::convex_polygon(pts, if sel { Color32::WHITE } else { grey(130) }, Stroke::NONE));
                }
                draw_tree_icon(ui.painter(), pos2(x0 + 24.0, r.center().y), it.icon, col);
                let tr = Rect::from_min_max(pos2(x0 + 40.0, r.top()), r.max);
                ui.painter().with_clip_rect(tr).text(pos2(tr.left(), r.center().y), Align2::LEFT_CENTER, &it.label, font(15.0), if sel { Color32::WHITE } else { TREE_TEXT });
                let on_tri = resp.interact_pointer_pos().map(|p| tri.contains(p)).unwrap_or(false);
                if resp.clicked() {
                    if let (true, Some(k)) = (on_tri, &it.exp) {
                        self.toggle_expand(k);
                    } else {
                        self.set_view(it.view.clone());
                    }
                }
                if resp.double_clicked() && !on_tri {
                    if let Some(k) = &it.exp {
                        self.toggle_expand(k);
                    }
                }
                if resp.drag_started() {
                    self.lib.ui.drag = Some(Drag::Tree(it.view.clone()));
                }
                let view = it.view.clone();
                resp.context_menu(|ui| self.tree_menu(ui, &view, eng));
            }
        });
    }

    fn tree_menu(&mut self, ui: &mut Ui, v: &View, eng: &mut Engine) {
        let ctx = ui.ctx().clone();
        match v {
            View::Collection | View::AllTracks => {
                for &it in COLLECTION_MENU {
                    if it == "-" {
                        ui.separator();
                        continue;
                    }
                    if !mi(ui, it) {
                        continue;
                    }
                    let t = self.collection_tracks();
                    match it {
                        "Save Collection" => {
                            if self.save_library() {
                                self.message = "Collection saved.".into();
                            }
                        }
                        "Check Consistency" => {
                            self.check_files();
                            self.lib.dlg.consistency_pending = true;
                        }
                        "Import Music Folders" => {
                            let d = self.lib.prefs.music_folders.clone();
                            self.import_folders(d, &ctx);
                        }
                        "Import another Collection…" => self.lib.dlg.file_req = Some(FileReq::ImportCollection),
                        // opened after the frame, so the music keeps playing while the dialog is up
                        "Add Music Folder…" => self.want_folder_dialog = true,
                        "Import Playlist…" => self.lib.dlg.file_req = Some(FileReq::ImportPlaylist(None)),
                        "Export the Collection…" => self.open_export("$COLLECTION", t),
                        "Save as Webpage…" => self.open_webpage("Track Collection", t),
                        "Reset Played-State" => self.reset_played(&t),
                        "Analyze" => self.open_analyze(t),
                        "Enable Analysis Lock" => self.set_lock(&t, true),
                        "Disable Analysis Lock" => self.set_lock(&t, false),
                        "Select All" => {
                            self.set_view(v.clone());
                            self.lib.ui.select_all = true;
                        }
                        // HV-085: the music on a new drive or path
                        "Find Moved Music…" => self.find_moved_music(),
                        "Clear Collection…" => self.open_delete(t, true),
                        _ => {}
                    }
                }
            }
            View::Playlists => self.folder_menu(ui, None),
            View::Node(id) => {
                let id = *id;
                let Some(kind) = self.lib.tree.find(id).map(|n| n.kind.clone()) else { return };
                let name = self.view_name(v);
                match kind {
                    NodeKind::Folder(_) => {
                        self.folder_menu(ui, Some(id));
                        ui.separator();
                        if mi(ui, "Rename…") {
                            self.open_name("Rename Folder", &name, NameAction::Rename(id));
                        }
                        if mi(ui, "Analyze") {
                            let t = unique(self.view_tracks(v));
                            self.open_analyze(t);
                        }
                        if mi(ui, "Export…") {
                            let t = self.view_tracks(v);
                            self.open_export(&name, t);
                        }
                        if mi(ui, "Save as Webpage…") {
                            let t = self.view_tracks(v);
                            self.open_webpage(&name, t);
                        }
                        if mi(ui, "Delete Folder") {
                            self.ask(&format!("Delete the folder \"{name}\" and every playlist in it?"), Confirm::DeleteNode(id));
                        }
                    }
                    NodeKind::Playlist(items) => {
                        let is_prep = self.lib.tree.prep == Some(id);
                        for &it in PLAYLIST_MENU {
                            if it == "-" {
                                ui.separator();
                                continue;
                            }
                            let clicked = if it == "Select as Preparation List" { mi_on(ui, !is_prep, it) } else { mi(ui, it) };
                            if !clicked {
                                continue;
                            }
                            match it {
                                "Rename Playlist" => self.open_name("Rename Playlist", &name, NameAction::Rename(id)),
                                "Duplicate Playlist" => {
                                    let parent = self.lib.tree.parent_of(id);
                                    let n = self.lib.tree.unique_name(&name);
                                    self.lib.tree.add(parent, &n, NodeKind::Playlist(items.clone()));
                                    self.mark_dirty();
                                }
                                "Consolidate Playlist" => self.consolidate(id),
                                "Remove Duplicates from Playlist" => {
                                    let n = self.lib.tree.items_mut(id).map(coll::remove_duplicates).unwrap_or(0);
                                    self.mark_dirty();
                                    self.message = format!("Removed {n} double entries from \"{name}\".");
                                }
                                "Export Playlist…" => {
                                    let t = self.view_tracks(v);
                                    self.open_export(&name, t);
                                }
                                "Save as Webpage…" => {
                                    let t = self.view_tracks(v);
                                    self.open_webpage(&name, t);
                                }
                                "Clear Playlist" => self.ask(&format!("Remove all {} tracks from \"{name}\"? (The files stay on your computer.)", items.len()), Confirm::ClearPlaylist(id)),
                                "Delete Playlist" => self.ask(&format!("Delete the playlist \"{name}\"? (Its tracks stay in the Track Collection.)"), Confirm::DeleteNode(id)),
                                "Select as Preparation List" => {
                                    self.lib.tree.prep = Some(id);
                                    self.mark_dirty();
                                }
                                "Reset Played-State" => {
                                    let t = unique(self.view_tracks(v));
                                    self.reset_played(&t);
                                }
                                "Analyze" => {
                                    let t = unique(self.view_tracks(v));
                                    self.open_analyze(t);
                                }
                                "Select All" => {
                                    self.set_view(v.clone());
                                    self.lib.ui.select_all = true;
                                }
                                "Restore AutoGain" => {
                                    let t = unique(self.view_tracks(v));
                                    self.restore_autogain(&t, eng);
                                }
                                // HV-081, HV-146: the playlist's songs queued for their stems (it says how many songs and how much space first)
                                "Make stems for this playlist" => {
                                    let t = unique(self.view_tracks(v));
                                    self.prepare_stems(&t);
                                }
                                // portable stems: the playlist's stems to a folder or USB stick
                                "Export Stems…" => {
                                    let t = unique(self.view_tracks(v));
                                    self.export_stems(&t);
                                }
                                _ => {}
                            }
                        }
                    }
                    NodeKind::Smart(_) => {
                        if mi(ui, "Edit Smartlist…") {
                            self.open_smart(Some(id), None);
                        }
                        if mi(ui, "Duplicate Smartlist") {
                            if let Some(n) = self.lib.tree.find(id).cloned() {
                                let parent = self.lib.tree.parent_of(id);
                                let nn = self.lib.tree.unique_name(&n.name);
                                self.lib.tree.add(parent, &nn, n.kind);
                                self.mark_dirty();
                            }
                        }
                        if mi(ui, "Save as Playlist") {
                            let t = self.view_tracks(v);
                            let n = self.lib.tree.unique_name(&name);
                            self.open_name("Save as Playlist", &n, NameAction::SaveAsPlaylist(t));
                        }
                        if mi(ui, "Export Smartlist…") {
                            let t = self.view_tracks(v);
                            self.open_export(&name, t);
                        }
                        if mi(ui, "Save as Webpage…") {
                            let t = self.view_tracks(v);
                            self.open_webpage(&name, t);
                        }
                        if mi(ui, "Delete Smartlist") {
                            self.ask(&format!("Delete the Smartlist \"{name}\"?"), Confirm::DeleteNode(id));
                        }
                        ui.separator();
                        if mi(ui, "Analyze") {
                            let t = unique(self.view_tracks(v));
                            self.open_analyze(t);
                        }
                        if mi(ui, "Select All") {
                            self.set_view(v.clone());
                            self.lib.ui.select_all = true;
                        }
                    }
                }
            }
            View::Artists | View::Releases | View::Labels | View::Genres | View::Artist(_) | View::Release(_) | View::Label(_) | View::Genre(_) | View::Demos => {
                let name = self.view_name(v);
                if mi(ui, "Analyze") {
                    let t = unique(self.view_tracks(v));
                    self.open_analyze(t);
                }
                if mi(ui, "Export…") {
                    let t = self.view_tracks(v);
                    self.open_export(&name, t);
                }
                if mi(ui, "Save as Webpage…") {
                    let t = self.view_tracks(v);
                    self.open_webpage(&name, t);
                }
            }
            View::ITunes => {
                if mi(ui, "Refresh iTunes Library") {
                    self.lib.itunes_tried = false;
                    self.lib.itunes = None;
                    self.load_itunes();
                }
            }
            View::ITunesList(i) => {
                let name = self.view_name(v);
                if mi(ui, "Import to Playlists…") {
                    let n = self.lib.tree.unique_name(&name);
                    self.open_name("Import to Playlists", &n, NameAction::ITunesImport(*i));
                }
            }
            View::Explorer | View::Archive => {
                if mi(ui, "Refresh Explorer Folder Content") {
                    self.refresh_explorer();
                }
            }
            View::MusicFolders => {
                if mi(ui, "Import Music Folders") {
                    let d = self.lib.prefs.music_folders.clone();
                    self.import_folders(d, &ctx);
                }
                if mi(ui, "Add Folder to Music Folders…") {
                    self.lib.dlg.file_req = Some(FileReq::AddMusicFolder);
                }
            }
            View::Dir(p) => {
                if mi(ui, "Refresh Explorer Folder Content") {
                    self.refresh_explorer();
                }
                if mi(ui, "Import Folder into Collection") {
                    self.import_folders(vec![p.clone()], &ctx);
                }
                let known = self.lib.prefs.music_folders.contains(p);
                if mi_on(ui, !known, "Add Folder To Music Folders") {
                    self.lib.prefs.music_folders.push(p.clone());
                    self.save_browser_prefs();
                    self.message = format!("{} is now a music folder.", p.to_string_lossy());
                }
            }
            View::History | View::ArchiveFile(_) => {
                let name = if *v == View::History { format!("History {}", library::today()) } else { self.view_name(v) };
                if mi(ui, "Save as Playlist…") {
                    let t = self.view_tracks(v);
                    let n = self.lib.tree.unique_name(&name);
                    self.open_name("Save as Playlist", &n, NameAction::SaveAsPlaylist(t));
                }
                if mi(ui, "Export…") {
                    let t = self.view_tracks(v);
                    self.open_export(&name, t);
                }
                if mi(ui, "Save as Webpage…") {
                    let t = self.view_tracks(v);
                    self.open_webpage(&name, t);
                }
            }
            View::Recordings => {
                if mi(ui, "Refresh") {
                    self.refresh_recordings();
                }
                if mi(ui, "Open the recordings folder") {
                    let d = self.rec_dir();
                    let _ = std::fs::create_dir_all(&d);
                    let _ = std::process::Command::new("explorer").arg(d).spawn();
                }
            }
            // HV-058: Traktor's LINK folders sync with Refresh (manual "Using ... My Playlists");
            // there is no streaming here, so the item is shown greyed with the reason
            // the streaming node's menu as Traktor 4.4.1 names it (HV-058 trace), greyed: no streaming
            View::Loops => {}
            View::RemixSets => {
                if mi(ui, "Import Remix Set or Traktor Pak…") {
                    self.lib.dlg.file_req = Some(FileReq::ImportPlaylist(None));
                }
            }
            View::Link(i) | View::LinkFolder(i, _) => {
                let _ = mi_on(ui, false, "Refresh Playlists");
                let _ = mi_on(ui, false, "Manage My Playlists on Beatport.com");
                ui.label(egui::RichText::new(format!("{} {}", coll::LINK_SERVICES[*i as usize], coll::LINK_WHY)).small().color(TEXT_DIM));
            }
        }
    }

    /// Menu of the Playlists folder and playlist folders.
    fn folder_menu(&mut self, ui: &mut Ui, parent: Option<u64>) {
        if mi(ui, "Create Playlist…") {
            let n = self.lib.tree.unique_name("New Playlist");
            self.open_name("Create Playlist", &n, NameAction::CreatePlaylist { parent, tracks: Vec::new() });
        }
        if mi(ui, "Create Folder…") {
            let n = self.lib.tree.unique_name("New Folder");
            self.open_name("Create Folder", &n, NameAction::CreateFolder { parent });
        }
        if mi(ui, "Create Smartlist…") {
            self.open_smart(None, parent);
        }
        if mi(ui, "Import Playlist…") {
            self.lib.dlg.file_req = Some(FileReq::ImportPlaylist(parent));
        }
    }

    fn refresh_explorer(&mut self) {
        self.lib.ui.subdirs.clear();
        self.lib.ui.drives = None;
        self.lib.ui.archive = None;
        self.lib.dir_cache.clear();
        self.lib.generation += 1;
    }

    // ------------------------------------------------------------ track list

    fn list_columns(&self) -> Vec<Col> {
        let mut cols: Vec<Col> = self.lib.prefs.columns.iter().copied().filter(|c| !c.history_only()).collect();
        if self.view.is_history() {
            // History and Archive lists are time-stamped (manual line 1630)
            let at = cols.iter().position(|c| *c == Col::Status).map(|p| p + 1).unwrap_or(cols.len().min(1));
            for (k, c) in [Col::StartTime, Col::Duration, Col::Deck].into_iter().enumerate() {
                cols.insert(at + k, c);
            }
        }
        cols
    }

    fn track_list(&mut self, ui: &mut Ui, rect: Rect, eng: &mut Engine) {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, BROWSER_BG);
        // HV-112: songs re-analysed in the background go into the collection as they finish
        self.poll_reanalyse();
        let rect = if matches!(self.view, View::Node(id) if self.lib.tree.prep == Some(id)) { self.reanalyse_strip(ui, rect) } else { rect };
        if std::mem::take(&mut self.lib.ui.select_all) {
            self.lib.sel = self.vis.iter().copied().collect();
        }
        let row_h = self.lib.prefs.row_height;
        let fs = self.lib.prefs.font_size;
        let cols = self.list_columns();
        let lay = layout_cols(&cols, row_h);
        // the header and the rows end with the last column (Traktor leaves the rest empty); a list
        // narrower than the columns scrolls sideways
        let avail = rect.width() - 12.0;
        let used = lay.last().map(|(x, w)| x + w).unwrap_or(0.0);
        let max_hs = (used - avail).max(0.0);
        let bar_h = if max_hs > 0.0 { 10.0 } else { 0.0 };
        let hp = ui.input(|i| i.pointer.latest_pos()).unwrap_or(pos2(-1.0, -1.0));
        if rect.contains(hp) && max_hs > 0.0 && wheel_free(ui, hp) {
            // a sideways wheel, or shift + wheel
            let d = ui.input(|i| if i.modifiers.shift { i.smooth_scroll_delta.y + i.smooth_scroll_delta.x } else { i.smooth_scroll_delta.x });
            self.lib.ui.list_hscroll -= d;
        }
        let hs = self.lib.ui.list_hscroll.clamp(0.0, max_hs);
        self.lib.ui.list_hscroll = hs;
        // ---- header
        let vis_head = Rect::from_min_size(rect.min, vec2(avail, HEAD_H));
        let hp = ui.painter().with_clip_rect(vis_head);
        let hr = Rect::from_min_size(rect.min - vec2(hs, 0.0), vec2(used, HEAD_H));
        hp.rect_filled(hr, CornerRadius::ZERO, grey(HEAD_BG));
        for (c, &(x, w)) in cols.iter().zip(lay.iter()) {
            let cr = Rect::from_min_size(pos2(hr.left() + x, hr.top()), vec2(w, hr.height()));
            let resp = ui.interact(cr.intersect(vis_head), ui.scope_id().with(("colhead", c.key())), Sense::click());
            if resp.hovered() {
                hp.rect_filled(cr, CornerRadius::ZERO, grey(HEAD_BG + 8));
            }
            hp.line_segment([pos2(cr.right() - 0.5, cr.top()), pos2(cr.right() - 0.5, cr.bottom())], Stroke::new(1.0, grey(20)));
            let (sc, asc) = self.lib.sort;
            // headers are UPPERCASE; the status column shows Traktor's hollow circle, lock and deck letter are blank
            let name = match c {
                Col::Status | Col::Lock | Col::DeckLetter => String::new(),
                _ => c.name().to_uppercase(),
            };
            let head_col = if sc == *c { Color32::WHITE } else { grey(HEAD_TEXT) };
            if *c == Col::Status {
                hp.circle_stroke(pos2(cr.left() + 11.0, cr.center().y), 4.5, Stroke::new(1.0, head_col));
            }
            hp.with_clip_rect(cr.shrink(1.0)).text(pos2(cr.left() + 4.0, cr.center().y), Align2::LEFT_CENTER, name, font(HEAD_FONT), head_col);
            if sc == *c && !(sc == Col::Index && asc) {
                let ax = cr.right() - 8.0;
                let cy = cr.center().y;
                let pts = if asc { vec![pos2(ax - 3.0, cy + 2.0), pos2(ax + 3.0, cy + 2.0), pos2(ax, cy - 2.5)] } else { vec![pos2(ax - 3.0, cy - 2.0), pos2(ax + 3.0, cy - 2.0), pos2(ax, cy + 2.5)] };
                hp.add(egui::Shape::convex_polygon(pts, grey(200), Stroke::NONE));
            }
            if resp.clicked() && !matches!(c, Col::Lock | Col::DeckLetter) {
                // a click sorts by the column; a second click inverts; # gives the original order
                self.lib.sort = if sc == *c { (*c, !asc) } else { (*c, true) };
                self.lib.inline = None;
            }
            resp.context_menu(|ui| self.column_menu(ui));
        }
        // ---- rows
        let lr = Rect::from_min_max(pos2(rect.left(), rect.top() + HEAD_H), pos2(rect.right(), rect.bottom() - bar_h));
        let list = self.vis.clone();
        let positions = self.lib.vis_pos.clone();
        let n = list.len();
        let mut on_deck: [Option<usize>; NDECKS] = [None; NDECKS];
        let mut playing = [false; NDECKS];
        for d in 0..NDECKS {
            on_deck[d] = eng.decks[d].lib_idx;
            playing[d] = eng.decks[d].playing;
        }
        let prep = self.prep_keys();
        let hist = self.view.is_history();
        // Key Highlighting reference: the focused deck, or the tempo master
        let ref_deck = if self.lib.prefs.key_ref_focus { self.lib.focus_deck } else { eng.master_deck.unwrap_or(self.lib.focus_deck) };
        // the key it is locked to (key lock and key shift applied), HV-056
        let rd = &eng.decks[ref_deck.min(NDECKS - 1)];
        let ref_key = locked_key(rd.analysed_key.or(rd.track.as_ref().and_then(|t| t.key)), rd.keylock_active(rd.speed()), rd.key_total());
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let dragging_tracks = matches!(self.lib.ui.drag, Some(Drag::Tracks(..)));
        let mut row_rects: Vec<Rect> = Vec::new();
        let mut first_row = 0;
        let mut load_req: Option<(usize, usize)> = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(lr));
        // show_rows takes its row pitch from this spacing, so it must be 0 before the call: rows are
        // drawn row_h apart, and any other value makes egui's offset-to-row maths drift (HV-065)
        child.spacing_mut().item_spacing.y = 0.0;
        // HV-065: the list scrolls in whole rows. `list_off` is the one true offset (always a multiple
        // of row_h); the wheel is read here, not by egui, and the viewport is exactly `lr`
        let view_h = lr.height();
        self.list_view = (row_h, view_h);
        let mut off = snap_off(self.list_off, row_h, n, view_h);
        if pointer.is_some_and(|p| lr.contains(p) && wheel_free(ui, p)) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
                let (o, acc) = wheel_offset(off, self.list_wheel, dy, row_h, n, view_h);
                off = o;
                self.list_wheel = acc;
            }
        }
        if std::mem::take(&mut self.follow_sel) {
            if let Some(p) = self.selected.and_then(|s| list.iter().position(|&x| x == s)) {
                off = follow_offset(off, p, row_h, view_h, n);
            }
        }
        let area = egui::ScrollArea::vertical()
            .id_salt("track_list")
            .auto_shrink([false, false])
            .scroll_source(egui::containers::scroll_area::ScrollSource { scroll_bar: true, drag: egui::containers::scroll_area::DragScroll::Never, mouse_wheel: false })
            .vertical_scroll_offset(off);
        let out = area.show_rows(&mut child, row_h, n, |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            first_row = range.start;
            let mut inline_drawn = false;
            for k in range {
                let i = list[k];
                if i >= self.entries.len() {
                    continue;
                }
                let pos = positions.get(k).copied().flatten();
                let (rr, resp) = ui.allocate_exact_size(vec2(lr.width() - 12.0, row_h), Sense::click_and_drag());
                let rr = Rect::from_min_size(rr.min - vec2(hs, 0.0), vec2(used, row_h));
                row_rects.push(rr);
                let sel = self.lib.sel.contains(&i) || (self.lib.sel.is_empty() && self.selected == Some(i));
                let bg = if sel { LIST_SELECT } else if resp.hovered() { grey(40) } else if k % 2 == 0 { grey(28) } else { grey(20) };
                ui.painter().rect_filled(rr, CornerRadius::ZERO, bg);
                let e = &self.entries[i];
                let tc = if self.preview_idx == Some(i) {
                    PRELISTEN
                } else if sel {
                    Color32::WHITE
                } else if e.missing {
                    grey(105)
                } else {
                    TEXT
                };
                let letters: Vec<(usize, bool)> = (0..NDECKS).filter(|&d| on_deck[d] == Some(i)).map(|d| (d, playing[d])).collect();
                let in_prep = prep.contains(&library::entry_ref(e));
                let info = RowInfo { i, k, pos, tc, fs, letters, in_prep, hist, ref_key, hovered: resp.hovered(), bold: sel };
                let mut click_used = false;
                for (c, &(x, w)) in cols.iter().zip(lay.iter()) {
                    let cr = Rect::from_min_size(pos2(rr.left() + x, rr.top()), vec2(w, row_h));
                    let editing = !inline_drawn && matches!(&self.lib.inline, Some((ei, ec, _)) if *ei == i && ec == c);
                    if editing {
                        inline_drawn = true;
                        self.inline_editor(ui, cr);
                        continue;
                    }
                    click_used |= self.list_cell(ui, cr, *c, &info, &resp);
                }
                if resp.clicked() && !click_used {
                    let m = ui.input(|i| i.modifiers);
                    if m.command {
                        if !self.lib.sel.insert(i) {
                            self.lib.sel.remove(&i);
                        }
                        self.lib.anchor = Some(k);
                    } else if let (true, Some(a)) = (m.shift, self.lib.anchor) {
                        let (lo, hi) = (a.min(k).min(n - 1), a.max(k).min(n - 1));
                        self.lib.sel = list[lo..=hi].iter().copied().collect();
                    } else {
                        self.lib.sel = [i].into_iter().collect();
                        self.lib.anchor = Some(k);
                    }
                    self.selected = Some(i);
                }
                if resp.secondary_clicked() && !self.lib.sel.contains(&i) {
                    self.lib.sel = [i].into_iter().collect();
                    self.lib.anchor = Some(k);
                    self.selected = Some(i);
                }
                if resp.double_clicked() {
                    let col = resp
                        .interact_pointer_pos()
                        .and_then(|p| cols.iter().zip(lay.iter()).find(|(_, (x, w))| p.x >= rr.left() + x && p.x < rr.left() + x + w).map(|(c, _)| *c));
                    match col {
                        // Allow Inline Editing in List Window: double-click a tag to edit it
                        Some(c) if self.lib.prefs.inline_edit && c.editable() => {
                            self.lib.inline = Some((i, c, library::cell_text(&self.entries[i], c)));
                            self.lib.ui.inline_focus = true;
                        }
                        _ => {
                            let d = if !playing[0] && (playing[1] || on_deck[0].is_none()) { 0 } else { 1 };
                            load_req = Some((d, i));
                        }
                    }
                }
                if resp.drag_started() {
                    if !self.lib.sel.contains(&i) {
                        self.lib.sel = [i].into_iter().collect();
                        self.lib.anchor = Some(k);
                        self.selected = Some(i);
                    }
                    let s = self.selection();
                    self.lib.ui.drag = Some(Drag::Tracks(s, self.view.clone()));
                }
                resp.context_menu(|ui| self.track_menu(ui, eng));
            }
        });
        // a scroll-bar drag moved egui's offset away from ours: take it, snapped to a row
        let shown = out.state.clamped_offset().y;
        let egui_max = (out.content_size.y - out.inner_rect.height()).max(0.0);
        self.list_off = if (shown - off.min(egui_max)).abs() > 0.5 {
            ui.ctx().request_repaint();
            snap_off(shown, row_h, n, view_h)
        } else {
            off
        };
        if let Some((d, i)) = load_req {
            self.request_load(d, i, eng, false);
        }
        // Traktor's first row starts under the header with a 1 px line of the list's own background (HV-057)
        ui.painter().rect_filled(Rect::from_min_size(lr.min, vec2(lr.width(), 1.0)), CornerRadius::ZERO, BROWSER_BG);
        // ---- sideways scroll bar (only when the columns are wider than the list)
        if max_hs > 0.0 {
            let track = Rect::from_min_size(pos2(rect.left(), rect.bottom() - bar_h), vec2(avail, bar_h));
            let tw = (avail * avail / used).max(24.0).min(avail);
            let thumb = Rect::from_min_size(pos2(track.left() + (avail - tw) * hs / max_hs, track.top() + 1.0), vec2(tw, bar_h - 2.0));
            let resp = ui.interact(track, ui.scope_id().with("list_hbar"), Sense::click_and_drag());
            if let (true, Some(p)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
                if avail > tw {
                    self.lib.ui.list_hscroll = ((p.x - track.left() - tw / 2.0) / (avail - tw) * max_hs).clamp(0.0, max_hs);
                }
            }
            ui.painter().rect_filled(track, CornerRadius::ZERO, grey(16));
            ui.painter().rect_filled(thumb, CornerRadius::from(2.0), grey(if resp.hovered() || resp.dragged() { 96 } else { 70 }));
        }
        // ---- drop position (the orange insert line), only inside a playlist
        if dragging_tracks && self.current_playlist().is_some() {
            if let Some(p) = pointer.filter(|p| lr.contains(*p)) {
                let (at, line_y) = match row_rects.iter().position(|rr| p.y < rr.center().y) {
                    Some(j) => (first_row + j, row_rects[j].top()),
                    None => (n, row_rects.last().map(|r| r.bottom()).unwrap_or(lr.top())),
                };
                ui.painter().line_segment([pos2(lr.left(), line_y), pos2(lr.right() - 12.0, line_y)], Stroke::new(2.0, INSERT_ORANGE));
                self.lib.ui.targets.push((lr, Target::List(at)));
            }
        }
        if n == 0 && self.view == View::RemixSets && !self.lib.tree.remix_sets.is_empty() {
            self.remix_set_rows(ui, lr);
            return;
        }
        if n == 0 {
            let link_msg = match &self.view {
                View::Link(i) | View::LinkFolder(i, _) => Some(format!("{} {}.", coll::LINK_SERVICES[*i as usize], coll::LINK_WHY)),
                _ => None,
            };
            let msg = link_msg.as_deref().unwrap_or(match &self.view {
                View::Node(id) if matches!(self.lib.tree.find(*id).map(|x| &x.kind), Some(NodeKind::Smart(_))) => "No tracks match this Smartlist's filters (right-click it > Edit Smartlist).",
                View::Node(_) => "This playlist is empty. Drag tracks onto it from another list.",
                View::Playlists => "Right-click Playlists to create a playlist, a folder or a Smartlist.",
                View::Explorer => "Open a drive or folder below Explorer to see its music files.",
                View::Archive => "Open Archive to see the History of earlier sessions.",
                View::Recordings => "No recordings yet. Press REC at the top to record your mix.",
                View::History => "Tracks you play show up here, with start time, duration and deck.",
                View::ITunes => "No iTunes Library found.",
                _ if !self.search.is_empty() => "No tracks match the search.",
                _ => "No tracks here yet. Add a music folder (Preferences > File Management) or drop files here.",
            });
            label(ui, lr.center(), Align2::CENTER_CENTER, msg, 12.0, TEXT_DIM);
        }
    }

    /// HV-058: Track Collection > All Remix Sets: one row per imported Remix Set (.trak or Traktor
    /// Pak): its name, samples and file. A click opens its samples; the right-click menu loads it
    /// into a Remix Deck (as dragging a Remix Set onto a deck does in Traktor).
    fn remix_set_rows(&mut self, ui: &mut Ui, lr: Rect) {
        let rows: Vec<(u64, String, usize, PathBuf)> = self
            .lib
            .tree
            .remix_sets
            .iter()
            .filter_map(|(id, f)| {
                let n = self.lib.tree.find(*id)?;
                let count = match &n.kind {
                    NodeKind::Playlist(k) => k.len(),
                    _ => 0,
                };
                Some((*id, n.name.clone(), count, f.clone()))
            })
            .collect();
        let rh = 20.0;
        for (k, (id, name, count, file)) in rows.iter().enumerate() {
            let r = Rect::from_min_size(pos2(lr.left(), lr.top() + k as f32 * rh), vec2(lr.width(), rh));
            if r.top() > lr.bottom() {
                break;
            }
            let resp = ui.interact(r, ui.scope_id().with(("remix-set-row", id)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::ZERO, grey(40));
            }
            let kind = if crate::remix::file_is_pak(file) { "Traktor Pak" } else { "Remix Set" };
            let fname = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            label(ui, pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, name, 12.0, TEXT);
            label(ui, pos2(r.left() + lr.width() * 0.45, r.center().y), Align2::LEFT_CENTER, &format!("{count} samples   {kind}   {fname}"), 11.0, TEXT_DIM);
            if resp.clicked() {
                self.set_view(View::Node(*id));
            }
            let file = file.clone();
            resp.context_menu(|ui| {
                for d in 0..crate::engine::NDECKS {
                    if mi(ui, &format!("Load into Remix Deck {}", crate::app::deck_name(d))) {
                        self.remix_load_set(d, file.clone());
                    }
                }
                if mi(ui, "Show Samples") {
                    self.set_view(View::Node(*id));
                }
            });
        }
    }

    /// HV-112: take what the background re-analysis finished; at its end, count again.
    fn poll_reanalyse(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        // the waveform run: when it ends, count again (0 hides the line)
        if self.lib.reanalyse.waves.as_ref().is_some_and(|p| !p.running.load(Relaxed)) {
            self.lib.reanalyse.waves = None;
            self.lib.reanalyse.waves_missing = Some(crate::browser_logic::waves_missing());
        }
        let Some(rx) = self.lib.reanalyse.rx.as_ref() else { return };
        // finished? read before draining: the run sends every song before it stops running
        let done = self.lib.reanalyse.progress.as_ref().is_some_and(|p| !p.running.load(Relaxed));
        let mut got = Vec::new();
        while let Ok(x) = rx.try_recv() {
            got.push(x);
        }
        for (path, det, sr) in got {
            if let Some(i) = self.index_of_ref(&path.to_string_lossy()) {
                crate::browser_logic::apply_reanalysis(&mut self.entries[i], &det, Some(sr));
                self.lib.needs.touch(&self.entries, i);
                self.mark_dirty();
            }
        }
        if done {
            self.lib.reanalyse.rx = None;
            self.lib.reanalyse.progress = None;
            self.lib.reanalyse.count = Some(crate::track::older_analysis_count());
        }
    }

    /// HV-112: the summary at the top of the Preparation list, one line each: how many songs can
    /// be re-analysed with the newer analyser [Re-analyse], and how many need their waveform
    /// prepared ahead of a set [Prepare] (HV-113); while one runs, its progress and [Stop]; a line
    /// at 0 is hidden, and with both at 0 there is no strip. Returns the list's rect below it.
    fn reanalyse_strip(&mut self, ui: &mut Ui, rect: Rect) -> Rect {
        use std::sync::atomic::Ordering::Relaxed;
        if self.lib.reanalyse.count.is_none() {
            self.lib.reanalyse.count = Some(crate::track::older_analysis_count());
        }
        if self.lib.reanalyse.waves_missing.is_none() {
            self.lib.reanalyse.waves_missing = Some(crate::browser_logic::waves_missing());
        }
        let prog = |p: &std::sync::Arc<crate::track::ReanalyseProgress>| (p.done.load(Relaxed), p.total.load(Relaxed));
        let run = self.lib.reanalyse.progress.as_ref().map(prog);
        let waves = self.lib.reanalyse.waves.as_ref().map(prog);
        let re_words = crate::browser_logic::reanalyse_line(self.lib.reanalyse.count.unwrap_or(0), run);
        let wave_words = crate::browser_logic::waves_line(self.lib.reanalyse.waves_missing.unwrap_or(0), waves);
        let lines: Vec<(bool, String)> = [(false, re_words), (true, wave_words)].into_iter().filter_map(|(w, t)| t.map(|t| (w, t))).collect();
        if lines.is_empty() {
            return rect;
        }
        let h = 26.0;
        let mut top = rect.top();
        for (is_waves, words) in lines {
            let strip = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), h));
            top = strip.bottom();
            ui.painter().rect_filled(strip, CornerRadius::ZERO, grey(30));
            label(ui, pos2(strip.left() + 10.0, strip.center().y), Align2::LEFT_CENTER, &words, 12.0, TEXT);
            let running = if is_waves { waves.is_some() } else { run.is_some() };
            let b = Rect::from_min_size(pos2(strip.right() - 110.0, strip.top() + 3.0), vec2(100.0, h - 6.0));
            let resp = ui.interact(b, ui.scope_id().with(if is_waves { "waves-btn" } else { "reanalyse-btn" }), Sense::click());
            ui.painter().rect_stroke(b, CornerRadius::from(3.0), Stroke::new(1.0, grey(if resp.hovered() { 160 } else { 100 })), egui::StrokeKind::Inside);
            label(ui, b.center(), Align2::CENTER_CENTER, if running { "Stop" } else if is_waves { "Prepare" } else { "Re-analyse" }, 12.0, TEXT);
            if !resp.clicked() {
                continue;
            }
            let state = &mut self.lib.reanalyse;
            match (is_waves, &state.waves, &state.progress) {
                (true, Some(p), _) | (false, _, Some(p)) => p.cancel.store(true, Relaxed),
                (true, None, _) => {
                    let paths: Vec<std::path::PathBuf> = self.entries.iter().filter_map(|e| e.path.clone()).collect();
                    let p = std::sync::Arc::new(crate::track::ReanalyseProgress::default());
                    crate::track::start_prepare_waves(paths, p.clone());
                    state.waves = Some(p);
                }
                (false, _, None) => {
                    let p = std::sync::Arc::new(crate::track::ReanalyseProgress::default());
                    state.rx = Some(crate::track::start_reanalyse_older(p.clone()));
                    state.progress = Some(p);
                }
            }
        }
        if run.is_some() || waves.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        Rect::from_min_max(pos2(rect.left(), top), rect.max)
    }

    /// The overview stripe of a track in the PREVIEW column (read once from the stripe store).
    fn draw_list_stripe(&mut self, ui: &Ui, rect: Rect, i: usize) {
        let Some(e) = self.entries.get(i).filter(|e| e.has_stripe) else { return };
        let key = library::entry_ref(e);
        if self.lib.ui.list_stripes.len() > 600 {
            self.lib.ui.list_stripes.clear();
        }
        let stripe = self.lib.ui.list_stripes.entry(key.clone()).or_insert_with(|| library::load_stripe(&key)).clone();
        let Some(s) = stripe.filter(|s| !s.is_empty()) else { return };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::ZERO, grey(8));
        let n = s.len();
        let w = rect.width().max(1.0) as usize;
        let mid = rect.center().y;
        let hh = rect.height() * 0.5;
        for x in 0..w {
            let c = s[(x * n / w).min(n - 1)];
            let h = (c[3] as f32 / 255.0).max(0.04) * hh;
            let col = spectrum_color(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
            let xx = rect.left() + x as f32 + 0.5;
            p.line_segment([pos2(xx, mid - h), pos2(xx, mid + h)], Stroke::new(1.0, col.gamma_multiply(0.85)));
        }
    }

    /// Install the chosen browser font in the context when the choice changed (HV-057).
    fn sync_browser_font(&mut self, ctx: &egui::Context) {
        let face = self.lib.prefs.font_face.clone();
        if self.lib.ui.face_loaded.as_ref().map(|(f, _)| f == &face).unwrap_or(face.is_empty()) {
            return;
        }
        let ok = !face.is_empty()
            && crate::browser_logic::font_file(&crate::browser_logic::windows_fonts_dir(), &face)
                .and_then(|p| std::fs::read(p).ok())
                .map(|bytes| {
                    ctx.add_font(egui::epaint::text::FontInsert::new(
                        &format!("browser_{face}"),
                        egui::FontData::from_owned(bytes),
                        vec![egui::epaint::text::InsertFontFamily {
                            family: egui::FontFamily::Name(face.clone().into()),
                            priority: egui::epaint::text::FontPriority::Highest,
                        }],
                    ));
                })
                .is_some();
        self.lib.ui.face_loaded = Some((face, ok));
    }

    /// The font family of the track list, tree and inline editor.
    fn browser_family(&self) -> egui::FontFamily {
        match &self.lib.ui.face_loaded {
            Some((f, true)) if *f == self.lib.prefs.font_face => egui::FontFamily::Name(f.clone().into()),
            _ => egui::FontFamily::Proportional,
        }
    }

    fn inline_editor(&mut self, ui: &mut Ui, cr: Rect) {
        let fam = self.browser_family();
        let font = |s: f32| egui::FontId::new(s, fam.clone());
        let Some((i, c, mut text)) = self.lib.inline.take() else { return };
        let te = egui::TextEdit::singleline(&mut text).font(font(self.lib.prefs.font_size)).margin(egui::Margin::symmetric(2, 0));
        let resp = ui.put(cr, te);
        if self.lib.ui.inline_focus {
            resp.request_focus();
            self.lib.ui.inline_focus = false;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Esc aborts inline editing
            return;
        }
        if resp.lost_focus() {
            // Enter (or leaving the field) confirms
            self.ensure_in_collection(i);
            library::set_cell(&mut self.entries[i], c, &text);
            self.mark_dirty();
            self.write_tags(&[i], None);
            return;
        }
        self.lib.inline = Some((i, c, text));
    }

    /// Draw one cell. Returns true when a click on it was used (rating, colour search).
    fn list_cell(&mut self, ui: &mut Ui, cr: Rect, c: Col, r: &RowInfo, resp: &egui::Response) -> bool {
        let fam = self.browser_family();
        let font = |s: f32| egui::FontId::new(s, fam.clone());
        let p = ui.painter().with_clip_rect(cr);
        let tc = r.tc;
        let cy = cr.center().y;
        let text = |s: &str, col: Color32| {
            p.text(pos2(cr.left() + 4.0, cy), Align2::LEFT_CENTER, s, font(r.fs), col);
            if r.bold {
                // the selected row is bold: egui has no bold face, so the text is drawn twice, half a pixel apart
                p.text(pos2(cr.left() + 4.5, cy), Align2::LEFT_CENTER, s, font(r.fs), col);
            }
        };
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let pointer_in = resp.hovered() && pointer.map(|q| cr.contains(q)).unwrap_or(false);
        match c {
            Col::Index => {
                let n = r.pos.map(|p| p + 1).unwrap_or(r.k + 1);
                text(&n.to_string(), if r.tc == Color32::WHITE { Color32::WHITE } else { grey(130) });
            }
            Col::DeckLetter => {
                // the letters of the decks holding the track, in grey (white on the selected row)
                let mut x = cr.left() + 6.0;
                for &(d, _) in &r.letters {
                    p.text(pos2(x, cy), Align2::LEFT_CENTER, deck_name(d), font(r.fs), if r.bold { Color32::WHITE } else { grey(170) });
                    x += r.fs * 0.8;
                }
            }
            Col::Lock => {
                if self.entries[r.i].bpm_locked {
                    draw_lock(&p, pos2(cr.left() + 13.0, cy), grey(if r.bold { 220 } else { 150 }));
                }
            }
            Col::Status => {
                let e = &self.entries[r.i];
                let mut x = cr.left() + 5.0;
                let ic = |x: f32| pos2(x + 4.0, cy);
                if e.missing {
                    p.text(ic(x), Align2::CENTER_CENTER, "!", font(r.fs + 1.0), Color32::from_rgb(230, 70, 60));
                    x += 10.0;
                } else if r.hist {
                    // the History triangle: played in that session (previewed tracks are never listed)
                    let c0 = ic(x);
                    p.add(egui::Shape::convex_polygon(vec![c0 + vec2(-3.0, -4.0), c0 + vec2(4.0, 0.0), c0 + vec2(-3.0, 4.0)], grey(170), Stroke::NONE));
                    x += 10.0;
                } else if e.played {
                    draw_check(&p, ic(x), grey(190));
                    x += 10.0;
                }
                if r.in_prep {
                    draw_diamond(&p, ic(x), 3.5, PRELISTEN);
                    x += 10.0;
                }
                // HV-081 / HV-098: the song's stems: ready (Traktor marks stem files with an icon
                // too), waiting their turn, or being made (x % and the time left on hover)
                let status = e.path.as_ref().map(|f| self.stems_status(f)).unwrap_or(crate::stemjobs::StemStatus::None);
                let cell = stem_cell(&status);
                match cell {
                    Some(StemCell::Ready) => draw_stems_mark(&p, ic(x), r.bold),
                    Some(StemCell::Queued(n)) => {
                        p.circle_stroke(ic(x), 3.5, Stroke::new(1.2, grey(150)));
                        p.text(ic(x) + vec2(8.0, 0.0), Align2::LEFT_CENTER, n.to_string(), font(r.fs - 1.0), grey(150));
                    }
                    Some(StemCell::Running(pct)) => {
                        let bar = Rect::from_min_size(ic(x) + vec2(-4.0, -2.0), vec2(22.0, 4.0));
                        p.rect_filled(bar, CornerRadius::ZERO, grey(55));
                        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * pct, bar.height())), CornerRadius::ZERO, crate::stemdeck::STEM_COLORS[1]);
                        p.text(bar.right_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, format!("{:.0}%", pct * 100.0), font(r.fs - 1.0), grey(190));
                    }
                    None => {}
                }
                if cell.is_some() {
                    if let Some(w) = status.words() {
                        ui.interact(cr, ui.scope_id().with(("stem-status", r.i)), Sense::hover()).on_hover_text(w);
                    }
                }
            }
            Col::Cover => {
                // the artwork fills the row's height, cropped to the column's width
                let rect = Rect::from_min_size(pos2(cr.left() + 3.0, cr.top()), vec2(cr.width() - 6.0, cr.height()));
                self.draw_cover_crop(ui, rect, r.i);
            }
            Col::Analyzed => {
                if self.entries[r.i].analyzed {
                    draw_check(&p, pos2(cr.left() + 12.0, cy), grey(if r.bold { 230 } else { 170 }));
                }
            }
            Col::Preview => {
                let rect = Rect::from_min_max(pos2(cr.left() + 3.0, cr.top() + 4.0), pos2(cr.right() - 3.0, cr.bottom() - 4.0));
                self.draw_list_stripe(ui, rect, r.i);
            }
            Col::StartTime | Col::Duration | Col::Deck => {
                if let Some(h) = self.hist_item(r.pos) {
                    let s = match c {
                        Col::StartTime => h.start.clone(),
                        Col::Duration => fmt_time(h.duration),
                        _ => deck_name(h.deck).to_string(),
                    };
                    text(&s, tc);
                }
            }
            Col::Key => {
                if let Some(k) = self.entries[r.i].key {
                    let lit = coll::key_highlighted(self.lib.prefs.key_highlight, k, r.ref_key);
                    text(&crate::track::key_label(k), if lit { key_color(k) } else { tc });
                }
            }
            Col::Rating => {
                let rating = self.entries[r.i].rating;
                for s in 0..5u8 {
                    let c0 = pos2(cr.left() + 8.0 + s as f32 * 10.0, cy);
                    draw_diamond(&p, c0, 3.2, if s < rating { grey(220) } else { grey(55) });
                }
                if resp.clicked() && pointer_in {
                    if let Some(q) = resp.interact_pointer_pos() {
                        let star = (((q.x - cr.left() - 3.0) / 10.0).floor() as i32 + 1).clamp(0, 5) as u8;
                        let new = if star == rating { 0 } else { star };
                        let idxs = if self.lib.sel.contains(&r.i) { self.selection() } else { vec![r.i] };
                        for &i in &idxs {
                            self.ensure_in_collection(i);
                            self.entries[i].rating = new;
                        }
                        self.mark_dirty();
                        self.write_tags(&idxs, None);
                        return true;
                    }
                }
            }
            Col::Color => {
                let col = self.entries[r.i].color;
                if col > 0 {
                    let sw = Rect::from_min_size(pos2(cr.left() + 4.0, cy - 5.0), vec2((cr.width() - 22.0).max(10.0), 10.0));
                    p.rect_filled(sw, CornerRadius::from(2.0), library::color32(col));
                }
                // the magnifier shows only tracks with the same colour (manual line 3735)
                if r.hovered && col > 0 {
                    let mr = Rect::from_center_size(pos2(cr.right() - 9.0, cy), vec2(14.0, 14.0));
                    let over = pointer.map(|q| mr.contains(q)).unwrap_or(false);
                    draw_magnifier(&p, mr.center(), if over { Color32::WHITE } else { grey(170) });
                    if resp.clicked() && resp.interact_pointer_pos().map(|q| mr.contains(q)).unwrap_or(false) {
                        self.search = format!("color:{}", library::color_name(col).to_lowercase());
                        return true;
                    }
                }
            }
            _ => {
                let mut s = library::cell_text(&self.entries[r.i], c);
                // HV-112: in the Preparation list a song's title says where its stems stand
                if c == Col::Title && matches!(self.view, View::Node(id) if self.lib.tree.prep == Some(id)) {
                    let stems = self.entries[r.i].path.as_ref().and_then(|f| crate::browser_logic::prep_stem_words(&self.stems_status(f)));
                    if let Some(w) = stems.or_else(|| coll::need_words(&self.entries[r.i])) {
                        s = format!("{s}   · {w}");
                    }
                }
                let col = if c == Col::Comment && self.entries[r.i].comment.is_empty() { TEXT_DIM } else { tc };
                text(&s, col);
            }
        }
        false
    }

    /// Does any track have data for this column? (Lyrics and Preview are greyed without.)
    fn column_has_data(&self, c: Col) -> bool {
        match c {
            Col::Lyrics => self.entries.iter().any(|e| !e.lyrics.is_empty()),
            Col::Preview => self.entries.iter().any(|e| e.has_stripe),
            _ => true,
        }
    }

    fn column_menu(&mut self, ui: &mut Ui) {
        for c in column_menu_cols() {
            // "Icons" is the status column with the lock and the deck letters
            let group: &[Col] = if c == Col::Status { &[Col::Status, Col::Lock, Col::DeckLetter] } else { std::slice::from_ref(&c) };
            let mut on = self.lib.prefs.columns.contains(&c);
            let usable = on || self.column_has_data(c);
            if ui.add_enabled(usable, egui::Checkbox::new(&mut on, c.menu_name())).changed() {
                let mut v = self.lib.prefs.columns.clone();
                for g in group {
                    v.retain(|x| x != g);
                    if on {
                        v.push(*g);
                    }
                }
                // keep the usual column order
                v.sort_by_key(|x| col_rank(*x));
                self.lib.prefs.columns = v;
                self.save_browser_prefs();
            }
        }
        ui.separator();
        let mut gain = self.lib.prefs.columns.contains(&Col::Gain);
        if ui.checkbox(&mut gain, "Gain").changed() {
            if gain {
                self.lib.prefs.columns.push(Col::Gain);
                self.lib.prefs.columns.sort_by_key(|x| col_rank(*x));
            } else {
                self.lib.prefs.columns.retain(|x| *x != Col::Gain);
            }
            self.save_browser_prefs();
        }
        if mi(ui, "Default Columns") {
            self.lib.prefs.columns = coll::DEFAULT_COLS.to_vec();
            self.save_browser_prefs();
        }
    }

    fn track_menu(&mut self, ui: &mut Ui, eng: &mut Engine) {
        let sel = self.selection();
        if sel.is_empty() {
            ui.close();
            return;
        }
        let first = sel[0];
        let st = TrackMenuState {
            decks: self.shown_decks(),
            in_playlist: self.current_playlist().is_some(),
            any_unlocked: sel.iter().any(|&i| !self.entries[i].bpm_locked),
            any_locked: sel.iter().any(|&i| self.entries[i].bpm_locked),
            any_outside: sel.iter().any(|&i| !self.entries[i].in_collection),
        };
        let has_file = self.entries[first].path.is_some();
        let any_file = sel.iter().any(|&i| self.entries[i].source == Source::File);
        let any_coll = sel.iter().any(|&i| self.entries[i].in_collection);
        for it in track_menu_items(&st) {
            if it == "-" {
                ui.separator();
                continue;
            }
            if it == "Color" {
                ui.menu_button("Color", |ui| {
                    for c in 0..=COLORS.len() as u8 {
                        let name = if c == 0 { "None" } else { library::color_name(c) };
                        let resp = ui.button(format!("       {name}"));
                        if c > 0 {
                            let sw = Rect::from_min_size(pos2(resp.rect.left() + 6.0, resp.rect.center().y - 5.0), vec2(14.0, 10.0));
                            ui.painter().rect_filled(sw, CornerRadius::from(2.0), library::color32(c));
                        }
                        if resp.clicked() {
                            self.set_color(&sel, c);
                            ui.close();
                        }
                    }
                });
                continue;
            }
            // Set Type has no counterpart here: shown greyed, as in Traktor. HV-081: Generate Stems
            // queues the songs for their stems where the stems models are in place
            let on = match it {
                "Generate Stems" => any_file && crate::stems::can_separate(),
                "Remove Stems" => any_file,
                "Set Type To Track" | "Set Type To One-Shot Sample" | "Set Type To Looped Sample" => false,
                "Show Track In Explorer" => has_file,
                "Relocate" => any_file,
                "Delete from Collection" => any_coll,
                _ => true,
            };
            if !mi_on(ui, on, it) {
                continue;
            }
            if let Some(d) = it.strip_prefix("Load into Track Deck ").and_then(|l| l.bytes().next()) {
                self.request_load((d - b'A') as usize, first, eng, false);
                continue;
            }
            match it {
                "Edit" => self.open_edit(sel.clone()),
                "Reset Played-State" => self.reset_played(&sel),
                "Import Cover" => self.lib.dlg.file_req = Some(FileReq::ImportCover(sel.clone())),
                "Delete Cover" => self.delete_cover(&sel),
                "Relocate" => self.lib.dlg.file_req = Some(FileReq::Relocate(sel.clone())),
                "Analyze" => self.open_analyze(sel.clone()),
                "Generate Stems" => self.prepare_stems(&sel),
                "Remove Stems" => self.remove_stems(&sel),
                "Enable Analysis Lock" => self.set_lock(&sel, true),
                "Disable Analysis Lock" => self.set_lock(&sel, false),
                "Show Track In Explorer" => self.show_in_explorer(first),
                "Search in Playlists" => self.search_in_playlists(&sel),
                "Check Consistency" => {
                    self.check_files();
                    self.lib.dlg.consistency_pending = true;
                }
                "Delete from Collection" => {
                    let t: Vec<usize> = sel.iter().copied().filter(|&i| self.entries[i].in_collection).collect();
                    self.open_delete(t, false);
                }
                "Append to Preparation List" => self.prep_append(&sel),
                "Add as Next to Preparation List" => self.prep_add_next(&sel),
                // ---- Harvesta's own items
                "Preview" => self.start_preview(first, true, eng),
                "Restore AutoGain" => self.restore_autogain(&sel, eng),
                "BPM Lock" => self.set_lock(&sel, true),
                "BPM Unlock" => self.set_lock(&sel, false),
                "Import to Collection" => {
                    for &i in &sel {
                        self.ensure_in_collection(i);
                        if let Some(p) = self.entries[i].path.clone() {
                            self.read_tags_later(p);
                        }
                    }
                    self.message = format!("Added {} tracks to the Track Collection.", sel.len());
                }
                // removes the entries from this playlist only
                "Delete from Playlist" => self.delete_from_playlist(),
                "Select All" => self.lib.sel = self.vis.iter().copied().collect(),
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ track info and status

    fn track_info(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, CornerRadius::ZERO, grey(14));
        let Some(i) = self.selected.filter(|&i| i < self.entries.len()) else { return };
        let e = &self.entries[i];
        let mut parts = vec![if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) }];
        for s in [&e.album, &e.genre, &e.label] {
            if !s.is_empty() {
                parts.push(s.clone());
            }
        }
        if let Some(b) = e.bpm {
            parts.push(format!("{b:.2} BPM"));
        }
        if let Some(k) = e.key {
            parts.push(crate::track::key_label(k));
        }
        if let Some(s) = e.seconds {
            parts.push(fmt_time(s));
        }
        if e.play_count > 0 {
            parts.push(format!("played {}x", e.play_count));
        }
        match (&e.path, e.source) {
            (_, Source::Demo(_)) => parts.push("built-in demo".into()),
            (Some(p), _) => parts.push(p.to_string_lossy().to_string()),
            _ => {}
        }
        ui.painter()
            .with_clip_rect(r.shrink(1.0))
            .text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, parts.join("   |   "), font(10.5), TEXT);
    }

    /// Total size of the listed files in MB (cached while the list stays the same; not worked
    /// out for very long lists).
    fn listed_megabytes(&mut self) -> Option<f64> {
        const MAX_FILES: usize = 2000;
        if self.vis.len() > MAX_FILES {
            return None;
        }
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.vis.hash(&mut h);
        self.lib.generation.hash(&mut h);
        let key = h.finish();
        if let Some((k, mb)) = self.lib.ui.size_cache {
            if k == key {
                return Some(mb);
            }
        }
        let paths: Vec<PathBuf> = self.vis.iter().filter_map(|&i| self.entries.get(i)).filter_map(|e| e.path.clone()).collect();
        if paths.is_empty() {
            return None;
        }
        let sum = move |paths: &[PathBuf]| paths.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum::<u64>() as f64 / 1_048_576.0;
        if self.shot_path.is_some() {
            // screenshot runs: the same picture every time
            let mb = sum(&paths);
            self.lib.ui.size_cache = Some((key, mb));
            return Some(mb);
        }
        // rc.40 (Yoga soak): asking Windows for up to 2,000 file sizes took 120-225 ms of a
        // frame on every track load (a load changes the list's generation); a worker does it and
        // the old total shows until the new one is in
        if let Some((k, rx)) = &self.lib.ui.size_job {
            match rx.try_recv() {
                Ok(mb) => {
                    let k = *k;
                    self.lib.ui.size_job = None;
                    self.lib.ui.size_cache = Some((k, mb));
                    if k == key {
                        return Some(mb);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return self.lib.ui.size_cache.map(|c| c.1),
                Err(_) => self.lib.ui.size_job = None,
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("list sizes".into())
            .spawn(move || {
                let _ = tx.send(sum(&paths));
            })
            .ok()?;
        self.lib.ui.size_job = Some((key, rx));
        self.lib.ui.size_cache.map(|c| c.1)
    }

    fn status_bar(&mut self, ui: &mut Ui, st: Rect, eng: &mut Engine) {
        ui.painter().rect_filled(st, CornerRadius::ZERO, BROWSER_BG);
        ui.painter().hline(st.x_range(), st.top() + 0.5, Stroke::new(1.0, grey(6)));
        let st = Rect::from_min_max(pos2(st.left() + 10.0, st.top() + 1.0), pos2(st.right() - 6.0, st.bottom()));
        let show_btns = st.width() >= 480.0;
        let btns_w = if show_btns { 168.0 } else { 0.0 };
        if show_btns {
            let cy = st.center().y;
            let bh = 20.0;
            let by = cy - bh * 0.5;
            let has_sel = self.selected.is_some();
            let bx0 = st.right() - 162.0;
            let la_r = Rect::from_min_size(pos2(bx0, by), vec2(50.0, bh));
            let lb_r = Rect::from_min_size(pos2(la_r.right() + 3.0, by), vec2(50.0, bh));
            let cr_r = Rect::from_min_size(pos2(lb_r.right() + 3.0, by), vec2(54.0, bh));
            if flat(ui, la_r, "status_load_a", "LOAD A", has_sel, DECK_BLUE)
                .on_hover_text("Load the selected track into Deck A")
                .clicked()
            {
                if let Some(i) = self.selected {
                    self.request_load(0, i, eng, false);
                } else {
                    self.message = "Select a track in the list first to load Deck A.".to_string();
                }
            }
            if flat(ui, lb_r, "status_load_b", "LOAD B", has_sel, DECK_BLUE)
                .on_hover_text("Load the selected track into Deck B")
                .clicked()
            {
                if let Some(i) = self.selected {
                    self.request_load(1, i, eng, false);
                } else {
                    self.message = "Select a track in the list first to load Deck B.".to_string();
                }
            }
            if flat(ui, cr_r, "status_cruise", "CRUISE", self.cruise.on, Color32::from_rgb(0x40, 0xb8, 0x60))
                .on_hover_text("Cruise: automatically plays through the track list")
                .clicked()
            {
                self.toggle_cruise(eng);
            }
        }
        let total: f64 = self.vis.iter().filter_map(|&i| self.entries.get(i).and_then(|e| e.seconds)).sum();
        let mb = self.listed_megabytes();
        let mut right = status_counts(self.vis.len(), total, mb);
        if self.view == View::Loops {
            // the Loops view lists loops, not songs: the loop count and the size they take (as the Recorded loops window says it)
            let (n, bytes) = { let items = self.mx.loops.items(); (items.len(), items.iter().map(|i| i.bytes).sum::<u64>()) };
            let limit = self.mx.loops.store().map(|s| s.limit()).unwrap_or(crate::loop_store::DEFAULT_LIMIT);
            right = crate::ui_loops_view::loops_footer(n, bytes, limit);
        }
        if self.analyse_rx.is_some() {
            right = format!("Analyzing {} of {}   |   {right}", (self.analyse_done + 1).min(self.analyse_total), self.analyse_total);
        } else if self.scanning {
            right = format!("Importing…   |   {right}");
        }
        // HV-081: the stems separation, with Reqs' pause while a deck plays
        if let Some(st) = self.stem_jobs.status() {
            right = format!("{st}   |   {right}");
        }
        // HV-084 phase D: live stems on a deck
        if let Some(st) = self.live_stems_status() {
            right = format!("{st}   |   {right}");
        }
        let rw = ui.painter().layout_no_wrap(right.clone(), font(STATUS_FONT), STATUS_TEXT).size().x;
        let err = self.message.starts_with("Could not");
        // HV-139 (hold): a separation waiting for the processor to cool says so, and the whole text is the click that starts it now
        let hold = self.stem_jobs.hold_text();
        if hold.is_some() && ui.interact(Rect::from_min_max(st.min, pos2(st.left() + 420.0, st.bottom())), ui.scope_id().with("heat-hold-start"), Sense::click()).on_hover_text("Start the waiting separation now, whatever the temperature").clicked() {
            self.stem_jobs.override_hold();
        }
        let left = match &hold {
            Some(t) => t.as_str(),
            None if self.message.is_empty() => "Ready…",
            None => self.message.as_str(),
        };
        // a status message has priority over the summary on the right: when both do not fit, the summary waits
        let lw = ui.painter().layout_no_wrap(left.to_string(), font(STATUS_FONT), STATUS_TEXT).size().x;
        let right_edge = st.right() - btns_w;
        let show_right = status_shows_summary((right_edge - st.left()).max(0.0), lw, rw, !self.message.is_empty());
        if show_right {
            label(ui, pos2(right_edge - 4.0, st.center().y), Align2::RIGHT_CENTER, &right, STATUS_FONT, STATUS_TEXT);
        }
        let clip_right = if show_right { right_edge - rw - 12.0 } else { right_edge };
        // a message too wide for its room ends in "…" at a word, and the whole text is the hover text
        let room = clip_right - st.left();
        let shown = fit_status(left, room, &|s: &str| ui.painter().layout_no_wrap(s.to_string(), font(STATUS_FONT), STATUS_TEXT).size().x);
        ui.painter()
            .with_clip_rect(Rect::from_min_max(st.min, pos2(clip_right, st.bottom())))
            .text(pos2(st.left(), st.center().y), Align2::LEFT_CENTER, &shown, font(STATUS_FONT), if err { Color32::from_rgb(235, 120, 90) } else { STATUS_TEXT });
        let hover = crate::memguard::hover_text(left);
        if shown != left || hover != left {
            ui.interact(Rect::from_min_max(st.min, pos2(clip_right, st.bottom())), ui.scope_id().with("status-message"), Sense::hover()).on_hover_text(hover);
        }
    }

    // ------------------------------------------------------------ keys and drag and drop

    fn browser_keys(&mut self, ui: &mut Ui) {
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if typing || self.show_settings {
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
            self.lib.sel = self.vis.iter().copied().collect();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.lib.ui.drag = None;
        }
    }

    /// Tracks dropped on a playlist node: appended (folder: a new playlist inside it).
    fn drop_on_node(&mut self, id: u64, idxs: Vec<usize>) {
        match self.lib.tree.find(id).map(|n| n.kind.clone()) {
            Some(NodeKind::Playlist(_)) => self.append_to(id, &idxs, None),
            Some(NodeKind::Folder(_)) => {
                let n = self.lib.tree.unique_name("New Playlist");
                self.open_name("Create Playlist", &n, NameAction::CreatePlaylist { parent: Some(id), tracks: idxs });
            }
            Some(NodeKind::Smart(_)) => self.message = "A Smartlist fills itself from its filters; drop tracks on a playlist instead.".into(),
            None => {}
        }
    }

    fn finish_drag(&mut self, ui: &mut Ui, eng: &mut Engine) {
        let Some(drag) = self.lib.ui.drag.clone() else { return };
        let ptr = ui.input(|i| i.pointer.latest_pos());
        let released = ui.input(|i| i.pointer.any_released());
        if !released {
            if !ui.input(|i| i.pointer.any_down()) {
                self.lib.ui.drag = None;
                return;
            }
            // a label follows the pointer
            if let Some(p) = ptr {
                let text = match &drag {
                    Drag::Tracks(v, _) if v.len() == 1 => self.entries.get(v[0]).map(|e| e.title.clone()).unwrap_or_default(),
                    Drag::Tracks(v, _) => format!("{} tracks", v.len()),
                    Drag::Tree(v) => self.view_name(v),
                };
                let painter = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("browser_drag")));
                let g = painter.layout_no_wrap(text, font(11.0), Color32::WHITE);
                let br = Rect::from_min_size(p + vec2(14.0, 8.0), g.size() + vec2(10.0, 6.0));
                painter.rect_filled(br, CornerRadius::from(3.0), Color32::from_black_alpha(200));
                painter.galley(br.min + vec2(5.0, 3.0), g, Color32::WHITE);
                // a deck lights up under the pointer
                if matches!(drag, Drag::Tracks(..)) {
                    for r in self.lib.ui.deck_rects.iter().flatten() {
                        if r.contains(p) {
                            painter.rect_stroke(r.shrink(1.0), CornerRadius::from(2.0), Stroke::new(2.0, INSERT_ORANGE), StrokeKind::Inside);
                        }
                    }
                }
            }
            return;
        }
        self.lib.ui.drag = None;
        let Some(p) = ptr else { return };
        let mut target = (0..NDECKS).find(|&d| self.lib.ui.deck_rects[d].map(|r| r.contains(p)).unwrap_or(false)).map(Target::Deck);
        if target.is_none() {
            target = self.lib.ui.targets.iter().rev().find(|(r, _)| r.contains(p)).map(|t| t.1.clone());
        }
        let Some(target) = target else { return };
        match (drag, target) {
            (Drag::Tracks(idxs, _), Target::Deck(d)) => {
                if let Some(&i) = idxs.first() {
                    // rc.33: Shift + drag-drop is the alternative load (Load as Track by default)
                    self.load_alt = ui.input(|i| i.modifiers.shift);
                    self.drop_load(d, i, eng);
                }
            }
            (Drag::Tracks(idxs, _), Target::Preview) => {
                if let Some(&i) = idxs.first() {
                    self.start_preview(i, false, eng);
                }
            }
            (Drag::Tracks(idxs, _), Target::Tree(View::Playlists)) => {
                // tracks dropped on Playlists become a new playlist (manual line 3637)
                let n = self.lib.tree.unique_name("New Playlist");
                self.open_name("Create Playlist", &n, NameAction::CreatePlaylist { parent: None, tracks: idxs });
            }
            (Drag::Tracks(idxs, _), Target::Tree(View::Node(id))) => self.drop_on_node(id, idxs),
            (Drag::Tracks(idxs, _), Target::Fav(s)) => {
                // Favorites > Add Selected Tracks To Favorite
                if let Some(View::Node(id)) = self.fav_view(s) {
                    self.drop_on_node(id, idxs);
                }
            }
            (Drag::Tracks(idxs, _), Target::Tree(View::Collection | View::AllTracks)) => {
                for &i in &idxs {
                    self.ensure_in_collection(i);
                }
                self.message = format!("{} tracks are in the Track Collection.", idxs.len());
            }
            (Drag::Tracks(idxs, from), Target::List(at)) => {
                let Some(id) = self.current_playlist() else { return };
                if from == self.view && self.lib.sort == (Col::Index, true) && self.search.is_empty() {
                    // dragging in original order changes the playlist's order (manual line 3726)
                    self.lib.sel = idxs.iter().copied().collect();
                    self.reorder_selection(at);
                } else if from == self.view {
                    self.message = "Sort the playlist by # (original order) and clear the search to change its order.".into();
                } else {
                    let len = self.lib.tree.items(id).map(|v| v.len()).unwrap_or(0);
                    let pos = self.lib.vis_pos.get(at).copied().flatten().unwrap_or(len);
                    self.append_to(id, &idxs, Some(pos));
                }
            }
            (Drag::Tree(v), Target::Fav(s)) => {
                // a tree item dropped on a Favorite slot is assigned to it (manual line 4268)
                let spec = self.fav_spec(&v);
                self.lib.prefs.favorites[s] = Some(spec);
                self.save_browser_prefs();
            }
            (Drag::Tree(View::Node(id)), Target::Tree(View::Node(f))) if id != f => {
                if self.lib.tree.move_into(id, Some(f)) {
                    self.lib.expanded.insert(format!("node:{f}"));
                    self.mark_dirty();
                }
            }
            (Drag::Tree(View::Node(id)), Target::Tree(View::Playlists)) => {
                if self.lib.tree.move_into(id, None) {
                    self.mark_dirty();
                }
            }
            _ => {}
        }
    }
}

/// The key Key Highlighting compares against (HV-056): the track's key moved by the deck's key
/// lock offset (semitone buttons plus Key knob, rounded) while Key Lock is on; with Key Lock off,
/// none, so no key is coloured as matching (TP4 manual: "If the key for the track in the Master
/// deck is locked, the Browser highlights the tracks with the matching keys"; strict parity, V1+
/// requirements ruling 2026-11-16). "Color all keys" still colours every key.
pub fn locked_key(track_key: Option<u8>, keylock_active: bool, key_total: f64) -> Option<u8> {
    let k = track_key?;
    keylock_active.then(|| crate::grid::transpose_key(k, key_total.round() as i32))
}

#[cfg(test)]
mod tests {
    /// HV-260: the wheel belongs to this ui only when no other layer is on top of the pointer.
    #[test]
    fn the_wheel_is_taken_only_when_no_other_layer_covers_the_pointer() {
        let mine = egui::LayerId::new(egui::Order::Background, egui::Id::new("browser_panel"));
        let prefs = egui::LayerId::new(egui::Order::Middle, egui::Id::new("preferences"));
        assert!(super::layer_free(None, mine), "nothing under the pointer: free");
        assert!(super::layer_free(Some(mine), mine), "this ui's own layer is on top: free");
        assert!(!super::layer_free(Some(prefs), mine), "Preferences over the list: the wheel is theirs (Global > Advanced scrolls)");
        let popup = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("menu"));
        assert!(!super::layer_free(Some(popup), mine), "a menu or popup over the list: not free");
    }

    #[test]
    fn highlight_follows_the_locked_key() {
        let am = crate::track::parse_key("Am").unwrap();
        let bm = crate::track::parse_key("Bm").unwrap();
        // key lock off: no reference, so nothing is coloured as matching (strict parity)
        assert_eq!(locked_key(Some(am), false, 0.0), None);
        assert_eq!(locked_key(Some(am), false, 2.0), None);
        assert!(!coll::key_highlighted(1, am, locked_key(Some(am), false, 0.0)), "not even its own key");
        assert!(!coll::key_highlighted(2, am, locked_key(Some(am), false, 0.0)), "nor adjacent keys");
        assert!(coll::key_highlighted(3, am, locked_key(Some(am), false, 0.0)), "Color all keys still colours all");
        // key lock on, no shift: its own key matches
        assert_eq!(locked_key(Some(am), true, 0.0), Some(am));
        assert!(coll::key_highlighted(1, am, locked_key(Some(am), true, 0.0)));
        // key lock on, +2 semitones: Am plays as Bm
        assert_eq!(locked_key(Some(am), true, 2.0), Some(bm));
        // the knob's fine part rounds; the mode stays; no key, no reference
        assert_eq!(locked_key(Some(am), true, 1.6), Some(bm));
        assert_eq!(locked_key(None, true, 2.0), None);
        // a track in Am next to a shifted deck now matches tracks near Bm, not near Am
        let f_sharp_m = crate::track::parse_key("F#m").unwrap();
        assert!(coll::key_highlighted(1, f_sharp_m, locked_key(Some(am), true, 2.0)));
        assert!(!coll::key_highlighted(1, f_sharp_m, locked_key(Some(am), false, 2.0)));
    }

    /// HV-098: the track list shows a song's stems as ready, waiting (with its place) or being made
    /// (x %, with the words and time left on hover).
    #[test]
    fn the_track_list_shows_where_a_songs_stems_stand() {
        use crate::stemjobs::StemStatus;
        use super::{stem_cell, StemCell};
        assert_eq!(stem_cell(&StemStatus::None), None);
        assert_eq!(stem_cell(&StemStatus::Ready), Some(StemCell::Ready));
        assert_eq!(stem_cell(&StemStatus::Queued { position: 2 }), Some(StemCell::Queued(2)));
        assert_eq!(stem_cell(&StemStatus::Running { pct: 0.42, eta_secs: Some(225.0), paused: false }), Some(StemCell::Running(0.42)));
        assert_eq!(stem_cell(&StemStatus::Running { pct: 1.7, eta_secs: None, paused: false }), Some(StemCell::Running(1.0)));
        assert_eq!(stem_cell(&StemStatus::Running { pct: f32::NAN, eta_secs: None, paused: true }), Some(StemCell::Running(0.0)));
        // the hover words come from the same status
        let w = StemStatus::Running { pct: 0.42, eta_secs: Some(225.0), paused: false }.words().unwrap();
        assert!(w.starts_with("preparing stems 42 %") && w.contains("3:45"), "{w}");
        assert_eq!(StemStatus::Ready.words().as_deref(), Some("stems ready"));
    }

    /// HV-058: the streaming node sits after Playlists as in Traktor 4.4.1, opens to the manual's
    /// sub-folders, lists nothing (no streaming here) and survives a Favorites slot.
    #[test]
    fn link_services_show_their_folders_and_stay_empty() {
        use crate::collection::{Playlists, View, LINK_FOLDERS, LINK_SERVICES};
        let t = Playlists::default();
        let groups: [Vec<String>; 4] = Default::default();
        let mut ex = std::collections::HashSet::new();
        let rows = |ex: &std::collections::HashSet<String>| {
            let src = super::TreeSrc { expanded: ex, tree: &t, groups: &groups, music_folders: &[], drives: &[], archive: &[], itunes: &[] };
            super::tree_items(&src, &mut |_| Vec::new()).into_iter().map(|r| (r.view, r.label, r.depth)).collect::<Vec<_>>()
        };
        let top = rows(&ex);
        let labels: Vec<_> = top.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(labels[..4], ["Track Collection", "Playlists", "Beatport (Preview)", "Explorer"]);
        assert_eq!(top.iter().filter(|r| LINK_SERVICES.contains(&r.1.as_str())).count(), LINK_SERVICES.len());
        ex.insert("link0".to_string());
        let open = rows(&ex);
        let at = open.iter().position(|r| r.0 == View::Link(0)).unwrap();
        let subs: Vec<_> = open[at + 1..at + 1 + LINK_FOLDERS.len()].iter().map(|r| (r.0.clone(), r.1.clone(), r.2)).collect();
        for (f, s) in subs.iter().enumerate() {
            assert_eq!(*s, (View::LinkFolder(0, f as u8), LINK_FOLDERS[f].to_string(), 1));
        }
        assert_eq!(open[at + 1 + LINK_FOLDERS.len()].0, View::Explorer, "the Explorer follows");
        for v in [View::Link(0), View::LinkFolder(0, 4)] {
            assert_eq!(View::from_spec(&v.spec()), Some(v));
        }
        assert_eq!(View::from_spec("link:1"), None);
        assert_eq!(View::from_spec("linkfolder:0:6"), None);
        // HV-058: Track Collection opens to All Tracks, then All Remix Sets (as Traktor's)
        ex.insert("collection".to_string());
        let coll = rows(&ex);
        assert_eq!((coll[1].0.clone(), coll[2].0.clone(), coll[2].1.as_str(), coll[2].2), (View::AllTracks, View::RemixSets, "All Remix Sets", 1));
    }

    use super::*;

    fn count(items: &[&str], what: &str) -> usize {
        items.iter().filter(|i| **i == what).count()
    }

    #[test]
    fn track_menu_follows_traktors_order_and_wording() {
        let st = TrackMenuState { decks: 4, in_playlist: false, any_unlocked: true, any_locked: false, any_outside: false };
        let items = track_menu_items(&st);
        let real: Vec<&str> = items.iter().copied().filter(|i| *i != "-" && *i != "Remove Stems").collect();
        let traktor = [
            "Edit", "Color", "Load into Track Deck A", "Load into Track Deck B", "Load into Track Deck C", "Load into Track Deck D", "Generate Stems",
            "Set Type To Track", "Set Type To One-Shot Sample", "Set Type To Looped Sample", "Reset Played-State", "Import Cover", "Delete Cover", "Relocate",
            "Analyze", "Enable Analysis Lock", "Disable Analysis Lock", "Show Track In Explorer", "Search in Playlists", "Check Consistency", "Delete from Collection",
            "Append to Preparation List", "Add as Next to Preparation List",
        ];
        assert_eq!(&real[..traktor.len()], &traktor);
        // Harvesta's own items come after Traktor's, behind a separator
        let extras = &real[traktor.len()..];
        assert_eq!(extras, ["Preview", "Restore AutoGain", "BPM Lock", "Select All"]);
        let sep = items.iter().rposition(|i| *i == "Append to Preparation List").unwrap() + 2;
        assert_eq!(items[sep], "-");
        // separators never come first, last or twice
        assert_ne!(items.first(), Some(&"-"));
        assert_ne!(items.last(), Some(&"-"));
        assert!(items.windows(2).all(|w| !(w[0] == "-" && w[1] == "-")));
    }

    #[test]
    fn track_menu_adapts_to_the_selection_and_decks() {
        let two = TrackMenuState { decks: 2, in_playlist: true, any_unlocked: false, any_locked: true, any_outside: true };
        let items = track_menu_items(&two);
        assert_eq!(count(&items, "Load into Track Deck B"), 1);
        assert_eq!(count(&items, "Load into Track Deck C"), 0);
        assert_eq!(count(&items, "BPM Lock"), 0);
        assert_eq!(count(&items, "BPM Unlock"), 1);
        assert_eq!(count(&items, "Import to Collection"), 1);
        assert_eq!(count(&items, "Delete from Playlist"), 1);
        // no extras at all: the menu still ends on a real item
        let st = TrackMenuState { decks: 4, in_playlist: false, any_unlocked: false, any_locked: false, any_outside: false };
        assert!(track_menu_items(&st).contains(&"Select All"));
    }

    #[test]
    fn collection_menu_starts_with_save_and_has_select_all_and_the_lock() {
        let real: Vec<&str> = COLLECTION_MENU.iter().copied().filter(|i| *i != "-").collect();
        assert_eq!(real[0], "Save Collection");
        for it in ["Check Consistency", "Import Music Folders", "Import another Collection…", "Export the Collection…", "Save as Webpage…", "Reset Played-State", "Analyze", "Enable Analysis Lock", "Disable Analysis Lock", "Select All", "Clear Collection…"] {
            assert_eq!(count(&real, it), 1, "{it}");
        }
        assert_eq!(*real.last().unwrap(), "Clear Collection…");
        assert!(COLLECTION_MENU.windows(2).all(|w| !(w[0] == "-" && w[1] == "-")));
    }

    #[test]
    fn playlist_menu_starts_with_rename_and_uses_the_full_names() {
        let real: Vec<&str> = PLAYLIST_MENU.iter().copied().filter(|i| *i != "-").collect();
        assert_eq!(real[0], "Rename Playlist");
        assert_eq!(&real[1..4], ["Duplicate Playlist", "Consolidate Playlist", "Remove Duplicates from Playlist"]);
        for it in ["Export Playlist…", "Save as Webpage…", "Clear Playlist", "Delete Playlist", "Select as Preparation List", "Reset Played-State", "Analyze", "Select All"] {
            assert_eq!(count(&real, it), 1, "{it}");
        }
        assert!(!real.contains(&"Consolidate") && !real.contains(&"Remove Duplicates"));
        // HV-146: the playlist's stems entry is named for what it does
        assert_eq!(count(&real, "Make stems for this playlist"), 1);
        assert!(!real.contains(&"Generate Stems"));
        assert!(PLAYLIST_MENU.windows(2).all(|w| !(w[0] == "-" && w[1] == "-")));
    }

    #[test]
    fn column_menu_is_alphabetical_with_traktors_31_names() {
        let names: Vec<&str> = column_menu_cols().iter().map(|c| c.menu_name()).collect();
        let traktor = [
            "#", "Analyzed", "Artist", "BPM", "Bitrate", "Catalog No.", "Color", "Comment", "Comment 2", "Cover Art", "File Name", "File Path", "Genre", "Icons", "Import Date",
            "Key", "Key Text", "Label", "Last Played", "Lyrics", "Mix", "Play Count", "Preview", "Producer", "Rating", "Release", "Release Date", "Remixer", "Time", "Title", "Track",
        ];
        assert_eq!(names, traktor);
    }

    /// rc.3 finding: the memory notice was cut mid-word at 1278 px. A message now ends in "…" at a word when it does
    /// not fit, the short notice fits with the deck-load prefix at about 1000 px, and the hover text has it all.
    #[test]
    fn a_long_status_message_ends_in_an_ellipsis_at_a_word_and_hovers_in_full() {
        let measure = |s: &str| s.chars().count() as f32 * 6.5; // a generous width per character
        let prefix = "Deck C: 2025-06-13_16h59m16 (120.0 BPM) ";
        let notice = crate::memguard::load_notice(2_600_000_000, Some(4_294_967_296)).unwrap();
        let msg = format!("{prefix}{notice}");
        assert!(msg.contains("Memory: decks hold 2.6 GB (61 % of 4 GB). Very long tracks use a lot."), "{msg}");
        for width in [1278.0f32, 1024.0] {
            // the window minus the margins and the room the summary would take (it waits when the message is long)
            let room = width - 16.0;
            assert_eq!(fit_status(&msg, room, &measure), msg, "the short notice fits whole at {width} px ({} px)", measure(&msg));
            assert!(crate::memguard::hover_text(&msg).contains("a 50-minute recording takes about 1.2 GB"));
        }
        // the old long notice (narrower windows, wider real fonts): it ends in "…" after a whole word, and fits
        let long = format!("{prefix}Memory: the decks now hold 2.6 GB, 61 % of this computer's 4 GB; very long tracks use a lot (a 50-minute recording takes about 1.2 GB).");
        for width in [900.0f32, 640.0, 300.0] {
            let room = width - 16.0;
            let cut = fit_status(&long, room, &measure);
            assert!(cut.ends_with('…') && measure(&cut) <= room, "{width}: {cut}");
            let body = cut.trim_end_matches('…');
            assert!(long.starts_with(body) && long[body.len()..].starts_with(' '), "cut inside a word at {width}: {cut}");
        }
        // one word wider than the room: letters, still with the "…"
        let c = fit_status("Supercalifragilistic", 60.0, &measure);
        assert!(c.ends_with('…') && measure(&c) <= 60.0, "{c}");
    }

    #[test]
    fn status_line_counts_like_traktor() {
        assert_eq!(status_counts(13, 29.7 * 60.0, Some(64.1)), "13 songs, 29.7 mins, 64.1 MB");
        // a message beats the summary at a narrow width (the memory notice was cut off by "719 songs, 1391.1 mins, ...")
        assert!(status_shows_summary(1400.0, 600.0, 300.0, true), "wide: both show");
        assert!(!status_shows_summary(700.0, 520.0, 300.0, true), "narrow: the message gets the room");
        assert!(status_shows_summary(700.0, 520.0, 300.0, false), "no message: the summary shows as before");

        assert_eq!(status_counts(1, 90.0, None), "1 song, 1.5 mins");
    }

    #[test]
    fn columns_keep_traktor_widths_whatever_the_list_width() {
        let cols = [Col::Index, Col::Status, Col::Title, Col::Artist, Col::Bpm];
        let lay = layout_cols(&cols, 40.0);
        assert_eq!(lay[2].1, 253.0);
        assert_eq!(lay[3].1, 235.0);
        assert_eq!(lay[0].1, 35.0);
        // the columns sit edge to edge; a list narrower than their sum scrolls sideways
        let (x, w) = lay[lay.len() - 1];
        assert_eq!(x + w, 35.0 + 41.0 + 253.0 + 235.0 + 59.0);
        assert_eq!(lay[1].0, 35.0);
    }

    #[test]
    fn default_columns_match_traktor_widths() {
        // 1452 px wide list as in the reference capture: 75 px of art in an 81 px column,
        // title and artist the widest, comment/label/genre in the Traktor proportions
        let lay = layout_cols(&coll::DEFAULT_COLS, 40.0);
        let w = |c: Col| lay[coll::DEFAULT_COLS.iter().position(|d| *d == c).unwrap()].1;
        assert_eq!(cover_w(40.0), 75.0);
        assert_eq!(w(Col::Cover), 81.0);
        assert_eq!((w(Col::Status), w(Col::Index)), (41.0, 35.0));
        assert!(w(Col::Title) > w(Col::Artist) && w(Col::Artist) > w(Col::Comment));
        assert!(w(Col::Comment) > w(Col::Label) && w(Col::Label) > w(Col::Genre));
        assert_eq!((w(Col::Title), w(Col::Artist), w(Col::Comment), w(Col::Label), w(Col::Genre)), (253.0, 235.0, 220.0, 161.0, 150.0));
        // the cover scales with the row height
        assert_eq!(cover_w(20.0), 38.0);
    }

    #[test]
    fn switched_on_columns_keep_the_traktor_order() {
        let mut v = vec![Col::Genre, Col::Title, Col::Status, Col::Label, Col::Time, Col::Bpm, Col::Index];
        v.sort_by_key(|c| col_rank(*c));
        assert_eq!(v, vec![Col::Status, Col::Index, Col::Title, Col::Bpm, Col::Label, Col::Genre, Col::Time]);
    }

    #[test]
    fn cover_crop_fills_the_cell() {
        // a square picture in a 75 x 40 cell keeps its full width and a centred band of its height
        let uv = cover_uv(vec2(128.0, 128.0), vec2(75.0, 40.0));
        assert_eq!((uv.left(), uv.right()), (0.0, 1.0));
        assert!((uv.height() - 40.0 / 75.0).abs() < 1e-5);
        assert!((uv.center().y - 0.5).abs() < 1e-5);
        // a wide picture is cropped left and right instead
        let uv = cover_uv(vec2(300.0, 100.0), vec2(75.0, 40.0));
        assert_eq!((uv.top(), uv.bottom()), (0.0, 1.0));
        assert!(uv.width() < 1.0 && (uv.center().x - 0.5).abs() < 1e-5);
    }

    #[test]
    fn archive_names_show_date_and_time() {
        assert_eq!(archive_label(std::path::Path::new(r"C:\h\history_2026-11-03_20-15-07.m3u")), "2026-11-03 20:15:07");
        assert_eq!(unique(vec![3, 1, 3, 2, 1]), vec![3, 1, 2]);
    }
}

/// HV-260: may this ui take the mouse wheel at `pos`? Only when no other layer (the Preferences window, a menu, a popup) is on top of the
/// pointer: the layer found under the pointer is none, or this ui's own layer. Else the wheel belongs to that layer (its ScrollArea).
pub(crate) fn layer_free(under_pointer: Option<egui::LayerId>, mine: egui::LayerId) -> bool {
    under_pointer.is_none_or(|l| l == mine)
}

/// HV-260: `layer_free` for a ui and a pointer position (the one check every wheel reader of the browser and the loop icons makes).
pub(crate) fn wheel_free(ui: &egui::Ui, pos: egui::Pos2) -> bool {
    layer_free(ui.ctx().layer_id_at(pos), ui.layer_id())
}

/// Whole rows that fit the viewport (at least one).
fn rows_in_view(row_h: f32, view_h: f32) -> usize {
    ((view_h / row_h).floor() as usize).max(1)
}

/// `off` as a multiple of `row_h`, within 0 and the last whole-row offset for `n` rows.
pub fn snap_off(off: f32, row_h: f32, n: usize, view_h: f32) -> f32 {
    let max_first = n.saturating_sub(rows_in_view(row_h, view_h));
    ((off / row_h).round().max(0.0) as usize).min(max_first) as f32 * row_h
}

/// The track list's scroll offset that keeps row `pos` fully in view: unchanged when it already is,
/// else the row lands on the top (moving up) or on the last whole row of the view (moving down).
pub fn follow_offset(off: f32, pos: usize, row_h: f32, view_h: f32, n: usize) -> f32 {
    let v = rows_in_view(row_h, view_h);
    let first = (off / row_h).round() as usize;
    let first = if pos < first {
        pos
    } else if pos >= first + v {
        pos + 1 - v
    } else {
        first
    };
    snap_off(first as f32 * row_h, row_h, n, view_h)
}

/// The mouse wheel moves the list by whole rows: `dy` pixels of wheel (positive = up) are added to the
/// carried remainder `acc`; every full row of it scrolls one row. Returns the new offset and remainder.
pub fn wheel_offset(off: f32, acc: f32, dy: f32, row_h: f32, n: usize, view_h: f32) -> (f32, f32) {
    let mut a = acc + dy;
    let rows = (a / row_h).trunc();
    a -= rows * row_h;
    let o = snap_off(off - rows * row_h, row_h, n, view_h);
    // at either end the remainder is dropped, so a turn back responds at once
    if (o == 0.0 && dy > 0.0) || (o == snap_off(f32::MAX / 4.0, row_h, n, view_h) && dy < 0.0) {
        a = 0.0;
    }
    (o, a)
}

#[cfg(test)]
mod follow_tests {
    use super::{follow_offset, snap_off, wheel_offset};
    // 10 whole rows of 20 px, plus a 7 px sliver of the next
    const H: f32 = 207.0;
    const N: usize = 100;
    fn visible(off: f32, pos: usize) -> bool {
        let top = pos as f32 * 20.0;
        top >= off && top + 20.0 <= off + H
    }
    #[test]
    fn offsets_are_whole_rows() {
        assert_eq!(snap_off(33.0, 20.0, N, H), 40.0);
        assert_eq!(snap_off(-5.0, 20.0, N, H), 0.0);
        assert_eq!(snap_off(1e9, 20.0, N, H), 90.0 * 20.0);
        assert_eq!(snap_off(50.0, 20.0, 4, H), 0.0, "a short list does not scroll");
    }
    #[test]
    fn the_selected_row_stays_fully_in_view() {
        // top edge: moving up past the first visible row lands it on top
        assert_eq!(follow_offset(200.0, 9, 20.0, H, N), 180.0);
        // inside the view: nothing moves
        assert_eq!(follow_offset(200.0, 10, 20.0, H, N), 200.0);
        assert_eq!(follow_offset(200.0, 19, 20.0, H, N), 200.0);
        // bottom edge: row 20 is the 11th row, so it needs a step; the sliver row never counts
        assert_eq!(follow_offset(200.0, 20, 20.0, H, N), 220.0);
        // fast turns far down and far up
        assert_eq!(follow_offset(0.0, 57, 20.0, H, N), 48.0 * 20.0);
        assert_eq!(follow_offset(960.0, 3, 20.0, H, N), 60.0);
        // every row from any offset ends fully visible, on a whole row
        for off in [0.0, 20.0, 340.0, 1800.0] {
            for pos in 0..N {
                let o = follow_offset(off, pos, 20.0, H, N);
                assert!(visible(o, pos), "pos {pos} from {off}");
                assert_eq!(o % 20.0, 0.0);
            }
        }
    }
    #[test]
    fn the_wheel_steps_whole_rows() {
        // a notch of 50 px (wheel down is negative) = 2 rows, 10 px carried
        let (o, a) = wheel_offset(200.0, 0.0, -50.0, 20.0, N, H);
        assert_eq!((o, a), (240.0, -10.0));
        // the carry adds up: -60 is 3 rows
        let (o, a) = wheel_offset(o, a, -50.0, 20.0, N, H);
        assert_eq!((o, a), (300.0, 0.0));
        // a small smooth step does not move yet, but is not lost
        assert_eq!(wheel_offset(200.0, 0.0, 6.0, 20.0, N, H), (200.0, 6.0));
        // clamped at either end, the remainder is dropped
        assert_eq!(wheel_offset(0.0, 0.0, 70.0, 20.0, N, H), (0.0, 0.0));
        assert_eq!(wheel_offset(1800.0, 0.0, -70.0, 20.0, N, H), (1800.0, 0.0));
        assert_eq!(wheel_offset(600.0, 0.0, 400.0, 20.0, N, H).0, 200.0);
    }
}
