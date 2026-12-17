//! Q-53: the Get music page (GetMusic board, canvas v51), wired with a real native Soulseek
//! client (`crate::soulseek`), persistent Want list (`%LOCALAPPDATA%\Combine\wantlist.json`),
//! live Downloads -> Inbox progress, and read-only removable-drive Devices scanner.
//! When `CRATE_SHOT_FIXTURE=1` and Inbox has no arrivals, the exact reference board fixture
//! layout is preserved for screenshot verification (`GET-010..041`).

use super::CrateApp;
use crate::soulseek::{
    self, ConnectionState, Credentials, SearchResult, TransferItem, TransferStatus, WantItem,
};
use crate::streaming::{self, CatalogTrack, Provider, SearchSource, StreamingConfig};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const SEARCH_COLS: [(&str, f32); 8] = [
    ("File", 0.0),
    ("Format", 80.0),
    ("Quality", 110.0),
    ("Size", 90.0),
    ("Length", 80.0),
    ("From", 130.0),
    ("Speed", 100.0),
    ("Check", 120.0),
];
static HIDE_RIGHT_PANEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const LIVE_SEARCH_COLS: [(&str, f32); 6] = [
    ("Track & Source", 0.0),
    ("Quality", 120.0),
    ("Length", 65.0),
    ("Size", 75.0),
    ("Speed", 125.0),
    ("Action", 96.0),
];
const DOWNLOAD_COLS: [(&str, f32); 6] = [
    ("File", 0.0),
    ("From", 130.0),
    ("Size", 90.0),
    ("Progress", 260.0),
    ("Speed", 100.0),
    ("Status", 200.0),
];
const DEVICE_COLS: [(&str, f32); 5] = [
    ("File", 0.0),
    ("Format", 72.0),
    ("Size", 85.0),
    ("Folder", 190.0),
    ("Action", 125.0),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SearchViewMode {
    Flat,
    ByFolder,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SearchSortCol {
    Quality,
    Length,
    Size,
    Speed,
}

impl SearchSortCol {
    fn from_col_index(idx: usize) -> Option<Self> {
        match idx {
            1 => Some(Self::Quality),
            2 => Some(Self::Length),
            3 => Some(Self::Size),
            4 => Some(Self::Speed),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FormatFilter {
    All,
    Flac,
    Mp3,
    WavAiff,
}

impl FormatFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All formats",
            Self::Flac => "FLAC",
            Self::Mp3 => "MP3",
            Self::WavAiff => "WAV / AIFF",
        }
    }

    fn matches(self, fmt: &str) -> bool {
        match self {
            Self::All => true,
            Self::Flac => fmt.eq_ignore_ascii_case("FLAC"),
            Self::Mp3 => fmt.eq_ignore_ascii_case("MP3"),
            Self::WavAiff => {
                fmt.eq_ignore_ascii_case("WAV")
                    || fmt.eq_ignore_ascii_case("AIF")
                    || fmt.eq_ignore_ascii_case("AIFF")
            }
        }
    }
}

#[derive(Clone, Debug)]
struct DeviceTrack {
    name: String,
    rel_folder: String,
    full_path: PathBuf,
    ext: String,
    size: u64,
}

#[derive(Clone, Debug)]
struct ScannedDevice {
    stick: crate::drives::Stick,
    tracks: Vec<DeviceTrack>,
}

struct GmUiState {
    initialized: bool,
    login_open: bool,
    username: String,
    password: String,
    remember: bool,
    status_note: Option<(String, bool)>,
    filter_open: bool,
    filter_text: String,
    filter_format: FormatFilter,
    filter_free_slot: bool,
    filter_checked_only: bool,
    view_mode: SearchViewMode,
    sort_col: Option<SearchSortCol>,
    sort_asc: bool,
    selected_result: Option<u64>,
    result_menu: Option<(egui::Pos2, u64)>,
    want_input: String,
    want_items: Vec<WantItem>,
    want_tokens: HashMap<u64, u32>,
    next_want_id: u64,
    add_list_open: bool,
    add_list_text: String,
    devices: Vec<ScannedDevice>,
    selected_device: usize,
    devices_scanning: bool,
    devices_scanned_once: bool,
    devices_note: Option<(String, bool)>,
    devices_filter: String,
    stream_cfg: StreamingConfig,
    stream_modal_open: bool,
    stream_testing: Option<Provider>,
    stream_test_rx: Option<mpsc::Receiver<(Provider, Result<String, String>)>>,
    stream_query: String,
    stream_source: SearchSource,
    stream_searching: bool,
    stream_search_rx: Option<mpsc::Receiver<Result<Vec<CatalogTrack>, String>>>,
    stream_results: Vec<CatalogTrack>,
    stream_note: Option<(String, bool)>,
}

impl GmUiState {
    fn new() -> Self {
        Self {
            initialized: false,
            login_open: false,
            username: String::new(),
            password: String::new(),
            remember: true,
            status_note: None,
            filter_open: false,
            filter_text: String::new(),
            filter_format: FormatFilter::All,
            filter_free_slot: false,
            filter_checked_only: false,
            view_mode: SearchViewMode::Flat,
            sort_col: None,
            sort_asc: false,
            selected_result: None,
            result_menu: None,
            want_input: String::new(),
            want_items: Vec::new(),
            want_tokens: HashMap::new(),
            next_want_id: 1,
            add_list_open: false,
            add_list_text: String::new(),
            devices: Vec::new(),
            selected_device: 0,
            devices_scanning: false,
            devices_scanned_once: false,
            devices_note: None,
            devices_filter: String::new(),
            stream_cfg: StreamingConfig::default(),
            stream_modal_open: false,
            stream_testing: None,
            stream_test_rx: None,
            stream_query: String::new(),
            stream_source: SearchSource::Bandcamp,
            stream_searching: false,
            stream_search_rx: None,
            stream_results: Vec::new(),
            stream_note: None,
        }
    }
}

static GM_STATE: OnceLock<Mutex<GmUiState>> = OnceLock::new();

fn gm_state() -> &'static Mutex<GmUiState> {
    GM_STATE.get_or_init(|| Mutex::new(GmUiState::new()))
}

/// A column header row: the first column takes what the fixed ones leave.
fn header(ui: &mut egui::Ui, cols: &[(&str, f32)]) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 33.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::BOARD_BAR);
    let fixed: f32 = cols.iter().map(|c| c.1).sum();
    let mut x = r.left();
    for (i, (name, w)) in cols.iter().enumerate() {
        let w = if i == 0 { (r.width() - fixed).max(60.0) } else { *w };
        ui.painter().text(
            egui::pos2(x + 4.0, r.center().y),
            egui::Align2::LEFT_CENTER,
            *name,
            egui::FontId::proportional(11.0),
            theme::GREY,
        );
        x += w;
    }
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        egui::Stroke::new(1.0, theme::BOARD_LINE),
    );
}

/// Clickable column header for the live Soulseek search results table.
fn live_search_header(
    ui: &mut egui::Ui,
    sort_col: Option<SearchSortCol>,
    sort_asc: bool,
) -> Option<SearchSortCol> {
    let mut clicked = None;
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 33.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::BOARD_BAR);
    let fixed: f32 = LIVE_SEARCH_COLS.iter().map(|c| c.1).sum();
    let mut x = r.left();
    for (i, (name, w)) in LIVE_SEARCH_COLS.iter().enumerate() {
        let w = if i == 0 { (r.width() - fixed).max(60.0) } else { *w };
        let col_kind = SearchSortCol::from_col_index(i);
        let active = col_kind.is_some() && col_kind == sort_col;
        let cell_rect = egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(w, r.height()));
        let hovered = if let Some(col) = col_kind {
            let resp = ui
                .interact(
                    cell_rect,
                    egui::Id::unique(("live-col-hdr", i)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("Sort by {name}"));
            if resp.clicked() {
                clicked = Some(col);
            }
            resp.hovered()
        } else {
            false
        };
        let label = if active {
            let arrow = if sort_asc { "\u{25B4}" } else { "\u{25BE}" };
            format!("{name} {arrow}")
        } else {
            (*name).to_string()
        };
        let ink = if active {
            theme::ACCENT_TEXT
        } else if hovered {
            theme::TEXT
        } else {
            theme::GREY
        };
        ui.painter().text(
            egui::pos2(x + 4.0, r.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(11.0),
            ink,
        );
        x += w;
    }
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        egui::Stroke::new(1.0, theme::BOARD_LINE),
    );
    clicked
}

fn small_btn(ui: &mut egui::Ui, label: &str, primary: bool, enabled: bool) -> bool {
    let (fill, stroke, ink) = if !enabled {
        (theme::BOARD_RAISE, theme::BOARD_LINE, theme::GREY)
    } else if primary {
        (theme::ACCENT_FILL, theme::ACCENT_LINE, theme::ACCENT_TEXT)
    } else {
        (theme::BOARD_RAISE, theme::LINE2, theme::TEXT)
    };
    let b = egui::Button::new(RichText::new(label).size(12.0).color(ink))
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(6.0)
        .min_size(egui::vec2(0.0, 26.0));
    ui.add_enabled(enabled, b).clicked()
}

fn header_btn(ui: &mut egui::Ui, rect: egui::Rect, text: &str, primary: bool) -> bool {
    let (fill, stroke, ink) = if primary {
        (theme::ACCENT_FILL, theme::ACCENT_LINE, theme::ACCENT_TEXT)
    } else {
        (theme::BOARD_RAISE, theme::LINE2, theme::TEXT)
    };
    let b = egui::Button::new(RichText::new(text).size(12.0).color(ink))
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(8.0)
        .min_size(rect.size());
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| ui.add(b).clicked())
        .inner
}

fn status_pill_colors(status: &ConnectionState) -> (&'static str, Color32, Color32, Color32) {
    match status {
        ConnectionState::Connected { .. } => {
            ("Soulseek: connected", theme::OK_FILL, theme::OK_LINE, theme::OK_TEXT)
        }
        ConnectionState::Connecting => (
            "Soulseek: connecting\u{2026}",
            theme::WARN_FILL,
            theme::WARN_LINE,
            theme::WARN_TEXT,
        ),
        ConnectionState::Error(_) => (
            "Soulseek: error",
            theme::DANGER_FILL,
            theme::DANGER_LINE,
            theme::DANGER,
        ),
        ConnectionState::Disconnected => (
            "Soulseek: not connected",
            theme::BOARD_RAISE,
            theme::LINE2,
            theme::GREY,
        ),
    }
}

fn result_folder(row: &SearchResult) -> String {
    row.filename
        .rsplit_once(['\\', '/'])
        .map(|(dir, _)| dir.replace('\\', "/"))
        .unwrap_or_default()
}

fn smart_cmp_results(a: &SearchResult, b: &SearchResult) -> std::cmp::Ordering {
    b.slot_free
        .cmp(&a.slot_free)
        .then_with(|| b.is_lossless().cmp(&a.is_lossless()))
        .then_with(|| b.bitrate.unwrap_or(0).cmp(&a.bitrate.unwrap_or(0)))
        .then_with(|| b.avg_speed.cmp(&a.avg_speed))
        .then_with(|| a.id.cmp(&b.id))
}

fn sort_results(
    results: &mut [&SearchResult],
    sort_col: Option<SearchSortCol>,
    sort_asc: bool,
) {
    let Some(col) = sort_col else {
        results.sort_by(|a, b| smart_cmp_results(a, b));
        return;
    };
    results.sort_by(|a, b| {
        let primary = match col {
            SearchSortCol::Quality => {
                let qa = (
                    a.is_lossless(),
                    a.bitrate.unwrap_or(0),
                    a.sample_rate.unwrap_or(0),
                    a.bit_depth.unwrap_or(0),
                );
                let qb = (
                    b.is_lossless(),
                    b.bitrate.unwrap_or(0),
                    b.sample_rate.unwrap_or(0),
                    b.bit_depth.unwrap_or(0),
                );
                if sort_asc { qa.cmp(&qb) } else { qb.cmp(&qa) }
            }
            SearchSortCol::Length => match (a.duration_secs, b.duration_secs) {
                (Some(la), Some(lb)) => {
                    if sort_asc { la.cmp(&lb) } else { lb.cmp(&la) }
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            },
            SearchSortCol::Size => {
                if sort_asc {
                    a.size.cmp(&b.size)
                } else {
                    b.size.cmp(&a.size)
                }
            }
            SearchSortCol::Speed => {
                if sort_asc {
                    a.avg_speed.cmp(&b.avg_speed)
                } else {
                    b.avg_speed.cmp(&a.avg_speed)
                }
            }
        };
        primary.then_with(|| smart_cmp_results(a, b))
    });
}

struct FolderGroup<'a> {
    username: String,
    folder: String,
    tracks: Vec<&'a SearchResult>,
}

fn group_results_by_folder<'a>(results: &[&'a SearchResult]) -> Vec<FolderGroup<'a>> {
    let mut groups: Vec<FolderGroup<'a>> = Vec::new();
    let mut index: HashMap<(String, String), usize> = HashMap::new();
    for &row in results {
        let folder = result_folder(row);
        let key = (row.username.clone(), folder.clone());
        if let Some(&idx) = index.get(&key) {
            groups[idx].tracks.push(row);
        } else {
            let idx = groups.len();
            index.insert(key, idx);
            groups.push(FolderGroup {
                username: row.username.clone(),
                folder,
                tracks: vec![row],
            });
        }
    }
    groups
}

fn is_transfer_active_or_done(
    row: &SearchResult,
    transfers: &[TransferItem],
) -> bool {
    transfers.iter().any(|t| {
        t.username == row.username
            && t.remote_path == row.filename
            && matches!(
                t.status,
                TransferStatus::Done(_)
                    | TransferStatus::Downloading
                    | TransferStatus::Queued(_)
                    | TransferStatus::Requested
            )
    })
}

fn draw_folder_group_header(
    ui: &mut egui::Ui,
    group_idx: usize,
    group: &FolderGroup<'_>,
    transfers: &[TransferItem],
) -> Vec<SearchResult> {
    let mut to_queue = Vec::new();
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 34.0),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(r, 0.0, theme::BOARD_BAR);
    ui.painter().hline(
        r.x_range(),
        r.top() + 0.5,
        egui::Stroke::new(1.0, theme::BOARD_LINE),
    );
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        egui::Stroke::new(1.0, theme::BOARD_LINE),
    );

    let pending_tracks: Vec<&SearchResult> = group
        .tracks
        .iter()
        .copied()
        .filter(|row| !is_transfer_active_or_done(row, transfers))
        .collect();
    let all_done = group.tracks.iter().all(|row| {
        transfers.iter().any(|t| {
            t.username == row.username
                && t.remote_path == row.filename
                && matches!(t.status, TransferStatus::Done(_))
        })
    });

    let btn_w = 118.0;
    let btn_rect = egui::Rect::from_min_size(
        egui::pos2(r.right() - 8.0 - btn_w, r.center().y - 12.0),
        egui::vec2(btn_w, 24.0),
    );
    let (btn_txt, primary, enabled) = if pending_tracks.is_empty() {
        if all_done {
            ("Folder in Inbox", false, false)
        } else {
            ("Folder queued", false, false)
        }
    } else {
        ("Download Folder", true, true)
    };

    let folder_label = if group.folder.is_empty() {
        "(root)"
    } else {
        group.folder.as_str()
    };
    let prefix = format!("{} \u{00B7} {}", group.username, folder_label);
    let count_suffix = if group.tracks.len() == 1 {
        " (1 track)".to_string()
    } else {
        format!(" ({} tracks)", group.tracks.len())
    };
    let prefix_font = egui::FontId::proportional(12.0);
    let suffix_font = egui::FontId::proportional(11.5);
    let suffix_galley = ui
        .painter()
        .layout_no_wrap(count_suffix.clone(), suffix_font.clone(), theme::GREY);
    let suffix_w = suffix_galley.size().x;
    let text_left = r.left() + 8.0;
    let avail_prefix_w = (btn_rect.left() - 12.0 - text_left - suffix_w).max(40.0);
    let (shown_prefix, cut) =
        super::setup_page::ellipsize(ui.painter(), &prefix, &prefix_font, avail_prefix_w);
    let prefix_galley = ui
        .painter()
        .layout_no_wrap(shown_prefix, prefix_font, theme::TEXT);
    let prefix_w = prefix_galley.size().x;
    ui.painter().galley(
        egui::pos2(text_left, r.center().y - prefix_galley.size().y / 2.0),
        prefix_galley,
        theme::TEXT,
    );
    ui.painter().galley(
        egui::pos2(
            text_left + prefix_w,
            r.center().y - suffix_galley.size().y / 2.0,
        ),
        suffix_galley,
        theme::GREY,
    );
    if cut {
        let tip_rect = egui::Rect::from_min_max(
            egui::pos2(text_left, r.top()),
            egui::pos2(btn_rect.left() - 8.0, r.bottom()),
        );
        ui.interact(
            tip_rect,
            egui::Id::unique(("gm-folder-tip", group_idx)),
            egui::Sense::hover(),
        )
        .on_hover_text(format!("{prefix}{count_suffix}"));
    }

    ui.push_id(("gm-folder-dl", group_idx), |ui| {
        let b = egui::Button::new(RichText::new(btn_txt).size(11.5).color(if !enabled {
            theme::OK_TEXT
        } else if primary {
            theme::ACCENT_TEXT
        } else {
            theme::TEXT
        }))
        .fill(if !enabled {
            theme::OK_FILL
        } else if primary {
            theme::ACCENT_FILL
        } else {
            theme::BOARD_RAISE
        })
        .stroke(egui::Stroke::new(
            1.0,
            if !enabled {
                theme::OK_LINE
            } else if primary {
                theme::ACCENT_LINE
            } else {
                theme::LINE2
            },
        ))
        .corner_radius(6.0)
        .min_size(btn_rect.size());
        let clicked = ui
            .scope_builder(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
                ui.add_enabled(enabled, b).clicked()
            })
            .inner;
        if clicked {
            to_queue = pending_tracks.into_iter().cloned().collect();
        }
    });

    to_queue
}

fn filter_results<'a>(
    results: &'a [SearchResult],
    text: &str,
    fmt: FormatFilter,
    free_only: bool,
    checked_only: bool,
) -> Vec<&'a SearchResult> {
    let needle = text.trim().to_ascii_lowercase();
    results
        .iter()
        .filter(|r| {
            if !fmt.matches(&r.format) {
                return false;
            }
            if free_only && !r.slot_free {
                return false;
            }
            if checked_only && !r.is_checked() {
                return false;
            }
            if !needle.is_empty() {
                let in_name = r.display_name.to_ascii_lowercase().contains(&needle);
                let in_user = r.username.to_ascii_lowercase().contains(&needle);
                let in_path = r.filename.to_ascii_lowercase().contains(&needle);
                if !in_name && !in_user && !in_path {
                    return false;
                }
            }
            true
        })
        .collect()
}

fn add_want_queries(state: &mut GmUiState, queries: &[String]) -> usize {
    let mut added = 0usize;
    let existing: HashSet<String> = state
        .want_items
        .iter()
        .map(|w| w.query.to_ascii_lowercase())
        .collect();
    let mut seen = existing;
    for raw in queries {
        let q = raw.trim();
        if q.is_empty() {
            continue;
        }
        let key = q.to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let id = state.next_want_id;
        state.next_want_id += 1;
        state.want_items.insert(
            0,
            WantItem {
                id,
                query: q.to_string(),
                added_ms: soulseek::now_ms(),
                last_searched_ms: None,
                match_count: 0,
            },
        );
        added += 1;
    }
    if added > 0 {
        let _ = soulseek::save_wantlist(&state.want_items);
    }
    added
}

fn spawn_device_scan(ctx: egui::Context) {
    {
        let mut st = gm_state().lock().unwrap();
        if st.devices_scanning {
            return;
        }
        st.devices_scanning = true;
        st.devices_scanned_once = true;
    }
    std::thread::Builder::new()
        .name("crate-dev-scan".into())
        .spawn(move || {
            let sticks = crate::drives::sticks();
            let mut scanned = Vec::with_capacity(sticks.len());
            for stick in sticks {
                let root = PathBuf::from(&stick.root);
                let mut tracks = Vec::new();
                walk_device_audio(&root, &root, 0, &mut tracks);
                tracks.sort_by(|a, b| a.name.cmp(&b.name));
                scanned.push(ScannedDevice { stick, tracks });
            }
            let mut st = gm_state().lock().unwrap();
            st.devices = scanned;
            if st.selected_device >= st.devices.len() {
                st.selected_device = 0;
            }
            st.devices_scanning = false;
            ctx.request_repaint();
        })
        .ok();
}

/// Read-only recursive scan of audio files on a removable drive.
fn walk_device_audio(root: &Path, dir: &Path, depth: usize, out: &mut Vec<DeviceTrack>) {
    if depth > 4 || out.len() >= 1500 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= 1500 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if depth == 0
            && (name.eq_ignore_ascii_case("System Volume Information")
                || name.eq_ignore_ascii_case("$RECYCLE.BIN")
                || name.eq_ignore_ascii_case(".Trashes"))
        {
            continue;
        }
        let Ok(md) = entry.metadata() else { continue };
        if md.is_dir() {
            walk_device_audio(root, &path, depth + 1, out);
        } else if md.is_file() {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_uppercase();
            if soulseek::is_audio_ext(&ext) {
                let rel_folder = dir
                    .strip_prefix(root)
                    .ok()
                    .and_then(|p| p.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("\\")
                    .to_string();
                out.push(DeviceTrack {
                    name,
                    rel_folder,
                    full_path: path,
                    ext,
                    size: md.len(),
                });
            }
        }
    }
}

fn copy_device_track_to_inbox(track: &DeviceTrack, inbox_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(inbox_dir).map_err(|e| format!("Could not create Inbox: {e}"))?;
    let dest = soulseek::unique_inbox_path(inbox_dir, &track.name);
    let tmp = inbox_dir.join(format!("{}.part", soulseek::sanitize_filename(&track.name)));
    std::fs::copy(&track.full_path, &tmp).map_err(|e| format!("Copy failed: {e}"))?;
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Move to Inbox failed: {e}")
    })?;
    Ok(dest)
}

impl CrateApp {
    /// The Inbox's new arrivals (read-only listing), looked at again every few seconds, not every frame.
    pub(super) fn arrivals(&self, ui: &egui::Ui) -> std::sync::Arc<Vec<crate::inbox::Arrival>> {
        let key = egui::Id::unique("inbox-arrivals");
        if let Some((at, v)) = ui.data(|d| {
            d.get_temp::<(std::time::Instant, std::sync::Arc<Vec<crate::inbox::Arrival>>)>(key)
        }) {
            if at.elapsed() < std::time::Duration::from_secs(4) {
                return v;
            }
        }
        let mut v = match &self.library {
            Ok(l) => {
                let since = l
                    .handle
                    .list_import_runs()
                    .ok()
                    .and_then(crate::last_import::latest)
                    .map_or(0, |li| li.finished_ms);
                crate::inbox::arrivals(&crate::inbox::dir(&l.dir), since)
            }
            Err(_) => Vec::new(),
        };
        if std::env::var_os("CRATE_SHOT_INBOX").is_some() {
            v = (1..=12)
                .map(|i| crate::inbox::Arrival {
                    name: format!("Artist 12 - Sample track {i:02}.mp3"),
                    size: 17_616_077 + i * 1_048_576,
                    modified_ms: 1_795_784_520_000 - i as i64 * 60_000,
                })
                .collect();
        }
        let v = std::sync::Arc::new(v);
        ui.data_mut(|d| d.insert_temp(key, (std::time::Instant::now(), v.clone())));
        v
    }

    pub(super) fn get_music_ui(&mut self, ui: &mut egui::Ui) {
        let shot_empty = self.shot.is_some() && std::env::var_os("CRATE_SHOT_EMPTY").is_some();
        let arrivals = if shot_empty { std::sync::Arc::new(Vec::new()) } else { self.arrivals(ui) };
        let fixture = super::get_music_fixture::on() && arrivals.is_empty() && !shot_empty;
        if fixture {
            self.get_music_fixture_ui(ui, &arrivals);
            return;
        }

        let inbox_dir = match &self.library {
            Ok(l) => crate::inbox::dir(&l.dir),
            Err(_) => soulseek::combine_data_dir().join("Inbox"),
        };

        let client = soulseek::client();
        client.set_repaint_ctx(ui.ctx());

        // One-time initialization of persisted credentials, want list, streaming config, and initial device scan
        let should_scan_devices = {
            let mut st = gm_state().lock().unwrap();
            if !st.initialized {
                st.initialized = true;
                st.want_items = if shot_empty { Vec::new() } else { soulseek::load_wantlist() };
                st.next_want_id = st.want_items.iter().map(|w| w.id).max().unwrap_or(0) + 1;
                st.stream_cfg = streaming::load_config();
                if let Some(creds) = soulseek::load_credentials() {
                    st.username = creds.username.clone();
                    st.password = creds.password.clone();
                    st.remember = true;
                    if creds.auto_connect && self.shot.is_none() && !cfg!(test) {
                        client.connect(&creds.username, &creds.password);
                    }
                } else if self.shot.is_none() && !cfg!(test) {
                    let seed = (soulseek::now_ms() as u64) ^ (std::process::id() as u64);
                    let u = format!("combine_{:08x}", (seed & 0xFFFF_FFFF) as u32);
                    let p = format!("cb_{:012x}", seed ^ 0x5A5A_A5A5_1234);
                    st.username = u.clone();
                    st.password = p.clone();
                    st.remember = true;
                    let _ = soulseek::save_credentials(&soulseek::Credentials {
                        username: u.clone(),
                        password: p.clone(),
                        auto_connect: true,
                    });
                    client.connect(&u, &p);
                }
            }
            // Poll background streaming connection test / catalog search results
            if let Some(rx) = st.stream_test_rx.take() {
                match rx.try_recv() {
                    Ok((prov, res)) => {
                        st.stream_testing = None;
                        let now = soulseek::now_ms();
                        let acc = st.stream_cfg.get_mut(prov);
                        acc.last_checked_ms = Some(now);
                        match res {
                            Ok(msg) => {
                                acc.connected = true;
                                acc.last_error = None;
                                st.stream_note = Some((msg, false));
                            }
                            Err(err) => {
                                acc.connected = false;
                                acc.last_error = Some(err.clone());
                                st.stream_note = Some((err, true));
                            }
                        }
                        let _ = streaming::save_config(&st.stream_cfg);
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        st.stream_test_rx = Some(rx);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        st.stream_testing = None;
                    }
                }
            }
            if let Some(rx) = st.stream_search_rx.take() {
                match rx.try_recv() {
                    Ok(res) => {
                        st.stream_searching = false;
                        match res {
                            Ok(tracks) => {
                                let n = tracks.len();
                                st.stream_results = tracks;
                                st.stream_note = Some((
                                    if n == 0 {
                                        "No catalog matches found".to_string()
                                    } else {
                                        format!("Found {n} catalog match(es)")
                                    },
                                    false,
                                ));
                            }
                            Err(err) => {
                                st.stream_results.clear();
                                st.stream_note = Some((err, true));
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        st.stream_search_rx = Some(rx);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        st.stream_searching = false;
                    }
                }
            }
            !st.devices_scanned_once && self.shot.is_none() && !cfg!(test)
        };
        if should_scan_devices {
            spawn_device_scan(ui.ctx().clone());
        }

        let snap = if shot_empty {
            soulseek::SoulseekSnapshot {
                status: ConnectionState::Disconnected,
                active_query: String::new(),
                search_in_flight: false,
                results: Vec::new(),
                transfers: Vec::new(),
                token_counts: HashMap::new(),
            }
        } else {
            client.snapshot()
        };

        // Sync background want-list search match counts
        {
            let mut st = gm_state().lock().unwrap();
            if !st.want_tokens.is_empty() {
                let mut changed = false;
                let tokens = st.want_tokens.clone();
                for item in &mut st.want_items {
                    if let Some(&tok) = tokens.get(&item.id) {
                        if let Some(&cnt) = snap.token_counts.get(&tok) {
                            if item.match_count != cnt {
                                item.match_count = cnt;
                                changed = true;
                            }
                        }
                    }
                }
                if changed {
                    let _ = soulseek::save_wantlist(&st.want_items);
                }
            }
        }

        let full = ui.available_rect_before_wrap();
        let hide_side = HIDE_RIGHT_PANEL.load(std::sync::atomic::Ordering::Relaxed);
        let side_w = if hide_side { 0.0 } else { 340.0 };
        let main = egui::Rect::from_min_max(full.min, egui::pos2(full.right() - side_w, full.bottom()));
        let side = egui::Rect::from_min_max(egui::pos2(full.right() - side_w, full.top()), full.max);
        if !hide_side {
            ui.painter().rect_filled(side, 0.0, theme::BOARD_PANEL);
            ui.painter().vline(
                side.left() + 0.5,
                side.y_range(),
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
        }
        let toggle_rect = egui::Rect::from_min_size(egui::pos2(main.right() - 32.0, main.top() + 8.0), egui::vec2(24.0, 22.0));
        if header_btn(ui, toggle_rect, if hide_side { "\u{00AB}" } else { "\u{00BB}" }, false) {
            HIDE_RIGHT_PANEL.store(!hide_side, std::sync::atomic::Ordering::Relaxed);
        }
        super::shot_hover_tip(ui.ctx(), toggle_rect, "collapse", &["GET-037"], "Collapse panel (Ctrl+B)");

        let mut want_to_search: Option<(Option<u64>, String)> = None;
        let mut download_targets: Vec<SearchResult> = Vec::new();

        // Deduplicate Inbox arrivals against finished Soulseek transfers shown in this session
        let done_names: HashSet<String> = snap
            .transfers
            .iter()
            .filter_map(|t| match &t.status {
                TransferStatus::Done(p) => p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_ascii_lowercase()),
                _ => None,
            })
            .collect();
        let extra_arrivals: Vec<&crate::inbox::Arrival> = arrivals
            .iter()
            .filter(|a| !done_names.contains(&a.name.to_ascii_lowercase()))
            .collect();

        ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| {
            let (head, _) =
                ui.allocate_exact_size(egui::vec2(main.width(), 64.0), egui::Sense::hover());
            ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
            ui.painter().hline(
                head.x_range(),
                head.bottom() - 0.5,
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
            let tg = ui.painter().layout_no_wrap(
                "Get music".to_string(),
                egui::FontId::proportional(22.0),
                theme::TEXT,
            );
            let tw = tg.size().x;
            ui.painter().galley(
                egui::pos2(head.left() + 24.0, head.center().y - tg.size().y / 2.0),
                tg,
                theme::TEXT,
            );
            ui.painter().text(
                egui::pos2(head.left() + 24.0 + tw + 14.0, head.center().y),
                egui::Align2::LEFT_CENTER,
                "Everything lands in Inbox: new arrivals, analysed, for you to accept",
                egui::FontId::proportional(12.0),
                theme::GREY,
            );

            let all_rect = egui::Rect::from_min_size(
                egui::pos2(head.right() - 24.0 - 137.0, head.top() + 16.0),
                egui::vec2(137.0, 32.0),
            );
            let list_rect = egui::Rect::from_min_size(
                egui::pos2(all_rect.left() - 8.0 - 151.0, head.top() + 16.0),
                egui::vec2(151.0, 32.0),
            );

            if header_btn(ui, list_rect, "Add a list of songs\u{2026}", false) {
                let mut st = gm_state().lock().unwrap();
                st.add_list_open = true;
            }
            if header_btn(ui, all_rect, "Search all missing", false) {
                let items = {
                    let st = gm_state().lock().unwrap();
                    st.want_items.clone()
                };
                if !matches!(snap.status, ConnectionState::Connected { .. }) {
                    let mut st = gm_state().lock().unwrap();
                    st.login_open = true;
                    st.status_note = Some(("Connect to Soulseek first to search want list".into(), true));
                } else if items.is_empty() {
                    let mut st = gm_state().lock().unwrap();
                    st.status_note = Some(("Want list is empty".into(), false));
                } else {
                    let mut st = gm_state().lock().unwrap();
                    st.status_note = Some((
                        format!("Searching {} want list item(s)\u{2026}", items.len().min(10)),
                        false,
                    ));
                    drop(st);
                    let ctx = ui.ctx().clone();
                    std::thread::Builder::new()
                        .name("slsk-want-all".into())
                        .spawn(move || {
                            for item in items.into_iter().take(10) {
                                if let Ok(tok) = soulseek::client().search_background(&item.query) {
                                    let mut st = gm_state().lock().unwrap();
                                    if let Some(w) = st.want_items.iter_mut().find(|x| x.id == item.id) {
                                        w.last_searched_ms = Some(soulseek::now_ms());
                                    }
                                    st.want_tokens.insert(item.id, tok);
                                    let _ = soulseek::save_wantlist(&st.want_items);
                                }
                                ctx.request_repaint();
                                std::thread::sleep(Duration::from_millis(1200));
                            }
                        })
                        .ok();
                }
            }

            // Tab bar
            let filtered_count = {
                let st = gm_state().lock().unwrap();
                filter_results(
                    &snap.results,
                    &st.filter_text,
                    st.filter_format,
                    st.filter_free_slot,
                    st.filter_checked_only,
                )
                .len()
            };
            let dl_count = snap.transfers.len() + extra_arrivals.len();

            ui.add_space((head.bottom() + 13.0 - ui.cursor().top()).max(0.0));
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                ui.add_space(24.0);
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(7.0)
                    .inner_margin(2.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let tabs = [
                            format!("Search results \u{00B7} {filtered_count}"),
                            format!("Downloads \u{00B7} {dl_count}"),
                        ];
                        for (i, t) in tabs.iter().enumerate() {
                            let on = self.gm_tab == i as u8;
                            let b = egui::Button::new(
                                RichText::new(t.as_str())
                                    .size(12.5)
                                    .color(if on { theme::TEXT } else { theme::GREY }),
                            )
                            .fill(if on {
                                theme::BOARD_RAISE
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(5.0)
                            .min_size(egui::vec2(0.0, 26.0));
                            if ui.add(b).clicked() {
                                self.gm_tab = i as u8;
                            }
                        }
                    });

                let note_opt = gm_state().lock().unwrap().status_note.clone();
                if let Some((note, is_err)) = note_opt {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(note)
                            .size(11.5)
                            .color(if is_err { theme::DANGER } else { theme::GREY }),
                    );
                } else if snap.search_in_flight && self.gm_tab == 0 {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Searching peers\u{2026}")
                            .size(11.5)
                            .color(theme::ACCENT_TEXT),
                    );
                }
            });

            ui.add_space((head.bottom() + 59.0 - ui.cursor().top()).max(0.0));
            ui.painter().hline(
                main.x_range(),
                ui.cursor().top(),
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
            ui.add_space(15.0);

            match self.gm_tab {
                0 => {
                    // Search row + live connection pill
                    let mut trigger_search = false;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(24.0);
                        let vt_w = 122.0;
                        let pill_reserve = if shot_empty { 0.0 } else { 12.0 + 160.0 };
                        let bw = (main.width()
                            - 24.0
                            - 24.0
                            - 12.0
                            - 129.0
                            - 12.0
                            - 57.0
                            - 12.0
                            - vt_w
                            - pill_reserve)
                            .max(160.0);
                        let (bx, _) =
                            ui.allocate_exact_size(egui::vec2(bw, 36.0), egui::Sense::hover());
                        ui.painter().rect(
                            bx,
                            6.0,
                            theme::BOARD_PANEL,
                            egui::Stroke::new(1.0, theme::LINE2),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            egui::pos2(bx.left() + 12.0, bx.center().y),
                            egui::Align2::LEFT_CENTER,
                            "\u{2315}",
                            egui::FontId::proportional(14.0),
                            theme::GREY,
                        );
                        let te = ui.put(
                            egui::Rect::from_min_max(
                                egui::pos2(bx.left() + 32.0, bx.top() + 4.0),
                                egui::pos2(bx.right() - 8.0, bx.bottom() - 4.0),
                            ),
                            egui::TextEdit::singleline(&mut self.gm_query)
                                .hint_text("Artist, track or remix\u{2026}")
                                .frame(egui::Frame::NONE)
                                .desired_width(bw - 40.0)
                                .align(egui::Align2::LEFT_CENTER),
                        );
                        if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            trigger_search = true;
                        }

                        let at = |x: f32, w: f32, h: f32| {
                            egui::Rect::from_min_size(
                                egui::pos2(x, bx.center().y - h / 2.0),
                                egui::vec2(w, h),
                            )
                        };
                        let sb = at(bx.right() + 12.0, 129.0, 32.0);
                        if header_btn(ui, sb, "Search Soulseek", true) {
                            trigger_search = true;
                        }
                        let fb = at(sb.right() + 12.0, 57.0, 32.0);
                        let (filter_active, view_mode) = {
                            let st = gm_state().lock().unwrap();
                            (st.filter_open, st.view_mode)
                        };
                        if header_btn(ui, fb, "Filter", filter_active) {
                            let mut st = gm_state().lock().unwrap();
                            st.filter_open = !st.filter_open;
                        }

                        let vt = at(fb.right() + 12.0, vt_w, 32.0);
                        ui.painter().rect(
                            vt,
                            8.0,
                            theme::BOARD_BAR,
                            egui::Stroke::new(1.0, theme::LINE2),
                            egui::StrokeKind::Inside,
                        );
                        let vt_inner = vt.shrink(3.0);
                        let flat_r = egui::Rect::from_min_size(
                            vt_inner.min,
                            egui::vec2(44.0, vt_inner.height()),
                        );
                        let folder_r = egui::Rect::from_min_max(
                            egui::pos2(flat_r.right() + 2.0, vt_inner.top()),
                            vt_inner.max,
                        );
                        for (mode, label, seg_r) in [
                            (SearchViewMode::Flat, "Flat", flat_r),
                            (SearchViewMode::ByFolder, "By Folder", folder_r),
                        ] {
                            let on = view_mode == mode;
                            let b = egui::Button::new(RichText::new(label).size(11.5).color(
                                if on { theme::TEXT } else { theme::GREY },
                            ))
                            .fill(if on {
                                theme::BOARD_RAISE
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(5.0)
                            .min_size(seg_r.size());
                            let clicked = ui
                                .scope_builder(egui::UiBuilder::new().max_rect(seg_r), |ui| {
                                    ui.add(b).clicked()
                                })
                                .inner;
                            if clicked {
                                gm_state().lock().unwrap().view_mode = mode;
                            }
                        }

                        if !shot_empty {
                            let pill = at(vt.right() + 12.0, 160.0, 24.0);
                            let (pill_label, fill, line, ink) = status_pill_colors(&snap.status);
                            let pill_resp = ui.interact(
                                pill,
                                egui::Id::unique("slsk-conn-pill"),
                                egui::Sense::click(),
                            );
                            ui.painter().rect(
                                pill,
                                12.0,
                                fill,
                                egui::Stroke::new(1.0, line),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                pill.center(),
                                egui::Align2::CENTER_CENTER,
                                pill_label,
                                egui::FontId::proportional(11.0),
                                ink,
                            );
                            let pill_resp = match &snap.status {
                                ConnectionState::Error(msg) => pill_resp.on_hover_text(msg),
                                ConnectionState::Connected { username, listen_port } => {
                                    pill_resp.on_hover_text(format!(
                                        "Signed in as {username} (port {listen_port}) \u{2014} click to manage"
                                    ))
                                }
                                _ => pill_resp.on_hover_text("Click to sign in to Soulseek"),
                            };
                            if pill_resp.clicked() {
                                let mut st = gm_state().lock().unwrap();
                                st.login_open = !st.login_open;
                            }
                        }
                    });

                    if trigger_search {
                        want_to_search = Some((None, self.gm_query.clone()));
                    }

                    // Collapsible Login / Account bar
                    let show_login = {
                        let st = gm_state().lock().unwrap();
                        !shot_empty && (st.login_open || matches!(snap.status, ConnectionState::Disconnected))
                    };
                    if show_login {
                        ui.add_space(10.0);
                        self.draw_login_bar(ui, main.width(), &snap.status);
                    }

                    // Collapsible Filter bar
                    if gm_state().lock().unwrap().filter_open {
                        ui.add_space(8.0);
                        self.draw_filter_bar(ui, main.width());
                    }

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.vertical(|ui| {
                            ui.set_width(main.width() - 48.0);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let (ftext, ffmt, ffree, fchk, sel_id, view_mode, sort_col, sort_asc) = {
                                let st = gm_state().lock().unwrap();
                                (
                                    st.filter_text.clone(),
                                    st.filter_format,
                                    st.filter_free_slot,
                                    st.filter_checked_only,
                                    st.selected_result,
                                    st.view_mode,
                                    st.sort_col,
                                    st.sort_asc,
                                )
                            };
                            if let Some(clicked_col) = live_search_header(ui, sort_col, sort_asc) {
                                let mut st = gm_state().lock().unwrap();
                                if st.sort_col != Some(clicked_col) {
                                    st.sort_col = Some(clicked_col);
                                    st.sort_asc = false;
                                } else if !st.sort_asc {
                                    st.sort_asc = true;
                                } else {
                                    st.sort_col = None;
                                    st.sort_asc = false;
                                }
                            }
                            let mut filtered =
                                filter_results(&snap.results, &ftext, ffmt, ffree, fchk);
                            sort_results(&mut filtered, sort_col, sort_asc);

                            if filtered.is_empty() {
                                let empty_msg = if shot_empty {
                                    "Search Soulseek for a song"
                                } else if !matches!(snap.status, ConnectionState::Connected { .. }) {
                                    "Connect to Soulseek above, then search for a song"
                                } else if snap.search_in_flight {
                                    "Waiting for search results from Soulseek peers\u{2026}"
                                } else if !snap.active_query.is_empty() {
                                    "No matching tracks found \u{2014} try another query or relax filters"
                                } else {
                                    "Search Soulseek for a song"
                                };
                                super::empty_state::empty_box(ui, empty_msg);
                            } else {
                                let table_w = (main.width() - 48.0).max(200.0);
                                let area = egui::Rect::from_min_max(
                                    ui.cursor().min,
                                    egui::pos2(
                                        ui.cursor().min.x + table_w,
                                        main.bottom() - 8.0,
                                    ),
                                );
                                ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                                    ui.set_clip_rect(area);
                                    egui::ScrollArea::vertical()
                                        .auto_shrink([false, false])
                                        .id_salt("slsk-search-rows")
                                        .show(ui, |ui| {
                                            ui.set_width(table_w);
                                            match view_mode {
                                                SearchViewMode::Flat => {
                                                    for row in filtered.into_iter().take(400) {
                                                        if let Some(dl) = draw_search_row(
                                                            ui,
                                                            row,
                                                            sel_id == Some(row.id),
                                                            &snap.transfers,
                                                            &done_names,
                                                        ) {
                                                            download_targets.push(dl);
                                                        }
                                                    }
                                                }
                                                SearchViewMode::ByFolder => {
                                                    let groups = group_results_by_folder(&filtered);
                                                    let mut drawn_rows = 0usize;
                                                    for (g_idx, group) in groups.iter().enumerate() {
                                                        if drawn_rows >= 400 {
                                                            break;
                                                        }
                                                        if g_idx > 0 {
                                                            ui.add_space(6.0);
                                                        }
                                                        let queued = draw_folder_group_header(
                                                            ui,
                                                            g_idx,
                                                            group,
                                                            &snap.transfers,
                                                        );
                                                        if !queued.is_empty() {
                                                            download_targets.extend(queued);
                                                        }
                                                        for &row in &group.tracks {
                                                            if let Some(dl) = draw_search_row(
                                                                ui,
                                                                row,
                                                                sel_id == Some(row.id),
                                                                &snap.transfers,
                                                                &done_names,
                                                            ) {
                                                                download_targets.push(dl);
                                                            }
                                                            drawn_rows += 1;
                                                        }
                                                    }
                                                }
                                            }
                                        });
                                });
                            }
                        });
                    });
                }
                1 => {
                    // Downloads tab
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new("Files land in Inbox, where you accept them. Pauses while DECKS is playing.")
                                .size(11.5)
                                .color(theme::GREY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(24.0);
                            let has_finished =
                                snap.transfers.iter().any(|t| t.status.is_finished());
                            if small_btn(ui, "Clear finished", false, has_finished) {
                                client.clear_finished();
                            }
                            let has_active =
                                snap.transfers.iter().any(|t| t.status.is_active());
                            if small_btn(ui, "Pause all", false, has_active) {
                                client.pause_all();
                            }
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.vertical(|ui| {
                            ui.set_width(main.width() - 48.0);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            header(ui, &DOWNLOAD_COLS);

                            if snap.transfers.is_empty() && extra_arrivals.is_empty() {
                                super::empty_state::empty_box(ui, "No downloads");
                            } else {
                                let area = egui::Rect::from_min_max(
                                    ui.cursor().min,
                                    egui::pos2(
                                        ui.cursor().min.x + main.width() - 48.0,
                                        main.bottom() - 8.0,
                                    ),
                                );
                                ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                                    egui::ScrollArea::vertical()
                                        .auto_shrink([false, false])
                                        .id_salt("slsk-dl-rows")
                                        .show(ui, |ui| {
                                            for t in &snap.transfers {
                                                draw_transfer_row(ui, t, &inbox_dir);
                                            }
                                            for a in extra_arrivals.iter().take(300) {
                                                draw_arrival_row(ui, a);
                                            }
                                        });
                                });
                            }
                        });
                    });
                }
                _ => {
                    // Devices tab (removable drives scanner, strictly read-only)
                    self.draw_devices_tab(ui, main, &inbox_dir);
                }
            }
        });

        // Right-click context menu for search results
        let menu_info = gm_state().lock().unwrap().result_menu;
        if let Some((at, res_id)) = menu_info {
            if let Some(res) = snap.results.iter().find(|r| r.id == res_id).cloned() {
                let mut close = false;
                egui::Area::new(egui::Id::unique("gm-live-res-menu"))
                    .fixed_pos(at)
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(theme::BOARD_BAR)
                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                ui.set_width(220.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let dl_btn = egui::Button::new(
                                    RichText::new("\u{21E9}   Download to Inbox")
                                        .size(12.5)
                                        .color(theme::TEXT),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(6.0)
                                .min_size(egui::vec2(ui.available_width(), 28.0));
                                if ui.add(dl_btn).clicked() {
                                    download_targets.push(res.clone());
                                    close = true;
                                }
                                let wl_btn = egui::Button::new(
                                    RichText::new("+   Add to want list")
                                        .size(12.5)
                                        .color(theme::TEXT),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(6.0)
                                .min_size(egui::vec2(ui.available_width(), 28.0));
                                if ui.add(wl_btn).clicked() {
                                    let stem = Path::new(&res.display_name)
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or(&res.display_name)
                                        .to_string();
                                    let mut st = gm_state().lock().unwrap();
                                    add_want_queries(&mut st, &[stem]);
                                    close = true;
                                }
                            });
                    });
                if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    gm_state().lock().unwrap().result_menu = None;
                }
            } else {
                gm_state().lock().unwrap().result_menu = None;
            }
        }

        // Right Sidebar: DOWNLOADS, WANT LIST, DEVICES, STREAMING
        if !hide_side {
            self.draw_sidebar(ui, side, &snap, &mut want_to_search);
        }

        // Modal: Add a list of songs
        self.draw_add_list_modal(ui.ctx());

        // Modal: Streaming connectors & catalog search
        self.draw_streaming_modal(ui.ctx(), &mut want_to_search);

        // Execute deferred search or download actions
        if let Some((want_id, q)) = want_to_search {
            let trimmed = q.trim().to_string();
            if !trimmed.is_empty() {
                self.gm_query = trimmed.clone();
                self.gm_tab = 0;
                match client.search(&trimmed) {
                    Ok(tok) => {
                        let mut st = gm_state().lock().unwrap();
                        st.status_note = None;
                        if let Some(wid) = want_id {
                            if let Some(w) = st.want_items.iter_mut().find(|x| x.id == wid) {
                                w.last_searched_ms = Some(soulseek::now_ms());
                            }
                            st.want_tokens.insert(wid, tok);
                            let _ = soulseek::save_wantlist(&st.want_items);
                        }
                    }
                    Err(e) => {
                        let mut st = gm_state().lock().unwrap();
                        st.login_open = true;
                        st.status_note = Some((e, true));
                    }
                }
            }
        }

        if !download_targets.is_empty() {
            let mut queued_count = 0usize;
            let mut last_name = String::new();
            let mut first_err: Option<String> = None;
            for res in download_targets {
                match client.download(&res, inbox_dir.clone()) {
                    Ok(_) => {
                        queued_count += 1;
                        last_name = res.display_name;
                    }
                    Err(e) => {
                        first_err = Some(e);
                        break;
                    }
                }
            }
            let mut st = gm_state().lock().unwrap();
            if let Some(e) = first_err {
                st.login_open = true;
                st.status_note = Some((e, true));
            } else if queued_count == 1 {
                st.status_note = Some((format!("Queued: {last_name}"), false));
            } else if queued_count > 1 {
                st.status_note = Some((format!("Queued {queued_count} tracks from folder"), false));
            }
        }

        ui.allocate_rect(full, egui::Sense::hover());
    }

    fn draw_login_bar(&self, ui: &mut egui::Ui, main_w: f32, status: &ConnectionState) {
        let mut connect_now: Option<(String, String, bool)> = None;
        let mut disconnect_now = false;
        let mut clear_saved = false;

        ui.horizontal(|ui| {
            ui.add_space(24.0);
            egui::Frame::new()
                .fill(theme::BOARD_BAR)
                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    let box_w = (main_w - 72.0).max(200.0);
                    ui.set_width(box_w);
                    ui.set_max_width(box_w);
                    let mut st = gm_state().lock().unwrap();
                    let is_connected = matches!(status, ConnectionState::Connected { .. });
                    let is_connecting = matches!(status, ConnectionState::Connecting);

                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Soulseek account").size(12.0).color(theme::TEXT));
                        ui.add_space(8.0);
                        ui.label(RichText::new("User").size(11.5).color(theme::GREY));
                        ui.add_enabled(
                            !is_connected && !is_connecting,
                            egui::TextEdit::singleline(&mut st.username)
                                .hint_text("username")
                                .desired_width(130.0),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Pass").size(11.5).color(theme::GREY));
                        let pw = ui.add_enabled(
                            !is_connected && !is_connecting,
                            egui::TextEdit::singleline(&mut st.password)
                                .password(true)
                                .hint_text("password")
                                .desired_width(130.0),
                        );
                        let enter_pw =
                            pw.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                        ui.add_space(6.0);
                        ui.checkbox(&mut st.remember, RichText::new("Remember").size(11.5).color(theme::TEXT_2));
                        ui.add_space(8.0);

                        if is_connected {
                            if small_btn(ui, "Disconnect", false, true) {
                                disconnect_now = true;
                            }
                            if small_btn(ui, "Forget saved", false, true) {
                                clear_saved = true;
                            }
                        } else if is_connecting {
                            small_btn(ui, "Connecting\u{2026}", false, false);
                            if small_btn(ui, "Cancel", false, true) {
                                disconnect_now = true;
                            }
                        } else if small_btn(ui, "Connect", true, true) || enter_pw {
                            connect_now = Some((
                                st.username.trim().to_string(),
                                st.password.clone(),
                                st.remember,
                            ));
                        }
                    });

                    ui.add_space(4.0);
                    match status {
                        ConnectionState::Connected { username, listen_port } => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "Connected to {}:{} as {username} (listening on port {listen_port})",
                                        soulseek::DEFAULT_HOST,
                                        soulseek::DEFAULT_PORT
                                    ))
                                    .size(11.0)
                                    .color(theme::OK_TEXT),
                                )
                                .wrap(),
                            );
                        }
                        ConnectionState::Error(msg) => {
                            ui.add(egui::Label::new(RichText::new(msg).size(11.0).color(theme::DANGER)).wrap());
                        }
                        ConnectionState::Connecting => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Connecting to server.slsknet.org:2242\u{2026}")
                                        .size(11.0)
                                        .color(theme::WARN_TEXT),
                                )
                                .wrap(),
                            );
                        }
                        ConnectionState::Disconnected => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Sign in with your Soulseek username & password (new usernames register automatically on Soulseek). Saved to %LOCALAPPDATA%\\Combine\\soulseek.json.")
                                        .size(11.0)
                                        .color(theme::GREY),
                                )
                                .wrap(),
                            );
                        }
                    }
                });
        });

        if let Some((u, p, remember)) = connect_now {
            if remember && !u.is_empty() && !p.is_empty() {
                let _ = soulseek::save_credentials(&Credentials {
                    username: u.clone(),
                    password: p.clone(),
                    auto_connect: true,
                });
            }
            let mut st = gm_state().lock().unwrap();
            st.status_note = None;
            drop(st);
            soulseek::client().connect(&u, &p);
        }
        if disconnect_now {
            soulseek::client().disconnect();
        }
        if clear_saved {
            let _ = soulseek::clear_credentials();
            soulseek::client().disconnect();
            let mut st = gm_state().lock().unwrap();
            st.username.clear();
            st.password.clear();
            st.status_note = Some(("Cleared saved Soulseek credentials".into(), false));
        }
    }

    fn draw_filter_bar(&self, ui: &mut egui::Ui, main_w: f32) {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            egui::Frame::new()
                .fill(theme::BOARD_BAR)
                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width((main_w - 72.0).max(200.0));
                    let mut st = gm_state().lock().unwrap();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Filter").size(11.5).color(theme::GREY));
                        ui.add(
                            egui::TextEdit::singleline(&mut st.filter_text)
                                .hint_text("filename or peer\u{2026}")
                                .desired_width(180.0),
                        );
                        ui.add_space(8.0);
                        for fmt in [
                            FormatFilter::All,
                            FormatFilter::Flac,
                            FormatFilter::Mp3,
                            FormatFilter::WavAiff,
                        ] {
                            let active = st.filter_format == fmt;
                            if small_btn(ui, fmt.label(), active, true) {
                                st.filter_format = fmt;
                            }
                        }
                        ui.add_space(8.0);
                        ui.checkbox(
                            &mut st.filter_free_slot,
                            RichText::new("Free slot").size(11.5).color(theme::TEXT_2),
                        );
                        ui.checkbox(
                            &mut st.filter_checked_only,
                            RichText::new("320+ / Lossless").size(11.5).color(theme::TEXT_2),
                        );
                        if small_btn(ui, "Reset", false, true) {
                            st.filter_text.clear();
                            st.filter_format = FormatFilter::All;
                            st.filter_free_slot = false;
                            st.filter_checked_only = false;
                        }
                    });
                });
        });
    }

    fn draw_devices_tab(&self, ui: &mut egui::Ui, main: egui::Rect, inbox_dir: &Path) {
        let (scanning, devices, sel_idx, dev_filter, dev_note) = {
            let st = gm_state().lock().unwrap();
            (
                st.devices_scanning,
                st.devices.clone(),
                st.selected_device,
                st.devices_filter.clone(),
                st.devices_note.clone(),
            )
        };

        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(
                RichText::new("Removable drives are read-only. Copy tracks into Inbox to analyse and import.")
                    .size(11.5)
                    .color(theme::GREY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(24.0);
                if small_btn(
                    ui,
                    if scanning { "Scanning\u{2026}" } else { "Scan devices" },
                    true,
                    !scanning,
                ) {
                    spawn_device_scan(ui.ctx().clone());
                }
            });
        });
        ui.add_space(8.0);

        if let Some((msg, is_err)) = dev_note {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(
                    RichText::new(msg)
                        .size(11.5)
                        .color(if is_err { theme::DANGER } else { theme::OK_TEXT }),
                );
            });
            ui.add_space(6.0);
        }

        if devices.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    ui.set_width(main.width() - 48.0);
                    let msg = if scanning {
                        "Scanning removable drives\u{2026}"
                    } else {
                        "No removable drives detected \u{2014} plug in a USB stick or SD card and click Scan devices"
                    };
                    super::empty_state::empty_box(ui, msg);
                });
            });
            return;
        }

        // Drive selector pills + filter
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            for (idx, d) in devices.iter().enumerate() {
                let title = format!("{} ({} tracks)", d.stick.line(), d.tracks.len());
                if small_btn(ui, &title, idx == sel_idx, true) {
                    gm_state().lock().unwrap().selected_device = idx;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(24.0);
                let mut st = gm_state().lock().unwrap();
                ui.add(
                    egui::TextEdit::singleline(&mut st.devices_filter)
                        .hint_text("Filter tracks\u{2026}")
                        .desired_width(180.0),
                );
            });
        });
        ui.add_space(10.0);

        let Some(dev) = devices.get(sel_idx) else { return };
        let needle = dev_filter.trim().to_ascii_lowercase();
        let tracks: Vec<&DeviceTrack> = dev
            .tracks
            .iter()
            .filter(|t| {
                needle.is_empty()
                    || t.name.to_ascii_lowercase().contains(&needle)
                    || t.rel_folder.to_ascii_lowercase().contains(&needle)
            })
            .collect();

        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_width(main.width() - 48.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                header(ui, &DEVICE_COLS);

                if tracks.is_empty() {
                    super::empty_state::empty_box(ui, "No audio files found on this removable drive");
                } else {
                    let area = egui::Rect::from_min_max(
                        ui.cursor().min,
                        egui::pos2(ui.cursor().min.x + main.width() - 48.0, main.bottom() - 8.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .id_salt("device-track-rows")
                            .show(ui, |ui| {
                                let fixed: f32 = DEVICE_COLS.iter().skip(1).map(|c| c.1).sum();
                                for (idx, track) in tracks.into_iter().take(400).enumerate() {
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 34.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().hline(
                                        r.x_range(),
                                        r.bottom(),
                                        egui::Stroke::new(1.0, theme::BOARD_LINE),
                                    );
                                    let mid = r.center().y;
                                    let mut x = r.left();
                                    let font = egui::FontId::proportional(12.5);
                                    for (col_i, (_, cw)) in DEVICE_COLS.iter().enumerate() {
                                        let w = if col_i == 0 {
                                            (r.width() - fixed).max(60.0)
                                        } else {
                                            *cw
                                        };
                                        if col_i == 4 {
                                            let btn_rect = egui::Rect::from_min_size(
                                                egui::pos2(x + 4.0, mid - 12.0),
                                                egui::vec2((w - 12.0).max(80.0), 24.0),
                                            );
                                            ui.push_id(("dev-copy", idx, &track.name), |ui| {
                                                if header_btn(ui, btn_rect, "Copy to Inbox", false) {
                                                    match copy_device_track_to_inbox(track, inbox_dir) {
                                                        Ok(_) => {
                                                            gm_state().lock().unwrap().devices_note = Some((
                                                                format!("Copied {} to Inbox", track.name),
                                                                false,
                                                            ));
                                                            ui.ctx().data_mut(|d| {
                                                                d.remove::<(Instant, std::sync::Arc<Vec<crate::inbox::Arrival>>)>(
                                                                    egui::Id::unique("inbox-arrivals"),
                                                                );
                                                            });
                                                        }
                                                        Err(e) => {
                                                            gm_state().lock().unwrap().devices_note =
                                                                Some((e, true));
                                                        }
                                                    }
                                                }
                                            });
                                        } else {
                                            let (text, col) = match col_i {
                                                0 => (track.name.as_str(), theme::TEXT),
                                                1 => (track.ext.as_str(), theme::TEXT_2),
                                                2 => (
                                                    "",
                                                    theme::TEXT_2,
                                                ),
                                                _ => (track.rel_folder.as_str(), theme::GREY),
                                            };
                                            let owned = if col_i == 2 {
                                                crate::inbox::size_text(track.size)
                                            } else {
                                                text.to_string()
                                            };
                                            let (shown, cut) = super::setup_page::ellipsize(
                                                ui.painter(),
                                                &owned,
                                                &font,
                                                w - 14.0,
                                            );
                                            let clip = egui::Rect::from_min_size(
                                                egui::pos2(x, r.top()),
                                                egui::vec2(w - 6.0, 34.0),
                                            );
                                            ui.painter().with_clip_rect(clip).text(
                                                egui::pos2(x + 4.0, mid),
                                                egui::Align2::LEFT_CENTER,
                                                shown,
                                                font.clone(),
                                                col,
                                            );
                                            if cut {
                                                ui.interact(
                                                    clip,
                                                    egui::Id::unique(("dev-tip", idx, col_i)),
                                                    egui::Sense::hover(),
                                                )
                                                .on_hover_text(owned);
                                            }
                                        }
                                        x += w;
                                    }
                                }
                            });
                    });
                }
            });
        });
    }

    fn draw_sidebar(
        &mut self,
        ui: &mut egui::Ui,
        side: egui::Rect,
        snap: &soulseek::SoulseekSnapshot,
        want_to_search: &mut Option<(Option<u64>, String)>,
    ) {
        let active_count = snap
            .transfers
            .iter()
            .filter(|t| t.status.is_active())
            .count();

        ui.scope_builder(egui::UiBuilder::new().max_rect(side.shrink(16.0)), |ui| {
            // DOWNLOADS
            ui.horizontal(|ui| {
                ui.label(RichText::new("DOWNLOADS").size(10.5).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{active_count} active"))
                            .size(12.0)
                            .color(theme::TEXT),
                    );
                });
            });
            ui.add_space(8.0);
            if snap.transfers.is_empty() {
                ui.label(
                    RichText::new("No active transfers. Pauses while DECKS is playing.")
                        .size(11.5)
                        .color(theme::GREY),
                );
            } else {
                for t in snap.transfers.iter().take(4) {
                    draw_sidebar_transfer_card(ui, t);
                    ui.add_space(4.0);
                }
                ui.label(
                    RichText::new("Pauses while DECKS is playing")
                        .size(11.0)
                        .color(theme::GREY),
                );
            }

            ui.add_space(16.0);
            ui.painter().hline(
                ui.available_rect_before_wrap().x_range(),
                ui.cursor().top(),
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
            ui.add_space(12.0);

            // WANT LIST
            let want_count = gm_state().lock().unwrap().want_items.len();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("WANT LIST \u{00B7} {want_count}"))
                        .size(10.5)
                        .color(theme::GREY),
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Songs you did not have when you needed them. Saved to wantlist.json.",
                )
                .size(11.5)
                .color(theme::GREY),
            );
            ui.add_space(6.0);

            let mut add_clicked = false;
            ui.horizontal(|ui| {
                let mut st = gm_state().lock().unwrap();
                let w = (ui.available_width() - 56.0).max(80.0);
                let te = ui.add(
                    egui::TextEdit::singleline(&mut st.want_input)
                        .hint_text("Artist - Track")
                        .desired_width(w),
                );
                let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if small_btn(ui, "+ Add", true, true) || enter {
                    add_clicked = true;
                }
            });
            if add_clicked {
                let mut st = gm_state().lock().unwrap();
                let q = st.want_input.trim().to_string();
                if !q.is_empty() {
                    add_want_queries(&mut st, &[q]);
                    st.want_input.clear();
                }
            }

            ui.add_space(6.0);
            let want_items = gm_state().lock().unwrap().want_items.clone();
            if want_items.is_empty() {
                super::empty_state::empty_box(ui, "Nothing on the want list");
            } else {
                let mut remove_id: Option<u64> = None;
                egui::ScrollArea::vertical()
                    .id_salt("want-list-scroll")
                    .max_height(190.0)
                    .show(ui, |ui| {
                        for item in &want_items {
                            egui::Frame::new()
                                .fill(theme::BOARD_BAR)
                                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let count_reserve = if item.last_searched_ms.is_some() { 56.0 } else { 0.0 };
                                        let label_w = (ui.available_width() - 62.0 - count_reserve).max(60.0);
                                        let (shown, cut) = super::setup_page::ellipsize(
                                            ui.painter(),
                                            &item.query,
                                            &egui::FontId::proportional(11.5),
                                            label_w,
                                        );
                                        let r = ui.label(
                                            RichText::new(shown).size(11.5).color(theme::TEXT),
                                        );
                                        if cut {
                                            r.on_hover_text(&item.query);
                                        }
                                        if item.last_searched_ms.is_some() {
                                            ui.label(
                                                RichText::new(format!("({})", item.match_count))
                                                    .size(11.0)
                                                    .color(if item.match_count > 0 {
                                                        theme::OK_TEXT
                                                    } else {
                                                        theme::GREY
                                                    }),
                                            );
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if small_btn(ui, "\u{2715}", false, true) {
                                                    remove_id = Some(item.id);
                                                }
                                                if small_btn(ui, "\u{1F50D}", false, true) {
                                                    *want_to_search =
                                                        Some((Some(item.id), item.query.clone()));
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(2.0);
                        }
                    });
                if let Some(id) = remove_id {
                    let mut st = gm_state().lock().unwrap();
                    st.want_items.retain(|w| w.id != id);
                    st.want_tokens.remove(&id);
                    let _ = soulseek::save_wantlist(&st.want_items);
                }
            }

            ui.add_space(14.0);
            ui.painter().hline(
                ui.available_rect_before_wrap().x_range(),
                ui.cursor().top(),
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
            ui.add_space(12.0);

            // DEVICES (removable drives scanner)
            let (devices, scanning) = {
                let st = gm_state().lock().unwrap();
                (st.devices.clone(), st.devices_scanning)
            };
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("DEVICES \u{00B7} {}", devices.len()))
                        .size(10.5)
                        .color(theme::GREY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_btn(ui, "Browse", false, true) {
                        self.page = super::Page::Import;
                    }
                    if small_btn(
                        ui,
                        if scanning { "\u{2026}" } else { "Scan" },
                        false,
                        !scanning,
                    ) {
                        spawn_device_scan(ui.ctx().clone());
                    }
                });
            });
            ui.add_space(4.0);
            if devices.is_empty() {
                ui.label(
                    RichText::new("No removable drives detected.")
                        .size(11.5)
                        .color(theme::GREY),
                );
            } else {
                for (idx, d) in devices.iter().take(3).enumerate() {
                    let line = format!("{} \u{00B7} {} tracks", d.stick.line(), d.tracks.len());
                    if ui
                        .selectable_label(false, RichText::new(line).size(11.5).color(theme::TEXT_2))
                        .clicked()
                    {
                        gm_state().lock().unwrap().selected_device = idx;
                        self.page = super::Page::Import;
                    }
                }
            }

            ui.add_space(14.0);
            let (stream_conn_count, connected_names) = {
                let st = gm_state().lock().unwrap();
                let names: Vec<&'static str> = st
                    .stream_cfg
                    .accounts
                    .iter()
                    .filter(|a| a.connected)
                    .map(|a| a.provider.label())
                    .collect();
                (names.len(), names.join(", "))
            };
            let stream_hdr = if stream_conn_count > 0 {
                format!("STREAMING \u{00B7} {stream_conn_count} connected")
            } else {
                "STREAMING".to_string()
            };
            ui.label(RichText::new(stream_hdr).size(10.5).color(theme::GREY));
            ui.add_space(4.0);
            let stream_desc = if stream_conn_count > 0 {
                format!("Connected: {connected_names}. Search streaming catalogs and add tracks to your Want list.")
            } else {
                "Connect Bandcamp, Beatport, SoundCloud or Tidal, or search public catalogs to add tracks to your Want list.".to_string()
            };
            ui.label(RichText::new(stream_desc).size(11.5).color(theme::GREY));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let btn_label = if stream_conn_count > 0 {
                    "Connected"
                } else {
                    "Connect"
                };
                if small_btn(ui, btn_label, stream_conn_count > 0, true) {
                    gm_state().lock().unwrap().stream_modal_open = true;
                }
                if small_btn(ui, "Search catalog", false, true) {
                    gm_state().lock().unwrap().stream_modal_open = true;
                }
            });
        });
    }

    fn draw_add_list_modal(&self, ctx: &egui::Context) {
        let open = gm_state().lock().unwrap().add_list_open;
        if !open {
            return;
        }
        let mut close = false;
        let mut submit = false;
        egui::Window::new("add-want-list")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .fixed_size([460.0, 0.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(12.0)
                    .inner_margin(16.0),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Add a list of songs")
                        .size(16.0)
                        .color(theme::TEXT),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Paste one song per line (e.g. Artist - Title). Saved to your Want list.")
                        .size(12.0)
                        .color(theme::GREY),
                );
                ui.add_space(10.0);
                {
                    let mut st = gm_state().lock().unwrap();
                    ui.add(
                        egui::TextEdit::multiline(&mut st.add_list_text)
                            .desired_rows(7)
                            .desired_width(ui.available_width()),
                    );
                }
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_btn(ui, "Add to want list", true, true) {
                        submit = true;
                    }
                    if small_btn(ui, "Cancel", false, true) {
                        close = true;
                    }
                });
            });

        if submit {
            let mut st = gm_state().lock().unwrap();
            let lines: Vec<String> = st
                .add_list_text
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let added = add_want_queries(&mut st, &lines);
            st.add_list_text.clear();
            st.add_list_open = false;
            st.status_note = Some((format!("Added {added} song(s) to want list"), false));
        } else if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            gm_state().lock().unwrap().add_list_open = false;
        }
    }

    fn draw_streaming_modal(
        &mut self,
        ctx: &egui::Context,
        want_to_search: &mut Option<(Option<u64>, String)>,
    ) {
        let open = gm_state().lock().unwrap().stream_modal_open;
        if !open {
            return;
        }
        let mut close = false;
        let mut test_provider: Option<Provider> = None;
        let mut disconnect_provider: Option<Provider> = None;
        let mut run_catalog_search = false;
        let mut add_want_track: Option<CatalogTrack> = None;
        let mut search_slsk_track: Option<CatalogTrack> = None;

        egui::Window::new("streaming-connectors")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .fixed_size([760.0, 560.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(12.0)
                    .inner_margin(16.0),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Streaming connectors & catalog search")
                            .size(16.0)
                            .color(theme::TEXT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_btn(ui, "Close", false, true) {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Saved to %LOCALAPPDATA%\\Combine\\streaming.json. Search Bandcamp or MusicBrainz publicly, or connect Beatport / SoundCloud / Tidal with your API token.")
                        .size(11.5)
                        .color(theme::GREY),
                );
                ui.add_space(10.0);

                // Provider account cards (2x2 grid)
                {
                    let mut st = gm_state().lock().unwrap();
                    let testing_now = st.stream_testing;
                    let mut changed = false;
                    for pair in Provider::ALL.chunks(2) {
                        ui.columns(2, |cols| {
                            for (col_idx, &prov) in pair.iter().enumerate() {
                                let ui = &mut cols[col_idx];
                                let acc = st.stream_cfg.get_mut(prov);
                                egui::Frame::new()
                                    .fill(theme::BOARD_BAR)
                                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                                    .corner_radius(8.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(prov.label())
                                                    .size(13.0)
                                                    .color(theme::TEXT),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let (ptxt, pfill, pline, pink) =
                                                        if testing_now == Some(prov) {
                                                            (
                                                                "Testing\u{2026}",
                                                                theme::WARN_FILL,
                                                                theme::WARN_LINE,
                                                                theme::WARN_TEXT,
                                                            )
                                                        } else if acc.connected {
                                                            (
                                                                "Connected",
                                                                theme::OK_FILL,
                                                                theme::OK_LINE,
                                                                theme::OK_TEXT,
                                                            )
                                                        } else if acc.last_error.is_some() {
                                                            (
                                                                "Error",
                                                                theme::DANGER_FILL,
                                                                theme::DANGER_LINE,
                                                                theme::DANGER,
                                                            )
                                                        } else {
                                                            (
                                                                "Offline",
                                                                theme::BOARD_RAISE,
                                                                theme::LINE2,
                                                                theme::GREY,
                                                            )
                                                        };
                                                    egui::Frame::new()
                                                        .fill(pfill)
                                                        .stroke(egui::Stroke::new(1.0, pline))
                                                        .corner_radius(10.0)
                                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                RichText::new(ptxt)
                                                                    .size(10.5)
                                                                    .color(pink),
                                                            );
                                                        });
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("User").size(11.0).color(theme::GREY),
                                            );
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(
                                                        &mut acc.account_name,
                                                    )
                                                    .hint_text("handle / email")
                                                    .desired_width(110.0),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            ui.label(
                                                RichText::new(if prov == Provider::Bandcamp {
                                                    "Key"
                                                } else {
                                                    "Token"
                                                })
                                                .size(11.0)
                                                .color(theme::GREY),
                                            );
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(
                                                        &mut acc.token_or_key,
                                                    )
                                                    .password(prov != Provider::Bandcamp)
                                                    .hint_text(prov.credential_hint())
                                                    .desired_width(ui.available_width()),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            let busy = testing_now.is_some();
                                            if small_btn(
                                                ui,
                                                if testing_now == Some(prov) {
                                                    "Testing\u{2026}"
                                                } else {
                                                    "Test & Connect"
                                                },
                                                !acc.connected,
                                                !busy,
                                            ) {
                                                test_provider = Some(prov);
                                            }
                                            if acc.connected
                                                && small_btn(ui, "Disconnect", false, !busy)
                                            {
                                                disconnect_provider = Some(prov);
                                            }
                                        });
                                        if let Some(ref err) = acc.last_error {
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(err).size(10.5).color(theme::DANGER),
                                            );
                                        }
                                    });
                            }
                        });
                        ui.add_space(6.0);
                    }
                    if changed {
                        let _ = streaming::save_config(&st.stream_cfg);
                    }
                }

                ui.add_space(6.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    egui::Stroke::new(1.0, theme::BOARD_LINE),
                );
                ui.add_space(8.0);

                // Catalog search controls
                {
                    let mut st = gm_state().lock().unwrap();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Catalog search")
                                .size(13.0)
                                .color(theme::TEXT),
                        );
                        ui.add_space(8.0);
                        for src in SearchSource::ALL {
                            let on = st.stream_source == src;
                            if small_btn(ui, src.label(), on, true) {
                                st.stream_source = src;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let searching = st.stream_searching;
                        let te = ui.add(
                            egui::TextEdit::singleline(&mut st.stream_query)
                                .hint_text("Search artist, track, remix or release\u{2026}")
                                .desired_width((ui.available_width() - 130.0).max(160.0)),
                        );
                        let enter =
                            te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if small_btn(
                            ui,
                            if searching {
                                "Searching\u{2026}"
                            } else {
                                "Search catalog"
                            },
                            true,
                            !searching,
                        ) || (enter && !searching)
                        {
                            run_catalog_search = true;
                        }
                    });
                    if let Some((ref msg, is_err)) = st.stream_note {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(msg)
                                .size(11.5)
                                .color(if is_err { theme::DANGER } else { theme::OK_TEXT }),
                        );
                    }
                }

                ui.add_space(6.0);
                let results = gm_state().lock().unwrap().stream_results.clone();
                if results.is_empty() {
                    super::empty_state::empty_box(
                        ui,
                        "Search Bandcamp, MusicBrainz, Beatport, SoundCloud or Tidal to add tracks to your Want list",
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("streaming-catalog-results")
                        .max_height(185.0)
                        .show(ui, |ui| {
                            for (idx, tr) in results.iter().enumerate() {
                                egui::Frame::new()
                                    .fill(theme::BOARD_BAR)
                                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                                    .corner_radius(6.0)
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            let title_str = tr.want_query();
                                            let meta_parts: Vec<String> = [
                                                Some(tr.source_label.clone()),
                                                (!tr.release.is_empty())
                                                    .then(|| tr.release.clone()),
                                                tr.duration_secs.map(|_| tr.duration_text()),
                                                tr.bpm.map(|b| format!("{b:.0} BPM")),
                                                tr.key.clone(),
                                            ]
                                            .into_iter()
                                            .flatten()
                                            .collect();
                                            let text_w = (ui.available_width() - 220.0).max(120.0);
                                            ui.vertical(|ui| {
                                                ui.set_width(text_w);
                                                let (shown, cut) = super::setup_page::ellipsize(
                                                    ui.painter(),
                                                    &title_str,
                                                    &egui::FontId::proportional(12.5),
                                                    text_w - 8.0,
                                                );
                                                let lbl = ui.label(
                                                    RichText::new(shown)
                                                        .size(12.5)
                                                        .color(theme::TEXT),
                                                );
                                                if cut {
                                                    lbl.on_hover_text(&title_str);
                                                }
                                                ui.label(
                                                    RichText::new(meta_parts.join(" \u{00B7} "))
                                                        .size(11.0)
                                                        .color(theme::GREY),
                                                );
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.push_id(("st-res", idx), |ui| {
                                                        if small_btn(
                                                            ui,
                                                            "Find on Soulseek",
                                                            false,
                                                            true,
                                                        ) {
                                                            search_slsk_track = Some(tr.clone());
                                                        }
                                                        if small_btn(ui, "+ Want list", true, true)
                                                        {
                                                            add_want_track = Some(tr.clone());
                                                        }
                                                    });
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        });
                }
            });

        if let Some(prov) = test_provider {
            let acc = {
                let mut st = gm_state().lock().unwrap();
                st.stream_testing = Some(prov);
                st.stream_note = None;
                let acc = st.stream_cfg.get(prov).clone();
                let (tx, rx) = mpsc::channel();
                st.stream_test_rx = Some(rx);
                (acc, tx)
            };
            let (account, tx) = acc;
            let ctx_clone = ctx.clone();
            std::thread::Builder::new()
                .name("crate-stream-test".into())
                .spawn(move || {
                    let res = streaming::test_connection(&account);
                    let _ = tx.send((prov, res));
                    ctx_clone.request_repaint();
                })
                .ok();
        }

        if let Some(prov) = disconnect_provider {
            let mut st = gm_state().lock().unwrap();
            let acc = st.stream_cfg.get_mut(prov);
            acc.connected = false;
            acc.last_error = None;
            st.stream_note = Some((format!("Disconnected {}", prov.label()), false));
            let _ = streaming::save_config(&st.stream_cfg);
        }

        if run_catalog_search {
            let (src, acc, q, tx) = {
                let mut st = gm_state().lock().unwrap();
                st.stream_searching = true;
                st.stream_note = None;
                let src = st.stream_source;
                let acc = src.provider().map(|p| st.stream_cfg.get(p).clone());
                let q = st.stream_query.clone();
                let (tx, rx) = mpsc::channel();
                st.stream_search_rx = Some(rx);
                (src, acc, q, tx)
            };
            let ctx_clone = ctx.clone();
            std::thread::Builder::new()
                .name("crate-stream-search".into())
                .spawn(move || {
                    let res = streaming::search_catalog(src, acc.as_ref(), &q);
                    let _ = tx.send(res);
                    ctx_clone.request_repaint();
                })
                .ok();
        }

        if let Some(tr) = add_want_track {
            let q = tr.want_query();
            let mut st = gm_state().lock().unwrap();
            let added = add_want_queries(&mut st, &[q.clone()]);
            st.stream_note = Some((
                if added > 0 {
                    format!("Added \"{q}\" to Want list")
                } else {
                    format!("\"{q}\" is already on your Want list")
                },
                false,
            ));
        }

        if let Some(tr) = search_slsk_track {
            *want_to_search = Some((None, tr.want_query()));
            gm_state().lock().unwrap().stream_modal_open = false;
        } else if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            gm_state().lock().unwrap().stream_modal_open = false;
        }
    }

    /// Original fixture-only board layout for `CRATE_SHOT_FIXTURE=1` screenshot baseline verification.
    fn get_music_fixture_ui(&mut self, ui: &mut egui::Ui, arrivals: &[crate::inbox::Arrival]) {
        let full = ui.available_rect_before_wrap();
        let hide_side = HIDE_RIGHT_PANEL.load(std::sync::atomic::Ordering::Relaxed);
        let side_w = if hide_side { 0.0 } else { 340.0 };
        let main = egui::Rect::from_min_max(full.min, egui::pos2(full.right() - side_w, full.bottom()));
        let side = egui::Rect::from_min_max(egui::pos2(full.right() - side_w, full.top()), full.max);
        if !hide_side {
            ui.painter().rect_filled(side, 0.0, theme::BOARD_PANEL);
            ui.painter().vline(
                side.left() + 0.5,
                side.y_range(),
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
        }
        let toggle_rect = egui::Rect::from_min_size(egui::pos2(main.right() - 32.0, main.top() + 8.0), egui::vec2(24.0, 22.0));
        if header_btn(ui, toggle_rect, if hide_side { "\u{00AB}" } else { "\u{00BB}" }, false) {
            HIDE_RIGHT_PANEL.store(!hide_side, std::sync::atomic::Ordering::Relaxed);
        }
        super::shot_hover_tip(ui.ctx(), toggle_rect, "collapse", &["GET-037"], "Collapse panel (Ctrl+B)");

        ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| {
            let (head, _) =
                ui.allocate_exact_size(egui::vec2(main.width(), 64.0), egui::Sense::hover());
            ui.painter().rect_filled(head, 0.0, theme::BOARD_BAR);
            ui.painter().hline(
                head.x_range(),
                head.bottom() - 0.5,
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
            let tg = ui.painter().layout_no_wrap(
                "Get music".to_string(),
                egui::FontId::proportional(22.0),
                theme::TEXT,
            );
            let tw = tg.size().x;
            ui.painter().galley(
                egui::pos2(head.left() + 24.0, head.center().y - tg.size().y / 2.0),
                tg,
                theme::TEXT,
            );
            ui.painter().text(
                egui::pos2(head.left() + 24.0 + tw + 14.0, head.center().y),
                egui::Align2::LEFT_CENTER,
                "Everything lands in Inbox: new arrivals, analysed, for you to accept",
                egui::FontId::proportional(12.0),
                theme::GREY,
            );
            let all = egui::Rect::from_min_size(
                egui::pos2(head.right() - 24.0 - 137.0, head.top() + 16.0),
                egui::vec2(137.0, 32.0),
            );
            let list = egui::Rect::from_min_size(
                egui::pos2(all.left() - 8.0 - 151.0, head.top() + 16.0),
                egui::vec2(151.0, 32.0),
            );
            super::gigs_page::btn(ui, list, "Add a list of songs\u{2026}", false, false);
            super::gigs_page::btn(ui, all, "Search all missing", false, false);

            ui.add_space(head.bottom() + 13.0 - ui.cursor().top());
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                ui.add_space(24.0);
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(7.0)
                    .inner_margin(2.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let counts = (5, 5);
                        for (i, t) in [
                            format!("Search results \u{00B7} {}", counts.0),
                            format!("Downloads \u{00B7} {}", counts.1),
                        ]
                        .iter()
                        .enumerate()
                        {
                            let on = self.gm_tab == i as u8;
                            let b = egui::Button::new(
                                RichText::new(t.as_str())
                                    .size(12.5)
                                    .color(if on { theme::TEXT } else { theme::GREY }),
                            )
                            .fill(if on {
                                theme::BOARD_RAISE
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .corner_radius(5.0)
                            .min_size(egui::vec2(0.0, 26.0));
                            if ui.add(b).clicked() {
                                self.gm_tab = i as u8;
                            }
                        }
                    });
                ui.add_space(12.0);
                let note = if self.gm_tab == 0 {
                    "Right-click a result for options (click a row on this board)"
                } else {
                    "Right-click a download for options (click a row on this board). Options depend on its state."
                };
                ui.label(RichText::new(note).size(11.5).color(theme::GREY));
            });
            ui.add_space((head.bottom() + 59.0 - ui.cursor().top()).max(0.0));
            ui.painter().hline(
                main.x_range(),
                ui.cursor().top(),
                egui::Stroke::new(1.0, theme::BOARD_LINE),
            );
            ui.add_space(1.0);
            if self.gm_tab == 0 && self.gm_query.is_empty() && std::env::var_os("CRATE_SHOT_EMPTY").is_none() {
                self.gm_query = "Sample track 12".to_string();
            }
            ui.add_space(15.0);
            if self.gm_tab == 0 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(24.0);
                    let bw = main.width() - 24.0 - 24.0 - 12.0 - 129.0 - 12.0 - 57.0 - (12.0 + 139.0);
                    let (bx, _) =
                        ui.allocate_exact_size(egui::vec2(bw, 36.0), egui::Sense::hover());
                    ui.painter().rect(
                        bx,
                        6.0,
                        theme::BOARD_PANEL,
                        egui::Stroke::new(1.0, theme::LINE2),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        egui::pos2(bx.left() + 12.0, bx.center().y),
                        egui::Align2::LEFT_CENTER,
                        "\u{2315}",
                        egui::FontId::proportional(14.0),
                        theme::GREY,
                    );
                    ui.put(
                        egui::Rect::from_min_max(
                            egui::pos2(bx.left() + 32.0, bx.top() + 4.0),
                            egui::pos2(bx.right() - 8.0, bx.bottom() - 4.0),
                        ),
                        egui::TextEdit::singleline(&mut self.gm_query)
                            .frame(egui::Frame::NONE)
                            .desired_width(bw - 40.0)
                            .align(egui::Align2::LEFT_CENTER),
                    );
                    let at = |x: f32, w: f32, h: f32| {
                        egui::Rect::from_min_size(
                            egui::pos2(x, bx.center().y - h / 2.0),
                            egui::vec2(w, h),
                        )
                    };
                    let sb = at(bx.right() + 12.0, 129.0, 32.0);
                    super::gigs_page::btn(ui, sb, "Search Soulseek", true, false);
                    let fb = at(sb.right() + 12.0, 57.0, 32.0);
                    super::gigs_page::btn(ui, fb, "Filter", false, false);
                    let pill = at(fb.right() + 12.0, 139.0, 22.0);
                    ui.painter().rect(
                        pill,
                        11.0,
                        theme::OK_FILL,
                        egui::Stroke::new(1.0, theme::OK_LINE),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        pill.center(),
                        egui::Align2::CENTER_CENTER,
                        "Soulseek: connected",
                        egui::FontId::proportional(11.0),
                        theme::OK_TEXT,
                    );
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.set_width(main.width() - 48.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        header(ui, &SEARCH_COLS);
                        let ctx = ui.ctx().clone();
                        let (sel, open) = super::get_music_fixture::state(&ctx, "gm-res");
                        let (rects, clicked) =
                            super::get_music_fixture::results(ui, &SEARCH_COLS, sel);
                        let (sel, mut open) =
                            super::get_music_fixture::step((sel, open), clicked, false);
                        if open {
                            let at =
                                egui::pos2(rects[sel].left() + 396.0, rects[sel].top() + 20.0);
                            let item = super::get_music_fixture::menu(
                                &ctx,
                                "gm-res-menu",
                                at,
                                "",
                                &super::get_music_fixture::RESULT_MENU,
                            );
                            open = super::get_music_fixture::step((sel, open), None, item).1;
                        }
                        super::get_music_fixture::set_state(&ctx, "gm-res", (sel, open));
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        RichText::new("Files land in Inbox, where you accept them. Pauses while DECKS is playing.")
                            .size(11.5)
                            .color(theme::GREY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(24.0);
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(110.0, 26.0), egui::Sense::hover());
                        super::gigs_page::btn(ui, r, "Clear finished", false, false);
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(80.0, 26.0), egui::Sense::hover());
                        super::gigs_page::btn(ui, r, "Pause all", false, false);
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.set_width(main.width() - 48.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        header(ui, &DOWNLOAD_COLS);
                        let _ = arrivals;
                        let blue = egui::Color32::from_rgb(0x4A, 0x9E, 0xFF);
                        let green = egui::Color32::from_rgb(0x5C, 0xC9, 0x8A);
                        let red = egui::Color32::from_rgb(0xE0, 0x5C, 0x5C);
                        let rows: [(&str, &str, &str, f32, &str, &str, egui::Color32); 5] = [
                            ("Artist 12 - Sample track 11.flac", "user_one", "38.2 MB", 0.64, "4.1 MB/s", "Downloading", blue),
                            ("Artist 12 - Sample track 12 (Extended).flac", "user_one", "41.2 MB", 0.0, "-", "Queued (place 3)", theme::GREY),
                            ("Artist 12 - Sample track 09.mp3", "user_two", "16.8 MB", 1.0, "-", "Done, in Inbox", green),
                            ("Artist 12 - Sample track 04 (Remix).mp3", "user_three", "9.4 MB", 0.31, "0.9 MB/s", "Downloading", blue),
                            ("Artist 12 - Sample track 07.flac", "user_four", "36.0 MB", 0.12, "-", "Failed: user went offline", red),
                        ];
                        let dim = 0.5_f32;
                        let ctx = ui.ctx().clone();
                        let (sel, open) = super::get_music_fixture::state(&ctx, "gm-dl");
                        let (mut sel_now, mut open_now) = (sel, open);
                        let mut rects: Vec<egui::Rect> = Vec::new();
                        for (n, (name, from, size, frac, speed, status, col)) in
                            rows.into_iter().enumerate()
                        {
                            let (r, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 37.0),
                                egui::Sense::click(),
                            );
                            if resp.clicked() {
                                (sel_now, open_now) = super::get_music_fixture::step(
                                    (sel_now, open_now),
                                    Some(n),
                                    false,
                                );
                            }
                            if n == sel {
                                ui.painter()
                                    .rect_filled(r, 0.0, theme::SEL.gamma_multiply(dim));
                            }
                            rects.push(r);
                            ui.painter().hline(
                                r.x_range(),
                                r.bottom(),
                                egui::Stroke::new(1.0, theme::BOARD_LINE),
                            );
                            let fixed: f32 = DOWNLOAD_COLS.iter().skip(1).map(|c| c.1).sum();
                            let mid = r.center().y;
                            let mut x = r.left();
                            for (i, (_, w)) in DOWNLOAD_COLS.iter().enumerate() {
                                let w = if i == 0 {
                                    (r.width() - fixed).max(60.0)
                                } else {
                                    *w
                                };
                                let (text, tc) = match i {
                                    0 => (name.to_string(), theme::TEXT),
                                    1 => (from.to_string(), theme::TEXT_2),
                                    2 => (size.to_string(), theme::TEXT_2),
                                    3 => (format!("{}%", (frac * 100.0).round() as i32), theme::TEXT_2),
                                    4 => (speed.to_string(), theme::GREY),
                                    _ => (status.to_string(), col),
                                };
                                let tc = tc.gamma_multiply(dim);
                                let tx = if i == 3 {
                                    x + 4.0 + (w - 70.0) + 8.0
                                } else {
                                    x + 4.0
                                };
                                if i == 5 {
                                    let (fill, line, ink) = if col == blue {
                                        (theme::ACCENT_FILL, theme::ACCENT_LINE, theme::ACCENT_TEXT)
                                    } else if col == green {
                                        (theme::OK_FILL, theme::OK_LINE, theme::OK_TEXT)
                                    } else if col == red {
                                        (
                                            theme::DANGER_FILL,
                                            theme::DANGER_LINE,
                                            egui::Color32::from_rgb(0xF2, 0x8B, 0x82),
                                        )
                                    } else {
                                        (theme::BOARD_RAISE, theme::LINE2, theme::TEXT_2)
                                    };
                                    let g = ui.painter().layout_no_wrap(
                                        text,
                                        egui::FontId::proportional(11.5),
                                        ink.gamma_multiply(dim),
                                    );
                                    let pill = egui::Rect::from_min_size(
                                        egui::pos2(x + 4.0, mid - 10.0),
                                        egui::vec2((g.size().x + 16.0).min(w - 8.0), 20.0),
                                    );
                                    ui.painter().rect(
                                        pill,
                                        10.0,
                                        fill.gamma_multiply(dim),
                                        egui::Stroke::new(1.0, line.gamma_multiply(dim)),
                                        egui::StrokeKind::Inside,
                                    );
                                    ui.painter()
                                        .with_clip_rect(pill)
                                        .galley(pill.center() - g.size() / 2.0, g, ink);
                                } else {
                                    let clip = egui::Rect::from_min_size(
                                        egui::pos2(x, r.top()),
                                        egui::vec2(w - 6.0, 37.0),
                                    );
                                    let font = egui::FontId::proportional(12.5);
                                    let (shown, cut) = if i == 0 {
                                        super::setup_page::ellipsize(
                                            ui.painter(),
                                            &text,
                                            &font,
                                            w - 14.0,
                                        )
                                    } else {
                                        (text.to_string(), false)
                                    };
                                    ui.painter().with_clip_rect(clip).text(
                                        egui::pos2(tx, mid),
                                        egui::Align2::LEFT_CENTER,
                                        shown,
                                        font,
                                        tc,
                                    );
                                    if cut {
                                        ui.interact(
                                            clip,
                                            egui::Id::unique(("dl-name", n, i)),
                                            egui::Sense::hover(),
                                        )
                                        .on_hover_text(text.to_string());
                                    }
                                }
                                if i == 3 {
                                    let bar = egui::Rect::from_min_size(
                                        egui::pos2(x + 4.0, mid - 3.0),
                                        egui::vec2(w - 70.0, 6.0),
                                    );
                                    ui.painter().rect_filled(bar, 3.0, theme::BOARD_LINE);
                                    if frac > 0.0 {
                                        let bc = if col == theme::GREY { theme::GREY } else { col };
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_size(
                                                bar.min,
                                                egui::vec2(bar.width() * frac, 6.0),
                                            ),
                                            3.0,
                                            bc.gamma_multiply(dim),
                                        );
                                    }
                                }
                                x += w;
                            }
                        }
                        if open_now {
                            let state = [0u8, 1, 2, 0, 3][sel_now.min(4)];
                            let at = egui::pos2(
                                rects[sel_now].left() + 396.0,
                                rects[sel_now].top() + 20.0,
                            );
                            let item = super::get_music_fixture::menu(
                                &ctx,
                                "gm-dl-menu",
                                at,
                                "",
                                &super::get_music_fixture::download_menu(state),
                            );
                            open_now =
                                super::get_music_fixture::step((sel_now, open_now), None, item).1;
                        }
                        super::get_music_fixture::set_state(&ctx, "gm-dl", (sel_now, open_now));
                    });
                });
            }
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(side.shrink(16.0)), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("DOWNLOADS").size(10.5).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    super::gigs_page::btn(ui, r, "\u{203A}", false, false);
                    ui.label(RichText::new("2 active").size(12.0).color(theme::TEXT));
                });
            });
            ui.add_space(12.0);
            super::get_music_fixture::side_cards(ui);
            ui.add_space(2.0);
            ui.label(
                RichText::new("Pauses while DECKS is playing")
                    .size(11.5)
                    .color(theme::GREY),
            );
            ui.add_space(18.0);
            ui.label(
                RichText::new("WANT LIST \u{00B7} 7")
                    .size(10.5)
                    .color(theme::GREY.gamma_multiply(0.6)),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Songs you did not have when you needed them: guest requests, tracks from a set check, and ones you noted at a gig. Crate keeps looking for them.",
                )
                .size(11.5)
                .color(theme::GREY),
            );
            ui.add_space(14.0);
            let (stream_conn_count, connected_names) = {
                let st = gm_state().lock().unwrap();
                let names: Vec<&'static str> = st
                    .stream_cfg
                    .accounts
                    .iter()
                    .filter(|a| a.connected)
                    .map(|a| a.provider.label())
                    .collect();
                (names.len(), names.join(", "))
            };
            let stream_hdr = if stream_conn_count > 0 {
                format!("STREAMING \u{00B7} {stream_conn_count} connected")
            } else {
                "STREAMING".to_string()
            };
            ui.label(RichText::new(stream_hdr).size(10.5).color(theme::GREY));
            ui.add_space(4.0);
            let stream_desc = if stream_conn_count > 0 {
                format!("Connected: {connected_names}. Search streaming catalogs and add tracks to your Want list.")
            } else {
                "Connect Bandcamp, Beatport, SoundCloud or Tidal, or search public catalogs to add tracks to your Want list.".to_string()
            };
            ui.label(RichText::new(stream_desc).size(11.5).color(theme::GREY));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let btn_label = if stream_conn_count > 0 {
                    "Connected"
                } else {
                    "Connect"
                };
                if small_btn(ui, btn_label, stream_conn_count > 0, true) {
                    gm_state().lock().unwrap().stream_modal_open = true;
                }
                if small_btn(ui, "Search catalog", false, true) {
                    gm_state().lock().unwrap().stream_modal_open = true;
                }
            });
        });
        ui.allocate_rect(full, egui::Sense::hover());
    }
}

fn draw_search_row(
    ui: &mut egui::Ui,
    row: &SearchResult,
    selected: bool,
    transfers: &[TransferItem],
    done_names: &HashSet<String>,
) -> Option<SearchResult> {
    let mut download_clicked = None;
    let fixed: f32 = LIVE_SEARCH_COLS.iter().filter(|c| c.1 > 0.0).map(|c| c.1).sum();
    let (r, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 44.0),
        egui::Sense::click(),
    );
    if selected {
        ui.painter().rect_filled(r, 0.0, theme::SEL);
    }
    ui.painter().hline(
        r.x_range(),
        r.bottom(),
        egui::Stroke::new(1.0, theme::BOARD_LINE),
    );
    if resp.clicked() {
        let mut st = gm_state().lock().unwrap();
        st.selected_result = Some(row.id);
        st.result_menu = None;
    }
    if resp.secondary_clicked() {
        let pos = resp.interact_pointer_pos().unwrap_or(r.center());
        let mut st = gm_state().lock().unwrap();
        st.selected_result = Some(row.id);
        st.result_menu = Some((pos, row.id));
    }

    let mid = r.center().y;
    let mut x = r.left();
    let qual = row.quality_text();
    let size = row.size_text();
    let len = row.length_text();
    let speed = row.speed_text();

    let existing_tx = transfers
        .iter()
        .find(|t| t.username == row.username && t.remote_path == row.filename);
    let already_in_inbox = done_names.contains(&row.display_name.to_ascii_lowercase());

    let folder = result_folder(row);

    let qual_label = if qual.is_empty() {
        row.format.clone()
    } else {
        format!("{} \u{00B7} {}", row.format, qual)
    };
    let avail_speed = if row.slot_free {
        format!("Free \u{00B7} {}", speed)
    } else if row.queue_len > 0 {
        format!("Q:{} \u{00B7} {}", row.queue_len, speed)
    } else {
        format!("Q \u{00B7} {}", speed)
    };

    for (i, (_, cw)) in LIVE_SEARCH_COLS.iter().enumerate() {
        let w = if *cw == 0.0 {
            (r.width() - fixed).max(120.0)
        } else {
            *cw
        };
        if i == 0 {
            let clip = egui::Rect::from_min_size(
                egui::pos2(x, r.top()),
                egui::vec2((w - 8.0).max(40.0), r.height()),
            );
            let title_font = egui::FontId::proportional(12.5);
            let sub_font = egui::FontId::proportional(10.5);
            let (title_shown, title_cut) =
                super::setup_page::ellipsize(ui.painter(), &row.display_name, &title_font, clip.width() - 8.0);
            let sub_raw = if folder.is_empty() {
                row.username.clone()
            } else {
                format!("{} \u{00B7} {}", row.username, folder)
            };
            let (sub_shown, sub_cut) =
                super::setup_page::ellipsize(ui.painter(), &sub_raw, &sub_font, clip.width() - 8.0);
            let painter = ui.painter().with_clip_rect(clip);
            painter.text(
                egui::pos2(x + 4.0, mid - 8.0),
                egui::Align2::LEFT_CENTER,
                title_shown,
                title_font,
                theme::TEXT,
            );
            painter.text(
                egui::pos2(x + 4.0, mid + 9.0),
                egui::Align2::LEFT_CENTER,
                sub_shown,
                sub_font,
                theme::GREY,
            );
            if title_cut || sub_cut {
                ui.interact(clip, egui::Id::unique(("sr-tip", row.id, 0)), egui::Sense::hover())
                    .on_hover_text(format!("{}\n{}", row.display_name, row.filename));
            }
            x += w;
            continue;
        }
        if i == 5 {
            let btn_rect = egui::Rect::from_min_size(
                egui::pos2(x + 4.0, mid - 12.0),
                egui::vec2((w - 8.0).max(40.0), 24.0),
            );
            let (btn_txt, primary, enabled) = match existing_tx.map(|t| &t.status) {
                Some(TransferStatus::Done(_)) => ("In Inbox", false, false),
                Some(TransferStatus::Downloading) => ("Downloading", false, false),
                Some(TransferStatus::Queued(_)) => ("Queued", false, false),
                Some(TransferStatus::Requested) => ("Connecting", false, false),
                Some(TransferStatus::Paused) => ("Paused", false, true),
                Some(TransferStatus::Failed(_)) => ("Retry", true, true),
                None if already_in_inbox => ("In Inbox", false, true),
                None => ("Download", true, true),
            };
            ui.push_id(("sr-dl", row.id), |ui| {
                let b = egui::Button::new(RichText::new(btn_txt).size(11.5).color(if !enabled {
                    theme::OK_TEXT
                } else if primary {
                    theme::ACCENT_TEXT
                } else {
                    theme::TEXT
                }))
                .fill(if !enabled {
                    theme::OK_FILL
                } else if primary {
                    theme::ACCENT_FILL
                } else {
                    theme::BOARD_RAISE
                })
                .stroke(egui::Stroke::new(
                    1.0,
                    if !enabled {
                        theme::OK_LINE
                    } else if primary {
                        theme::ACCENT_LINE
                    } else {
                        theme::LINE2
                    },
                ))
                .corner_radius(6.0)
                .min_size(btn_rect.size());
                let clicked = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
                        ui.add_enabled(enabled, b).clicked()
                    })
                    .inner;
                if clicked {
                    if let Some(t) = existing_tx {
                        if matches!(
                            t.status,
                            TransferStatus::Paused | TransferStatus::Failed(_)
                        ) {
                            soulseek::client().resume_transfer(t.id);
                        } else {
                            download_clicked = Some(row.clone());
                        }
                    } else {
                        download_clicked = Some(row.clone());
                    }
                }
            });
        } else {
            let (text, col) = match i {
                1 => (
                    qual_label.as_str(),
                    if row.is_lossless() {
                        theme::OK
                    } else if row.is_checked() {
                        theme::TEXT_2
                    } else {
                        theme::WARN
                    },
                ),
                2 => (len.as_str(), theme::TEXT_2),
                3 => (size.as_str(), theme::TEXT_2),
                _ => (
                    avail_speed.as_str(),
                    if row.slot_free { theme::OK } else { theme::WARN },
                ),
            };
            let font = egui::FontId::proportional(12.5);
            let (shown, cut) =
                super::setup_page::ellipsize(ui.painter(), text, &font, w - 14.0);
            let clip =
                egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(w - 6.0, 37.0));
            ui.painter().with_clip_rect(clip).text(
                egui::pos2(x + 4.0, mid),
                egui::Align2::LEFT_CENTER,
                shown,
                font,
                col,
            );
            if cut || i == 0 {
                let tip = if i == 0 { &row.filename } else { text };
                ui.interact(clip, egui::Id::unique(("sr-tip", row.id, i)), egui::Sense::hover())
                    .on_hover_text(tip);
            }
        }
        x += w;
    }
    download_clicked
}

fn draw_transfer_row(ui: &mut egui::Ui, t: &TransferItem, inbox_dir: &Path) {
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 38.0),
        egui::Sense::hover(),
    );
    ui.painter().hline(
        r.x_range(),
        r.bottom(),
        egui::Stroke::new(1.0, theme::BOARD_LINE),
    );
    let fixed: f32 = DOWNLOAD_COLS.iter().skip(1).map(|c| c.1).sum();
    let mid = r.center().y;
    let mut x = r.left();

    let frac = t.progress_frac();
    let size_txt = if t.total_bytes > 0 {
        crate::inbox::size_text(t.total_bytes)
    } else {
        crate::inbox::size_text(t.downloaded_bytes)
    };
    let pct_txt = format!("{}%", (frac * 100.0).round() as i32);
    let speed_txt = t.speed_text();
    let status_txt = t.status_label();

    let (fill, line, ink, bar_col) = match &t.status {
        TransferStatus::Downloading | TransferStatus::Requested => (
            theme::ACCENT_FILL,
            theme::ACCENT_LINE,
            theme::ACCENT_TEXT,
            theme::ACCENT,
        ),
        TransferStatus::Queued(_) | TransferStatus::Paused => {
            (theme::BOARD_RAISE, theme::LINE2, theme::TEXT_2, theme::GREY)
        }
        TransferStatus::Done(_) => (theme::OK_FILL, theme::OK_LINE, theme::OK_TEXT, theme::OK),
        TransferStatus::Failed(_) => (
            theme::DANGER_FILL,
            theme::DANGER_LINE,
            theme::DANGER,
            theme::DANGER,
        ),
    };

    for (i, (_, cw)) in DOWNLOAD_COLS.iter().enumerate() {
        let w = if i == 0 {
            (r.width() - fixed).max(60.0)
        } else {
            *cw
        };
        if i == 5 {
            // Status pill + compact inline action button
            let pill_w = (w - 86.0).max(70.0);
            let pill = egui::Rect::from_min_size(
                egui::pos2(x + 4.0, mid - 10.0),
                egui::vec2(pill_w, 20.0),
            );
            ui.painter().rect(
                pill,
                10.0,
                fill,
                egui::Stroke::new(1.0, line),
                egui::StrokeKind::Inside,
            );
            let font = egui::FontId::proportional(11.0);
            let (shown, cut) =
                super::setup_page::ellipsize(ui.painter(), &status_txt, &font, pill_w - 14.0);
            ui.painter()
                .with_clip_rect(pill)
                .text(pill.center(), egui::Align2::CENTER_CENTER, shown, font, ink);
            if cut || matches!(t.status, TransferStatus::Failed(_)) {
                ui.interact(pill, egui::Id::unique(("tx-st", t.id)), egui::Sense::hover())
                    .on_hover_text(&status_txt);
            }

            let act_rect = egui::Rect::from_min_size(
                egui::pos2(pill.right() + 4.0, mid - 11.0),
                egui::vec2(28.0, 22.0),
            );
            let cancel_rect = egui::Rect::from_min_size(
                egui::pos2(act_rect.right() + 4.0, mid - 11.0),
                egui::vec2(24.0, 22.0),
            );
            ui.push_id(("tx-act", t.id), |ui| match &t.status {
                TransferStatus::Downloading
                | TransferStatus::Requested
                | TransferStatus::Queued(_) => {
                    if header_btn(ui, act_rect, "\u{23F8}", false) {
                        soulseek::client().pause_transfer(t.id);
                    }
                    if header_btn(ui, cancel_rect, "\u{2715}", false) {
                        soulseek::client().cancel_transfer(t.id);
                    }
                }
                TransferStatus::Paused | TransferStatus::Failed(_) => {
                    if header_btn(ui, act_rect, "\u{25B6}", true) {
                        soulseek::client().resume_transfer(t.id);
                    }
                    if header_btn(ui, cancel_rect, "\u{2715}", false) {
                        soulseek::client().remove_transfer(t.id);
                    }
                }
                TransferStatus::Done(_) => {
                    if header_btn(ui, act_rect, "Inbox", false) {
                        #[cfg(windows)]
                        {
                            let _ = std::process::Command::new("explorer")
                                .arg(inbox_dir)
                                .spawn();
                        }
                        #[cfg(not(windows))]
                        {
                            let _ = inbox_dir;
                        }
                    }
                    if header_btn(ui, cancel_rect, "\u{2715}", false) {
                        soulseek::client().remove_transfer(t.id);
                    }
                }
            });
        } else {
            let (text, col) = match i {
                0 => (t.display_name.as_str(), theme::TEXT),
                1 => (t.username.as_str(), theme::TEXT_2),
                2 => (size_txt.as_str(), theme::TEXT_2),
                3 => (pct_txt.as_str(), theme::TEXT_2),
                _ => (speed_txt.as_str(), theme::GREY),
            };
            let tx = if i == 3 {
                x + 4.0 + (w - 70.0) + 8.0
            } else {
                x + 4.0
            };
            let font = egui::FontId::proportional(12.5);
            let (shown, cut) =
                super::setup_page::ellipsize(ui.painter(), text, &font, w - 14.0);
            let clip =
                egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(w - 6.0, 38.0));
            ui.painter().with_clip_rect(clip).text(
                egui::pos2(tx, mid),
                egui::Align2::LEFT_CENTER,
                shown,
                font,
                col,
            );
            if cut {
                ui.interact(clip, egui::Id::unique(("tx-tip", t.id, i)), egui::Sense::hover())
                    .on_hover_text(text);
            }
            if i == 3 {
                let bar = egui::Rect::from_min_size(
                    egui::pos2(x + 4.0, mid - 3.0),
                    egui::vec2(w - 70.0, 6.0),
                );
                ui.painter().rect_filled(bar, 3.0, theme::BOARD_LINE);
                if frac > 0.0 {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, 6.0)),
                        3.0,
                        bar_col,
                    );
                }
            }
        }
        x += w;
    }
}

fn draw_arrival_row(ui: &mut egui::Ui, a: &crate::inbox::Arrival) {
    let green = theme::OK;
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 32.0),
        egui::Sense::hover(),
    );
    ui.painter().hline(
        r.x_range(),
        r.bottom(),
        egui::Stroke::new(1.0, theme::BOARD_LINE),
    );
    let fixed: f32 = DOWNLOAD_COLS.iter().skip(1).map(|c| c.1).sum();
    let mid = r.center().y;
    let mut x = r.left();
    for (i, (_, cw)) in DOWNLOAD_COLS.iter().enumerate() {
        let w = if i == 0 {
            (r.width() - fixed).max(60.0)
        } else {
            *cw
        };
        let (text, col) = match i {
            0 => (a.name.clone(), theme::TEXT),
            1 | 4 => ("-".to_string(), theme::GREY),
            2 => (crate::inbox::size_text(a.size), theme::TEXT_2),
            3 => ("100%".to_string(), theme::TEXT_2),
            _ => ("Done, in Inbox".to_string(), green),
        };
        let mut job =
            egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(12.5), col);
        job.wrap.max_width = w - 12.0;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('\u{2026}');
        let g = ui.painter().layout_job(job);
        let tx = if i == 3 {
            x + 4.0 + (w - 70.0) + 8.0
        } else {
            x + 4.0
        };
        ui.painter()
            .galley(egui::pos2(tx, mid - g.size().y / 2.0), g, col);
        if i == 3 {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(egui::pos2(x + 4.0, mid - 3.0), egui::vec2(w - 70.0, 6.0)),
                3.0,
                green,
            );
        }
        x += w;
    }
}

fn draw_sidebar_transfer_card(ui: &mut egui::Ui, t: &TransferItem) {
    let frac = t.progress_frac();
    let right = match &t.status {
        TransferStatus::Downloading => format!("{}%", (frac * 100.0).round() as i32),
        TransferStatus::Queued(0) => "queued".to_string(),
        TransferStatus::Queued(p) => format!("queued (place {p})"),
        TransferStatus::Requested => "connecting\u{2026}".to_string(),
        TransferStatus::Paused => "paused".to_string(),
        TransferStatus::Done(_) => "in Inbox".to_string(),
        TransferStatus::Failed(_) => "failed".to_string(),
    };
    egui::Frame::new()
        .fill(theme::BOARD_BAR)
        .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
        .corner_radius(10.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                let lw = (ui.available_width() - 115.0).max(80.0);
                let (shown, cut) = super::setup_page::ellipsize(
                    ui.painter(),
                    &t.display_name,
                    &egui::FontId::proportional(12.0),
                    lw,
                );
                let lr = ui.label(RichText::new(shown).size(12.0).color(theme::TEXT));
                if cut {
                    lr.on_hover_text(&t.display_name);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if t.status.is_active() {
                        if small_btn(ui, "\u{2715}", false, true) {
                            soulseek::client().cancel_transfer(t.id);
                        }
                        if small_btn(ui, "\u{2016}", false, true) {
                            soulseek::client().pause_transfer(t.id);
                        }
                    } else if matches!(t.status, TransferStatus::Paused | TransferStatus::Failed(_)) {
                        if small_btn(ui, "\u{2715}", false, true) {
                            soulseek::client().remove_transfer(t.id);
                        }
                        if small_btn(ui, "\u{21BB}", false, true) {
                            soulseek::client().resume_transfer(t.id);
                        }
                    } else if small_btn(ui, "\u{2715}", false, true) {
                        soulseek::client().remove_transfer(t.id);
                    }
                    ui.label(RichText::new(right).size(11.0).color(theme::GREY));
                });
            });
            if matches!(t.status, TransferStatus::Downloading | TransferStatus::Done(_)) && frac > 0.0 {
                let (bar, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 6.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(bar, 3.0, theme::BOARD_LINE);
                let col = if matches!(t.status, TransferStatus::Done(_)) {
                    theme::OK
                } else {
                    theme::ACCENT
                };
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, 6.0)),
                    3.0,
                    col,
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_results_filters_by_format_slot_quality_and_text() {
        let mk = |id: u64, name: &str, fmt: &str, br: u32, free: bool| SearchResult {
            id,
            token: 1,
            username: "peer1".into(),
            filename: format!("music\\{name}"),
            display_name: name.into(),
            format: fmt.into(),
            bitrate: Some(br),
            sample_rate: None,
            bit_depth: None,
            duration_secs: Some(240),
            vbr: false,
            size: 10_000_000,
            slot_free: free,
            avg_speed: 1_000_000,
            queue_len: if free { 0 } else { 2 },
        };
        let rows = vec![
            mk(1, "Track A.flac", "FLAC", 1411, true),
            mk(2, "Track B.mp3", "MP3", 320, false),
            mk(3, "Track C.mp3", "MP3", 192, true),
        ];
        assert_eq!(
            filter_results(&rows, "", FormatFilter::Flac, false, false).len(),
            1
        );
        assert_eq!(
            filter_results(&rows, "", FormatFilter::All, true, true).len(),
            1
        );
        assert_eq!(
            filter_results(&rows, "track b", FormatFilter::Mp3, false, false).len(),
            1
        );
    }

    #[test]
    fn want_list_deduplicates_case_insensitively() {
        let mut st = GmUiState::new();
        let added = add_want_queries(
            &mut st,
            &[
                "Daft Punk - Voyager".into(),
                "daft punk - voyager".into(),
                "  ".into(),
                "Modjo - Lady".into(),
            ],
        );
        assert_eq!(added, 2);
        assert_eq!(st.want_items.len(), 2);
    }

    fn mk_result(
        id: u64,
        user: &str,
        path: &str,
        fmt: &str,
        br: Option<u32>,
        dur: Option<u32>,
        size: u64,
        free: bool,
        speed: u32,
    ) -> SearchResult {
        let display_name = path
            .rsplit_once(['\\', '/'])
            .map(|(_, f)| f.to_string())
            .unwrap_or_else(|| path.to_string());
        SearchResult {
            id,
            token: 1,
            username: user.into(),
            filename: path.into(),
            display_name,
            format: fmt.into(),
            bitrate: br,
            sample_rate: None,
            bit_depth: None,
            duration_secs: dur,
            vbr: false,
            size,
            slot_free: free,
            avg_speed: speed,
            queue_len: if free { 0 } else { 2 },
        }
    }

    #[test]
    fn sort_results_preserves_smart_sort_and_sorts_all_columns() {
        let rows = vec![
            mk_result(1, "u1", "a\\t1.mp3", "MP3", Some(320), Some(180), 8_000_000, false, 900_000),
            mk_result(2, "u2", "b\\t2.flac", "FLAC", Some(1411), Some(300), 30_000_000, true, 400_000),
            mk_result(3, "u3", "c\\t3.mp3", "MP3", Some(192), None, 4_000_000, true, 1_200_000),
        ];

        // Default smart sort: Free slot -> Lossless/Bitrate -> Speed
        let mut refs: Vec<&SearchResult> = rows.iter().collect();
        sort_results(&mut refs, None, false);
        let ids: Vec<u64> = refs.iter().map(|r| r.id).collect();
        assert_eq!(ids, vec![2, 3, 1]);

        // Quality ascending: 192 MP3 -> 320 MP3 -> 1411 FLAC
        sort_results(&mut refs, Some(SearchSortCol::Quality), true);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![3, 1, 2]);

        // Quality descending: 1411 FLAC -> 320 MP3 -> 192 MP3
        sort_results(&mut refs, Some(SearchSortCol::Quality), false);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2, 1, 3]);

        // Length ascending (None last): 180 -> 300 -> None
        sort_results(&mut refs, Some(SearchSortCol::Length), true);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1, 2, 3]);

        // Length descending (None last): 300 -> 180 -> None
        sort_results(&mut refs, Some(SearchSortCol::Length), false);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2, 1, 3]);

        // Size ascending & descending
        sort_results(&mut refs, Some(SearchSortCol::Size), true);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![3, 1, 2]);
        sort_results(&mut refs, Some(SearchSortCol::Size), false);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2, 1, 3]);

        // Speed ascending & descending
        sort_results(&mut refs, Some(SearchSortCol::Speed), true);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2, 1, 3]);
        sort_results(&mut refs, Some(SearchSortCol::Speed), false);
        assert_eq!(refs.iter().map(|r| r.id).collect::<Vec<_>>(), vec![3, 1, 2]);
    }

    #[test]
    fn group_results_by_folder_groups_by_user_and_normalized_folder() {
        let rows = vec![
            mk_result(1, "alice", "Music\\House\\01.flac", "FLAC", Some(1411), Some(200), 20_000_000, true, 500_000),
            mk_result(2, "bob", "Music/House/01.mp3", "MP3", Some(320), Some(200), 8_000_000, true, 500_000),
            mk_result(3, "alice", "Music/House/02.flac", "FLAC", Some(1411), Some(210), 21_000_000, true, 500_000),
            mk_result(4, "alice", "root_track.mp3", "MP3", Some(320), Some(180), 7_000_000, true, 500_000),
        ];
        let refs: Vec<&SearchResult> = rows.iter().collect();
        let groups = group_results_by_folder(&refs);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].username, "alice");
        assert_eq!(groups[0].folder, "Music/House");
        assert_eq!(groups[0].tracks.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(groups[1].username, "bob");
        assert_eq!(groups[1].folder, "Music/House");
        assert_eq!(groups[1].tracks.len(), 1);
        assert_eq!(groups[2].username, "alice");
        assert_eq!(groups[2].folder, "");
        assert_eq!(groups[2].tracks.len(), 1);
    }
}
