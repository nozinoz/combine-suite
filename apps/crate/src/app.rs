//! The first window: dark, a logo placeholder, the library state, and the three regions of the approved Main screen
//! (left tree, centre table, right details) laid out empty ("a panel with no information is shown empty, never hidden").
pub(crate) mod add_songs;
pub(crate) mod export_check;
mod export_page;
mod gigs_page;
mod mashup_page;
mod home_page;
mod rail_ui;
mod rules;
mod import_page;
mod get_music_page;
mod get_music_fixture;
mod system_sheet;
mod editor_audio;
mod editor_after;
mod editor_page;
mod editor_stems;
mod editor_view;
mod empty_state;
mod organise_page;
mod recordings_page;
mod prefs_page;
mod setup_page;
mod track_panel;
mod track_menu;
mod library_lookup;
mod relink_ui;
mod duplicates_ui;
mod heavy_job_ui;
mod remote_devices;
mod vinyl_view;

use crate::edits;
use crate::import::{ScanJob, Stage};
use crate::library::{Library, DEFAULT_DIR};
use crate::nml::map::PathMap;
use crate::table::{self, Scope, Synthetic, Table, TrackSource};
use combine_library::api::{PlaylistKind, PlaylistNode};
use crate::theme;
use eframe::egui::{self, RichText};
use std::path::PathBuf;

/// An edit asked for while the table was drawn.
enum Act {
    Set([u8; 16], i64, table::Column, String),
    Revert([u8; 16], table::Column),
    Cancel,
}

/// The canvas's amber for "edited in Crate only".
const AMBER: egui::Color32 = egui::Color32::from_rgb(0xE3, 0xA2, 0x4A);

pub struct CrateApp {
    library: Result<Library, String>,
    /// background analysis (BPM, key, overview); paused while Harvesta is live
    analysis: Option<crate::analysis::Job>,
    /// the selected song's overview bars for the right panel
    panel_wave: Option<([u8; 16], Vec<u8>)>,
    panel_spec: Option<track_panel::PanelWaveLoad>,
    panel_glide: combine_wave::Glide,
    vinyl: vinyl_view::VinylCache,
    panel_source: Option<([u8; 16], Option<String>)>,
    dir: PathBuf,
    stage: Stage,
    table: Table,
    /// the real library source arrives with the library's query calls; CRATE_DEMO_ROWS=N shows N made-up songs instead
    source: Option<Box<dyn TrackSource>>,
    tree: Vec<PlaylistNode>,
    selected: Option<i64>,
    /// --screenshot <png>: draw some frames, save the window, close
    shot: Option<Shot>,
    pre: crate::prelisten_ui::Pre,
    /// a play button was pressed in the table: (uid, path, title), handled after the table is drawn
    play: Option<([u8; 16], String, String)>,
    /// a cell being edited: (song, column, the text typed so far)
    editing: Option<([u8; 16], table::Column, String)>,
    /// the row last clicked: its edited tags show the amber bar under the table
    sel_row: Option<[u8; 16]>,
    /// tracks the previous selected row so Library auto-expands the right rail on selection
    last_sel_row: Option<[u8; 16]>,
    /// follows another window's writes (data_version polling); None without a library
    poller: Option<crate::live::Poller>,
    /// watches `<library_dir>/sync/link-import.json` for Combine Link SQLite imports
    link_watcher: crate::sync_bridge::LinkImportWatcher,
    link_notice: Option<(std::time::Instant, String)>,
    /// the rows on screen at the last frame, so a change re-queries only those
    visible: (usize, usize),
    /// the songs picked in the table (click, Ctrl-click, Shift-click) and the one a Shift-click counts from
    picked: std::collections::BTreeSet<[u8; 16]>,
    anchor: Option<usize>,
    /// the MyTag panel: what it last read, the filter box text, a tag or group being typed in, and a refusal to show
    tags: Option<crate::mytag::Panel>,
    tag_text: String,
    new_tag: Option<(Option<i64>, String)>,
    tag_note: Option<String>,
    /// which of the four views this library was left in (kept in its folder)
    view: crate::views::View,
    /// the page the rail shows
    page: Page,
    /// the rail's items and order (Q-51), the menu a right-click on the rail opens (where) and whether the "Customise the rail" dialog is open
    rail: crate::rail::Rail,
    rail_menu: Option<egui::Pos2>,
    rail_dlg: bool,
    /// the Organise page's smart playlist card (Q-52)
    smart_ed: organise_page::SmartEd,
    /// the Get music page: the open tab (0 search results, 1 downloads) and the search box (Q-53)
    gm_tab: u8,
    /// the Editor window (Q-55): the song it is open on, and its tab
    editor: Option<combine_library::api::Uid>,
    editor_tab: editor_page::Tab,
    /// the Editor's waveform for its song (Q-55b), built on a thread
    editor_wave: Option<editor_page::WaveLoad>,
    /// the Editor's song grid as the library holds it (Q-55c), and the import run its edits are written under
    browser: crate::columns::Browser,
    editor_grid: Option<(combine_library::api::Uid, Option<combine_library::api::GridView>)>,
    editor_run: Option<i64>,
    /// the Editor's own state (zoom, playhead, pad, loop, cues as held)
    ed: editor_view::EdState,
    /// a Re-analyse running: (bpm, first beat ms) when it is done
    ed_reanalyse: Option<std::sync::Arc<std::sync::Mutex<Option<(f64, f64)>>>>,
    /// Q-55d: the "write tags to file" preview open in the Editor: the song, what would change, what to write, and the result line once written
    tag_dlg: Option<editor_page::TagDlg>,
    gm_query: String,
    /// the Import page: whether Traktor's collection file was found, the file chosen, and a line to show under the header
    traktor_found: bool,
    traktor_file: Option<PathBuf>,
    import_note: Option<String>,
    /// the Import page: which source is picked, whether Mixxx's library was found, the file chosen for it, and what the user ticked
    import_from: crate::app::import_page::Src,
    mixxx_found: bool,
    mixxx_file: Option<PathBuf>,
    /// the file or folder picked for Serato or "Something else…"
    other_file: Option<PathBuf>,
    mixxx_opts: crate::mixxx_import::Opts,
    /// the footer of the Import page: the last import's result and its backup line (None: nothing imported in this run)
    last_import: Option<String>,
    /// Import card 4, "Which music file to keep": the choice made
    keep: crate::import_run::KeepFile,
    /// the groups of the Grouped view
    grouped: crate::grouped::Groups,
    /// the pictures of the Covers view
    covers: crate::covers::Cache,
    /// the library's size, for "16 of 3,311" in the search field
    all_total: Option<u64>,
    /// the track right-click menu: where, the row clicked, the rows it works on
    track_menu: Option<(egui::Pos2, [u8; 16], Vec<[u8; 16]>)>,
    /// the Library tree's fixed rows: 0 none, 1 Missing files, 2 Recently added, 3 Inbox: new arrivals
    quick: u8,
    /// persisted Inbox triage state (marked Done arrivals & Hide inbox from main library)
    inbox_triage: crate::inbox::TriageState,
    /// selected arrival keys in the Library Inbox triage view
    inbox_picked: std::collections::HashSet<String>,
    /// whether the empty right-hand rail hint drawer was manually expanded while no track is selected
    empty_panel_open: bool,
    /// the footer's import lines, looked up at most every 5 s
    footer: Option<(std::time::Instant, String, String)>,
    /// (missing files, recently added) counts for those rows, looked up at most every 5 s
    quick_counts: Option<(std::time::Instant, u64, u64)>,
    /// non-blocking Library batch metadata & album-art hunt state
    lookup_batch: Option<library_lookup::LibraryLookupUi>,
    lookup_ctx: Option<egui::Context>,
    /// whether the right-hand track panel is shown
    panel_open: bool,
    /// whether the Library left playlists/drives sidebar is open
    tree_open: bool,
    /// the gig library (Crate's own file in the library folder), the gigs as last read, and the one picked on the Gigs page
    gigs: Option<crate::gigs::Store>,
    gig_list: Vec<crate::gigs::Gig>,
    gig_pick: Option<i64>,
    gig_menu: Option<(i64, egui::Pos2)>,
    /// the gigs open in their own tabs, the one shown (None: the library tab), and the "New gig" dialog while it is open
    open_gigs: Vec<i64>,
    gig_view: Option<i64>,
    new_gig: Option<gigs_page::NewGig>,
    /// the name being typed for a slot that was just added (a slot starts with an empty name, its field focused)
    slot_name: String,
    slot_focus: bool,
    /// the slot being renamed on the open gig (its card shows the name field), and the open slot menu: (slot, where its button is)
    slot_rename: Option<usize>,
    slot_menu: Option<(usize, egui::Pos2)>,
    /// the open gig's track lists, the ones shown open, the one being renamed (its field focused) and the Gig check as last worked out
    gig_lists: Vec<crate::gigs::TrackList>,
    open_lists: std::collections::HashSet<i64>,
    list_rename: Option<i64>,
    list_name: String,
    list_focus: bool,
    /// the Gigs page shows its gigs as a list (the "List" half of Cards | List) instead of cards
    gigs_list_view: bool,
    /// the two add-songs windows: "Add to a gig list" (from the Library selection bar) and the "Add songs" picker of a list
    add_to_gig: Option<add_songs::AddToGig>,
    add_songs: Option<add_songs::AddSongs>,
    add_request: bool,
    /// the "Change times" dialog of a slot, while it is open
    times_dlg: Option<gigs_page::TimesDlg>,
    /// the Export page: the format and the location chosen
    export: export_page::ExportState,
    setup: setup_page::SetupState,
    /// the gig copy being made, or the last one made (its result shows on the Gig library copy card)
    gig_copy: Option<crate::gigcopy::Job>,
    /// the "From rules" dialog of a slot, while it is open
    rules_dlg: Option<rules::RulesDlg>,
    /// how many tracks each gig has in its lists, and the track a "Fix" selected in an open list: (list, track)
    gig_tracks: std::collections::HashMap<i64, usize>,
    list_sel: Option<(i64, Vec<[u8; 16]>)>,
    /// the right-click menu of the ticked tracks of a gig list: the list, where it hangs, and whether it shows the list picker of "Move to another list…"
    tick_menu: Option<(i64, egui::Pos2, bool)>,
    /// each gig's "N to fix" from the Gig check (a gig with no tracks is left out), and when it was worked out
    gig_fixes: Option<(std::time::Instant, std::collections::HashMap<i64, usize>)>,
    gig_check: Option<(i64, std::time::Instant, Vec<crate::gigs::CheckRow>)>,
    /// whether each shown song's file is there (and when that was looked up), and the selected song's cues
    files: std::collections::HashMap<[u8; 16], (bool, std::time::Instant)>,
    /// the Status column's word per song (0 none, 1 analysed, 2 unverified), looked up at most every 5 s
    row_state: std::collections::HashMap<[u8; 16], (u8, std::time::Instant)>,
    panel_cues: Option<([u8; 16], Vec<combine_library::api::CueView>)>,
    /// Missing-file relink modal state (`relink_plan.rs`, Q-8 / Q-9)
    relink_dlg: Option<relink_ui::RelinkDlg>,
    /// Safe Duplicate Inspector modal state (`duplicates.rs`, NB-011)
    dup_dlg: Option<duplicates_ui::DuplicatesDlg>,
    /// Stems storage cleanup & drive relocation modal (`NB-003` / `NB-004`)
    stems_dlg: Option<prefs_page::StemsManageDlg>,
    /// Live remote peer library browser (`OTHER DEVICES`, `NB-010`)
    remote_browse: remote_devices::RemoteDevicesState,
    /// NB-008 background watcher for `<library>/Recordings` audio & `.cue` updates
    rec_watcher: Option<crate::recordings::RecordingsWatcher>,
    /// NB-001 shared pre-flight confirmation modal for heavy library jobs
    pub(super) heavy_job_confirm: Option<crate::heavy_job::ConfirmHeavyJob>,
    /// NB-001 background queue for confirmed full-library stem generation
    pub(super) stem_batch: Option<heavy_job_ui::StemBatchJob>,
}

/// The page the rail shows: the library (the playlist tree, the table, the details) or the Import page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    /// the Home page (Q-50): the opening page
    Home,
    /// the Organise page (Q-52)
    Organise,
    /// the Get music page (Q-53)
    GetMusic,
    /// the Recordings tab of the Library (Q-54)
    Recordings,
    Library,
    /// the Mashup page: dedicated rail section, also reachable via Library right-click "Start a mashup"
    Mashup,
    Import,
    Gigs,
    Export,
    Prefs,
    /// the setup guide (steps 1 to 5): where the music is, what was found, the library place, the folder layout, the plan
    Setup,
}

struct Shot {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl CrateApp {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: PathBuf, shot: Option<PathBuf>) -> Self {
        Self::with_ctx(&cc.egui_ctx, dir, shot)
    }

    /// `new` without the creation context: tests build the app on a plain egui Context and run frames on it (EDF-008..010, LIB-RC-012).
    pub(crate) fn with_ctx(ctx: &egui::Context, dir: PathBuf, shot: Option<PathBuf>) -> Self {
        theme::install(ctx);
        let library = Library::open(&dir).map_err(|e| e.to_string());
        crate::keys::set(crate::keys::load(&dir));
        crate::stems_store::sync_active_stems_store(&dir);
        // test hook: CRATE_SHOT_IMPORT=<a COPY of a collection.nml> imports it before the first frame (screenshots and tests, never his own file)
        if let (Ok(lib), Some(nml)) = (&library, std::env::var_os("CRATE_SHOT_IMPORT")) {
            preimport(lib, std::path::Path::new(&nml));
        }
        // GAD-006..011 / EDT: the Add to a gig list and Editor boards are drawn on the Library board's sample songs.
        let shot_empty = shot.is_some() && std::env::var_os("CRATE_SHOT_EMPTY").is_some();
        if shot.is_some()
            && !shot_empty
            && (std::env::var_os("CRATE_SHOT_ADDGIG").is_some()
                || std::env::var_os("CRATE_SHOT_EDITOR").is_some())
            && std::env::var_os("CRATE_SHOT_BOARD").is_none()
        {
            std::env::set_var("CRATE_SHOT_BOARD", "1");
        }
        // test hook: an empty throwaway library gets the repository's sample collection (22 songs of the Traktor fixture) so that the views, colours,
        // ticks and the selection bar have songs; CRATE_SHOT_FIXTURE=1 asks for it, and so does every hook that needs songs
        if std::env::args().any(|a| a == "--screenshot")
            && !shot_empty
            && ["CRATE_SHOT_FIXTURE", "CRATE_SHOT_COLOURS", "CRATE_SHOT_PICK", "CRATE_SHOT_SELBAR", "CRATE_SHOT_ADDGIG", "CRATE_SHOT_VIEW", "CRATE_SHOT_COLUMNS_PICK", "CRATE_SHOT_BOARD", "CRATE_SHOT_LOOKUP_BATCH", "CRATE_SHOT_HEAVY_WARN"].iter().any(|k| std::env::var_os(k).is_some())
        {
            if let Ok(lib) = &library {
                if lib.handle.status().map_or(false, |st| st.records == 0) && crate::board_sample::on() {
                    crate::board_sample::make(lib);
                } else if lib.handle.status().map_or(false, |st| st.records == 0) {
                    let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
                    if nml.exists() {
                        preimport(lib, &nml);
                    }
                }
            }
        }
        // CRATE_DEMO_ROWS=N shows N made-up songs; otherwise the table shows the library itself
        let source: Option<Box<dyn TrackSource>> = match std::env::var("CRATE_DEMO_ROWS").ok().and_then(|n| n.parse::<usize>().ok()) {
            Some(n) => Some(Box::new(Synthetic::new(n))),
            None => library.as_ref().ok().map(|l| Box::new(table::LibrarySource(l.handle.clone())) as Box<dyn TrackSource>),
        };
        let mut table = Table::new();
        if let Some(s) = &source {
            table.reset(s.as_ref());
        }
        // test hooks for screenshots, on the throwaway library only: CRATE_SHOT_COLOURS=1 marks the first songs with the palette colours,
        // CRATE_SHOT_PICK=<n> picks the n-th song
        let mut picked_at_start = std::collections::BTreeSet::new();
        if let (Ok(lib), Some(s)) = (&library, &source) {
            if std::env::var_os("CRATE_SHOT_COLOURS").is_some() {
                for (i, r) in table.rows.iter().take(24).enumerate() {
                    let _ = lib.handle.edit_fields(combine_library::Role::Prep, r.uid, None, vec![combine_library::api::FieldEdit { field: combine_library::api::Field::Colour, value: combine_library::api::FieldValue::Int(1 + (i as i64 % 7)) }]);
                }
                table.reset(s.as_ref());
            }
            if std::env::var_os("CRATE_SHOT_SELBAR").is_some() || (std::env::var_os("CRATE_SHOT_ADDGIG").is_some() && !crate::board_sample::on()) {
                for r in table.rows.iter().take(3) {
                    picked_at_start.insert(r.uid);
                }
            }
            // CRATE_SHOT_BOARD: rows 3 and 12 are ticked and selected, as on the board (LIB-036, LIB-045)
            if crate::board_sample::on() {
                // the Add to a gig list board (GAD-006/007) ticks Sample tracks 12 and 14 only: "2 tracks"
                let ticked: [usize; 2] = if std::env::var_os("CRATE_SHOT_ADDGIG").is_some() { [11, 13] } else { [2, 11] };
                for i in ticked {
                    if let Some(r) = table.rows.get(i) {
                        picked_at_start.insert(r.uid);
                    }
                }
            }
            if let Some(n) = std::env::var("CRATE_SHOT_PICK").ok().and_then(|n| n.parse::<usize>().ok()) {
                if let Some(r) = table.rows.get(n) {
                    picked_at_start.insert(r.uid);
                }
            }
            // CRATE_SHOT_PICK=data picks the first song that has a tempo and a key (Related, track panel facts)
            if std::env::var("CRATE_SHOT_PICK").as_deref() == Ok("data") {
                if let Some(r) = table.rows.iter().find(|r| r.bpm.is_some_and(|b| b > 0.0) && r.key.as_deref().is_some_and(|k| !k.trim().is_empty())) {
                    picked_at_start.insert(r.uid);
                }
            }
            // CRATE_SHOT_MYTAG_SAMPLE=1 makes the board's tag group and its seven tags (ORG-017)
            if let (Some(_), Ok(l)) = (std::env::var_os("CRATE_SHOT_MYTAG_SAMPLE"), &library) {
                if let Ok(g) = crate::mytag::add_group(&l.handle, "Vibe", false) {
                    for t in ["peak", "opener", "vocal", "dub", "closer", "warm", "sing-along"] {
                        let _ = crate::mytag::add_tag(&l.handle, g, t);
                    }
                }
            }
        }
        // CRATE_SHOT_SEARCH=<text> types that into the search box (LIB-020 chips, LIB-026 "filtered by search")
        if shot.is_some() {
            if let Ok(t) = std::env::var("CRATE_SHOT_SEARCH") {
                table.search = t;
            }
        }
        let shot = shot.map(|path| Shot { path, frames: 0, requested: false, done: Default::default() });
        let poller = match &library {
            Ok(l) => {
                let ctx = ctx.clone();
                crate::live::Poller::start_with_handle(
                    &l.handle,
                    &l.dir.join(crate::library::DB_NAME),
                    move || ctx.request_repaint(),
                )
                .ok()
            }
            Err(_) => None,
        };
        let view = crate::views::load(&dir);
        // screenshot hook: CRATE_SHOT_VIEW=list|columns|covers|grouped
        let view = match std::env::var("CRATE_SHOT_VIEW").ok().as_deref() { Some("columns") => crate::views::View::Columns, Some("covers") => crate::views::View::Covers, Some("grouped") => crate::views::View::Grouped, Some("list") => crate::views::View::List, _ => view };
        let dir_for_panel = dir.clone();
        // a library with no songs yet opens on the setup guide (the first run)
        let first_run = library.as_ref().ok().and_then(|l| l.handle.status().ok()).map_or(false, |s| s.records == 0);
        let shot_is_none = shot.is_none();
        // screenshot hooks that need others imply them, so one variable reaches its state: a track list, ticks, the tick menu and its picker, the gig copy and the
        // times / rules / add dialogs all show inside the open gig (GIG_OPEN); every gig hook needs the made-up gigs (GIGS) on the Gigs page
        if !shot_is_none {
            let on = |k: &str| std::env::var_os(k).is_some();
            let dlg = std::env::var("CRATE_SHOT_GIG_DIALOG").unwrap_or_default();
            if on("CRATE_SHOT_IMPORT_CHECK") { std::env::set_var("CRATE_SHOT_PAGE_IMPORT", "1"); }
            if on("CRATE_SHOT_ADDGIG") { std::env::set_var("CRATE_SHOT_GIG_LIST", "1"); }
            if on("CRATE_SHOT_RAIL_ALL") { std::env::set_var("CRATE_SHOT_RAIL_DLG", "1"); }
            if on("CRATE_SHOT_GIG_TICKPICK") { std::env::set_var("CRATE_SHOT_GIG_TICKMENU", "1"); }
            if on("CRATE_SHOT_GIG_TICKMENU") { std::env::set_var("CRATE_SHOT_GIG_TICKS", "1"); }
            if on("CRATE_SHOT_GIG_PLAYED") || on("CRATE_SHOT_GIG_TICKS") || ["times", "rules", "add"].contains(&dlg.as_str()) { std::env::set_var("CRATE_SHOT_GIG_LIST", "1"); }
            if on("CRATE_SHOT_GIG_TICKS") { std::env::set_var("CRATE_SHOT_LIBFIX", "1"); if !on("CRATE_SHOT_FIXTURE") { std::env::set_var("CRATE_SHOT_FIXTURE", "gig"); } }
            if on("CRATE_SHOT_GIG_TICKS") { std::env::set_var("CRATE_SHOT_GIG_SLOTRENAME", "1"); std::env::set_var("CRATE_SHOT_GIG_SLOTMENU", "1"); }
            if ["CRATE_SHOT_EXPORT_FORMAT", "CRATE_SHOT_EXPORT_PRESETS", "CRATE_SHOT_EXPORT_FOLDER", "CRATE_SHOT_EXPORT_STEMS", "CRATE_SHOT_EXPORT_TAG", "CRATE_SHOT_EXPORT_COPY"].iter().any(|k| on(k)) { std::env::set_var("CRATE_SHOT_GIGS", "1"); std::env::set_var("CRATE_SHOT_PAGE_EXPORT", "1"); }
            if on("CRATE_SHOT_EXPORT_LAN") { std::env::set_var("CRATE_SHOT_PAGE_EXPORT", "1"); }
            // the gig page and its dialogs show the GigView board's night (FIXTURE=gig) unless a hook asks for a state of its own
            if !on("CRATE_SHOT_FIXTURE") && !on("CRATE_SHOT_GIG_TICKS") && !on("CRATE_SHOT_GIG_PLAYED") && !on("CRATE_SHOT_EXPORT_GIG") && !on("CRATE_SHOT_ADDGIG")
                && (on("CRATE_SHOT_GIG_SLOTRENAME") || on("CRATE_SHOT_GIG_SLOTMENU") || on("CRATE_SHOT_GIG_TABS") || on("CRATE_SHOT_GIGCOPY_STATE") || ["times", "rules", "add"].contains(&dlg.as_str()))
            {
                std::env::set_var("CRATE_SHOT_FIXTURE", "gig");
            }
            if matches!(std::env::var("CRATE_SHOT_FIXTURE").as_deref(), Ok("gig") | Ok("gig-fail")) { std::env::set_var("CRATE_SHOT_GIG_LIST", "1"); }
            if on("CRATE_SHOT_EXPORT_GIG") { std::env::set_var("CRATE_SHOT_GIG_LIST", "1"); std::env::set_var("CRATE_SHOT_PAGE_EXPORT", "1"); }
            if on("CRATE_SHOT_GIG_LIST") || on("CRATE_SHOT_GIG_TABS") || on("CRATE_SHOT_GIGCOPY") || on("CRATE_SHOT_GIGCOPY_STATE") || on("CRATE_SHOT_GIG_SLOTRENAME") || on("CRATE_SHOT_GIG_SLOTMENU") || ["times", "rules", "add"].contains(&dlg.as_str()) { std::env::set_var("CRATE_SHOT_GIG_OPEN", "1"); }
            if ["CRATE_SHOT_GIG_OPEN", "CRATE_SHOT_GIG_PLAYED", "CRATE_SHOT_GIG_PASTLIST", "CRATE_SHOT_GIG_TEMPLATE", "CRATE_SHOT_GIG_DIALOG"].iter().any(|k| on(k)) { std::env::set_var("CRATE_SHOT_GIGS", "1"); }
            if on("CRATE_SHOT_GIGS") || on("CRATE_SHOT_PAGE_GIGS") { std::env::set_var("CRATE_SHOT_GIGS", "1"); std::env::set_var("CRATE_SHOT_PAGE_GIGS", "1"); }
        }
        if shot_is_none && !first_run {
            if let Ok(lib) = &library {
                let h = lib.handle.clone();
                let d = dir_for_panel.clone();
                let c = ctx.clone();
                std::thread::spawn(move || {
                    if crate::recordings::ingest_new_recordings(&d, &h) > 0 {
                        c.request_repaint();
                    }
                });
            }
        }
        let mut app = CrateApp { analysis: None, panel_wave: None, panel_spec: None, panel_glide: combine_wave::Glide::default(), vinyl: vinyl_view::VinylCache::default(), panel_source: None, rail: crate::rail::Rail::load(&dir), rail_menu: std::env::var_os("CRATE_SHOT_RAIL_MENU").is_some().then(|| egui::pos2(8.0, 8.0)), rail_dlg: std::env::var_os("CRATE_SHOT_RAIL_DLG").is_some(), smart_ed: organise_page::SmartEd::start(), gm_tab: std::env::var("CRATE_SHOT_GM_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0), gm_query: String::new(), editor: None, editor_tab: Default::default(), editor_wave: None, browser: Default::default(), editor_grid: None, editor_run: None, ed: Default::default(), ed_reanalyse: None, tag_dlg: None, link_watcher: crate::sync_bridge::LinkImportWatcher::new(&dir_for_panel), rec_watcher: if shot_is_none { Some(crate::recordings::RecordingsWatcher::start(&dir_for_panel, { let c = ctx.clone(); move || c.request_repaint() })) } else { None }, link_notice: None, library, dir, stage: Stage::Idle, table, source, tree: Vec::new(), selected: None, shot, pre: crate::prelisten_ui::Pre::new(), play: None, editing: None, sel_row: picked_at_start.iter().next().copied(), last_sel_row: picked_at_start.iter().next().copied(), poller, visible: (0, 40), picked: picked_at_start, anchor: None, tags: None, tag_text: String::new(), new_tag: None, tag_note: None, view, all_total: None, track_menu: None, quick: 0, inbox_triage: crate::inbox::load_triage(&dir_for_panel), inbox_picked: Default::default(), empty_panel_open: false, footer: None, quick_counts: None, lookup_batch: None, lookup_ctx: Some(ctx.clone()), panel_open: crate::views::load_panel(&dir_for_panel) && std::env::var_os("CRATE_SHOT_PANEL_CLOSED").is_none(), tree_open: crate::views::load_tree(&dir_for_panel), covers: Default::default(), grouped: crate::grouped::Groups::new(), page: if std::env::var_os("CRATE_SHOT_PAGE_RECORDINGS").is_some() { Page::Recordings } else if std::env::var_os("CRATE_SHOT_PAGE_MASHUP").is_some() { Page::Mashup } else if std::env::var_os("CRATE_SHOT_PAGE_GETMUSIC").is_some() { Page::GetMusic } else if std::env::var_os("CRATE_SHOT_PAGE_ORGANISE").is_some() { Page::Organise } else if std::env::var_os("CRATE_SHOT_PAGE_HOME").is_some() { Page::Home } else if std::env::var_os("CRATE_SHOT_PAGE_IMPORT").is_some() { Page::Import } else if std::env::var_os("CRATE_SHOT_PAGE_PREFS").is_some() { Page::Prefs } else if std::env::var_os("CRATE_SHOT_PAGE_GIGS").is_some() { Page::Gigs } else if std::env::var_os("CRATE_SHOT_PAGE_EXPORT").is_some() { Page::Export } else if std::env::var_os("CRATE_SHOT_PAGE_SETUP").is_some() || (shot_is_none && first_run) { Page::Setup } else if shot_is_none { Page::Home } else { Page::Library }, traktor_found: import_page::traktor_found(), import_from: import_page::Src::Usb, mixxx_found: crate::mixxx_import::default_db().is_some(), mixxx_file: None, other_file: None, mixxx_opts: Default::default(), traktor_file: None, import_note: None, keep: Default::default(), gigs: None, gig_list: Vec::new(), gig_pick: None, gig_menu: None, open_gigs: Vec::new(), gig_view: None, new_gig: None, slot_name: String::new(), slot_focus: false, slot_rename: None, slot_menu: None, gig_lists: Vec::new(), open_lists: Default::default(), list_rename: None, list_name: String::new(), list_focus: false, gigs_list_view: false, add_to_gig: None, add_songs: None, add_request: false, times_dlg: None, export: export_page::ExportState::load(&dir_for_panel), setup: { let mut s = setup_page::SetupState::load(&dir_for_panel); if let Some(n) = std::env::var("CRATE_SHOT_SETUP_STEP").ok().and_then(|n| n.parse::<usize>().ok()) { s.step = n.min(6); } s }, rules_dlg: None, gig_copy: None, gig_tracks: Default::default(), list_sel: None, tick_menu: None, gig_fixes: None, gig_check: None, files: std::collections::HashMap::new(), row_state: Default::default(), panel_cues: None, relink_dlg: None, dup_dlg: None, stems_dlg: None, remote_browse: Default::default(), heavy_job_confirm: None, stem_batch: None, last_import: std::env::var_os("CRATE_SHOT_FOOTER").map(|_| "Import done: 3,311 of 3,311 tracks, 0 skipped".to_string()) };
        // CRATE_SHOT_RAIL_MOVED=1 (RAIL-020): the rail after a drag of the last movable item to the top of the movable ones, shown in the customise dialog
        if app.shot.is_some() && std::env::var_os("CRATE_SHOT_PRELISTEN").is_some() {
            app.pre.title = "Wish I Didn't Miss You (John Morales M+M Mix)".to_string();
            app.pre.shot_preview = Some((530.0, 620.0));
        }
        if app.shot.is_some() {
            match std::env::var("CRATE_SHOT_PRELISTEN_STATE").ok().as_deref() {
                Some("playing") => {
                    app.pre.title = "Wish I Didn't Miss You (John Morales M+M Mix)".to_string();
                    app.pre.shot_preview = Some((530.0, 620.0));
                    app.pre.shot_playing = true;
                }
                Some("paused") => {
                    app.pre.title = "Wish I Didn't Miss You (John Morales M+M Mix)".to_string();
                    app.pre.shot_preview = Some((530.0, 620.0));
                    app.pre.shot_playing = false;
                }
                Some("error") => {
                    app.pre.error = Some("No sound output: audio device unavailable".into());
                }
                Some("locked") => {
                    app.pre.gig_lock.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                _ => {}
            }
            if std::env::var_os("CRATE_SHOT_LOOKUP_BATCH").is_some() {
                app.page = Page::Library;
                app.lookup_batch = Some(library_lookup::LibraryLookupUi {
                    queue: Some(crate::online_lookup::BatchLookupQueue::sample_for_shot(&app.table.rows)),
                    modal_open: true,
                    note: None,
                });
            }
            if let Ok(mode) = std::env::var("CRATE_SHOT_HEAVY_WARN") {
                app.page = Page::Library;
                app.heavy_job_confirm = Some(crate::heavy_job::ConfirmHeavyJob::sample_for_shot(&mode));
            }
        }
        if app.shot.is_some() && std::env::var_os("CRATE_SHOT_DUPLICATES").is_some() {
            app.page = Page::Library;
            app.dup_dlg = Some(duplicates_ui::DuplicatesDlg::from_sample(
                crate::duplicates::sample_groups_for_shot(),
            ));
        }
        if app.shot.is_some() && std::env::var_os("CRATE_SHOT_RAIL_MOVED").is_some() {
            app.rail_dlg = true;
            let n = app.rail.on.len();
            if n > 2 { app.rail.move_item(n - 1, 1); }
        }
        app.load_tree();
        if app.shot.is_some() && std::env::var_os("CRATE_SHOT_ADDGIG").is_some() {
            // the Library page with three songs ticked and the "Add to a gig list" dialog over it
            app.page = Page::Library;
            app.add_request = true;
        }
        // screenshot hook: CRATE_SHOT_GIGS=1 puts a few made-up gigs (an upcoming one, a past one and an undated one) into the throwaway library's gig file
        if std::env::var_os("CRATE_SHOT_GIGS").is_some() {
            // the ids of the made-up gigs (a library that already holds gigs gives them other numbers than 1, 2, 3)
            let (mut wed, mut past) = (1i64, 2i64);
            if let Ok(mut st) = crate::gigs::Store::open(&app.dir) {
                let blank = crate::gigs::templates().remove(0);
                // the board's night: Warm-up 12:00-15:00, Afternoon 15:00-19:00, Evening 19:00-23:00, Peak time 23:00-03:00 (15 h, four slots)
                let three: Vec<crate::gigs::Slot> = [("Warm-up", 3.0, 720u16, 900u16), ("Afternoon", 4.0, 900, 1140), ("Evening", 4.0, 1140, 1380), ("Peak time", 4.0, 1380, 180)].iter().enumerate().map(|(i, (n, h, a, z))| crate::gigs::Slot { name: n.to_string(), hours: Some(*h), colour: i as u8 + 1, start: Some(*a), end: Some(*z) }).collect();
                // CRATE_SHOT_PAGE_GIGS=1 (the library page): the upcoming wedding carries its four slots and lists, and "Club night" (13 Dec, Sample club, two slots,
                // 72 analysed tracks, so its Gig check passes) is the board's second upcoming card
                let library_shot = std::env::var_os("CRATE_SHOT_PAGE_GIGS").is_some() && std::env::var_os("CRATE_SHOT_GIG_OPEN").is_none();
                if library_shot { std::env::set_var("CRATE_SHOT_LIBFIX", "1"); }
                let existing_names: std::collections::HashSet<String> = st.list().unwrap_or_default().into_iter().map(|g| g.name).collect();
                let mut sample_gigs: Vec<(&str, Option<&str>, &str)> = vec![("Sample wedding and party", Some("2099-12-06"), "Sample venue")];
                if library_shot || std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some() {
                    sample_gigs.push(("Martin and Jenna's wedding", Some("2020-11-22"), "Sample venue"));
                }
                if library_shot {
                    sample_gigs.push(("Sample venue night", Some("2020-11-08"), "Sample venue"));
                    // GIG-028/029: the board's past cards 3 and 4 (Birthday, Sample hall, 25 Oct; Garden party, 11 Oct) on the Gigs library page
                    sample_gigs.push(("Birthday, Sample hall", Some("2020-10-25"), "Sample hall"));
                    sample_gigs.push(("Garden party", Some("2020-10-11"), "Sample garden"));
                }
                let tabs = std::env::var_os("CRATE_SHOT_GIG_TABS").is_some();
                if library_shot || tabs || std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                    sample_gigs.push(("Club night", Some("2099-12-13"), "Sample club"));
                }
                if library_shot {
                    sample_gigs.push(("Blank", None, ""));
                }
                for (name, date, venue) in sample_gigs {
                    if existing_names.contains(name) {
                        continue;
                    }
                    if let Ok(id) = st.create_from_template(&blank) {
                        let _ = st.set_details(id, name, date, venue);
                        if (library_shot || tabs || std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some()) && name == "Club night" {
                            let two: Vec<crate::gigs::Slot> = vec![crate::gigs::Slot { name: "Early".into(), hours: Some(3.0), colour: 1, start: Some(1260), end: Some(1440) }, crate::gigs::Slot { name: "Late".into(), hours: Some(3.0), colour: 2, start: Some(0), end: Some(180) }];
                            let _ = st.replace_slots(id, &two);
                            for (slot, base) in [(0usize, 100u8), (1, 150)] {
                                if let Ok(l) = st.add_list(id, slot, if slot == 0 { "Early set" } else { "Late set" }) {
                                    let tr: Vec<crate::gigs::ListTrack> = (0u8..36).map(|n| crate::gigs::ListTrack { record: [base + n % 50; 16], title: format!("Club track {}", base as u32 + n as u32), artist: "Artist".into(), key: "8A".into(), bpm: Some(124.0), secs: Some(300.0), path: format!("C:/Sample/c{}.mp3", base as u32 + n as u32) }).collect();
                                    let _ = st.add_tracks(l, &tr);
                                }
                            }
                        }
                        if name.starts_with("Sample wedding") || name.starts_with("Martin and Jenna") {
                            let _ = st.set_template(id, Some("Wedding"));
                        } else if name == "Sample venue night" || name == "Club night" {
                            let _ = st.set_template(id, Some("Club night"));
                        } else if name.starts_with("Birthday, ") {
                            let _ = st.set_template(id, Some("Birthday"));
                        } else if name == "Garden party" {
                            let _ = st.set_template(id, Some("Blank"));
                        }
                        // the board draws the same four-colour night strip on every past card
                        if name.starts_with("Birthday, ") || name == "Garden party" {
                            let _ = st.replace_slots(id, &three);
                        }
                        if name.starts_with("Sample wedding") {
                            wed = id;
                        } else if name.starts_with("Martin and Jenna") {
                            past = id;
                        }
                        if library_shot && name.starts_with("Martin and Jenna") {
                            let _ = st.replace_slots(id, &three);
                        }
                        let played_shot = name.starts_with("Martin and Jenna") && std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some();
                        if (name.starts_with("Sample wedding") && (std::env::var_os("CRATE_SHOT_GIG_OPEN").is_some() || library_shot)) || played_shot {
                            let _ = st.replace_slots(id, &three);
                            // CRATE_SHOT_GIG_LIST=1: slot A gets a list of made-up tracks, open
                            if std::env::var_os("CRATE_SHOT_GIG_LIST").is_some() || library_shot {
                                let timed = three.clone();
                                let _ = st.replace_slots(id, &timed);
                                let fixture_slot = std::env::var_os("CRATE_SHOT_FIXTURE").is_some() || library_shot;
                                if let Ok(l) = st.add_list(id, if std::env::var_os("CRATE_SHOT_ADDGIG").is_some() || std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() || fixture_slot { 2 } else { 0 }, "Party opener") {
                                    let mut peak: Option<i64> = None;
                                    let fixture_on = std::env::var_os("CRATE_SHOT_FIXTURE").is_some() || library_shot;
                                    let fail = crate::gigs::fixture_variant() == Some("gig-fail");
                                    // GAD-020 (CRATE_SHOT_GIG_DIALOG=add): the board's option B shows Party opener open with two rows, Sample track 21 (8A, 124) and 22 (9A, 125)
                                    let after = std::env::var("CRATE_SHOT_GIG_AFTER").unwrap_or_default();
                                    let add_board = std::env::var("CRATE_SHOT_GIG_DIALOG").is_ok_and(|v| v == "add");
                                    let tr: Vec<crate::gigs::ListTrack> = if add_board {
                                        [(21u8, "8A", 124.0), (22, "9A", 125.0)].into_iter().map(|(n, k, b)| crate::gigs::ListTrack { record: [n; 16], title: format!("Sample track {n}"), artist: format!("Artist {n}"), key: k.into(), bpm: Some(b), secs: Some(3600.0), path: format!("C:/Sample/{n}.mp3") }).collect()
                                    } else { (1u8..=4).map(|n| crate::gigs::ListTrack { record: [n; 16], title: format!("Sample track {n}"), artist: format!("Artist {n}"), key: "8A".into(), bpm: if fixture_on { None } else { Some(120.0 + n as f64) }, secs: Some(if fixture_on { 3600.0 } else { 300.0 }), path: format!("C:/Sample/{n}.mp3") }).collect() };
                                    let _ = st.add_tracks(l, &tr);
                                    // GAD-016 (CRATE_SHOT_GIG_AFTER=add): the board's "Add 2 tracks" done, Sample tracks 12 and 14 sit at the end of Party opener
                                    if after == "add" {
                                        let more: Vec<crate::gigs::ListTrack> = [(12u8, 124.0, 393.0), (14, 122.0, 362.0)].into_iter().map(|(n, b, secs)| crate::gigs::ListTrack { record: [n; 16], title: format!("Sample track {n}"), artist: format!("Artist {n}"), key: "8A".into(), bpm: Some(b), secs: Some(secs), path: format!("C:/Sample/{n}.mp3") }).collect();
                                        let _ = st.add_tracks(l, &more);
                                        app.open_lists.insert(l);
                                    }
                                    // CRATE_SHOT_FIXTURE=gig (the GigView board, also =1 for the library page): the board's sample Gig check: Party opener's four tracks have no BPM
                                    // (4 unanalysed), Dinner in Evening ends on 8A, Peak hour (Peak time) starts on 3B (key clash at Evening to Peak time) and three of its tracks
                                    // have no cues, "Closer" is short, no duplicates, files all found, stems ready for 52 tracks.
                                    // CRATE_SHOT_FIXTURE=gig-fail (or =1 on a gig page; the GigCheckFail board): the same night with Sample track 12 in Party opener and in
                                    // Floor fillers ("1 track in two lists") and one file missing (C:/Sample/9.mp3).
                                    if fixture_on {
                                        let mk = |n: u8, key: &str, secs: f64| crate::gigs::ListTrack { record: [n; 16], title: format!("Sample track {n}"), artist: format!("Artist {n}"), key: key.into(), bpm: Some(124.0), secs: Some(secs), path: if fail && n == 9 { crate::gigs::FIXTURE_MISSING.to_string() } else { format!("C:/Sample/{n}.mp3") } };
                                        // the board's nine track lists: Warm-up (Doors and arrivals, Lunch background), Afternoon (Dinner quiet, Speeches and toasts), Evening
                                        // (Party opener, First dance set, Floor fillers), Peak time (Peak hour, Late melodic, Closer); long enough for their slot except Closer
                                        let big = 14400.0;
                                        for (slot, name, n) in [(0usize, "Doors and arrivals", 20u8), (0, "Lunch background", 21), (1, "Dinner quiet", 22), (1, "Speeches and toasts", 23)] {
                                            if let Ok(x) = st.add_list(id, slot, name) {
                                                let _ = st.add_tracks(x, &[mk(n, "8A", big)]);
                                            }
                                        }
                                        if fail {
                                            let _ = st.add_tracks(l, &[mk(12, "8A", 300.0)]);
                                        }
                                        if let Ok(x) = st.add_list(id, 2, "First dance set") {
                                            let _ = st.add_tracks(x, &[mk(24, "8A", big)]);
                                        }
                                        if let Ok(f) = st.add_list(id, 2, "Floor fillers") {
                                            if fail {
                                                let _ = st.add_tracks(f, &[mk(12, "8A", big), mk(9, "8A", big)]);
                                            } else {
                                                let _ = st.add_tracks(f, &[mk(25, "8A", big)]);
                                            }
                                        }
                                        if let Ok(ph) = st.add_list(id, 3, "Peak hour") {
                                            let recs: Vec<u8> = if after == "move" { vec![10, 13] } else { vec![10, 11, 12, 13] };
                                            let mut ts: Vec<crate::gigs::ListTrack> = recs.iter().map(|n| mk(*n, "3B", 3600.0)).collect();
                                            // the board's Peak hour reads Sample track 10, 11, 12, 13 even in the failing night, where track 12 is the duplicate in Party opener and Floor fillers only:
                                            // this row is a different record under the same title, so the check still reads "Party opener, Floor fillers" (GCF-034)
                                            if fail { for t in ts.iter_mut().filter(|t| t.title == "Sample track 12") { t.record = [112; 16]; } }
                                            let _ = st.add_tracks(ph, &ts);
                                            peak = Some(ph);
                                        }
                                        if let Ok(x) = st.add_list(id, 3, "Late melodic") {
                                            // GMV-009 (CRATE_SHOT_GIG_AFTER=move): the ticked Sample tracks 11 and 12 moved from Peak hour into Late melodic, order kept
                                            if after == "move" {
                                                let _ = st.add_tracks(x, &[mk(26, "3B", big), mk(11, "3B", 3600.0), mk(12, "3B", 3600.0)]);
                                                app.open_lists.insert(x);
                                            } else {
                                            let _ = st.add_tracks(x, &[mk(26, "3B", big)]);
                                            }
                                        }
                                        if let Ok(c) = st.add_list(id, 3, "Closer") {
                                            let _ = st.add_tracks(c, &[mk(14, "3B", 300.0), mk(15, "3B", 300.0), mk(16, "3B", 300.0), mk(17, "3B", 300.0)]);
                                        }
                                    }
                                    // CRATE_SHOT_EXPORT_GIG=1: the board's nine playlists (Doors and arrivals ... Closer), one track each, Party opener fourth
                                    if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() && std::env::var_os("CRATE_SHOT_FIXTURE").is_none() {
                                        for (i, (slot, name)) in [(0usize, "Doors and arrivals"), (0, "Lunch background"), (1, "Dinner quiet"), (2, "First dance set"), (2, "Floor fillers"), (3, "Peak hour"), (3, "Late melodic"), (3, "Closer")].into_iter().enumerate() {
                                            if let Ok(x) = st.add_list(id, slot, name) {
                                                if name != "Late melodic" {
                                                    app.export.what.gig_lists.insert(x);
                                                }
                                                let n = 20 + i as u8;
                                                let _ = st.add_tracks(x, &[crate::gigs::ListTrack { record: [n; 16], title: format!("Sample track {n}"), artist: format!("Artist {n}"), key: "8A".into(), bpm: Some(124.0), secs: Some(300.0), path: format!("C:/Sample/{n}.mp3") }]);
                                            }
                                        }
                                    }
                                    app.open_lists.insert(peak.unwrap_or(l));
                                    if add_board { app.open_lists.insert(l); }
                                    // CRATE_SHOT_EXPORT_GIG=1: the Export page with the sample gig opened in What and its track list ticked
                                    if std::env::var_os("CRATE_SHOT_EXPORT_GIG").is_some() {
                                        app.export.what.open.insert(id);
                                        app.export.what.gig_lists.insert(l);
                                    }
                                    // CRATE_SHOT_GIG_DIALOG=add opens the "+ Add songs" picker for this list
                                    if std::env::var("CRATE_SHOT_GIG_DIALOG").is_ok_and(|v| v == "add") {
                                        app.add_songs = Some(add_songs::AddSongs { list: l, gig: id, text: String::new(), rows: Vec::new(), queried: None });
                                    }
                                    // CRATE_SHOT_GIG_TICKS=1 ticks the second track and adds a second list; CRATE_SHOT_GIG_TICKMENU=1 also opens the right-click menu (CRATE_SHOT_GIG_TICKPICK=1: its list picker)
                                    if std::env::var_os("CRATE_SHOT_GIG_TICKS").is_some() {
                                        // the board's ticked tracks are in "Peak hour" (Sample tracks 10 to 13, 11 and 12 ticked), the list the fixture opens
                                        let pl = peak.unwrap_or(l);
                                        app.list_sel = Some((pl, vec![[11; 16], [12; 16]]));
                                        if std::env::var_os("CRATE_SHOT_GIG_TICKMENU").is_some() {
                                            app.tick_menu = Some((pl, egui::pos2(1223.0, 482.0), std::env::var_os("CRATE_SHOT_GIG_TICKPICK").is_some()));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // the Gigs library shows the selected past card in its right panel (GIG-035..039); the open-gig hooks pick the upcoming one
            // Export hooks (test renders): CRATE_SHOT_EXPORT_FORMAT=0..5 the format, _PRESETS=1 the Presets menu open, _FOLDER=1 a folder chosen (location Folder),
            // _STEMS=1 / _TAG=1 the Traktor options on
            if let Some(n) = std::env::var("CRATE_SHOT_EXPORT_FORMAT").ok().and_then(|v| v.parse::<usize>().ok()) {
                app.export.choose_format(n.min(5));
            }
            app.export.presets_open = std::env::var_os("CRATE_SHOT_EXPORT_PRESETS").is_some();
            if app.export.presets_open {
                // test renders only: the board's five saved presets ("5 of 6 saved")
                let how = [true, true, true, true, true, false, false];
                let mk = |name: &str, format: usize, loc: u8, all: bool| crate::export_presets::Preset { name: name.into(), format, loc, all, playlists: Vec::new(), gig_lists: Vec::new(), how };
                app.export.presets.items = vec![mk("Wedding USB for CDJs", 2, 1, false), mk("Traktor, all music", 0, 0, true), mk("Serato crates", 1, 0, false), mk("Mixxx weekly", 4, 0, true), mk("Folder backup", 5, 0, true)];
            }
            if std::env::var_os("CRATE_SHOT_EXPORT_FOLDER").is_some() {
                app.export.folder = Some(std::path::PathBuf::from(r"C:\GigExports\6 Dec"));
                if std::env::var_os("CRATE_SHOT_EXPORT_STICK").is_none() {
                    app.export.loc = export_page::Where::Folder;
                }
            }
            app.export.how.stems = std::env::var_os("CRATE_SHOT_EXPORT_STEMS").is_some();
            app.export.how.tag = std::env::var_os("CRATE_SHOT_EXPORT_TAG").is_some();
            if app.export.how.tag { app.export.format = 0; }
            // CRATE_SHOT_EXPORT_TAG=nocopy: the tag box on with "Copy the music files" off (EXP-049, the amber "needs copied files" note)
            if std::env::var("CRATE_SHOT_EXPORT_TAG").map_or(false, |v| v == "nocopy") { app.export.how.copy = false; }
            if std::env::var_os("CRATE_SHOT_EXPORT_COPY").is_some() { app.export.how.copy = false; if !app.export.how.tag { app.export.format = 1; } }
            if std::env::var_os("CRATE_SHOT_PAGE_EXPORT").is_some() {
                app.page = Page::Export;
            }
            // CRATE_SHOT_GIGCOPY_STATE=mid|done|partial: the Gig library copy card's three states (copying 84 of 212, copied 212 of 212, copied 208 of 212 with 4 not on disk)
            if let Ok(state) = std::env::var("CRATE_SHOT_GIGCOPY_STATE") {
                app.gig_copy = Some(crate::gigcopy::Job::sample(wed, &state));
            }
            app.gig_pick = Some(if std::env::var_os("CRATE_SHOT_GIG_OPEN").is_some() { wed } else { past });
            // CRATE_SHOT_GIG_PLAYED=1 (with CRATE_SHOT_GIG_LIST=1): the profile of the sample past gig, with a note
            if std::env::var_os("CRATE_SHOT_GIG_OPEN").is_some() {
                app.open_gigs = if past != 0 && std::env::var_os("CRATE_SHOT_GIG_TABS").is_some() { vec![wed, past] } else { vec![wed] };
                app.gig_view = Some(wed);
                // CRATE_SHOT_GIG_SLOTRENAME=1: the second slot's name is being renamed (GCF-024); CRATE_SHOT_GIG_SLOTMENU=1: its menu is open (GCF-031)
                if std::env::var_os("CRATE_SHOT_GIG_SLOTRENAME").is_some() {
                    app.slot_rename = Some(0);
                    app.slot_name = "Warm-up".to_string();
                    app.slot_focus = true;
                }
                if std::env::var_os("CRATE_SHOT_GIG_SLOTMENU").is_some() {
                    app.slot_menu = Some((2, egui::pos2(f32::NAN, 0.0)));
                }
            }
            if std::env::var_os("CRATE_SHOT_GIG_PLAYED").is_some() {
                if let Ok(mut st) = crate::gigs::Store::open(&app.dir) {
                    let _ = st.set_notes(past, "Floor full from 22:30. Slow start at the dinner. Three requests for older tracks; two were not in the library (now on the want list). First dance was a request.");
                }
                app.open_gigs = if wed != 0 { vec![wed, past] } else { vec![past] };
                app.gig_view = Some(past);
            }
            // GIG-014 (CRATE_SHOT_GIGS_TAB=1 with CRATE_SHOT_PAGE_GIGS=1): the Gigs library page with Library selected and the sample wedding's tab open beside it, not selected
            if std::env::var_os("CRATE_SHOT_GIGS_TAB").is_some() && wed != 0 {
                app.open_gigs = vec![wed];
            }
            // CRATE_SHOT_GIG_TEMPLATE=1: a saved template "Sample night" (two slots with times) beside the built-in Blank
            if std::env::var_os("CRATE_SHOT_GIG_TEMPLATE").is_some() {
                if let Ok(mut st) = crate::gigs::Store::open(&app.dir) {
                    let slots = vec![
                        crate::gigs::Slot { name: "Warm-up".into(), hours: Some(3.0), colour: 1, start: Some(720), end: Some(900) },
                        crate::gigs::Slot { name: "Peak time".into(), hours: Some(4.0), colour: 2, start: Some(1380), end: Some(180) },
                    ];
                    let _ = st.save_template("Sample night", &slots);
                }
            }
            // the board's saved templates (Wedding 15 h, Club night 6 h, Birthday 6 h): the Gigs library page and the New gig dialog (CRATE_SHOT_GIG_TEMPLATES=1 asks for them too)
            let tpl_fixture = std::env::var_os("CRATE_SHOT_LIBFIX").is_some() || std::env::var_os("CRATE_SHOT_GIG_TEMPLATES").is_some() || std::env::var("CRATE_SHOT_GIG_DIALOG").is_ok_and(|v| v == "new");
            if tpl_fixture {
                if let Ok(mut st) = crate::gigs::Store::open(&app.dir) {
                    let mk = |v: &[(&str, f64, u16, u16)]| -> Vec<crate::gigs::Slot> { v.iter().enumerate().map(|(i, (n, h, a, z))| crate::gigs::Slot { name: n.to_string(), hours: Some(*h), colour: i as u8 + 1, start: Some(*a), end: Some(*z) }).collect() };
                    let _ = st.save_template("Wedding", &mk(&[("Warm-up", 3.0, 720, 900), ("Afternoon", 4.0, 900, 1140), ("Evening", 4.0, 1140, 1380), ("Peak time", 4.0, 1380, 180)]));
                    let _ = st.save_template("Club night", &mk(&[("Opening", 2.0, 1260, 1380), ("Main", 2.0, 1380, 60), ("Closing", 2.0, 60, 180)]));
                    let _ = st.save_template("Birthday", &mk(&[("Arrival", 2.0, 1140, 1260), ("Party", 2.0, 1260, 1380), ("Late", 2.0, 1380, 1500 - 1440)]));
                }
            }
            // CRATE_SHOT_GIG_PASTLIST=1: the past gig (the basis in the New gig dialog) has a track list, so "Copy the track lists too" shows
            if std::env::var_os("CRATE_SHOT_GIG_PASTLIST").is_some() {
                if let Ok(mut st) = crate::gigs::Store::open(&app.dir) {
                    let _ = st.replace_slots(past, &[crate::gigs::Slot { name: "Sample slot A".into(), hours: Some(4.0), colour: 1, start: Some(1140), end: Some(1380) }]);
                    let _ = st.add_list(past, 0, "Sample list");
                }
            }
            // CRATE_SHOT_GIG_DIALOG=new|times|rules opens that dialog (anything else is "new")
            if let Some(v) = std::env::var_os("CRATE_SHOT_GIG_DIALOG") {
                match v.to_string_lossy().as_ref() {
                    "add" => {}
                    "times" => app.times_dlg = Some(gigs_page::TimesDlg { gig: wed, slot: 2, starts: if std::env::var("CRATE_SHOT_GIG_TIMES").is_ok_and(|v| v == "bad") { "25:99".into() } else { "19:00".into() }, ends: "23:30".into(), move_later: true }),
                    "rules" => app.rules_dlg = Some(rules::RulesDlg { gig: wed, slot: 2, name: String::new(), rule: match std::env::var("CRATE_SHOT_GIG_RULE").as_deref() { Ok("bad") => "bpm:>".to_string(), Ok(_) => "bpm:122-126 rating:>=3 genre:\"deep house\"".to_string(), Err(_) => String::new() }, queried: None, found: Default::default() }),
                    _ if tpl_fixture => {
                        // the board's New gig dialog: Wedding picked, the details "Sample party", "20 Dec", "Sample venue"
                        let mut n = gigs_page::NewGig::new(None);
                        n.basis = 0;
                        n.name = "Sample party".into();
                        n.date = "20 Dec".into();
                        n.venue = "Sample venue".into();
                        app.new_gig = Some(n);
                    }
                    _ => app.new_gig = Some(gigs_page::NewGig::new(Some(past))),
                }
            }
            // the saved template shows in the New gig dialog (its Basis list), so the template hook opens it
            else if std::env::var_os("CRATE_SHOT_GIG_TEMPLATE").is_some() {
                app.new_gig = Some(gigs_page::NewGig::new(Some(past)));
            }
        }
        // screenshot hook: CRATE_SHOT_SCAN=<a COPY of a collection.nml> starts the Import page's check at once
        if let Some(f) = std::env::var_os("CRATE_SHOT_SCAN") {
            let handle = app.library.as_ref().ok().map(|l| l.handle.clone());
            app.import_from = import_page::Src::Traktor; // a Traktor check: the Traktor card is the selected one (IMP-059/060/070)
            app.stage = Stage::Reading(ScanJob::start_known(std::path::Path::new(&f), PathMap::new(), handle));
        }
        // screenshot hooks: CRATE_SHOT_SERATO=<a COPY of a _Serato_ folder>, CRATE_SHOT_OTHER=<a list or rekordbox XML file>
        for (var, src, reader) in [("CRATE_SHOT_SERATO", import_page::Src::Serato, crate::other_import::read_serato as fn(&std::path::Path) -> Result<crate::mixxx_import::Mixxx, String>), ("CRATE_SHOT_OTHER", import_page::Src::Other, crate::other_import::read)] {
            if let Some(f) = std::env::var_os(var) {
                let handle = app.library.as_ref().ok().map(|l| l.handle.clone());
                app.import_from = src;
                app.other_file = Some(std::path::PathBuf::from(&f));
                app.stage = Stage::ReadingMixxx(crate::mixxx_import::Job::start_with(std::path::Path::new(&f), handle, reader));
            }
        }
        // screenshot hook: CRATE_SHOT_IMPORT_CHECK=<usb|rekordbox|virtualdj|serato|mixxx|traktor> shows the Check panel of that source with the board's sample facts
        // (3,311 songs, 1,258 already in Crate, 14 lists); nothing is read
        if std::env::var("CRATE_SHOT_IMPORT_CHECK").as_deref() == Ok("traktor") {
            // the Traktor check reads the repository's sample collection (22 songs) for real
            let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
            let handle = app.library.as_ref().ok().map(|l| l.handle.clone());
            app.import_from = import_page::Src::Traktor;
            app.stage = Stage::Reading(ScanJob::start_known(&nml, PathMap::new(), handle));
        }
        if let Some(v) = std::env::var("CRATE_SHOT_IMPORT_CHECK").ok().filter(|v| v != "traktor") {
            let src = match v.as_str() {
                "rekordbox" => import_page::Src::Rekordbox,
                "virtualdj" => import_page::Src::VirtualDj,
                "serato" => import_page::Src::Serato,
                "mixxx" => import_page::Src::Mixxx,
                "other" => import_page::Src::Other,
                "traktor-board" => import_page::Src::Traktor, // IMP-031: the board's Traktor lists (CRATE_SHOT_IMPORT_CHECK=traktor-board)
                _ => import_page::Src::Usb,
            };
            // the board's lists of that source with their counts (IMP-028..030, 032..034); the counts are filler paths, nothing is read
            let board: &[(&str, usize)] = match v.as_str() {
                "rekordbox" => &[("Warm-up", 320), ("Peak", 540), ("Weddings", 288), ("Radio", 150), ("Archive", 1980)],
                "virtualdj" => &[("Favourites", 188), ("Latin", 412), ("Disco", 276), ("Requests", 94)],
                "serato" => &[("Warm-up", 342), ("Peak", 410), ("Open format", 520), ("Weddings", 238), ("Hip hop", 1016)],
                "mixxx" => &[("Hot", 160), ("Chill", 140), ("Last gig", 72)],
                "other" => &[("gig-list.m3u8", 64)],
                "traktor-board" => &[("Club nights", 380), ("Residency", 296), ("Warm-up", 210), ("Radio", 124), ("Archive", 1402)],
                _ => &[("Doors and arrivals", 112), ("Dinner quiet", 96), ("Party opener", 140), ("First dance set", 88), ("Floor fillers", 210), ("Peak hour", 260), ("Closer", 44), ("Warm-up", 254)],
            };
            let lists: Vec<crate::mixxx_import::List> = board.iter().map(|(n, c)| crate::mixxx_import::List { name: n.to_string(), paths: vec![String::new(); *c], ..Default::default() }).collect();
            let data = crate::mixxx_import::Mixxx { label: String::new(), tracks: (0..3311).map(|_| Default::default()).collect(), playlists: lists, crates: Vec::new(), ..Default::default() };
            let grid_diffs = (0..151).map(|i| ([i as u8; 16], format!("Song {i}"), "120.0".to_string(), "121.0".to_string())).collect();
            app.import_from = src;
            // CRATE_SHOT_IMPORT_INPLACE=1: "Use the files where they are" is picked (IMP-040: the USB note); CRATE_SHOT_SOURCES_FOUND=1: Traktor and Mixxx count as installed (IMP-016/018)
            app.mixxx_opts.in_place = std::env::var_os("CRATE_SHOT_IMPORT_INPLACE").is_some();
            // CRATE_SHOT_IMPORT_LISTS=none | one: the state after the clicks of IMP-024 / IMP-027, made with the page's own `click_list`:
            // none = "Everything" unticked (every list off); one = the second list clicked while "Everything" is ticked (only it stays ticked)
            {
                let names: Vec<String> = board.iter().map(|(n, _)| n.to_string()).collect();
                match std::env::var("CRATE_SHOT_IMPORT_LISTS").as_deref() {
                    Ok("none") => import_page::click_list(&mut app.mixxx_opts.lists_off, &names, None),
                    Ok("one") => import_page::click_list(&mut app.mixxx_opts.lists_off, &names, names.get(1).map(|s| s.as_str())),
                    _ => {}
                }
            }
            if std::env::var_os("CRATE_SHOT_SOURCES_FOUND").is_some() {
                app.traktor_found = true;
                app.mixxx_found = true;
            }
            app.stage = Stage::ReportMixxx(Box::new(crate::mixxx_import::Report { data, source: std::path::PathBuf::from("E:\\"), already: 1258, different: 226, grid_diffs, cues_diff: 390, lists_shared: 2 }));
        }
        // screenshot hook: CRATE_SHOT_SETUP_COPY=mid|done (with CRATE_SHOT_PAGE_SETUP=1 and CRATE_SHOT_SETUP_STEP=5) shows step 6 with the board's sample copy:
        // mid = 1,284 of 3,311 tracks, 38.2 of 98.4 GB, a USB waiting; done = all 3,311 verified
        if let Ok(v) = std::env::var("CRATE_SHOT_SETUP_COPY") {
            use std::sync::atomic::Ordering::Relaxed;
            let done = v == "done";
            let st = crate::setup_copy::State { total_tracks: 3311, total_bytes: 105_656_195_482, ..Default::default() };
            st.verified.store(if done { 3311 } else { 1284 }, Relaxed);
            st.bytes_done.store(if done { 105_656_195_482 } else { 41_016_937_677 }, Relaxed);
            st.active_ms.store(2_190_000, Relaxed);
            st.finished.store(done, Relaxed);
            if !done {
                *st.waiting.lock().unwrap() = Some("Gig stick".to_string());
            }
            app.setup.copy = Some(std::sync::Arc::new(st));
        }
        // screenshot hooks (IS7-022, MSH-058): the state after "Open the Library" and after a Mashup render
        // CRATE_SHOT_VIEW=system draws the System board's sheet in the main area; a page with no side panels keeps the rest of the shell as on the board
        if std::env::var("CRATE_SHOT_VIEW").as_deref() == Ok("system") {
            app.page = Page::Home;
        }
        if std::env::var_os("CRATE_SHOT_SETUP_OPENED").is_some() {
            app.setup_open_library();
        }
        if std::env::var_os("CRATE_SHOT_MASHUP_LIBRARY").is_some() {
            mashup_page::shot_render_into_library(&mut app);
        }
        if std::env::var_os("CRATE_SHOT_GRIDS_ASK").is_some() {
            app.mixxx_opts.grids = crate::mixxx_import::GridChoice::Ask;
        }
        // screenshot hook: CRATE_SHOT_MIXXX=<a COPY of a mixxxdb.sqlite> picks Mixxx and starts its check at once
        if let Some(f) = std::env::var_os("CRATE_SHOT_MIXXX") {
            let handle = app.library.as_ref().ok().map(|l| l.handle.clone());
            app.import_from = import_page::Src::Mixxx; app.mixxx_file = Some(std::path::PathBuf::from(&f));
            app.stage = Stage::ReadingMixxx(crate::mixxx_import::Job::start(std::path::Path::new(&f), handle));
        }
        // test renders do not analyse unless asked (CRATE_ANALYSE=1)
        if app.shot.is_none() || std::env::var_os("CRATE_ANALYSE").is_some() {
            app.analysis = app.library.as_ref().ok().map(|l| crate::analysis::Job::start(l.dir.join(crate::library::DB_NAME), l.handle.clone()));
        }
        // CRATE_SHOT_REAL_PAGE=gigs|newgig|export|recordings: opens that page on the library as it is, no made-up data (real-data runs)
        if app.shot.is_some() {
            match std::env::var("CRATE_SHOT_REAL_PAGE").as_deref() {
                Ok("gigs") => app.page = Page::Gigs,
                Ok("newgig") => { app.page = Page::Gigs; app.new_gig = Some(gigs_page::NewGig::new(None)); }
                Ok("realgig") => {
                    // one gig made from the library's own songs (no made-up tracks); the gig view opens on it
                    let tracks = app.library.as_ref().ok().map(|l| add_songs::real_tracks(l)).unwrap_or_default();
                    if let Ok(mut st) = crate::gigs::Store::open(&app.dir) {
                        let blank = crate::gigs::templates().remove(0);
                        if let Ok(id) = st.create_from_template(&blank) {
                            let _ = st.set_details(id, "Real test gig", Some("2026-12-20"), "");
                            if let Ok(l) = st.add_list(id, 0, "Real songs") { let _ = st.add_tracks(l, &tracks); }
                            app.gig_list = st.list().unwrap_or_default();
                            app.gigs = Some(st);
                            app.page = Page::Gigs;
                            app.open_gig(id);
                            if std::env::var_os("CRATE_SHOT_REAL_EXPORT").is_some() { app.page = Page::Export; }
                        }
                    }
                }
                Ok("export") => app.page = Page::Export,
                Ok("recordings") => app.page = Page::Recordings,
                _ => {}
            }
        }
        app
    }

    fn load_tree(&mut self) {
        if let Ok(l) = &self.library {
            self.tree = if self.shot.is_some() && crate::board_sample::on() { crate::board_sample::tree() } else { l.handle.playlist_tree().unwrap_or_default() };
        }
    }

    /// A click in the tree: the table shows that list (a folder: every list under it; a smart list: its rule).
    fn select(&mut self, node: &PlaylistNode) {
        self.quick = 0;
        self.selected = Some(node.id);
        self.table.scope = match (node.kind, &node.rule) {
            (PlaylistKind::Smart, Some(rule)) if !rule.trim().is_empty() => Scope::Rule(rule.clone()),
            _ => Scope::Playlist(node.id),
        };
        if let Some(s) = &self.source {
            self.table.reset(s.as_ref());
        }
    }

    fn select_all(&mut self) {
        self.quick = 0;
        self.selected = None;
        self.table.scope = Scope::All;
        if let Some(s) = &self.source {
            self.table.reset(s.as_ref());
        }
    }

    /// A fixed row of the Library tree: 1 Missing files, 2 Recently added, 3 Inbox: new arrivals.
    fn select_quick(&mut self, q: u8) {
        self.quick = q;
        self.selected = None;
        if q == 3 {
            return;
        }
        self.table.scope = Scope::Rule(if q == 1 { "missing:yes".to_string() } else { "added:7d".to_string() });
        if let Some(s) = &self.source {
            self.table.reset(s.as_ref());
        }
    }

    pub(super) fn pending_arrivals(&self, ui: &egui::Ui) -> Vec<crate::inbox::Arrival> {
        let raw = self.arrivals(ui);
        crate::inbox::pending(&raw, &self.inbox_triage)
    }

    fn apply_inbox_hide_filter(&mut self) {
        if self.quick != 3 && self.inbox_triage.hide_from_library {
            let dir = &self.dir;
            self.table.rows.retain(|r| {
                r.path
                    .as_deref()
                    .map_or(true, |p| !crate::inbox::is_inbox_path(dir, p))
            });
        }
    }

    /// --screenshot: ask for a repaint every frame (an idle window would never get there), save the picture after 60 frames, then close.
    fn shot_step(&mut self, ctx: &egui::Context) {
        let Some(s) = self.shot.as_mut() else { return };
        ctx.request_repaint();
        s.frames += 1;
        if s.frames >= 60 && !s.requested {
            s.requested = true;
            let (path, done) = (s.path.clone(), s.done.clone());
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for c in &img.pixels {
                    bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = im.save(&path);
                }
                done.store(true, std::sync::atomic::Ordering::SeqCst);
            });
        }
        if s.done.load(std::sync::atomic::Ordering::SeqCst) || s.frames > 600 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Another window wrote, or Combine Link imported into the shared SQLite DB: refresh visible rows, tree, counts, and cached views.
    /// Not while this window is importing (its own writes would fire it every poll).
    fn follow_other_windows(&mut self, ctx: &egui::Context) {
        let importing = matches!(self.stage, Stage::Importing(_));
        let (db_changed, link_changed) = match self.poller.as_mut() {
            Some(p) => {
                p.set_focused(ctx.input(|i| i.focused));
                (p.changed(), p.link_changed())
            }
            None => (false, false),
        };
        let link_sig = if link_changed {
            self.link_watcher.force_check()
        } else {
            self.link_watcher.poll()
        };
        if importing {
            return;
        }
        if let Some(sig) = link_sig {
            self.reload_after_link_import(&sig);
            return;
        }
        if self.rec_watcher.as_mut().is_some_and(|w| w.changed()) {
            recordings_page::invalidate_cache();
            if let Ok(lib) = &self.library {
                let h = lib.handle.clone();
                let d = self.dir.clone();
                let c = ctx.clone();
                std::thread::spawn(move || {
                    if crate::recordings::ingest_new_recordings(&d, &h) > 0 {
                        c.request_repaint();
                    }
                });
            }
        }
        if !db_changed {
            return;
        }
        let Some(src) = self.source.as_ref() else { return };
        let (a, b) = self.visible;
        if !self.table.refresh_visible(src.as_ref(), a, b) {
            self.table.reload_keep(src.as_ref());
            self.all_total = src.count(&combine_library::api::Filter::default()).ok();
            self.load_tree();
        }
    }

    fn reload_after_link_import(&mut self, sig: &crate::sync_bridge::LinkImportSignal) {
        self.load_tree();
        if let Some(src) = self.source.as_ref() {
            self.table.reload_keep(src.as_ref());
            self.all_total = src.count(&combine_library::api::Filter::default()).ok();
        }
        self.covers.clear();
        self.grouped = crate::grouped::Groups::new();
        self.footer = None;
        self.quick_counts = None;
        self.tags = None;
        self.gigs = None;
        self.gig_list.clear();
        self.gig_fixes = None;
        self.gig_check = None;
        self.export.invalidate_gigs_cache();
        if let Ok(lib) = &self.library {
            let _ = self.browser.refresh(&lib.handle, &mut self.table);
        }
        self.link_notice = Some((std::time::Instant::now(), sig.notice_text()));
    }

    /// The MyTag panel (the approved Organise board): groups of tag chips; a tap tags the picked songs, an Alt-click filters the table by the tag,
    /// and the box at the top follows what is typed.
    fn mytag_ui(&mut self, ui: &mut egui::Ui) {
        let Ok(lib) = &self.library else { return };
        let h = lib.handle.clone();
        let picked: Vec<[u8; 16]> = self.picked.iter().copied().collect();
        if self.tags.is_none() {
            self.tags = crate::mytag::load(&h, &picked).ok();
        }
        let mut reload_table = false;
        let before = self.tag_text.clone();
        let mut shown: Option<Vec<(i64, i64)>> = None;
        if self.tag_text != before {
            if let Some(p) = &self.tags {
                shown = Some(crate::mytag::typed(&mut self.table, &p.groups, &self.tag_text));
            }
            reload_table = true;
        } else if !self.tag_text.is_empty() {
            if let Some(p) = &self.tags {
                shown = Some(crate::mytag::typed(&mut self.table, &p.groups, &self.tag_text));
            }
        }
        let mut tapped: Option<(i64, crate::mytag::Have, bool, String, String)> = None;
        let mut add: Option<(Option<i64>, String)> = None;
        if let Some(p) = &self.tags {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if p.groups.iter().all(|g| g.tags.is_empty()) {
                    empty_state::empty_box(ui, "No tags yet");
                }
                let n_groups = p.groups.len();
                for (gi, g) in p.groups.iter().enumerate() {
                    // the board has no group heading over a single group (ORG-017)
                    if n_groups > 1 {
                        ui.label(RichText::new(&g.name).size(11.0).color(theme::GREY));
                    }
                    ui.horizontal_wrapped(|ui| {
                        for t in &g.tags {
                            if let Some(s) = &shown {
                                if !s.contains(&(g.id, t.id)) {
                                    continue;
                                }
                            }
                            let have = p.have.get(&t.id).copied().unwrap_or(crate::mytag::Have::None);
                            let colour = t.colour_rgb.map(|c| egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)).unwrap_or(egui::Color32::from_rgb(0x4C, 0x9A, 0xFF));
                            let on = have != crate::mytag::Have::None;
                            let filtering = self.table.tag_filter.contains(&crate::mytag::term(&g.name, &t.name));
                            let label = RichText::new(format!("{}{}", t.name, if have == crate::mytag::Have::Some { " ·" } else { "" })).size(12.0);
                            let b = egui::Button::new(label)
                                .min_size(egui::vec2(0.0, 28.0)).corner_radius(14.0)
                                .fill(if on { colour.gamma_multiply(0.25) } else { egui::Color32::TRANSPARENT })
                                .stroke(egui::Stroke::new(if filtering { 2.0 } else { 1.0 }, if on || filtering { colour } else { egui::Color32::from_rgb(0x3A, 0x3F, 0x48) }));
                            let r = ui.add(b);
                            if r.clicked() {
                                let alt = ui.input(|i| i.modifiers.alt);
                                tapped = Some((t.id, have, alt, g.name.clone(), t.name.clone()));
                            }
                        }
                        if ui.add(egui::Button::new("+").min_size(egui::vec2(0.0, 28.0)).corner_radius(14.0)).clicked() {
                            add = Some((Some(g.id), String::new()));
                        }
                        if gi + 1 == n_groups && ui.add(egui::Button::new("+ Tag group").min_size(egui::vec2(0.0, 28.0)).corner_radius(14.0)).clicked() {
                            add = Some((None, String::new()));
                        }
                    });
                }
                // the board's "+" next to "+ Tag group": it adds a tag to a group; with no group yet it starts the first group (a tag needs one)
                ui.horizontal(|ui| {
                    if p.groups.is_empty() && ui.small_button("+").on_hover_text("A tag lives in a group: this starts the first group").clicked() {
                        add = Some((None, String::new()));
                    }
                    if p.groups.is_empty() && ui.small_button("+ Tag group").clicked() {
                        add = Some((None, String::new()));
                    }
                });
            });
        }
        if let Some(a) = add {
            self.new_tag = Some(a);
        }
        if let Some((group, text)) = self.new_tag.as_mut() {
            let r = ui.add(egui::TextEdit::singleline(text));
            r.request_focus();
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let res = match group {
                    Some(g) => crate::mytag::add_tag(&h, *g, text).map(|_| ()),
                    None => crate::mytag::add_group(&h, text, false).map(|_| ()),
                };
                self.tag_note = res.err();
                self.new_tag = None;
                self.tags = None;
            } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.new_tag = None;
            }
        }
        if let Some((tag, have, alt, g, name)) = tapped {
            if alt {
                crate::mytag::alt_click(&mut self.table, &g, &name);
                reload_table = true;
            } else {
                self.tag_note = crate::mytag::tap(&h, tag, &picked, have).err();
                self.tags = None;
                if !self.table.tag_filter.is_empty() || self.table.typed_tag.is_some() {
                    reload_table = true;
                }
            }
        }
        if let Some(n) = &self.tag_note {
            ui.label(RichText::new(n).size(11.0).color(egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)));
        }
        if reload_table {
            if let Some(s) = &self.source {
                self.table.reset(s.as_ref());
            }
        }
    }

    fn status_line(&self) -> String {
        match &self.library {
            Ok(l) => match l.handle.status() {
                Ok(s) => format!("Library {}  ·  {} tracks  ·  schema {}  ·  {}", l.dir.display(), s.records, s.schema, crate::sync_bridge::sync_status(&l.dir, crate::sync_bridge::current_seq())),
                Err(e) => format!("Library {}  ·  status unavailable ({e:?})", l.dir.display()),
            },
            Err(e) => format!("No library open: {e}"),
        }
    }
}

impl eframe::App for CrateApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // CRATE_PERF=1: print how long the first frames' UI took (ms) and any frame over 100 ms ("SLOW") to stderr
        if std::env::var_os("CRATE_PERF").is_none() {
            return self.ui_inner(ui, frame);
        }
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let t = std::time::Instant::now();
        self.ui_inner(ui, frame);
        let (ms, n) = (t.elapsed().as_secs_f64() * 1000.0, N.fetch_add(1, Ordering::Relaxed) + 1);
        if n <= 3 || ms > 100.0 {
            eprintln!("CRATE_PERF page={:?} frame={n} ui={ms:.1} ms{}{}", self.page, if n == 1 { " first" } else { "" }, if ms > 100.0 { " SLOW" } else { "" });
        }
    }
}

impl CrateApp {
    fn ui_inner(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _status = self.status_line();
        self.follow_other_windows(ui.ctx());
        if matches!(self.page, Page::Library | Page::Gigs | Page::Export | Page::Import) && ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::B)) {
            self.toggle_panel();
        }
        let mut perf = false;
        if let Ok(l) = &self.library {
            perf = l.handle.status().map(|s| s.performance_mode).unwrap_or(false);
            if self.shot.is_none() || std::env::var("CRATE_SHOT_PRELISTEN_STATE").as_deref() != Ok("locked") {
                self.pre.gig_lock.store(perf, std::sync::atomic::Ordering::Relaxed);
            }
        }
        // CRATE_SHOT_LIVE shows the "DECKS live" pill in a screenshot; in the app it shows only while DECKS (or legacy Harvesta) really is live
        let live = perf || std::env::var_os("CRATE_SHOT_LIVE").is_some();
        let pause_while_decks = live && crate::prefs_store::Prefs::load(&self.dir).on("while_playing", true);
        crate::soulseek::client().sync_decks_playback_pause(pause_while_decks);
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("decks-live"), perf));
        if let Some(a) = &self.analysis {
            // heavy jobs pause while DECKS plays; the Preferences switch "While DECKS is playing" is on by default
            a.paused.store(pause_while_decks, std::sync::atomic::Ordering::Relaxed);
        }
        let lib_dir = self.dir.display().to_string();
        egui::Panel::top("top").exact_size(40.0).frame(egui::Frame::new().fill(theme::BOARD_BAR).inner_margin(egui::Margin::symmetric(8, 2))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                // Crate brand mark: compact vector crate icon
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                let p = ui.painter();
                p.rect(
                    r,
                    3.0,
                    theme::ACCENT_FILL,
                    egui::Stroke::new(1.0, theme::ACCENT_LINE),
                    egui::StrokeKind::Inside,
                );
                p.line_segment(
                    [egui::pos2(r.left() + 3.0, r.top() + 5.5), egui::pos2(r.right() - 3.0, r.top() + 5.5)],
                    egui::Stroke::new(1.2, theme::ACCENT),
                );
                p.line_segment(
                    [egui::pos2(r.left() + 3.0, r.top() + 10.5), egui::pos2(r.right() - 3.0, r.top() + 10.5)],
                    egui::Stroke::new(1.2, theme::ACCENT_TEXT),
                );
                p.rect_filled(
                    egui::Rect::from_center_size(r.center(), egui::vec2(4.0, 2.5)),
                    1.0,
                    theme::ACCENT,
                );
                {
                    // the board's wordmark: weight 300, 15 px, 0.2 px letter spacing
                    let mut job = egui::text::LayoutJob::default();
                    let mut tf = egui::TextFormat::simple(egui::FontId::new(15.0, egui::FontFamily::Name(crate::inter::LIGHT_FAMILY.into())), theme::TEXT);
                    tf.extra_letter_spacing = 0.2;
                    job.append("Crate", 0.0, tf);
                    ui.label(job);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(12.0);
                    if ui.add(egui::Button::new(RichText::new("Open DECKS").size(12.0)).corner_radius(8.0)).clicked() {
                        launch_decks();
                    }
                    ui.label(RichText::new(format!("Library \u{00B7} {lib_dir}")).size(11.0).color(theme::GREY))
                        .on_hover_text("Current library folder (change in Prefs)");
                    if let Some(Some(rec_path)) = ui.ctx().data_mut(|d| d.get_temp::<Option<std::path::PathBuf>>(egui::Id::unique("crate_open_recording"))) {
                        ui.ctx().data_mut(|d| d.remove_temp::<Option<std::path::PathBuf>>(egui::Id::unique("crate_open_recording")));
                        let _ = rec_path;
                        self.page = Page::Library;
                    }
                    if ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::unique("crate_nav_missing"))).unwrap_or(false) {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("crate_nav_missing"), false));
                        self.table.search = "missing:yes".to_string();
                        self.page = Page::Library;
                    }
                    if let Some((at, notice)) = &self.link_notice {
                        if at.elapsed() < std::time::Duration::from_secs(12) {
                            egui::Frame::new()
                                .fill(theme::OK_FILL)
                                .stroke(egui::Stroke::new(1.0, theme::OK_LINE))
                                .corner_radius(10.0)
                                .inner_margin(egui::Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(notice).size(11.0).color(theme::OK_TEXT));
                                });
                        } else {
                            self.link_notice = None;
                        }
                    }
                    if live {
                        egui::Frame::new().fill(theme::DANGER_FILL).stroke(egui::Stroke::new(1.0, theme::DANGER_LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                            // EXP-002 / REC-002: the dot is first on screen; the bar lays out right to left, so the text is added first
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                ui.label(RichText::new("DECKS live \u{00B7} heavy jobs paused").size(11.0).color(theme::WARN_TEXT));
                                let (dr, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                                ui.painter().circle_filled(dr.center(), 3.5, theme::DANGER_LINE);
                            });
                        });
                    }
                });
            });
        });
        // the footer (36 px): the last import at the left, the pre-listen at the right (Main board)
        if self.footer.as_ref().map_or(true, |f| f.0.elapsed() > std::time::Duration::from_secs(5)) {
            let db = self.dir.join(crate::library::DB_NAME);
            let mut li = self.library.as_ref().ok().and_then(|l| l.handle.list_import_runs().ok()).and_then(crate::last_import::latest);
            let mut unv = crate::lib_facts::counts(&db).0;
            let mut sample_stamp = false;
            if self.shot.is_some() && (std::env::var_os("CRATE_SHOT_LASTIMPORT").is_some() || std::env::var_os("CRATE_SHOT_FOOTER").is_some() || (std::env::var_os("CRATE_SHOT_FIXTURE").is_some() && self.page == Page::GetMusic)) {
                // test render: the same sample import as Home's Last import card
                li = Some(crate::last_import::LastImport { finished_ms: 1_795_784_520_000, done: 3311, of: 3311, skipped: 0, backup: true });
                unv = 14;
                sample_stamp = true; // the board's sample date is a fixed text, not this machine's time zone (GET-006)
            }
            let total_records = self
                .library
                .as_ref()
                .ok()
                .and_then(|l| l.handle.status().ok())
                .map(|s| s.records.max(0) as u64)
                .unwrap_or(0);
            let sync_txt = self
                .library
                .as_ref()
                .ok()
                .map(|l| crate::sync_bridge::sync_status(&l.dir, crate::sync_bridge::current_seq()))
                .unwrap_or_default();
            let (l1, l2) = match li {
                Some(li) => (
                    format!("Import done: {} of {} tracks, {} skipped, {} marked unverified", thousands(li.done), thousands(li.of), li.skipped, unv),
                    if li.backup { format!("Backup made before import \u{00B7} {}", if sample_stamp { "27 Nov 13:02".to_string() } else { crate::last_import::stamp(li.finished_ms) }) } else { String::new() },
                ),
                None if total_records > 0 => (
                    format!(
                        "{} {} in library  \u{00B7}  {}",
                        thousands(total_records),
                        if total_records == 1 { "track" } else { "tracks" },
                        sync_txt
                    ),
                    String::new(),
                ),
                None => (format!("No import yet  \u{00B7}  {sync_txt}"), String::new()),
            };
            self.footer = Some((std::time::Instant::now(), l1, l2));
        }
        let (foot1, foot2) = self.footer.as_ref().map(|f| (f.1.clone(), f.2.clone())).unwrap_or_default();
        egui::Panel::bottom("status").exact_size(36.0).frame(egui::Frame::new().fill(theme::BOARD_BAR).inner_margin(egui::Margin::symmetric(8, 2))).show(ui, |ui| {
            let full = ui.max_rect();
            let right_resp = ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(full)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                |ui| {
                    self.pre.bar(ui);
                },
            );
            let player_left = right_resp.response.rect.left();
            let left_right = (player_left - 16.0).clamp(full.left(), full.right());
            let left = egui::Rect::from_min_max(full.min, egui::pos2(left_right, full.bottom()));
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(left)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.set_clip_rect(left.intersect(ui.clip_rect()));
                    if foot1.starts_with("Import done") {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, egui::Color32::from_rgb(0x5C, 0xC9, 0x8A));
                    }
                    ui.add(egui::Label::new(RichText::new(foot1.as_str()).size(11.0).color(theme::TEXT_2)).truncate());
                    if !foot2.is_empty() && ui.available_width() > 24.0 {
                        ui.add(egui::Label::new(RichText::new(foot2.as_str()).size(11.0).color(theme::GREY)).truncate());
                    }
                },
            );
        });
        self.rail_ui(ui);
        if self.page == Page::Recordings {
            egui::Panel::left("tree").exact_size(260.0).frame(egui::Frame::new().fill(theme::BOARD_PANEL).inner_margin(8.0)).show(ui, |ui| {
                let full = ui.max_rect();
                ui.painter().vline(full.right() + 8.0 - 0.5, full.y_range().expand(8.0), egui::Stroke::new(1.0, theme::BOARD_LINE));
                self.recordings_list_ui(ui);
            });
        }
        // the board draws the one-gig view and the profile full width: the tree belongs to the library tab only
        if self.page == Page::Gigs && self.gig_view.is_none() {
            egui::Panel::left("gigs-tree").exact_size(240.0).frame(egui::Frame::new().fill(theme::BOARD_PANEL).inner_margin(8.0)).show(ui, |ui| {
                let full = ui.max_rect();
                ui.painter().vline(full.right() + 8.0 - 0.5, full.y_range().expand(8.0), egui::Stroke::new(1.0, theme::BOARD_LINE));
                self.gigs_tree_ui(ui);
            });
        }
        if self.page == Page::Library && self.tree_open {
        egui::Panel::left("tree").exact_size(250.0).frame(egui::Frame::new().fill(theme::BOARD_PANEL).inner_margin(8.0)).show(ui, |ui| {
            let full = ui.max_rect();
            ui.painter().vline(full.right() + 8.0 - 0.5, full.y_range().expand(8.0), egui::Stroke::new(1.0, theme::BOARD_LINE));
            self.library_tabs_ui(ui, false);
            ui.add_space(8.0);
            ui.label(RichText::new("LIBRARY").size(11.0).extra_letter_spacing(0.4).color(theme::GREY));
            let mut picked: Option<Option<PlaylistNode>> = None;
            if self.quick_counts.map_or(true, |c| c.0.elapsed() > std::time::Duration::from_secs(5)) {
                let missing = crate::lib_facts::counts(&self.dir.join(crate::library::DB_NAME)).1;
                let recent = self.source.as_ref().and_then(|s| s.count(&combine_library::api::Filter { canonical: Some("added:7d".into()), ..Default::default() }).ok()).unwrap_or(0);
                self.quick_counts = Some((std::time::Instant::now(), missing, recent));
            }
            let (_, missing, recent) = self.quick_counts.unwrap_or((std::time::Instant::now(), 0, 0));
            let inbox = self.pending_arrivals(ui).len() as u64;
            let mut quick: Option<u8> = None;
            if tree_row(ui, self.selected.is_none() && self.quick == 0, "\u{266A}", "All tracks", self.all_total, 0, None) {
                picked = Some(None);
            }
            if tree_row(ui, self.quick == 3, "\u{2193}", "Inbox: new arrivals", Some(inbox), 0, None) {
                quick = Some(3);
            }
            if tree_row(ui, self.quick == 1, "!", "Missing files", Some(missing), 0, None) {
                quick = Some(1);
            }
            if tree_row(ui, self.quick == 2, "\u{25F7}", "Recently added", Some(recent), 0, None) {
                quick = Some(2);
            }
            if !crate::board_sample::on()
                && tree_row(ui, self.dup_dlg.is_some(), "\u{2263}", "Find duplicates\u{2026}", None, 0, None)
            {
                self.open_duplicates_dialog(ui.ctx());
            }
            ui.add_space(6.0);
            ui.label(RichText::new("PLAYLISTS").size(11.0).extra_letter_spacing(0.4).color(theme::GREY));
            // LIB-012: the gig lists live under their own row (no count); it opens the Gigs page
            if tree_row(ui, false, "\u{25B8}", "Gigs", None, 0, None) {
                self.page = Page::Gigs;
            }
            // CRATE_SHOT_BOARD (LIB-013, 014): the two gig lists the board shows under Gigs
            if self.shot.is_some() && crate::board_sample::on() {
                tree_row(ui, false, "\u{2261}", "6 Dec warm-up", Some(42), 2, None);
                tree_row(ui, false, "\u{2261}", "6 Dec peak", Some(38), 2, None);
            }
            if self.tree.is_empty() {
                ui.label(RichText::new("No playlists yet").size(11.0).color(theme::GREY));
            }
            if let Some(q) = quick {
                self.select_quick(q);
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                tree_ui(ui, &self.tree, None, self.selected, &mut picked);
                // LIB-017..019: other computers' libraries are not reachable yet; drawn as the board has them, dimmed, doing nothing
                ui.add_space(6.0);
                let sample = self.shot.is_some() && crate::board_sample::on();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("OTHER DEVICES").size(11.0).extra_letter_spacing(0.4).color(theme::GREY));
                    if self.shot.is_none() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new("CDJ\u{2026}").size(10.0).color(theme::GREY)).frame(false))
                                .on_hover_text("Inspect CDJ dbserver metadata over Pro DJ Link")
                                .clicked()
                            {
                                self.remote_browse.open_cdj_inspector(None);
                            }
                        });
                    }
                });
                if sample {
                    for (name, count, online) in [("Mini PC", Some("4,020"), true), ("Carbon", Some("2,870"), true), ("Gig laptop", None, false)] {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.circle_filled(egui::pos2(rect.left() + 12.0, rect.center().y), 3.5, if online { theme::OK } else { theme::GREY });
                        p.text(egui::pos2(rect.left() + 26.0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), if online { theme::TEXT_2 } else { theme::GREY.gamma_multiply(0.7) });
                        p.text(egui::pos2(rect.right() - 8.0, rect.center().y), egui::Align2::RIGHT_CENTER, count.unwrap_or("offline"), egui::FontId::proportional(11.0), if online { theme::GREY } else { theme::GREY.gamma_multiply(0.7) });
                    }
                } else if self.remote_browse.peers.is_empty() {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::hover());
                    ui.painter().text(egui::pos2(rect.left() + 12.0, rect.center().y), egui::Align2::LEFT_CENTER, "No devices online", egui::FontId::proportional(11.5), theme::GREY.gamma_multiply(0.7));
                } else {
                    let mut open_remote: Option<combine_sync::PeerDevice> = None;
                    for peer in &self.remote_browse.peers {
                        let active = self.remote_browse.active_peer.as_ref().is_some_and(|a| a.device_id == peer.device_id);
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
                        let p = ui.painter();
                        if active {
                            p.rect_filled(rect, 4.0, theme::SEL);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 4.0, theme::BOARD_RAISE);
                        }
                        p.circle_filled(egui::pos2(rect.left() + 12.0, rect.center().y), 3.5, if peer.online { theme::OK } else { theme::GREY });
                        p.text(egui::pos2(rect.left() + 26.0, rect.center().y), egui::Align2::LEFT_CENTER, &peer.name, egui::FontId::proportional(13.0), if peer.online { theme::TEXT_2 } else { theme::GREY.gamma_multiply(0.7) });
                        let rtxt = if peer.online { format!("{}", peer.track_count) } else { "offline".to_string() };
                        p.text(egui::pos2(rect.right() - 8.0, rect.center().y), egui::Align2::RIGHT_CENTER, rtxt, egui::FontId::proportional(11.0), theme::GREY);
                        if resp.clicked() && peer.online {
                            open_remote = Some(peer.clone());
                        }
                    }
                    if let Some(peer) = open_remote {
                        self.remote_browse.open_peer(peer, ui.ctx());
                    }
                }
            });
            match picked {
                Some(Some(n)) => {
                    self.remote_browse.close_browser();
                    self.select(&n);
                }
                Some(None) => {
                    self.remote_browse.close_browser();
                    self.select_all();
                }
                None => {}
            }
            if quick.is_some() {
                self.remote_browse.close_browser();
            }
        });
        }
        if self.page == Page::Library {
            if self.sel_row != self.last_sel_row {
                if self.sel_row.is_some()
                    && self.last_sel_row.is_none()
                    && !(self.shot.is_some() && std::env::var_os("CRATE_SHOT_PANEL_CLOSED").is_some())
                {
                    self.panel_open = true;
                }
                self.last_sel_row = self.sel_row;
            }
            if self.sel_row.is_none() {
                if self.empty_panel_open {
                    egui::Panel::right("details").exact_size(220.0).show(ui, |ui| {
                        self.track_panel_empty_ui(ui);
                    });
                } else {
                    // auto-collapse empty right rail when no track is selected
                    egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                        self.track_panel_collapsed_ui_for("Select a track", ui);
                    });
                }
            } else if self.panel_open {
                egui::Panel::right("details").exact_size(340.0).show(ui, |ui| {
                    self.track_panel_ui(ui);
                });
            } else {
                // collapsed: a 40 px strip
                egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                    self.track_panel_collapsed_ui(ui);
                });
            }
        }
        if self.page == Page::Recordings {
            if self.panel_open {
                egui::Panel::right("details").exact_size(340.0).show(ui, |ui| {
                    self.recording_panel_ui(ui);
                });
            } else {
                egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                    self.track_panel_collapsed_ui_for("Recording", ui);
                });
            }
        }
        // the Gig check belongs to a gig, not to the working copy a template is edited through
        let editing_template = self.gig_view.and_then(|id| self.gig_list.iter().find(|g| g.id == id)).is_some_and(|g| g.shadow_of.is_some());
        // and it shows only when the gig has tracks to check (a heading with no rows under it is not drawn)
        let _has_rows = self.gig_lists.iter().any(|l| !l.tracks.is_empty());
        // a played gig has its Notes in this place instead (Q-62)
        let today = crate::gigs::today();
        let played_id = self.gig_view.filter(|id| self.gig_list.iter().any(|g| g.id == *id && g.shadow_of.is_none() && g.is_past(&today)));
        if self.page == Page::Gigs && played_id.is_some() {
            if self.panel_open {
                egui::Panel::right("details").exact_size(340.0).show(ui, |ui| {
                    if let Some(id) = played_id {
                        self.played_panel_ui(ui, id);
                    }
                });
            } else {
                egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                    self.track_panel_collapsed_ui_for("Notes", ui);
                });
            }
        } else if self.page == Page::Gigs && self.gig_view.is_some() && !editing_template {
            if self.panel_open {
                egui::Panel::right("details").exact_size(340.0).show(ui, |ui| {
                    self.gig_check_panel_ui(ui);
                });
            } else {
                egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                    self.track_panel_collapsed_ui_for("Gig check", ui);
                });
            }
        }
        if self.page == Page::Organise {
            if self.panel_open {
                egui::Panel::right("details").exact_size(340.0).show(ui, |ui| {
                    self.organise_panel_ui(ui);
                });
            } else {
                egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                    self.track_panel_collapsed_ui_for("To play", ui);
                });
            }
        }
        if self.page == Page::Export {
            let auto_id = egui::Id::unique("export-panel-auto-opened");
            if std::env::var_os("CRATE_SHOT_PANEL_CLOSED").is_none() && !ui.ctx().data(|d| d.get_temp::<bool>(auto_id).unwrap_or(false)) {
                self.panel_open = true;
                ui.ctx().data_mut(|d| d.insert_temp(auto_id, true));
            }
            if self.panel_open {
                egui::Panel::right("details").exact_size(340.0).show(ui, |ui| {
                    self.export_check_panel_ui(ui);
                });
            } else {
                egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                    self.track_panel_collapsed_ui_for("Check before export", ui);
                });
            }
        }
        if self.page == Page::Gigs && self.gig_view.is_none() {
            if self.panel_open {
                egui::Panel::right("details").exact_size(340.0).show(ui, |ui| {
                    self.gigs_panel_ui(ui);
                });
            } else {
                egui::Panel::right("details").exact_size(40.0).show(ui, |ui| {
                    self.track_panel_collapsed_ui_for("Selected gig", ui);
                });
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(if !matches!(self.page, Page::Library) { theme::BG } else { ui.visuals().panel_fill })).show(ui, |ui| {
            if self.stem_batch.is_some() {
                let pause_while_decks = ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::unique("decks-live"))).unwrap_or(false)
                    && crate::prefs_store::Prefs::load(&self.dir).on("while_playing", true);
                self.stem_batch_banner_ui(ui, pause_while_decks);
            }
            if self.shot.is_some() && std::env::var("CRATE_SHOT_VIEW").as_deref() == Ok("system") {
                // test render only (SYS-003..041): the System board's reference sheet, drawn with the app's own tokens and widgets; no rail tile leads here
                system_sheet::system_sheet_ui(ui);
            } else if self.page == Page::Home {
                self.home_ui(ui);
            } else if self.page == Page::Mashup {
                self.mashup_ui(ui);
            } else if self.page == Page::GetMusic {
                self.get_music_ui(ui);
            } else if self.page == Page::Recordings {
                self.recordings_ui(ui);
            } else if self.page == Page::Organise {
                self.organise_ui(ui);
            } else if self.page == Page::Import {
                self.import_page_ui(ui);
            } else if self.page == Page::Prefs {
                self.prefs_page_ui(ui);
            } else if self.page == Page::Gigs {
                self.gigs_page_ui(ui);
            } else if self.page == Page::Export {
                self.export_page_ui(ui);
            } else if self.page == Page::Setup {
                self.setup_page_ui(ui);
            } else if let Err(e) = &self.library {
                ui.label(RichText::new(e).color(egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)));
                ui.label(format!("Default location: {DEFAULT_DIR}"));
            } else if self.remote_browse.is_browsing() {
                self.remote_library_panel_ui(ui);
            } else if self.source.is_some() {
                self.table_ui(ui);
            } else {
                ui.label(RichText::new("No tracks yet. The Import page on the left brings your songs in.").color(theme::GREY));
            }
        });
        let allow_peer_poll = self.shot.is_none() && (self.page == Page::Library || self.page == Page::Prefs);
        self.remote_browse.poll_background(ui.ctx(), allow_peer_poll);
        self.import_window(ui.ctx());
        self.add_to_gig_window(ui.ctx());
        self.lookup_review_modal_ui(ui.ctx());
        self.relink_dialog_ui(ui.ctx());
        self.duplicates_dialog_ui(ui.ctx());
        self.stems_manage_dialog_ui(ui.ctx());
        self.confirm_heavy_job_modal_ui(ui.ctx());
        self.track_menu_ui(ui.ctx());
        self.apply_prefs_once(ui.ctx());
        self.add_songs_window(ui.ctx());
        self.change_times_window(ui.ctx());
        self.rules_window(ui.ctx());
        self.rail_menu_and_dialog(ui.ctx());
        if self.shot.is_some() && self.editor.is_none() && std::env::var_os("CRATE_SHOT_EDITOR").is_some() {
            // CRATE_SHOT_EDITOR_SAMPLE=1: the board's sample song (Sample track 03) with its grid (124 BPM, first beat 0:02.0) and its four cues; the playhead goes to 1:06.4
            let sample = std::env::var_os("CRATE_SHOT_EDITOR_SAMPLE").is_some();
            self.editor = self.table.rows.iter().find(|r| sample && r.title.as_deref() == Some("Sample track 03")).or(self.table.rows.first()).map(|r| r.uid);
            if std::env::var_os("CRATE_SHOT_EDITOR_AUDIO").is_some()
                || ((std::env::var_os("CRATE_SHOT_EDITOR_TIP").is_some()
                    || matches!(std::env::var("CRATE_SHOT_HOVER").ok().as_deref(), Some("audacity" | "EDT-006")))
                    && std::env::var_os("CRATE_SHOT_EDITOR_TAB").is_none())
            {
                if let Some(r) = self.table.rows.first().cloned() {
                    self.editor_tab = editor_page::Tab::Audio;
                    self.aud_enter(r.uid, r.path.clone(), r.title.clone().unwrap_or_default());
                }
            }
            if std::env::var("CRATE_SHOT_EDITOR").as_deref() == Ok("cues") {
                self.editor_tab = editor_page::Tab::Cues;
                self.ed.adv_panel = editor_view::AdvPanel::Cue;
            }
            if std::env::var_os("CRATE_SHOT_TAGDLG").is_some() {
                // test render: a sample preview of a tag write
                self.tag_dlg = Some(editor_page::TagDlg::sample());
            }
            let shot_empty = self.shot.is_some() && std::env::var_os("CRATE_SHOT_EMPTY").is_some();
            // test renders: CRATE_SHOT_EDITOR=loaded gives the first song a sample grid and four sample cues; CRATE_SHOT_EDITOR_TAB picks the tab
            let loaded = !shot_empty && std::env::var("CRATE_SHOT_EDITOR").as_deref() != Ok("empty") && (sample || std::env::var("CRATE_SHOT_EDITOR").as_deref() == Ok("loaded") || std::env::var_os("CRATE_SHOT_EDITOR_TAB").is_some());
            if let Ok(t) = std::env::var("CRATE_SHOT_EDITOR_TAB") {
                self.editor_tab = match t.to_lowercase().as_str() {
                    "beat grid" | "grid" => {
                        self.ed.adv_panel = editor_view::AdvPanel::Grid;
                        editor_page::Tab::Grid
                    }
                    "cue points" | "cues" => {
                        self.ed.adv_panel = editor_view::AdvPanel::Cue;
                        editor_page::Tab::Cues
                    }
                    "loops" | "loops, trim and gain" => editor_page::Tab::Loops,
                    "audio" | "edit audio" => editor_page::Tab::Audio,
                    "format" => editor_page::Tab::Format,
                    "stems" => editor_page::Tab::Stems,
                    _ => editor_page::Tab::Info,
                };
                if self.editor_tab == editor_page::Tab::Audio {
                    if let Some(r) = self.table.rows.first().cloned() {
                        self.aud_enter(r.uid, r.path.clone(), r.title.clone().unwrap_or_default());
                    }
                }
            }
            // test renders: CRATE_SHOT_EDITOR_FIELDS=1 fills Composer, Colour, Grouping and Tags for the first song and edits its Genre (EDT-053, EDT-054)
            if std::env::var_os("CRATE_SHOT_EDITOR_FIELDS").is_some() {
                if let (Some(r), Ok(l)) = (self.table.rows.first().cloned(), &self.library) {
                    for (n, v) in [("composer", "A. Composer"), ("colour", "Amber"), ("grouping", "Warm-up"), ("tags", "vocal, groovy, sunset")] {
                        let _ = crate::extras::set(&l.dir, &r.uid, n, v);
                    }
                    let h = l.handle.clone();
                    if crate::edits::set(&h, r.uid, r.rev, crate::table::Column::Genre, "Deep house").is_ok() {
                        self.table.reload_keep(&crate::table::LibrarySource(h));
                    }
                }
            }
            if loaded {
                if let (Some(u), Ok(l)) = (self.editor, &self.library) {
                    let cues: [(i64, &str, &str, f64, Option<f64>); 4] = if sample {
                        [(0, "cue", "Intro", 2000.0, None), (1, "cue", "First drop", 64000.0, None), (2, "fadeout", "Breakdown", 192000.0, None), (3, "loop", "Loop 8", 68000.0, Some(71871.0))]
                    } else {
                        [(0, "cue", "Intro", 0.0, None), (1, "cue", "First drop", 64000.0, None), (2, "cue", "Breakdown", 192000.0, None), (3, "loop", "Loop 16 beats", 288000.0, Some(295742.0))]
                    };
                    for (slot, kind, name, ms, end) in cues {
                        let f = |m: f64| (m * 44.1).round() as i64;
                        let _ = crate::cue_edit::write(&l.handle, u, crate::cue_edit::Edit::Put { slot: Some(slot), kind: kind.into(), name: name.into(), pos_frames: f(ms), end_frames: end.map(f), colour: Some(crate::cue_edit::SWATCHES[slot as usize % 6]) });
                    }
                    // the board's trim: start 0:02, end 5:58 (EDT-019)
                    if sample {
                        let _ = crate::ed_store::write(&l.handle, u, crate::ed_store::Set::Trim(Some(2000.0), Some(358000.0)));
                    }
                }
            }
            if std::env::var("CRATE_SHOT_EDITOR").as_deref() == Ok("grid") || loaded {
                if !loaded {
                    self.editor_tab = editor_page::Tab::Grid;
                }
                // test render: the first song gets a sample grid through the library's grid API
                if let (Some(u), Ok(l)) = (self.editor, &self.library) {
                    if let Ok(run) = l.handle.begin_import(combine_library::Role::Prep, "shot", "sample") {
                        let g = combine_library::api::ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: if sample { 2000.0 } else { 180.0 }, locked: false, anchors: vec![] };
                        let _ = l.handle.set_grid(combine_library::Role::Prep, run, u, g, false);
                    }
                }
            }
        }
        self.editor_after_shot(); // spec/HOOKS.md: CRATE_SHOT_EDITOR_AFTER (src/app/editor_after.rs)
        self.editor_window(ui.ctx());
        if let (Some((uid, path, title)), Ok(l)) = (self.play.take(), &self.library) {
            if !(self.editor == Some(uid) && self.pre.uid == Some(uid) && self.pre.playing()) {
                self.pre.play(&l.handle, uid, path, title);
            }
        }
        self.shot_step(ui.ctx());
        let _ = &self.dir;
    }
}

impl CrateApp {
    /// The import steps as one window over the library: reading, the dry-run report with the drive mapping, the result.
    fn import_window(&mut self, ctx: &egui::Context) {
        if let Stage::Reading(job) = &self.stage {
            if let Some(r) = job.done() {
                let (path, map) = (job.path.clone(), job.map.clone());
                self.stage = match r {
                    Ok(scan) => Stage::report(scan, path, map),
                    Err(e) => Stage::Failed(e),
                };
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if let Stage::ReadingMixxx(job) = &self.stage {
            if let Some(r) = job.done() {
                self.stage = match r {
                    Ok(rep) => Stage::ReportMixxx(Box::new(rep)),
                    Err(e) => Stage::Failed(e),
                };
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let mut next: Option<Stage> = None;
        let confirm = false;
        // on the Import page the same steps show in its right-hand panel instead of in windows
        let windows = self.page == Page::Library;
        match &mut self.stage {
            Stage::Idle => {}
            _ if !windows => {}
            Stage::Reading(job) => {
                egui::Window::new("Reading the Traktor collection").collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.label(format!("{} tracks read so far ({} KB file)", job.progress.load(std::sync::atomic::Ordering::Relaxed), job.bytes / 1024));
                    ui.add(egui::ProgressBar::new(0.0).animate(true));
                    ui.label(RichText::new("The file is only read; Traktor's own files are never changed.").size(11.0).color(theme::GREY));
                });
            }
            // the check of a chosen collection is shown on the Import page only
            Stage::Report { .. } | Stage::ReportMixxx(_) => {}
            Stage::ReadingMixxx(_) => {
                egui::Window::new("Reading the Mixxx library").collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.add(egui::ProgressBar::new(0.0).animate(true));
                    ui.label(RichText::new("A copy of the library is read; Mixxx's own files are never changed.").size(11.0).color(theme::GREY));
                });
            }
            Stage::Importing(run) => {
                egui::Window::new("Importing").collapsible(false).resizable(false).show(ctx, |ui| {
                    let done = run.done.load(std::sync::atomic::Ordering::Relaxed);
                    ui.label(run.phase.lock().map(|p| p.clone()).unwrap_or_default());
                    ui.add(egui::ProgressBar::new(if run.total > 0 { done as f32 / run.total as f32 } else { 0.0 }).text(format!("{done} of {} songs", run.total)));
                });
            }
            Stage::Done(msg) | Stage::Failed(msg) => {
                let mut close = false;
                egui::Window::new("Import").collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.label(msg.as_str());
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
                if close {
                    next = Some(Stage::Idle);
                }
            }
        }
        if confirm {
            // the backup comes first inside the write (an import whose backup failed writes nothing)
            if let (Ok(lib), Stage::Report { .. }) = (&self.library, &self.stage) {
                if let Stage::Report { scan, map, source, .. } = std::mem::replace(&mut self.stage, Stage::Idle) {
                    next = Some(Stage::Importing(crate::import_run::start_import(lib.handle.clone(), lib.dir.clone(), source, scan.dry.tracks, map, self.keep)));
                }
            }
        }
        let mut reload_tree = false;
        let mut finished_note: Option<String> = None;
        if let Stage::Importing(run) = &self.stage {
            if let Some(r) = run.finished() {
                reload_tree = true;
                if let Ok(s) = &r {
                    // only the counts the import really has ("marked unverified" and the backup line wait until they are real figures)
                    finished_note = Some(format!("Import done: {} of {} tracks, {} skipped", thousands((s.created + s.existing + s.matched_path + s.matched_name) as u64), thousands(run.total), s.ambiguous));
                }
                next = Some(match r {
                    Ok(s) => Stage::Done(format!("{} songs imported, {} already there, {} not imported because several songs fit (listed in the report), {} playlists. A backup was made first: {}", s.created, s.existing + s.matched_path + s.matched_name, s.ambiguous, s.playlists, s.backup)),
                    Err(e) => Stage::Failed(e),
                });
                if let Some(src) = &self.source {
                    self.table.reset(src.as_ref());
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if let Some(n) = next {
            self.stage = n;
        }
        if finished_note.is_some() {
            self.last_import = finished_note;
        }
        if reload_tree {
            self.load_tree();
        }
    }
}

impl CrateApp {
    /// Search box, header (click to sort, right-click for the column picker) and the rows, one page at a time.
    fn table_ui(&mut self, ui: &mut egui::Ui) {
        if self.quick == 3 {
            self.inbox_triage_ui(ui);
            return;
        }
        if self.source.is_none() {
            return;
        }
        let mut reset = false;
        let mut hunt_unmatched = false;
        ui.horizontal(|ui| {
            // the board's toolbar controls are 32 px high
            ui.spacing_mut().interact_size.y = 32.0;
            let tree_lbl = if self.tree_open { "Hide playlists sidebar" } else { "Show playlists sidebar" };
            let tr_btn = egui::Button::new(RichText::new("\u{25E7}").color(if self.tree_open { theme::ACCENT_TEXT } else { theme::GREY }))
                .fill(if self.tree_open { theme::SEL } else { egui::Color32::TRANSPARENT })
                .stroke(egui::Stroke::NONE)
                .corner_radius(4.0);
            let tr = ui.add(tr_btn).on_hover_text(tree_lbl);
            tr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tree_lbl));
            if tr.clicked() {
                self.tree_open = !self.tree_open;
                let _ = crate::views::save_tree(&self.dir, self.tree_open);
            }
            // LIB-020: a structured search shows as chips with an x inside the field, before the text input; the table searches chips plus text
            let sid = egui::Id::unique("search-chips");
            let (mut chips, mut typed, last): (Vec<String>, String, String) = ui.data_mut(|d| d.get_temp(sid)).unwrap_or_default();
            if self.table.search != last {
                // changed from outside (a test hook, a cleared search): split it again
                chips.clear();
                typed = self.table.search.clone();
                split_chips(&mut chips, &mut typed);
                reset = true;
            }
            let mut drop_chip: Option<usize> = None;
            let mut clear_all_search = false;
            let mut te_resp: Option<egui::Response> = None;
            let box_r = egui::Frame::new()
                .fill(theme::BOARD_RAISE)
                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(8, 0))
                .show(ui, |ui| {
                ui.set_width(244.0);
                ui.set_height(36.0);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (i, c) in chips.iter().enumerate() {
                        egui::Frame::new().fill(theme::PANEL).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new(c).size(11.0).color(theme::TEXT));
                            if ui.add(egui::Label::new(RichText::new("\u{00D7}").size(12.0).color(theme::GREY)).sense(egui::Sense::click())).clicked() {
                                drop_chip = Some(i);
                            }
                        });
                    }
                    let has_q = !chips.is_empty() || !typed.is_empty();
                    let w = (ui.available_width() - if has_q { 92.0 } else { 70.0 }).max(40.0);
                    te_resp = Some(ui.add_sized([w, 22.0], egui::TextEdit::singleline(&mut typed).font(egui::FontId::proportional(11.5)).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).hint_text("Search the library").align(egui::Align2::LEFT_CENTER)));
                    if has_q && ui.add(egui::Button::new(RichText::new("\u{2715}").size(11.0).color(theme::GREY)).frame(false).min_size(egui::vec2(18.0, 18.0))).on_hover_text("Clear search").clicked() {
                        chips.clear();
                        typed.clear();
                        clear_all_search = true;
                    }
                });
            });
            let r = egui::Response { rect: box_r.response.rect, ..te_resp.clone().unwrap().clone() };
            let te = te_resp.unwrap();
            let mut changed = te.changed() || clear_all_search;
            if let Some(i) = drop_chip {
                chips.remove(i);
                changed = true;
            }
            if te.changed() && typed.ends_with(' ') || (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                split_chips(&mut chips, &mut typed);
            }
            if changed {
                let mut s = chips.join(" ");
                if !typed.is_empty() {
                    if !s.is_empty() {
                        s.push(' ');
                    }
                    s.push_str(&typed);
                }
                self.table.search = s;
                reset = true;
            }
            ui.data_mut(|d| d.insert_temp(sid, (chips, typed, self.table.search.clone())));
            // the count sits inside the field at its right end: "16 of 3,311" while narrowed, the library's size otherwise
            if self.table.search.trim().is_empty() {
                self.all_total = self.table.total;
            } else if self.all_total.is_none() {
                if let Some(src) = self.source.as_ref() {
                    self.all_total = src.count(&combine_library::api::Filter::default()).ok();
                }
            }
            if let (Some(n), Some(all)) = (self.table.total, self.all_total) {
                let text = format!("{} of {}", thousands(n), thousands(all));
                ui.painter().text(r.rect.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, text, egui::FontId::proportional(11.0), theme::GREY);
            }
            // Labeled segmented view controls (List | Columns | Covers | Grouped)
            ui.add_space(10.0);
            ui.label(RichText::new("View").size(11.0).color(theme::GREY));
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(theme::BOARD_BAR)
                .stroke(egui::Stroke::new(1.0, theme::LINE2))
                .corner_radius(7.0)
                .inner_margin(2.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for v in crate::views::ALL.iter() {
                            let on = self.view == *v;
                            let text = RichText::new(v.title())
                                .size(12.0)
                                .color(if on { theme::TEXT } else { theme::GREY });
                            let resp = ui.add(
                                egui::Button::new(text)
                                    .fill(if on { theme::SEL } else { egui::Color32::TRANSPARENT })
                                    .stroke(if on {
                                        egui::Stroke::new(1.0, theme::ACCENT_LINE)
                                    } else {
                                        egui::Stroke::NONE
                                    })
                                    .corner_radius(5.0)
                                    .min_size(egui::vec2(0.0, 26.0)),
                            );
                            if resp.clicked() && !on {
                                self.view = *v;
                                let _ = crate::views::save(&self.dir, *v);
                            }
                        }
                    });
                });
            let gap = ui.spacing().item_spacing.x;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // show or hide the bottom track dock
                let label = "Show or hide the track dock";
                let dock_btn = egui::Button::new(RichText::new("\u{2B13}").color(if self.panel_open { theme::ACCENT_TEXT } else { theme::GREY }))
                    .fill(if self.panel_open { theme::SEL } else { egui::Color32::TRANSPARENT })
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(4.0);
                let r = ui.add(dock_btn).on_hover_text(label);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                if r.clicked() {
                    self.panel_open = !self.panel_open;
                    let _ = crate::views::save_panel(&self.dir, self.panel_open);
                }
                let picker = ui.menu_button("\u{2261}", |ui| {
                    for c in table::ALL_COLUMNS {
                        let mut on = self.table.columns.contains(&c);
                        if ui.checkbox(&mut on, table::title(c)).changed() {
                            if on {
                                self.table.columns.push(c);
                            } else if self.table.columns.len() > 1 {
                                self.table.columns.retain(|x| *x != c);
                            }
                            reset = true;
                        }
                    }
                });
                picker.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Column picker"));
                let hunt_btn = egui::Button::new(RichText::new("Match Metadata").size(11.5).color(theme::TEXT_2))
                    .fill(theme::BOARD_RAISE)
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(6.0);
                if ui.add(hunt_btn).on_hover_text("Look up missing tags and album art online (1 req/s background queue)").clicked() {
                    hunt_unmatched = true;
                }
                let _ = gap;
            });
        });
        if hunt_unmatched {
            self.start_hunt_all_unmatched();
        }
        if self.quick == 1 {
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(theme::BOARD_PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Showing tracks whose audio files were moved or not found on disk.").size(12.0).color(theme::TEXT_2));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new("Relink missing files\u{2026}").fill(theme::ACCENT).stroke(egui::Stroke::NONE)).clicked() {
                                self.open_relink_dialog();
                            }
                        });
                    });
                });
        }
        // path A: the selection bar, while songs are picked
        {
            let scope = self.selected.and_then(|id| self.tree.iter().find(|n| n.id == id)).map(|n| n.name.clone()).unwrap_or_else(|| "All tracks".to_string());
            let act = add_songs::selection_bar_actions(ui, &mut self.picked, &mut self.anchor, &scope);
            if act.add_to_gig {
                self.add_request = true;
            }
            if act.lookup_metadata {
                let uids: Vec<[u8; 16]> = self.picked.iter().copied().collect();
                self.start_batch_lookup(&uids, true);
            }
        }
        self.lookup_banner_ui(ui);
        self.apply_inbox_hide_filter();
        // Drag-and-drop audio files or folders directly onto the Library page
        let dropped: Vec<std::path::PathBuf> = ui
            .ctx()
            .input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.import_dropped_paths(dropped, ui.ctx());
        }
        // Poll active folder/drop import job if running
        let drop_id = egui::Id::unique("lib-drop-import-rx");
        if let Some(rx) = ui.ctx().data_mut(|d| {
            d.get_temp::<std::sync::Arc<std::sync::Mutex<Option<std::sync::mpsc::Receiver<Result<usize, String>>>>>>(drop_id)
        }) {
            if let Ok(mut g) = rx.lock() {
                if let Some(inner_rx) = g.as_ref() {
                    match inner_rx.try_recv() {
                        Ok(res) => {
                            *g = None;
                            ui.ctx().data_mut(|d| d.remove::<std::sync::Arc<std::sync::Mutex<Option<std::sync::mpsc::Receiver<Result<usize, String>>>>>>(drop_id));
                            match res {
                                Ok(added) => {
                                    if let Some(src) = self.source.as_ref() {
                                        self.table.reset(src.as_ref());
                                    }
                                    self.footer = None;
                                    self.quick_counts = None;
                                    self.all_total = None;
                                    self.link_notice = Some((std::time::Instant::now(), format!("Added {added} track(s) to Library")));
                                }
                                Err(e) => self.table.error = Some(e),
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            *g = None;
                        }
                    }
                }
            }
        }
        let Some(src) = self.source.as_ref() else { return };
        let src = src.as_ref();
        if self.view == crate::views::View::Covers {
            if prepare_view(self.view, reset, &mut self.table, src) {
                self.covers.clear();
            }
            ui.add_space(8.0);
            covers_ui(ui, &mut self.table, src, &mut self.picked, &mut self.anchor, &mut self.sel_row, &mut self.tags, &mut self.covers);
            return;
        }
        if self.view == crate::views::View::Grouped {
            prepare_view(self.view, reset, &mut self.table, src);
            ui.add_space(8.0);
            grouped_ui(ui, &self.library, &mut self.grouped, &mut self.table, &mut self.picked, &mut self.sel_row, &mut self.tags, &mut self.pre, &mut self.play);
            return;
        }
        if self.view == crate::views::View::Columns {
            if let Ok(lib) = &self.library {
                let h = lib.handle.clone();
                if self.browser.apply(&mut self.table) {
                    self.table.reset(src);
                }
                if let Err(e) = self.browser.refresh(&h, &mut self.table) {
                    ui.label(RichText::new(e).size(11.0).color(theme::GREY));
                }
                // test renders only: CRATE_SHOT_COLUMNS_PICK=1 picks the first Genre value and the first Key value (LIB-055: the selected entry's fill)
                if self.shot.is_some() && std::env::var_os("CRATE_SHOT_COLUMNS_PICK").is_some() {
                    for i in [0usize, 2] {
                        if self.browser.sel[i].is_none() {
                            if let Some((Some(v), _)) = self.browser.lists[i].iter().find(|(v, _)| v.is_some()).cloned() {
                                self.browser.click(i, Some(v));
                            }
                        }
                    }
                }
                columns_strip(ui, &mut self.browser);
            }
        }
        if self.view != crate::views::View::Columns && !self.table.col_terms.is_empty() {
            self.table.col_terms.clear();
            self.table.reset(src);
        }
        if !matches!(self.view, crate::views::View::List | crate::views::View::Columns) {
            ui.add_space(12.0);
            ui.label(RichText::new(self.view.empty_state()).color(theme::GREY));
            return;
        }
        let sv = table::search_view(&self.table.search);
        if sv.error.is_some() || !sv.chips.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if let Some(c) = &sv.canonical {
                    ui.label(RichText::new(format!("searching: {c}")).size(11.0).color(theme::GREY));
                }
                if let Some(e) = &sv.error {
                    ui.label(RichText::new(format!("not a search the library can read as written: {e}")).size(11.0).color(theme::GREY));
                }
            });
        }
        // the line above the table: what is shown, whether the search narrows it, and the table usage hint
        // (hidden while selection_bar is active above so the scope isn't duplicated)
        if self.picked.is_empty() {
            let scope = self.selected.and_then(|id| self.tree.iter().find(|n| n.id == id)).map(|n| n.name.clone()).unwrap_or_else(|| "All tracks".to_string());
            let filtered = !self.table.search.trim().is_empty();
            ui.add_space(4.0);
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let total_w = ui.available_width();
                    let scope_resp = ui.label(RichText::new(&scope).font(theme::semibold(13.5)).color(theme::TEXT));
                    let mut used_w = scope_resp.rect.width();
                    if filtered {
                        ui.add_space(4.0);
                        let f_resp = ui.label(RichText::new("\u{00B7} filtered by search").size(11.5).color(theme::GREY));
                        used_w += 4.0 + f_resp.rect.width() + ui.spacing().item_spacing.x;
                    }

                    const FULL_HINT: &str = "Click a header to sort \u{00B7} double-click a cell to edit \u{00B7} \u{25B6} to pre-listen";
                    const SHORT_HINT: &str = "Click header to sort \u{00B7} \u{25B6} to pre-listen";
                    let hint_font = egui::FontId::proportional(11.0);
                    let full_hint_w = ui.painter().layout_no_wrap(FULL_HINT.to_string(), hint_font.clone(), theme::GREY).size().x;
                    let short_hint_w = ui.painter().layout_no_wrap(SHORT_HINT.to_string(), hint_font, theme::GREY).size().x;
                    let gap = 20.0_f32;
                    let hint_to_draw = if used_w + gap + full_hint_w <= total_w {
                        Some(FULL_HINT)
                    } else if used_w + gap + short_hint_w <= total_w {
                        Some(SHORT_HINT)
                    } else {
                        None
                    };

                    if let Some(hint) = hint_to_draw {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(hint).size(11.0).color(theme::GREY));
                        });
                    }
                });
            });
        }
        ui.add_space(4.0);
        let cols = self.table.columns.clone();
        // no column of its own for the play button: on a hovered or picked row it takes the place of the number
        let (tick_w, play_w, num_w, status_w) = (34.0, 0.0, 40.0, 100.0);
        // the board's widths for its own column set (Title 24%, Artist 16%, BPM, Key and Time 64, Rating 90, Genre the rest); a set the user changed keeps the old ones
        let widths: Vec<f32> = if cols == table::BOARD_COLUMNS {
            let avail = (ui.available_width() - tick_w - play_w - num_w - status_w - 8.0).max(500.0);
            let (title, artist) = (avail * 0.24, avail * 0.16);
            let genre = (avail - title - artist - 64.0 * 3.0 - 90.0).max(90.0);
            vec![title, artist, 64.0, 64.0, 64.0, genre, 90.0]
        } else {
            cols.iter().map(|c| col_width(*c)).collect()
        };
        let total_w: f32 = widths.iter().sum::<f32>() + 8.0 + tick_w + play_w + num_w + status_w;
        let mut clicked: Option<table::Column> = None;
        let row_h = 35.0;
        let n = self.table.rows.len();
        let more = self.table.has_more();
        let mut near_end = false;
        let mut seen_rows = self.visible;
        let mut play: Option<([u8; 16], String, String)> = None;
        let mut stop_play = false;
        // edits asked for in this frame, done after the table is drawn
        let mut act: Option<Act> = None;
        if n == 0 && !more && self.table.search.trim().is_empty() && self.selected.is_none() && self.quick == 0 && self.table.col_terms.is_empty() {
            let mut pick_folder = false;
            let mut go_import = false;
            let mut go_setup = false;
            let hovering_files = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                let card_w = ui.available_width().min(520.0);
                let stroke_col = if hovering_files { theme::ACCENT } else { theme::LINE2 };
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, stroke_col))
                    .corner_radius(10.0)
                    .inner_margin(24.0)
                    .show(ui, |ui| {
                        ui.set_width(card_w - 48.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Your library is empty").font(theme::semibold(17.0)).color(theme::TEXT));
                            ui.add_space(6.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Import a music folder, drop audio files or folders here, or bring in your collection from Traktor, Serato, rekordbox, or Mixxx.")
                                        .size(12.5)
                                        .color(theme::GREY),
                                )
                                .wrap(),
                            );
                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                let imp_folder_btn = egui::Button::new(RichText::new("Import folder\u{2026}").font(theme::semibold(12.5)).color(theme::ACCENT_TEXT))
                                    .fill(theme::ACCENT_FILL)
                                    .stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
                                    .corner_radius(7.0)
                                    .min_size(egui::vec2(128.0, 32.0));
                                if ui.add(imp_folder_btn).clicked() {
                                    pick_folder = true;
                                }
                                let imp_app_btn = egui::Button::new(RichText::new("Import from DJ app").size(12.5).color(theme::TEXT))
                                    .fill(theme::BOARD_RAISE)
                                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                    .corner_radius(7.0)
                                    .min_size(egui::vec2(138.0, 32.0));
                                if ui.add(imp_app_btn).clicked() {
                                    go_import = true;
                                }
                                let setup_btn = egui::Button::new(RichText::new("Setup guide").size(12.5).color(theme::TEXT_2))
                                    .fill(theme::BOARD_RAISE)
                                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                    .corner_radius(7.0)
                                    .min_size(egui::vec2(96.0, 32.0));
                                if ui.add(setup_btn).clicked() {
                                    go_setup = true;
                                }
                            });
                            if hovering_files {
                                ui.add_space(10.0);
                                ui.label(RichText::new("Drop files or folders to add them to Crate").size(12.0).color(theme::ACCENT_TEXT));
                            }
                        });
                    });
            });
            if pick_folder {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.import_dropped_paths(vec![folder], ui.ctx());
                }
            } else if go_import {
                self.page = Page::Import;
            } else if go_setup {
                self.page = Page::Setup;
            }
            return;
        }
        // one horizontal scroll over the header and the rows together, so a wide column set scrolls sideways instead of being cut off
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_min_width(total_w);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(tick_w + play_w);
                let head = |ui: &mut egui::Ui, w: f32, text: String| -> egui::Response {
                    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
                    ui.painter().text(egui::pos2(rect.left() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, text, theme::semibold(11.5), theme::GREY);
                    r
                };
                head(ui, num_w, "#".to_string());
                for (c, w) in cols.iter().zip(&widths) {
                    let sorted = table::sort_key(*c).is_some() && table::sort_key(*c) == Some(self.table.sort);
                    let arrow = if sorted { if self.table.dir == table::Dir::Asc { " ▲" } else { " ▼" } } else { "" };
                    let r = head(ui, *w, format!("{}{arrow}", table::title(*c)));
                    if r.clicked() {
                        clicked = Some(*c);
                    }
                }
                head(ui, status_w, "Status".to_string());
            });
            ui.separator();
            let h = ui.available_height();
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(h).show_rows(ui, row_h, n, |ui, range| {
                seen_rows = (range.start, range.end);
                if more && range.end + 40 >= n {
                    near_end = true;
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let r = &self.table.rows[i];
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(total_w, row_h), egui::Sense::hover());
                    let row_hover = ui.rect_contains_pointer(rect);
                    if self.picked.contains(&r.uid) {
                        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(0x24, 0x30, 0x3F));
                    } else if row_hover {
                        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(0x18, 0x18, 0x1D));
                    }
                    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_ROW_LINE));
                    // the "#" cell: the row number; on a hovered or picked row, or while this song pre-listens, a play triangle (a stop square while it plays)
                    let pr = egui::Rect::from_min_size(rect.min + egui::vec2(tick_w, 0.0), egui::vec2(num_w, row_h));
                    // the colour tick: a 4 x 18 px bar at the left of the row, the song's colour (none: nothing)
                    if r.colour.unwrap_or(0) > 0 {
                        ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left() + 25.0, rect.center().y - 9.0), egui::vec2(4.0, 18.0)), 1.0, colour_of(r.colour));
                    }
                    // the tick box (the board's square mark): a click ticks or unticks this song and leaves the others as they are; the selection bar counts the ticked
                    let tb = egui::Rect::from_center_size(egui::pos2(rect.left() + 13.0, rect.center().y), egui::vec2(14.0, 14.0));
                    let on_tick = self.picked.contains(&r.uid);
                    export_page::mark(ui.painter(), tb.center(), on_tick as u8, 14.0, &|c| c);
                    if ui.interact(tb.expand(4.0), ui.scope_id().with(("tick", i)), egui::Sense::click()).clicked() {
                        add_songs::toggle(&mut self.picked, r.uid);
                        self.anchor = Some(i);
                        self.tags = None;
                    }
                    let resp = ui.interact(pr, ui.scope_id().with(("play", i)), egui::Sense::click());
                    let on = self.pre.is_on(&r.uid);
                    if row_hover {
                        track_menu::mark_under(ui.ctx(), r.uid);
                    }
                    if row_hover || self.picked.contains(&r.uid) || on {
                        let c0 = egui::pos2(pr.left() + 14.0, pr.center().y);
                        if on {
                            ui.painter().rect_filled(egui::Rect::from_center_size(c0, egui::vec2(9.0, 9.0)), 1.0, theme::GREY);
                        } else {
                            ui.painter().add(egui::Shape::convex_polygon(vec![c0 + egui::vec2(-4.0, -6.0), c0 + egui::vec2(-4.0, 6.0), c0 + egui::vec2(6.0, 0.0)], theme::GREY, egui::Stroke::NONE));
                        }
                    } else {
                        ui.painter().text(egui::pos2(pr.left() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, (i + 1).to_string(), egui::FontId::proportional(13.0), theme::GREY);
                    }
                    if resp.clicked() {
                        if on {
                            stop_play = true;
                        } else {
                            play = Some((r.uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default()));
                        }
                    }
                    let edited_cols = self.table.edited.get(&r.uid);
                    let mut x = rect.left() + tick_w + play_w + num_w;
                    for (c, w) in cols.iter().zip(&widths) {
                        let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(*w, row_h));
                        x += *w;
                        let cell_resp = ui.interact(cell, ui.scope_id().with(("cell", i, *c as u8)), egui::Sense::click_and_drag());
                        if cell_resp.drag_started() || (cell_resp.dragged() && egui::DragAndDrop::payload::<combine_library::api::Row>(ui.ctx()).is_none()) {
                            egui::DragAndDrop::set_payload(ui.ctx(), r.clone());
                        }
                        if cell_resp.dragged() {
                            if let Some(pos) = ui.input(|inp| inp.pointer.interact_pos()) {
                                let txt = format!("+ Mashup: {}", r.title.as_deref().unwrap_or("Track"));
                                let tp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("lib-dnd-tip")));
                                let g = tp.layout_no_wrap(txt, egui::FontId::proportional(11.5), theme::TEXT);
                                let tr = egui::Rect::from_min_size(pos + egui::vec2(12.0, 12.0), g.size() + egui::vec2(14.0, 8.0));
                                tp.rect(tr, 5.0, theme::BOARD_PANEL, egui::Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
                                tp.galley(tr.min + egui::vec2(7.0, 4.0), g, theme::TEXT);
                            }
                        }
                        if cell_resp.clicked() || cell_resp.double_clicked() {
                            self.sel_row = Some(r.uid);
                            let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                            if shift && self.anchor.is_some() {
                                let a = self.anchor.unwrap();
                                self.picked = (a.min(i)..=a.max(i)).filter_map(|k| self.table.rows.get(k).map(|x| x.uid)).collect();
                            } else if ctrl {
                                if !self.picked.remove(&r.uid) {
                                    self.picked.insert(r.uid);
                                }
                                self.anchor = Some(i);
                            } else {
                                self.picked = std::iter::once(r.uid).collect();
                                self.anchor = Some(i);
                            }
                            self.tags = None;
                        }
                        if *c == table::Column::Rating {
                            draw_stars_tone(ui, cell, r.rating.unwrap_or(0), AMBER, 1.0);
                            if cell_resp.clicked() {
                                if let Some(p) = cell_resp.interact_pointer_pos() {
                                    let n = (((p.x - cell.left() - 6.0) / 14.0).floor() as i64 + 1).clamp(1, 5);
                                    // a click on the last lit star puts the rating back to none
                                    act = Some(Act::Set(r.uid, r.rev, *c, if n == r.rating.unwrap_or(0) { "0".into() } else { n.to_string() }));
                                }
                            }
                            continue;
                        }
                        if let Some((u, ec, buf)) = self.editing.as_mut() {
                            if *u == r.uid && ec == c {
                                let te = ui.put(cell.shrink2(egui::vec2(2.0, 2.0)), egui::TextEdit::singleline(buf));
                                te.request_focus();
                                if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    act = Some(Act::Set(r.uid, r.rev, *c, buf.clone()));
                                } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    act = Some(Act::Cancel);
                                }
                                continue;
                            }
                        }
                        if cell_resp.double_clicked() && edits::field_of(*c).is_some() {
                            self.editing = Some((r.uid, *c, if *c == table::Column::Key { r.key.clone().unwrap_or_default() } else { table::cell(r, *c) }));
                        }
                        let text = table::cell(r, *c);
                        if *c == table::Column::Key {
                            key_pill(ui, cell, &text);
                            continue;
                        }
                        let painter = ui.painter().with_clip_rect(cell.shrink2(egui::vec2(2.0, 0.0)));
                        if is_numeric(*c) {
                            cell_text(&painter, cell, text, 13.0, cell_colour(*c), true, 6.0, 8.0);
                        } else {
                            let right = cell_text(&painter, cell, text, 13.0, cell_colour(*c), false, 6.0, 8.0);
                            if edited_cols.map_or(false, |v| v.contains(c)) {
                                // the canvas mark: a small amber dot after the text, "edited in Crate only"
                                let dot = egui::pos2((right + 9.0).min(cell.right() - 6.0), cell.center().y);
                                painter.circle_filled(dot, 3.5, AMBER);
                                ui.interact(egui::Rect::from_center_size(dot, egui::vec2(12.0, 12.0)), ui.scope_id().with(("dot", i, *c as u8)), egui::Sense::hover()).on_hover_text("edited in Crate only");
                            }
                        }
                    }
                    // Status: "File missing" (red), "Unverified" (amber, the import flagged the path) or "Analysed" (grey)
                    let mut word: Option<(&str, egui::Color32)> = None;
                    if let Some(path) = r.path.as_deref().filter(|p| !p.is_empty()) {
                        if !track_panel::file_found(&mut self.files, r.uid, path) {
                            word = Some(("File missing", egui::Color32::from_rgb(0xF2, 0x8B, 0x82)));
                        }
                    }
                    if word.is_none() {
                        let db = self.dir.join(crate::library::DB_NAME);
                        let e = self.row_state.entry(r.uid).or_insert_with(|| (crate::lib_facts::row_status(&db, r.uid), std::time::Instant::now()));
                        if e.1.elapsed() > std::time::Duration::from_secs(5) {
                            *e = (crate::lib_facts::row_status(&db, r.uid), std::time::Instant::now());
                        }
                        word = match e.0 {
                            2 => Some(("Unverified", AMBER)),
                            1 => Some(("Analysed", theme::GREY)),
                            _ => None,
                        };
                    }
                    if let Some((w, col)) = word {
                        ui.painter().text(egui::pos2(x + 8.0, rect.center().y), egui::Align2::LEFT_CENTER, w, egui::FontId::proportional(12.0), col);
                    }
                }
            });
        });
        self.visible = seen_rows;
        if play.is_some() {
            self.play = play;
        }
        if stop_play {
            self.pre.stop();
        }
        // the amber bar for the selected row's edited tags, as on the canvas: what was edited, and one click back to the file's value
        if let Some(uid) = self.sel_row {
            let cols = self.table.edited.get(&uid).cloned().unwrap_or_default();
            for c in cols {
                egui::Frame::new().fill(egui::Color32::from_rgb(0x2A, 0x21, 0x13)).stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0x5A, 0x45, 0x20))).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} edited in Crate only", table::title(c))).size(12.0).color(egui::Color32::from_rgb(0xF1, 0xD3, 0xA0)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Revert to file").clicked() {
                                act = Some(Act::Revert(uid, c));
                            }
                        });
                    });
                });
            }
        }
        if let (Some(a), Ok(l)) = (act, &self.library) {
            let h = &l.handle;
            let res = match a {
                Act::Cancel => {
                    self.editing = None;
                    Ok(())
                }
                Act::Set(uid, rev, c, text) => {
                    self.editing = None;
                    edits::set(h, uid, rev, c, &text).map(|_| ())
                }
                Act::Revert(uid, c) => edits::revert(h, uid, c),
            };
            match res {
                Ok(()) => self.table.reload_keep(src),
                Err(e) => self.table.error = Some(e),
            }
        }
        if let Some(c) = clicked {
            self.table.click_header(c, src);
        } else if reset {
            self.table.reset(src);
        } else if near_end {
            self.table.load_more(src);
        }
        let _ = src;
        if let Some(e) = &self.table.error {
            ui.label(RichText::new(e).color(egui::Color32::from_rgb(0xE3, 0xA2, 0x4A)));
        }
        self.apply_inbox_hide_filter();
    }

    fn import_dropped_paths(&mut self, paths: Vec<std::path::PathBuf>, ctx: &egui::Context) {
        let Ok(lib) = &self.library else { return };
        let h = lib.handle.clone();
        let (tx, rx) = std::sync::mpsc::channel::<Result<usize, String>>();
        let ctx_bg = ctx.clone();
        let drop_id = egui::Id::unique("lib-drop-import-rx");
        ctx.data_mut(|d| {
            d.insert_temp(drop_id, std::sync::Arc::new(std::sync::Mutex::new(Some(rx))));
        });
        std::thread::spawn(move || {
            let res = (|| -> Result<usize, String> {
                let cancel = std::sync::atomic::AtomicBool::new(false);
                let mut audio_files: Vec<std::path::PathBuf> = Vec::new();
                for p in paths {
                    if p.is_dir() {
                        for f in crate::setup_scan::scan(&p, 32, &cancel) {
                            if !f.unreadable && !f.online_only {
                                audio_files.push(f.path);
                            }
                        }
                    } else if p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| crate::setup_scan::AUDIO.contains(&e.to_ascii_lowercase().as_str()))
                    {
                        audio_files.push(p);
                    }
                }
                if audio_files.is_empty() {
                    return Err("No supported audio files found in selection.".to_string());
                }
                let mut records: Vec<combine_library::api::ImportRecord> = Vec::with_capacity(audio_files.len());
                for path in audio_files {
                    let tags = crate::setup_scan::tags_of(&path);
                    let fallback_title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Track").to_string();
                    let length_s = lofty::probe::Probe::open(&path)
                        .and_then(|p| p.read())
                        .ok()
                        .map(|f| {
                            use lofty::file::AudioFile;
                            f.properties().duration().as_secs_f64()
                        })
                        .filter(|d| *d > 0.0);
                    records.push(combine_library::api::ImportRecord {
                        title: if tags.title.is_empty() { fallback_title } else { tags.title },
                        artist: tags.artist,
                        album: tags.album,
                        length_s,
                        path: path.to_string_lossy().into_owned(),
                        ..Default::default()
                    });
                }
                let n = records.len();
                let run = h.begin_import(combine_library::Role::Prep, "folder", "Library import").map_err(|e| format!("{e:?}"))?;
                h.import_records(combine_library::Role::Prep, run, records).map_err(|e| format!("{e:?}"))?;
                let _ = h.finish_import(combine_library::Role::Prep, run, "{}");
                Ok(n)
            })();
            let _ = tx.send(res);
            ctx_bg.request_repaint();
        });
    }

    fn inbox_triage_ui(&mut self, ui: &mut egui::Ui) {
        let pending = self.pending_arrivals(ui);
        let visible_keys: std::collections::HashSet<String> =
            pending.iter().map(crate::inbox::arrival_key).collect();
        self.inbox_picked.retain(|k| visible_keys.contains(k));

        let mut selected_done = false;
        let mut all_done = false;
        let mut toggle_hide = false;
        let mut reset_done = false;
        let mut open_get_music = false;

        ui.add_space(6.0);
        egui::Frame::new()
            .fill(theme::BOARD_PANEL)
            .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let tree_lbl = if self.tree_open {
                        "Hide playlists sidebar"
                    } else {
                        "Show playlists sidebar"
                    };
                    let tr_btn = egui::Button::new(
                        RichText::new("\u{25E7}").color(if self.tree_open {
                            theme::ACCENT_TEXT
                        } else {
                            theme::GREY
                        }),
                    )
                    .fill(if self.tree_open {
                        theme::SEL
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(4.0);
                    if ui.add(tr_btn).on_hover_text(tree_lbl).clicked() {
                        self.tree_open = !self.tree_open;
                        let _ = crate::views::save_tree(&self.dir, self.tree_open);
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Inbox: new arrivals")
                            .font(theme::semibold(14.5))
                            .color(theme::TEXT),
                    );
                    egui::Frame::new()
                        .fill(theme::ACCENT_FILL)
                        .stroke(egui::Stroke::new(1.0, theme::ACCENT_LINE))
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{} pending", pending.len()))
                                    .size(11.0)
                                    .color(theme::ACCENT_TEXT),
                            );
                        });
                    if !self.inbox_picked.is_empty() {
                        ui.label(
                            RichText::new(format!("\u{00B7} {} selected", self.inbox_picked.len()))
                                .size(11.5)
                                .color(theme::TEXT_2),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let sel_enabled = !self.inbox_picked.is_empty();
                        let sel_btn = egui::Button::new(
                            RichText::new("Selected Done").size(12.0).color(if sel_enabled {
                                egui::Color32::from_rgb(0x12, 0x12, 0x14)
                            } else {
                                theme::GREY
                            }),
                        )
                        .fill(if sel_enabled {
                            theme::ACCENT
                        } else {
                            theme::BOARD_RAISE
                        })
                        .stroke(egui::Stroke::new(
                            1.0,
                            if sel_enabled {
                                theme::ACCENT
                            } else {
                                theme::LINE2
                            },
                        ))
                        .corner_radius(6.0);
                        if ui.add_enabled(sel_enabled, sel_btn).clicked() {
                            selected_done = true;
                        }

                        let all_enabled = !pending.is_empty();
                        let all_btn = egui::Button::new(
                            RichText::new("All Done").size(12.0).color(if all_enabled {
                                theme::TEXT
                            } else {
                                theme::GREY
                            }),
                        )
                        .fill(theme::BOARD_RAISE)
                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                        .corner_radius(6.0);
                        if ui.add_enabled(all_enabled, all_btn).clicked() {
                            all_done = true;
                        }

                        let mut hide = self.inbox_triage.hide_from_library;
                        if ui
                            .checkbox(
                                &mut hide,
                                RichText::new("Hide inbox from main library")
                                    .size(11.5)
                                    .color(theme::TEXT_2),
                            )
                            .changed()
                        {
                            toggle_hide = true;
                        }
                    });
                });
            });

        ui.add_space(8.0);
        if pending.is_empty() {
            ui.add_space(36.0);
            let card_w = ui.available_width().min(440.0);
            let side_pad = ((ui.available_width() - card_w) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side_pad);
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 48.0).max(200.0));
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("Inbox clear")
                                    .font(theme::semibold(16.0))
                                    .color(theme::TEXT),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("New Soulseek downloads and Inbox folder drops appear here for triage.")
                                    .size(12.0)
                                    .color(theme::GREY),
                            );
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("Open Get music").size(12.0))
                                            .fill(theme::BOARD_RAISE)
                                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                                            .corner_radius(6.0),
                                    )
                                    .clicked()
                                {
                                    open_get_music = true;
                                }
                                if !self.inbox_triage.done.is_empty()
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Restore triaged items")
                                                    .size(12.0)
                                                    .color(theme::GREY),
                                            )
                                            .fill(egui::Color32::TRANSPARENT)
                                            .stroke(egui::Stroke::NONE),
                                        )
                                        .clicked()
                                {
                                    reset_done = true;
                                }
                            });
                        });
                    });
            });
        } else {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let all_selected = pending
                .iter()
                .all(|a| self.inbox_picked.contains(&crate::inbox::arrival_key(a)));
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                let mut check_all = all_selected;
                if ui.checkbox(&mut check_all, "").clicked() {
                    if check_all {
                        for a in &pending {
                            self.inbox_picked.insert(crate::inbox::arrival_key(a));
                        }
                    } else {
                        self.inbox_picked.clear();
                    }
                }
                ui.label(RichText::new("File").size(11.5).color(theme::GREY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    ui.label(RichText::new("Status").size(11.5).color(theme::GREY));
                    ui.add_space(48.0);
                    ui.label(RichText::new("Arrived").size(11.5).color(theme::GREY));
                    ui.add_space(44.0);
                    ui.label(RichText::new("Size").size(11.5).color(theme::GREY));
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt("lib-inbox-triage")
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for a in &pending {
                        let key = crate::inbox::arrival_key(a);
                        let picked = self.inbox_picked.contains(&key);
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 34.0),
                            egui::Sense::click(),
                        );
                        if picked {
                            ui.painter()
                                .rect_filled(rect, 0.0, egui::Color32::from_rgb(0x24, 0x30, 0x3F));
                        } else if resp.hovered() {
                            ui.painter()
                                .rect_filled(rect, 0.0, egui::Color32::from_rgb(0x18, 0x18, 0x1D));
                        }
                        ui.painter().hline(
                            rect.x_range(),
                            rect.bottom() - 0.5,
                            egui::Stroke::new(1.0, theme::BOARD_ROW_LINE),
                        );

                        let tb = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 20.0, rect.center().y),
                            egui::vec2(14.0, 14.0),
                        );
                        export_page::mark(ui.painter(), tb.center(), picked as u8, 14.0, &|c| c);

                        let size_s = crate::inbox::size_text(a.size);
                        let age_s = home_page::age_text(a.modified_ms, now_ms);
                        let right_reserve = 260.0;
                        let name_w = (rect.width() - 42.0 - right_reserve).max(120.0);
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            a.name.clone(),
                            egui::FontId::proportional(13.0),
                            theme::TEXT,
                        );
                        job.wrap.max_width = name_w;
                        job.wrap.max_rows = 1;
                        job.wrap.overflow_character = Some('\u{2026}');
                        let ng = ui.painter().layout_job(job);
                        ui.painter().galley(
                            egui::pos2(rect.left() + 40.0, rect.center().y - ng.size().y / 2.0),
                            ng,
                            theme::TEXT,
                        );

                        ui.painter().text(
                            egui::pos2(rect.right() - 200.0, rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            size_s,
                            egui::FontId::proportional(12.0),
                            theme::GREY,
                        );
                        ui.painter().text(
                            egui::pos2(rect.right() - 108.0, rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            age_s,
                            egui::FontId::proportional(12.0),
                            theme::GREY,
                        );
                        ui.painter().text(
                            egui::pos2(rect.right() - 16.0, rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            "New arrival",
                            egui::FontId::proportional(11.5),
                            theme::OK_TEXT,
                        );

                        if resp.clicked() {
                            if picked {
                                self.inbox_picked.remove(&key);
                            } else {
                                self.inbox_picked.insert(key);
                            }
                        }
                    }
                });
        }

        if selected_done {
            let items: Vec<&crate::inbox::Arrival> = pending
                .iter()
                .filter(|a| self.inbox_picked.contains(&crate::inbox::arrival_key(a)))
                .collect();
            crate::inbox::mark_done(&mut self.inbox_triage, &items);
            self.inbox_picked.clear();
            let _ = crate::inbox::save_triage(&self.dir, &self.inbox_triage);
        } else if all_done {
            crate::inbox::mark_all_done(&mut self.inbox_triage, &pending);
            self.inbox_picked.clear();
            let _ = crate::inbox::save_triage(&self.dir, &self.inbox_triage);
        } else if toggle_hide {
            self.inbox_triage.hide_from_library = !self.inbox_triage.hide_from_library;
            let _ = crate::inbox::save_triage(&self.dir, &self.inbox_triage);
            if let Some(src) = &self.source {
                self.table.reset(src.as_ref());
            }
            self.apply_inbox_hide_filter();
        } else if reset_done {
            self.inbox_triage.done.clear();
            let _ = crate::inbox::save_triage(&self.dir, &self.inbox_triage);
        }
        if open_get_music {
            self.page = Page::GetMusic;
        }
    }
}

/// Backwards-compatible process-name check for DECKS and legacy Harvesta binaries.
#[allow(dead_code)]
pub(super) fn is_decks_or_legacy_process_name(name: &str) -> bool {
    let lo = name.trim().to_ascii_lowercase();
    lo == "decks.exe" || lo == "harvesta_pro.exe" || lo == "harvesta.exe"
        || lo.starts_with("decks-") && lo.ends_with(".exe")
        || lo.starts_with("harvesta-") && lo.ends_with(".exe")
}

pub(super) fn launch_decks() {
    let candidates: Vec<std::path::PathBuf> = [
        crate::setup_apps::find_decks_exe(),
        Some(std::path::PathBuf::from("apps/decks/app/target/release/decks.exe")),
        Some(std::path::PathBuf::from("decks.exe")),
    ]
    .into_iter()
    .flatten()
    .collect();
    if let Some(exe) = candidates.into_iter().find(|p| p.exists() || p == std::path::Path::new("decks.exe")) {
        let _ = std::process::Command::new(&exe).spawn();
    }
}

/// LIB-032: Artist, Time and Genre cells are grey; the others keep the bright text.
fn cell_colour(c: table::Column) -> egui::Color32 {
    match c {
        table::Column::Artist | table::Column::Length | table::Column::Genre => theme::GREY,
        _ => theme::TEXT,
    }
}

/// Narrow defaults so the usual columns fit a 1280 px window; a wider set scrolls sideways.
fn col_width(c: table::Column) -> f32 {
    use table::Column::*;
    match c {
        Path => 300.0,
        Title => 230.0,
        Artist | Album | Comment => 160.0,
        Genre => 100.0,
        Rating => 76.0,
        Length | Bpm | Key | Year | PlayCount | Cues | Colour => 58.0,
        DateAdded | LastPlayed => 90.0,
    }
}

/// The Key as a small green pill (the text as the library holds it).
fn key_pill(ui: &egui::Ui, cell: egui::Rect, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(11.0), theme::OK_TEXT);
    let pill = egui::Rect::from_min_size(egui::pos2(cell.left() + 6.0, cell.center().y - 8.0), egui::vec2(g.size().x + 12.0, 16.0));
    ui.painter().rect_filled(pill, 8.0, theme::OK_FILL);
    ui.painter().rect_stroke(pill, 8.0, egui::Stroke::new(1.0, theme::OK_LINE), egui::StrokeKind::Inside);
    ui.painter().galley(pill.center() - g.size() / 2.0, g, theme::OK_TEXT);
}

/// Numbers sit against the right edge of their column, text against the left.
fn is_numeric(c: table::Column) -> bool {
    use table::Column::*;
    matches!(c, Bpm | Year | Length | PlayCount | Cues | DateAdded | LastPlayed | Colour)
}

/// Five-point stars drawn as shapes (the bundled font has no star glyph): `n` filled, the rest outlined faintly.
fn draw_stars_tone(ui: &egui::Ui, cell: egui::Rect, n: i64, lit: egui::Color32, scale: f32) {
    let n = n.clamp(0, 5);
    let r = 6.0 * scale;
    let gap = 14.0 * scale;
    let start = cell.left() + 6.0 * scale + r;
    for i in 0..5 {
        let c = egui::pos2(start + gap * i as f32, cell.center().y);
        let on = i < n;
        let col = if on { lit } else { theme::LINE };
        let mut mesh = egui::epaint::Mesh::default();
        let pt = |k: usize| {
            let rad = if k % 2 == 0 { r } else { r * 0.45 };
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            c + egui::vec2(a.cos(), a.sin()) * rad
        };
        mesh.colored_vertex(c, col);
        for k in 0..10 {
            mesh.colored_vertex(pt(k), col);
        }
        for k in 0..10u32 {
            mesh.add_triangle(0, 1 + k, 1 + (k + 1) % 10);
        }
        ui.painter().add(egui::Shape::mesh(mesh));
    }
}

/// The playlist tree: folders open and close, every row selects what the table shows.
fn tree_ui(ui: &mut egui::Ui, all: &[PlaylistNode], parent: Option<i64>, selected: Option<i64>, picked: &mut Option<Option<PlaylistNode>>) {
    tree_level(ui, all, parent, selected, picked, 0);
}

/// One row of the tree: an icon in front, the name, and the count at the right edge. `indent` is the depth; a folder shows an open/closed mark
/// (its state kept in the window's memory) and clicking its row both opens or closes it and shows its songs.
fn tree_row(ui: &mut egui::Ui, selected: bool, icon: &str, name: &str, count: Option<u64>, indent: usize, fold: Option<bool>) -> bool {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 6.0, egui::Color32::from_rgb(0x24, 0x30, 0x3F));
    } else if r.hovered() {
        ui.painter().rect_filled(rect, 6.0, theme::BOARD_RAISE);
    }
    let x0 = rect.left() + 6.0 + indent as f32 * 14.0;
    let x = x0;
    let _ = fold;
    ui.painter().text(egui::pos2(x + 6.0, rect.center().y), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(13.0), if selected { theme::ACCENT } else { theme::GREY });
    let right = rect.right() - 8.0;
    let mut name_right = right;
    if let Some(n) = count {
        let g = ui.painter().layout_no_wrap(thousands(n), egui::FontId::proportional(11.0), theme::GREY);
        let w = g.size().x;
        ui.painter().galley(egui::pos2(right - w, rect.center().y - g.size().y / 2.0), g, theme::GREY);
        name_right = right - w - 8.0;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), egui::FontId::proportional(13.0), theme::TEXT);
    job.wrap.max_width = (name_right - (x + 22.0)).max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('\u{2026}');
    let g = ui.painter().layout_job(job);
    ui.painter().galley(egui::pos2(x + 22.0, rect.center().y - g.size().y / 2.0), g, theme::TEXT);
    r.clicked()
}

fn tree_level(ui: &mut egui::Ui, all: &[PlaylistNode], parent: Option<i64>, selected: Option<i64>, picked: &mut Option<Option<PlaylistNode>>, depth: usize) {
    let mut kids: Vec<&PlaylistNode> = all.iter().filter(|n| n.parent == parent).collect();
    kids.sort_by_key(|n| n.position);
    for n in kids {
        match n.kind {
            PlaylistKind::Folder => {
                let id = ui.scope_id().with(("fold", n.id));
                let open = ui.data_mut(|d| *d.get_persisted_mut_or(id, true));
                if tree_row(ui, selected == Some(n.id), "\u{25B8}", &n.name, Some(n.items).filter(|c| *c > 0), depth, Some(open)) {
                    ui.data_mut(|d| d.insert_persisted(id, !open));
                    *picked = Some(Some(n.clone()));
                }
                if open {
                    tree_level(ui, all, Some(n.id), selected, picked, depth + 1);
                }
            }
            kind => {
                let icon = if kind == PlaylistKind::Smart { "\u{26A1}" } else { "\u{2261}" };
                // an imported list named like one of the fixed rows above is shown with its source, so the tree never has two of one name
                let mut label = n.name.clone();
                if parent.is_none() && ["Recently added", "Missing files", "Inbox: new arrivals"].contains(&n.name.as_str()) {
                    label = format!("{label} (imported)");
                }
                // a Traktor smart list Crate cannot say is an empty plain list that keeps the expression
                if kind == PlaylistKind::List && n.rule.is_some() {
                    label = format!("{label} (not supported)");
                }
                if tree_row(ui, selected == Some(n.id), icon, &label, Some(n.items), depth, None) {
                    *picked = Some(Some(n.clone()));
                }
            }
        }
    }
}

/// The screenshot/test hook: read a collection copy and import it, as the window would, before the first frame.
/// The Covers view, as on the approved board: six equal columns, 16 px of padding and gap, from the top. A card: the panel colour, a 1 px line,
/// radius 10; a picture 130 px high across the whole card (no picture: "art"), a 3 px edge in the song's colour, then title, artist, and tempo,
/// key (green) and length (right). A picked card has a 2 px blue outline; the others have nothing there, so nothing shifts.
#[allow(clippy::too_many_arguments)]
fn covers_ui(ui: &mut egui::Ui, table: &mut table::Table, src: &dyn table::TrackSource, picked: &mut std::collections::BTreeSet<[u8; 16]>, anchor: &mut Option<usize>, sel_row: &mut Option<[u8; 16]>, tags: &mut Option<crate::mytag::Panel>, cache: &mut crate::covers::Cache) {
    const COLS: usize = 6;
    const PAD: f32 = 16.0;
    const GAP: f32 = 16.0;
    const ART: f32 = 130.0;
    const EDGE: f32 = 3.0;
    const TEXT_H: f32 = 68.0;
    let card_h = 1.0 + ART + EDGE + TEXT_H + 1.0;
    let row_h = card_h + GAP;
    cache.begin_frame();
    let ctx = ui.ctx().clone();
    let page = ui.visuals().panel_fill;
    let n = if crate::board_sample::on() { table.rows.len().min(12) } else { table.rows.len() };
    let n_rows = n.div_ceil(COLS);
    let more = table.has_more();
    let mut near_end = false;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_viewport(ui, |ui, vp| {
        let avail = ui.available_width();
        let w = ((avail - PAD * 2.0 - GAP * (COLS as f32 - 1.0)) / COLS as f32).max(60.0);
        ui.set_height(n_rows as f32 * row_h + PAD);
        let origin = ui.min_rect().min;
        let first = ((vp.min.y - PAD) / row_h).floor().max(0.0) as usize;
        let last = (((vp.max.y / row_h).ceil() as usize) + 1).min(n_rows);
        if more && last + 2 >= n_rows {
            near_end = true;
        }
        for r in first..last {
            for c in 0..COLS {
                let i = r * COLS + c;
                let Some(row) = table.rows.get(i) else { break };
                let rect = egui::Rect::from_min_size(origin + egui::vec2(PAD + c as f32 * (w + GAP), PAD + r as f32 * row_h), egui::vec2(w, card_h));
                let resp = ui.interact(rect, ui.scope_id().with(("card", i)), egui::Sense::click());
                if resp.hovered() {
                    track_menu::mark_under(ui.ctx(), row.uid);
                }
                let p = ui.painter();
                p.rect_filled(rect, 10.0, theme::BOARD_PANEL);
                let art = egui::Rect::from_min_size(rect.min + egui::vec2(1.0, 1.0), egui::vec2(w - 2.0, ART));
                p.rect_filled(art, 0.0, theme::BOARD_RAISE);
                match cache.get(&ctx, row.uid, row.path.as_deref()) {
                    Some(Some(tex)) => {
                        // the picture fills the box, centred, the long side cropped
                        let ts = tex.size_vec2();
                        let s = (art.width() / ts.x).max(ART / ts.y);
                        let (vw, vh) = (art.width() / s / ts.x, ART / s / ts.y);
                        let uv = egui::Rect::from_min_max(egui::pos2((1.0 - vw) / 2.0, (1.0 - vh) / 2.0), egui::pos2((1.0 + vw) / 2.0, (1.0 + vh) / 2.0));
                        p.image(tex.id(), art, uv, egui::Color32::WHITE);
                    }
                    Some(None) => {
                        p.text(art.center(), egui::Align2::CENTER_CENTER, "art", egui::FontId::proportional(11.0), theme::ART_TEXT);
                    }
                    None => {}
                }
                // the corners of the card cut the picture: the page colour over what lies outside the radius
                corner_mask(p, rect.left_top(), 10.0, 1.0, 1.0, page);
                corner_mask(p, rect.right_top(), 10.0, -1.0, 1.0, page);
                p.rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left() + 1.0, art.bottom()), egui::vec2(w - 2.0, EDGE)), 0.0, colour_of(row.colour));
                p.rect_stroke(rect, 10.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);
                let (text_x, tw) = (rect.left() + 10.0, w - 20.0);
                let one = |text: &str, size: f32, color: egui::Color32| {
                    let mut j = egui::text::LayoutJob::simple_singleline(text.to_string(), egui::FontId::proportional(size), color);
                    j.wrap.max_width = tw;
                    j.wrap.max_rows = 1;
                    j.wrap.break_anywhere = true;
                    j.wrap.overflow_character = Some('\u{2026}');
                    j
                };
                let top = art.bottom() + EDGE + 8.0;
                let g = p.layout_job(one(row.title.as_deref().unwrap_or("(no title)"), 13.0, theme::TEXT));
                p.galley(egui::pos2(text_x, top), g, egui::Color32::WHITE);
                if let Some(a) = row.artist.as_deref().filter(|a| !a.trim().is_empty()) {
                    let g = p.layout_job(one(a, 12.0, theme::TEXT_2));
                    p.galley(egui::pos2(text_x, top + 18.0), g, egui::Color32::WHITE);
                }
                // tempo, key and length: 4 px below the artist, 8 px apart, the length at the right edge
                let y3 = top + 18.0 + 16.0 + 4.0;
                let mut x = text_x;
                if let Some(b) = row.bpm.filter(|b| *b > 0.0) {
                    let g = p.layout_no_wrap(format!("{b:.0}"), egui::FontId::proportional(12.0), theme::GREY);
                    let wd = g.size().x;
                    p.galley(egui::pos2(x, y3), g, egui::Color32::WHITE);
                    x += wd + 8.0;
                }
                if let Some(k) = row.key.as_ref().filter(|k| !k.trim().is_empty()) {
                    let g = p.layout_no_wrap(crate::keys::show(k), egui::FontId::proportional(12.0), theme::OK_TEXT);
                    p.galley(egui::pos2(x, y3), g, egui::Color32::WHITE);
                }
                let len = crate::covers::length_text(row.length_s);
                if !len.is_empty() {
                    let g = p.layout_no_wrap(len, egui::FontId::proportional(12.0), theme::GREY);
                    let wd = g.size().x;
                    p.galley(egui::pos2(rect.right() - 10.0 - wd, y3), g, egui::Color32::WHITE);
                }
                if picked.contains(&row.uid) && (!crate::board_sample::on() || i == 2) {
                    p.rect_stroke(rect, 10.0, egui::Stroke::new(2.0, theme::ACCENT), egui::StrokeKind::Outside);
                }
                if resp.clicked() {
                    *sel_row = Some(row.uid);
                    let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                    if shift && anchor.is_some() {
                        let a = anchor.unwrap();
                        *picked = (a.min(i)..=a.max(i)).filter_map(|k| table.rows.get(k).map(|x| x.uid)).collect();
                    } else if ctrl {
                        if !picked.remove(&row.uid) {
                            picked.insert(row.uid);
                        }
                        *anchor = Some(i);
                    } else {
                        *picked = std::iter::once(row.uid).collect();
                        *anchor = Some(i);
                    }
                    *tags = None;
                }
            }
        }
    });
    if near_end {
        table.load_more(src);
    }
}

/// The part of a square corner that lies outside a quarter circle of radius `r` (the card's rounded corner), in the page colour.
fn corner_mask(p: &egui::Painter, corner: egui::Pos2, r: f32, sx: f32, sy: f32, col: egui::Color32) {
    let c = corner + egui::vec2(sx * r, sy * r);
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(corner, col);
    const N: usize = 8;
    for k in 0..=N {
        let t = std::f32::consts::FRAC_PI_2 * k as f32 / N as f32;
        mesh.colored_vertex(c + egui::vec2(-sx * r * t.cos(), -sy * r * t.sin()), col);
    }
    for k in 0..N as u32 {
        mesh.add_triangle(0, 1 + k, 2 + k);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The views that draw their own body (Covers, Grouped) leave the table's code before the List's re-read at its end, so a search typed or a column
/// chosen in the toolbar has to narrow the songs here. True when the songs were read again.
fn prepare_view(view: crate::views::View, reset: bool, table: &mut Table, src: &dyn TrackSource) -> bool {
    if reset && matches!(view, crate::views::View::Covers | crate::views::View::Grouped) {
        table.reset(src);
        return true;
    }
    false
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use crate::views::View;
    use std::sync::{atomic::AtomicU64, Mutex};

    #[test]
    fn a_search_typed_in_the_toolbar_narrows_the_covers_grid() {
        let dir = std::env::temp_dir().join(format!("crate-covers-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = Library::open(&dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        let src = table::LibrarySource(lib.handle.clone());
        let mut t = Table::new();
        t.reset(&src);
        let all = t.total.unwrap();
        // the search box changes: the Covers grid draws table.rows, so they must be the narrowed ones
        t.search = "afrikan".into();
        assert!(prepare_view(View::Covers, true, &mut t, &src), "the songs are read again");
        let n = t.total.unwrap();
        assert!(n > 0 && n < all, "narrowed from {all} to {n}");
        assert!(t.rows.iter().all(|r| r.artist.as_deref().is_some_and(|a| a.to_lowercase().contains("afrikan"))), "every card is a match");
        // nothing typed, nothing read; and the List does its own re-read, so it is left alone here
        assert!(!prepare_view(View::Covers, false, &mut t, &src));
        assert!(!prepare_view(View::List, true, &mut t, &src));
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The Grouped view, as on the approved board: a list in groups by genre, the biggest group first. A group header is 34 px high (the bar colour, a
/// 1 px line above and below): an arrow, the name, "N tracks". A row is 32 px: a colour tick, the number, title, artist, tempo, key (green), length
/// and stars. The picked row is in the selection colour.
fn grouped_ui(
    ui: &mut egui::Ui,
    library: &Result<Library, String>,
    groups: &mut crate::grouped::Groups,
    table: &mut table::Table,
    picked: &mut std::collections::BTreeSet<[u8; 16]>,
    sel_row: &mut Option<[u8; 16]>,
    tags: &mut Option<crate::mytag::Panel>,
    pre: &mut crate::prelisten_ui::Pre,
    play: &mut Option<([u8; 16], String, String)>,
) {
    let Ok(lib) = library else { return };
    let h = lib.handle.clone();
    if let Err(e) = groups.refresh(&h, table) {
        ui.label(RichText::new(e).size(11.0).color(theme::GREY));
        return;
    }
    let line = egui::Stroke::new(1.0, theme::BOARD_LINE);
    let mut toggle: Option<usize> = None;
    let mut more: Option<usize> = None;
    let mut stop_play = false;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in 0..groups.groups.len() {
            if groups.groups[i].open && !groups.groups[i].loaded {
                if let Err(e) = groups.load(i, &h, table) {
                    ui.label(RichText::new(e).size(11.0).color(theme::GREY));
                }
            }
            let g = &groups.groups[i];
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, 0.0, theme::BOARD_BAR);
            p.hline(rect.x_range(), rect.top() + 0.5, line);
            p.hline(rect.x_range(), rect.bottom() - 0.5, line);
            let mut x = rect.left() + 16.0;
            for (text, size, colour, gap) in [
                (if g.open { "\u{25BE}".to_string() } else { "\u{25B8}".to_string() }, 13.0, theme::GREY, 10.0),
                (crate::grouped::Groups::name(g), 13.0, theme::TEXT, 10.0),
                (format!("{} {}", g.count, if g.count == 1 { "track" } else { "tracks" }), 12.0, theme::GREY, 0.0),
            ] {
                let gl = p.layout_no_wrap(text, egui::FontId::proportional(size), colour);
                let wd = gl.size().x;
                // LIB-062: the genre name is bold (one weight of font: drawn twice, 0.6 px apart)
                if colour == theme::TEXT {
                    p.galley(egui::pos2(x + 0.6, rect.center().y - gl.size().y / 2.0), gl.clone(), colour);
                }
                p.galley(egui::pos2(x, rect.center().y - gl.size().y / 2.0), gl, colour);
                x += wd + gap;
            }
            if resp.clicked() {
                toggle = Some(i);
            }
            if g.open {
                for (k, r) in g.rows.iter().enumerate() {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::hover());
                    let row_hover = ui.rect_contains_pointer(rect);
                    if row_hover {
                        track_menu::mark_under(ui.ctx(), r.uid);
                    }
                    let play_rect = egui::Rect::from_min_size(egui::pos2(rect.left() + 28.0, rect.top()), egui::vec2(40.0, 32.0));
                    let play_resp = ui.interact(play_rect, ui.scope_id().with(("grouped_play", i, k)), egui::Sense::click());
                    let body_rect = egui::Rect::from_min_max(egui::pos2(play_rect.right(), rect.top()), rect.max);
                    let body_resp = ui.interact(body_rect, ui.scope_id().with(("grouped_row", i, k)), egui::Sense::click());

                    let p = ui.painter();
                    if picked.contains(&r.uid) {
                        p.rect_filled(rect, 0.0, theme::SEL);
                    }
                    p.hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_ROW_LINE));
                    // the colour tick: 4 by 18, 12 px from the left, in a 28 px cell
                    p.rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.center().y - 9.0), egui::vec2(4.0, 18.0)), 2.0, colour_of(r.colour));

                    let on = pre.is_on(&r.uid);
                    if row_hover || picked.contains(&r.uid) || on {
                        let c0 = egui::pos2(play_rect.left() + 14.0, play_rect.center().y);
                        if on {
                            p.rect_filled(egui::Rect::from_center_size(c0, egui::vec2(9.0, 9.0)), 1.0, theme::GREY);
                        } else {
                            p.add(egui::Shape::convex_polygon(
                                vec![c0 + egui::vec2(-4.0, -6.0), c0 + egui::vec2(-4.0, 6.0), c0 + egui::vec2(6.0, 0.0)],
                                theme::GREY,
                                egui::Stroke::NONE,
                            ));
                        }
                    } else {
                        cell_text(p, play_rect, format!("{}", k + 1), 13.0, theme::GREY, false, 0.0, 8.0);
                    }

                    let flex = (rect.width() - (28.0 + 40.0 + 64.0 * 3.0 + 90.0)).max(100.0);
                    let widths = [flex * 3.0 / 5.0, flex * 2.0 / 5.0, 64.0, 64.0, 64.0];
                    let texts: [(String, egui::Color32); 5] = [
                        (r.title.clone().unwrap_or_default(), theme::TEXT),
                        (r.artist.clone().unwrap_or_default(), theme::TEXT_2),
                        (r.bpm.filter(|b| *b > 0.0).map(|b| format!("{b:.0}")).unwrap_or_default(), theme::TEXT_2),
                        (crate::keys::show(r.key.as_deref().unwrap_or("")), theme::OK_TEXT),
                        (crate::grouped::length(r.length_s), theme::TEXT_2),
                    ];
                    let mut x = play_rect.right();
                    for (w, (text, colour)) in widths.iter().zip(texts) {
                        let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(*w, 32.0));
                        cell_text(p, cell, text, 13.0, colour, false, 0.0, 8.0);
                        x += *w;
                    }
                    draw_stars_tone(ui, egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(90.0, 32.0)), r.rating.unwrap_or(0), theme::WARN, 0.9);

                    if play_resp.clicked() {
                        *sel_row = Some(r.uid);
                        *tags = None;
                        if on {
                            stop_play = true;
                        } else {
                            *play = Some((r.uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default()));
                        }
                    }
                    if body_resp.clicked() || body_resp.double_clicked() {
                        *sel_row = Some(r.uid);
                        let ctrl = ui.input(|i| i.modifiers.command);
                        if ctrl {
                            if !picked.remove(&r.uid) {
                                picked.insert(r.uid);
                            }
                        } else {
                            *picked = std::iter::once(r.uid).collect();
                        }
                        *tags = None;
                    }
                    if body_resp.double_clicked() {
                        if on {
                            stop_play = true;
                        } else {
                            *play = Some((r.uid, r.path.clone().unwrap_or_default(), r.title.clone().unwrap_or_default()));
                        }
                    }
                }
                if g.next.is_some() && ui.small_button("More").clicked() {
                    more = Some(i);
                }
            }
        }
    });
    if stop_play {
        pre.stop();
    }
    if let Some(i) = toggle {
        groups.toggle(i);
    }
    if let Some(i) = more {
        let _ = groups.load(i, &h, table);
    }
}

#[cfg(test)]
mod grouped_view_tests {
    use super::*;
    use crate::views::View;
    use std::sync::{atomic::AtomicU64, Mutex};

    #[test]
    fn a_search_typed_in_the_toolbar_narrows_the_grouped_groups() {
        let dir = std::env::temp_dir().join(format!("crate-grouped-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = Library::open(&dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        let h = lib.handle.clone();
        let src = table::LibrarySource(h.clone());
        let mut t = Table::new();
        t.reset(&src);
        let all = t.total.unwrap();
        let mut g = crate::grouped::Groups::new();
        g.refresh(&h, &t).unwrap();
        assert_eq!(g.groups.iter().map(|x| x.count).sum::<u64>(), all);
        // the search box changes: the window re-reads the songs for the Grouped view, then the groups follow the table
        t.search = "afrikan".into();
        assert!(prepare_view(View::Grouped, true, &mut t, &src), "the songs are read again");
        g.refresh(&h, &t).unwrap();
        let n = t.total.unwrap();
        assert!(n > 0 && n < all, "narrowed from {all} to {n}");
        assert_eq!(g.groups.iter().map(|x| x.count).sum::<u64>(), n, "the groups add up to the narrowed table");
        for i in 0..g.groups.len() {
            g.load(i, &h, &t).unwrap();
            assert!(g.groups[i].rows.iter().all(|r| r.artist.as_deref().is_some_and(|a| a.to_lowercase().contains("afrikan"))), "every row of every group is a match");
        }
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The colour a song is marked with (the library keeps a number: 0 none, 1 to 7 the palette), as a colour for the card's edge.
fn colour_of(c: Option<i64>) -> egui::Color32 {
    const PALETTE: [(u8, u8, u8); 7] = [(0xE5, 0x48, 0x4D), (0xF5, 0xA5, 0x24), (0xE8, 0xD4, 0x4D), (0x4C, 0xC3, 0x7A), (0x4C, 0x9A, 0xFF), (0xA7, 0x8B, 0xFA), (0xF4, 0x72, 0xB6)];
    match c {
        Some(n) if (1..=7).contains(&n) => {
            let (r, g, b) = PALETTE[(n - 1) as usize];
            egui::Color32::from_rgb(r, g, b)
        }
        _ => theme::LINE,
    }
}

/// Text in a cell: on one line, and where it is cut at the cell's edge it ends in an ellipsis. Returns the right edge of what was drawn.
#[allow(clippy::too_many_arguments)]
fn cell_text(p: &egui::Painter, cell: egui::Rect, text: String, size: f32, colour: egui::Color32, align_right: bool, left_pad: f32, right_pad: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), colour);
    job.wrap.max_width = (cell.width() - left_pad - right_pad).max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('\u{2026}');
    let g = p.layout_job(job);
    let w = g.size().x;
    let x = if align_right { cell.right() - right_pad - w } else { cell.left() + left_pad };
    p.galley(egui::pos2(x, cell.center().y - g.size().y / 2.0), g, colour);
    x + w
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn preimport(lib: &Library, nml: &std::path::Path) {
    let (done, phase) = (std::sync::atomic::AtomicU64::new(0), std::sync::Mutex::new(String::new()));
    if let Err(e) = crate::import_run::write_import(&lib.handle, &lib.dir, nml, &PathMap::new(), &done, &phase) {
        eprintln!("CRATE_SHOT_IMPORT: {e}");
    }
}


/// The Columns view's browser strip: 200 px high on a darker fill, three equal columns. Each has a 28 px header with the field's name, then 24 px
/// entries (name left, count right); the chosen entry has the selection fill and white text.
fn columns_strip(ui: &mut egui::Ui, b: &mut crate::columns::Browser) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 200.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::BOARD_BAR);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
    let cw = w / 3.0;
    let mut click: Option<(usize, Option<String>)> = None;
    for (i, (_, name, _)) in crate::columns::FIELDS.iter().enumerate() {
        let col = egui::Rect::from_min_size(egui::pos2(rect.left() + cw * i as f32, rect.top()), egui::vec2(cw, 200.0));
        if i > 0 {
            ui.painter().vline(col.left() + 0.5, col.y_range(), egui::Stroke::new(1.0, theme::BOARD_LINE));
        }
        let head = egui::Rect::from_min_size(col.min, egui::vec2(cw, 28.0));
        ui.painter().text(egui::pos2(head.left() + 12.0, head.center().y), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(12.0), theme::GREY);
        ui.painter().hline(col.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, theme::BOARD_LINE));
        let body = egui::Rect::from_min_max(egui::pos2(col.left(), head.bottom()), col.max);
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        cui.set_clip_rect(body.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt(("col-browser", i)).auto_shrink([false, false]).show(&mut cui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let list = b.lists[i].clone();
            for (v, n) in list {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(cw - 1.0, 24.0), egui::Sense::click());
                let chosen = b.sel[i].as_ref() == Some(&v);
                if chosen {
                    ui.painter().rect_filled(r.shrink2(egui::vec2(4.0, 0.0)), 4.0, theme::SEL);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r.shrink2(egui::vec2(4.0, 0.0)), 4.0, theme::BOARD_RAISE);
                }
                let txt = match &v {
                    Some(t) if i == 2 => crate::keys::show(t),
                    Some(t) => t.clone(),
                    None => "(none)".to_string(),
                };
                let colour = if chosen { egui::Color32::WHITE } else { theme::TEXT_2 };
                ui.painter().with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.right() - 44.0, r.bottom()))).text(egui::pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, txt, egui::FontId::proportional(12.5), colour);
                ui.painter().text(egui::pos2(r.right() - 12.0, r.center().y), egui::Align2::RIGHT_CENTER, n.to_string(), egui::FontId::proportional(11.5), if chosen { egui::Color32::WHITE } else { theme::GREY });
                if resp.clicked() {
                    click = Some((i, v));
                }
            }
        });
    }
    if let Some((i, v)) = click {
        b.click(i, v);
    }
}

/// Move the structured terms (bpm:120-128, key:8A, not genre:house ...) of the typed text into chips; the rest stays as text.
fn split_chips(chips: &mut Vec<String>, typed: &mut String) {
    let Ok(p) = combine_library::parse_query(typed) else { return };
    if p.chips.is_empty() {
        return;
    }
    let raw = typed.clone();
    let mut spans: Vec<(usize, usize)> = p.chips.iter().map(|c| c.span).collect();
    spans.sort();
    let mut parts = Vec::new();
    for (a, b) in &spans {
        match raw.get(*a..*b) {
            Some(s) if !s.trim().is_empty() => parts.push(s.trim().to_string()),
            _ => return,
        }
    }
    let mut rest = String::new();
    let mut at = 0;
    for (a, b) in &spans {
        if *a < at {
            return;
        }
        rest.push_str(&raw[at..*a]);
        at = *b;
    }
    rest.push_str(&raw[at..]);
    chips.extend(parts);
    *typed = rest.split_whitespace().collect::<Vec<_>>().join(" ");
}

/// Test renders only (`CRATE_SHOT_HOVER=<id>`): draws a hover tooltip at `Order::Tooltip` over `target`
/// when `CRATE_SHOT_HOVER` matches `id` or one of `aliases`.
pub(super) fn shot_hover_tip(ctx: &egui::Context, target: egui::Rect, id: &str, aliases: &[&str], tip: &str) {
    let Ok(want) = std::env::var("CRATE_SHOT_HOVER") else { return };
    if want != id && !aliases.contains(&want.as_str()) {
        return;
    }
    let screen = ctx.content_rect();
    let est_w = (tip.len() as f32 * 6.8 + 20.0).min(screen.width() - 16.0);
    let x = (target.right() - est_w).clamp(8.0, (screen.right() - est_w - 8.0).max(8.0));
    let y = (target.bottom() + 6.0).min((screen.bottom() - 32.0).max(8.0));
    egui::Area::new(egui::Id::unique(("shot-hover-tip", id)))
        .order(egui::Order::Tooltip)
        .fixed_pos(egui::pos2(x, y))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::BOARD_RAISE)
                .stroke(egui::Stroke::new(1.0, theme::LINE2))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.label(RichText::new(tip).size(12.0).color(theme::TEXT));
                });
        });
}

#[cfg(test)]
mod link_ipc_tests {
    use super::*;

    #[test]
    fn combine_link_ipc_signal_reloads_open_crate_library_without_restart() {
        let dir = std::env::temp_dir().join(format!("crate-app-link-ipc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let incoming_dir = dir.join("incoming");
        std::fs::create_dir_all(&incoming_dir).unwrap();
        let track_path = incoming_dir.join("synced_anthem.wav");
        std::fs::write(&track_path, b"FAKE-SYNCED-AUDIO").unwrap();
        let (sha256, size_bytes) = combine_sync::sha256_file(&track_path).unwrap();

        let ctx = egui::Context::default();
        let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
        assert_eq!(app.table.rows.len(), 0);
        assert!(app.tree.is_empty());

        // Close Crate's LibraryService temporarily only if needed, or import via SQLite/LibraryService.
        // Wait: LibraryService allows external SQLite writes on separate connections in WAL mode!
        // Here we verify Combine Link writing into the shared DB + IPC signal reloads Crate's tree/table/total.
        let uid_hex = sha256[..32].to_string();
        let mut manifest = combine_sync::SyncManifest::new("yoga-1", "YOGA", "DECKS", combine_sync::SyncScope::Playlists);
        manifest.transfer_id = "tx-crate-reload-1".into();
        manifest.playlist_names.push("Synced Warmup".into());
        manifest.tracks.push(combine_sync::SyncTrackEntry {
            uid_hex: uid_hex.clone(),
            relative_path: "synced_anthem.wav".into(),
            file_name: "synced_anthem.wav".into(),
            size_bytes,
            mtime_ms: 1_700_000_000_000,
            sha256,
            title: "Synced Anthem".into(),
            artist: "YOGA DJ".into(),
            bpm: Some(124.0),
            key: "8A".into(),
            ..Default::default()
        });
        manifest.playlists.push(combine_sync::SyncPlaylistEntry {
            name: "Synced Warmup".into(),
            kind: "list".into(),
            track_uids: vec![uid_hex],
        });
        manifest.recompute_totals();

        let summary = combine_sync::import_manifest_to_library(
            &dir.join(crate::library::DB_NAME),
            &dir.join(crate::library::SESSION_NAME),
            &incoming_dir,
            &manifest,
        )
        .unwrap();
        combine_sync::write_ipc_refresh_signal(&dir, &summary, &manifest).unwrap();

        // Trigger Crate's live watcher without restarting Crate.
        std::thread::sleep(std::time::Duration::from_millis(450));
        app.follow_other_windows(&ctx);

        assert_eq!(app.table.rows.len(), 1, "open Crate table should show newly imported track");
        assert_eq!(app.table.rows[0].title.as_deref(), Some("Synced Anthem"));
        assert_eq!(app.all_total, Some(1));
        assert!(app.tree.iter().any(|n| n.name == "Synced Warmup"), "open Crate tree should show imported playlist");
        assert!(app.link_notice.as_ref().is_some_and(|(_, msg)| msg.contains("YOGA") && msg.contains("1 new track")));

        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}