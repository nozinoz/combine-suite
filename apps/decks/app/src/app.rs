//! App state and behaviour: loading songs, Cruise, preview, recording, analysis, settings.
//! Drawing lives in ui_main.rs (header, FX, decks, mixer) and ui_browser.rs (browser, settings).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Ui};

use crate::audio::{self, AudioOut};
use crate::engine::{AUTO_FADE_SECS, BEND_SENS, Engine, EqType, NDECKS, Routing, XfSide};
use crate::grid::{CuePoint, CueType};
use crate::ui_deck::{AdvPage, DEFAULT_HEADER, DeckSize, DeckUi, HeaderField};
use crate::library::{self, Analysed, DEMOS, Entry, ScanMsg, Source};
use crate::outputs::{AutoSetup, AutoStep, CurrentSetup, DeviceMemory, ExtOptions, MixingMode, Pickup, SeenDevice};
use crate::recorder;
use crate::track::{self, Track};
use crate::widgets::*;

/// A track counts as played after this many seconds (Transport.Played… default 10.0).
pub const PLAYED_SECS: f64 = 10.0;


pub struct PendingLoad {
    pub idx: usize,
    /// The track, with the collection's analysis result when the load worker made it (rc.41).
    pub rx: Receiver<Result<(Track, Option<crate::library::AnalysisResult>), String>>,
    pub autoplay: bool,
    /// Load even if the deck plays (Load next at end of track).
    pub force: bool,
    /// rc.33 Load as Stem: the load came from the alternative gesture (Shift + drag-drop).
    pub alt: bool,
}

/// HV-156: a saved deck flavour "loop" comes back only where the Loop Deck is offered (test builds); a release build starts the deck
/// as a Track Deck.
pub(crate) fn loop_flavor_restored(tag: &str, offered: bool) -> bool {
    tag == "loop" && offered
}

/// HV-156: the loop memory armed in all the Loop Decks (HV-142's notice counts what is actually armed).
pub(crate) fn loops_held_bytes(eng: &Engine) -> u64 {
    eng.loopdecks.iter().flatten().map(|l| l.bytes()).sum()
}

/// HV-156 / HV-142: everything the decks hold (every deck's track and stems, and the armed loops).
pub(crate) fn decks_held_bytes(eng: &Engine) -> u64 {
    (0..NDECKS)
        .map(|k| {
            eng.decks[k].track.as_ref().map_or(0, |x| crate::memguard::track_bytes(x.data.len() / 2))
                + eng.decks[k].stems.as_ref().map_or(0, |s| s.iter().map(|p| p.bytes() as u64).sum::<u64>())
        })
        .sum::<u64>()
        + loops_held_bytes(eng)
}

pub struct App {
    /// The user interface's copy of the engine (only this thread uses it). The audio thread owns
    /// the engine that makes the sound; `link` keeps the two in step every frame (rt.rs).
    pub engine: Arc<Mutex<Engine>>,
    pub link: crate::rt::Link,
    /// The audio supervisor: streams, device loss and reopening (audio.rs).
    pub audio_sys: audio::AudioSystem,
    /// HV-044: the DJ power plan while a stream is open (power.rs).
    pub(crate) power: crate::power::PowerPlan<crate::power::Real>,    /// HV-088: DJ power mode (djmode.rs) and its frame state.
    pub dj: crate::djmode::DjMode<crate::djmode::Real>,
    /// HV-086/088: DJ power mode's settings for this soak run only (`--dj-mode`); never saved.
    pub dj_test: Option<crate::djmode::DjSettings>,
    pub dj_ui: crate::djmode::DjUi,
    /// Last sound card status shown.
    pub(crate) audio_version: u64,    pub audio: Option<AudioOut>,
    pub audio_status: String,
    /// While the sound card is lost or not responding: the banner over the decks.
    pub(crate) audio_banner: Option<String>,    pub entries: Vec<Entry>,
    pub search: String,
    pub selected: Option<usize>,
    /// The selection moved by the keyboard or a controller: scroll the list so it stays in view (HV-065).
    pub follow_sel: bool,
    /// The track list scroll offset, always a whole number of rows (HV-065).
    pub list_off: f32,
    /// The track list's row height and visible height last frame (tests read it).
    pub list_view: (f32, f32),
    /// Mouse-wheel pixels not yet worth a whole row (HV-065).
    pub list_wheel: f32,
    pub view: View,
    pub scan_rx: Option<Receiver<ScanMsg>>,
    pub scanning: bool,
    pub loading: [Option<PendingLoad>; NDECKS],
    /// Deck user interface state (zoom, Advanced Panel pages, MOVE settings, TAP ...).
    pub dui: DeckUi,
    /// HV-288: which look the Vinyl layout draws (variations for the design check).
    pub vinyl: crate::ui_vinyl::Look,
    /// HV-288 phase 2: what Vinyl mode changed in FX units 1 and 2 (None while another layout is shown), and the held peaks of the channel rings.
    pub vinyl_fx_saved: Option<[crate::ui_vinyl::FxSaved; 2]>,
    pub vinyl_peaks: [crate::ui_vinyl::PeakHold; 4],
    /// HV-285: the controller editor window, when open.
    pub ceditor: Option<crate::ui_ceditor::CEditor>,
    pub cruise: crate::cruise::Cruise,
    /// Mixer, master section, header, keyboard and layout state (mixer package).
    pub mx: crate::ui_master::MasterUi,
    /// Controller Manager: keyboard mappings.
    pub kb: crate::ui_controller::KbState,
    pub four_decks: bool,
    pub layout: Layout,
    /// Left and right slot of the top global section.
    pub global: [GlobalPanel; 2],
    pub message: String,
    /// HV-230: how many times the engine has kept a started deck from taking the tempo master over playing loops, as the screen has seen it.
    pub seen_kept_clock: u32,
    /// HV-230 stage 2: how many automatic key lock switches the screen has seen, and each Loop Deck's switch as last seen.
    pub seen_kl_auto: u32,
    /// HV-230: the settings are to be saved at the next frame of a Loop Deck panel (a real press changed the user's key lock choice).
    pub kl_save: bool,
    pub kl_prev: [bool; NDECKS],
    /// HV-156: the loop memory the Loop Decks held when the memory notice last looked (a notice when it grows past 60 %).
    pub loop_mem_seen: u64,
    /// HV-086: the graphics backend this start uses (None: WGPU_BACKEND or a test decides).
    pub gpu_backend: Option<&'static str>,
    /// HV-080: a crash report saved since the last notice (shown once at start).
    pub crash_notice: Option<std::path::PathBuf>,
    /// rc.33: why RECORD did not start, shown in a window until OK.
    pub rec_refusal: Option<String>,
    /// HV-080: Windows is ending the session and the close has been asked for.
    pub session_closing: bool,
    /// rc.37: the closing work has run (logic and ui may both see the close request).
    pub closed_once: bool,
    /// Last UI time (`ctx.input(|i| i.time)`) when `crate_sync::poll_deltas` ran.
    pub last_crate_sync: f64,
    /// HV-081: songs waiting for their stems and the separation running (one child process).
    pub stem_jobs: crate::stemjobs::StemJobs,
    /// HV-081: stems being read from the store for a deck, with the song they belong to.
    /// HV-084: compact stems come with the job that makes them from the song.
    /// HV-145: when each deck's stem load started (for the "stems loaded ... in N ms" line).
    pub(crate) stem_load_t0: [Option<std::time::Instant>; NDECKS],    pub stem_loading: [Option<(Arc<crate::track::Track>, std::sync::mpsc::Receiver<Result<(crate::stemdeck::Stems, Option<crate::livestems::LiveJob>), String>>)>; NDECKS],
    /// HV-081: the songs with stems ready in the chosen mode (the browser's mark), read from the
    /// store when first needed and kept up as separations finish.
    pub stems_ready: Option<(crate::stems::Mode, std::collections::HashSet<String>)>,
    /// HV-084: when the library was last checked for songs without stems.
    pub stems_lib_at: Option<std::time::Instant>,
    /// HV-146: the stems store's size and when it was read (the storage display)
    pub stems_info: Option<(std::time::Instant, crate::stems_store::StoreInfo)>,
    /// HV-084 phase D: each deck's live stems being made (Preferences > Loading > live stems).
    pub live_stems: [Option<crate::livestems::LiveJob>; NDECKS],
    /// HV-084 phase D: live stems on for a soak run only (HARVESTA_SOAK_LIVE_STEMS=1), not saved.
    pub live_stems_test: bool,
    /// The song file each deck's live stems are for.
    pub live_files: [Option<PathBuf>; NDECKS],
    /// HV-098: the time left of each deck's live pass.
    pub live_eta: [crate::stemjobs::Eta; NDECKS],
    /// HV-240: the live separations are at half pace for heat now (logged on each change).
    pub live_braked: bool,
    /// HV-098: live passes whose song left the deck well on (50 % or more): they go on in the
    /// background and their stems are stored for the song. (file, job, time left)
    pub live_detached: Vec<(PathBuf, crate::livestems::LiveJob, crate::stemjobs::Eta)>,
    /// One Stem Deck load at a time (see `stemdeck::LoadGate`).
    pub load_gate: crate::stemdeck::LoadGate,
    /// Whether any deck played at the last frame (for the log's stems_queue line).
    pub last_playing: bool,
    /// Portable stems: an export or import running (its report comes back here).
    pub stems_moving: Option<std::sync::mpsc::Receiver<String>>,
    /// rc.33: deck flavour choices from the menu or Preferences, applied with the engine at hand.
    pub flavor_req: Vec<(usize, bool)>,
    /// A soak (HV-086): a load follows the deck's flavour, never the Load as Stem gesture.
    pub soak_plain: bool,
    /// HV-020: the Remix Decks' screen state and sample loading (ui_remix.rs).
    pub rmx_ui: crate::ui_remix::RemixUi,
    /// rc.33 Load as Stem: the next load is the alternative gesture (Shift held on the drop).
    pub load_alt: bool,
    /// rc.33: the stems being read for a deck switch it to a Stem Deck when they arrive (the
    /// song was loaded "as stem").
    pub stem_switch: [bool; NDECKS],
    /// rc.33: a Stem Deck whose song has no stems: the offer to make them (deck, entry).
    pub stem_offer: Option<(usize, Option<usize>)>,
    /// Track Collection, playlists, History and browser state (browser_logic.rs).
    pub lib: crate::browser_logic::Lib,
    /// Analysis results saved by earlier versions (used once, when files are first imported).
    pub old_analysis: HashMap<String, (f64, Option<u8>, f64)>,
    pub ctx: egui::Context,
    pub analyse_rx: Option<Receiver<Analysed>>,
    pub analyse_total: usize,
    pub analyse_done: usize,
    // preview player
    pub preview_load: Option<(usize, Receiver<Result<Track, String>>)>,
    pub preview_idx: Option<usize>,
    // recorder
    pub recording: Option<recorder::RecInfo>,
    /// The recorder's own sender, for CUT.
    pub rec_ctl: Option<std::sync::mpsc::Sender<recorder::RecMsg>>,
    /// Source External: the input's pump (recorder::capture_feed).
    pub rec_capture: Option<recorder::Capture>,
    /// The last file the recorder finished, shown with an Open folder button (HV-031).
    pub last_recording: Option<PathBuf>,
    /// HV-136: the cheat sheet key is held.
    pub cheat_open: bool,
    /// HV-126: the running recording's set (which song started when), and the writer of its sheets after a stop.
    pub rec_set: Option<crate::rectracklist::RecSession>,
    pub rec_sheets: Option<(std::sync::mpsc::Receiver<Vec<crate::rectracklist::FileMarkers>>, std::thread::JoinHandle<()>)>,
    /// HV-126: "start recording at the first play" has fired this session.
    pub rec_auto_done: bool,
    // settings
    pub show_settings: bool,
    pub settings_page: usize,
    /// HV-172: the Preferences search box, what the pages hold (its index and the panels' marks), and when it was last read.
    pub prefs_query: String,
    pub prefs_index: Option<(Vec<crate::prefs_tidy::Item>, Vec<crate::prefs_tidy::PanelInfo>)>,
    pub prefs_marks: Vec<bool>,
    pub prefs_stale: bool,
    pub prefs_indexed_at: f64,
    /// Preferences fills the window (first start setup screen).
    pub prefs_full: bool,
    pub prefs: Prefs,
    pub devices: Vec<String>,
    /// Name and driver type of the system's default output (shown in Audio Setup).
    pub default_device: Option<String>,
    pub main_device: Option<String>,
    pub phones_device: Option<String>,
    pub restart_audio: bool,
    /// Outputs of the system's own sound system, for the headphone device.
    pub phones_devices: Vec<String>,
    /// Output routing and the answer to the External offer, per sound card (outputs.rs).
    pub dev_mem: DeviceMemory,
    /// Lists the sound cards of every driver on its own thread (None for screenshots).
    pub watcher: Option<audio::DeviceWatcher>,
    /// The newest device list.
    pub dev_infos: Vec<audio::DevInfo>,
    /// The chosen Audio Device was in the newest list (it coming back while another card plays
    /// in its place switches back to it).
    pub(crate) chosen_listed: bool,    pub(crate) pickup: Pickup,    /// HV-047: the Xone:DB2 set up by itself until the user chooses the audio set-up themselves
    /// (`audio_by_user`, saved); `db2_asked`: "Use the Xone:DB2 set-up" was pressed.
    pub(crate) auto_setup: AutoSetup,    pub audio_by_user: bool,
    pub db2_asked: bool,
    pub(crate) auto_check_at: Option<std::time::Instant>,    /// A multichannel card offered External mixing (its prompt shows while this is set).
    pub ext_offer: Option<SeenDevice>,
    /// The device the engine's output routing belongs to.
    pub routed_for: Option<String>,
    // screenshot
    pub shot_path: Option<PathBuf>,
    pub frames: u32,
    pub shot_requested: bool,
    /// Frames a screenshot waited for the test commands' loads.
    pub shot_wait: u32,
    pub shot_done: Arc<AtomicBool>,
    /// Rows shown in the browser this frame.
    pub vis: Vec<usize>,
    pub want_folder_dialog: bool,
    pub want_import: bool,
    pub want_export: bool,
    pub want_rec_dir: bool,
    pub want_perf_save: bool,
    pub confirm_reset_settings: bool,
    /// The update checker (update.rs) and Later on its reminder (until the next start).
    pub updater: crate::update::Updater,
    pub update_later: bool,
    /// HV-149: a `--script` "guide" screenshot waiting for its frames (file, frames to wait).
    pub guide_shot: Option<(PathBuf, u8)>,
    /// HV-129: which deck started playing last (a counter per deck, 0 = never) and who was playing at the last look.
    pub play_started: [u64; crate::engine::NDECKS],
    pub play_prev: [bool; crate::engine::NDECKS],
    pub play_seq: u64,
    /// `--soak <minutes>`: the unattended stability run (soak.rs).
    pub soak: Option<crate::soak::Soak>,
    /// rc.40: the test-only commands (--load, --stemdeck, --fx, --script; testrun.rs).
    pub test: Option<crate::testrun::TestRun>,
    /// Keeps the window's position and size for the next start (winstate.rs); idle for screenshots and soak.
    pub win: crate::winstate::Tracker,
    /// HV-085: the rig guide and rig profiles.
    pub rig: crate::ui_rig::RigUi,
    /// Part 1 #10 UI prep: 8-deck bank toggle (false = A-D, true = E-H).
    pub deck_bank_eh: bool,
    /// Context-collapsible UI state for the E-H hybrid / Inserts / PerfCap / Macro strip.
    pub hybrid_bar_open: bool,
    pub hybrid_collapsed: bool,
    /// Native VST3/CLAP plugin insert rack drawer/window open flag.
    pub plugin_rack_open: bool,
    /// Part 1 #6 UI prep: beat-locked drum fill trigger & controls.
    pub drum_fill_on: bool,
    pub drum_fill_density: f32,
    pub drum_fill_div: u8,
    /// Context-collapsible UI state for the Drum Fill / Buildup strip.
    pub fill_tray_open: bool,
    pub fill_collapsed: bool,
    /// DECKS v2.1.0 runtime (EngineService/TCP door, 8-deck E-H hybrid, plugin host, PerfCapture, macro scripting).
    pub v2_runtime: Box<crate::v2_engine_bridge::V2AppRuntime>,
}

impl App {
    /// `shot_four`: with --screenshot, show the 4-deck layout instead of the default 2 decks.
    pub fn new(cc: &eframe::CreationContext<'_>, shot_path: Option<PathBuf>, shot_four: bool) -> Self {
        // HV-095 (the Yoga, 13 Nov: "wgpu error: Invalid surface" in Surface::configure ended the
        // program, three copies starting at once): a graphics error is logged, never fatal. wgpu's
        // own handler panics; the window's next frame gets the surface back by itself (egui-wgpu
        // reconfigures or recreates it when the texture comes back Outdated or Lost). The log
        // keeps the first 20 errors and then every 100th, so a storm cannot fill it.
        if let Some(rs) = cc.wgpu_render_state.as_ref() {
            // HV-136: the dark-booth filter's pipeline
            crate::darkbooth::init(rs);
            // the device error handler is surface_guard::install_handler (main.rs); a second on_uncaptured_error here would replace it (int.61)
        }
        let ctx = cc.egui_ctx.clone();
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = grey(22);
        style.visuals.extreme_bg_color = grey(14);
        style.visuals.selection.bg_fill = SELECT_BLUE;
        style.visuals.window_fill = grey(30);
        ctx.set_global_style(style);
        crate::widgets::install_ui_font(&ctx);

        let screenshot = shot_path.is_some();
        let settings = if screenshot {
            Settings::for_layout(if shot_four { Layout::Extended } else { Layout::Mixer })
        } else {
            Settings::load()
        };
        track::set_bpm_preset(settings.bpm_preset);
        // the chosen sample rate and fallback device must be known before the card opens
        for (k, v) in &settings.mx {
            crate::ui_master::apply_audio_kv(k, v);
        }
        // the sound card's rate (read without opening a stream, so also for screenshots; HV-063:
        // for ASIO without loading the driver: the chosen rate, confirmed when the stream opens)
        crate::splash::step("Checking the sound card");
        let rate = audio::probe_rate(settings.main_device.as_deref());
        let sr = rate.unwrap_or(audio::FALLBACK_SR);
        // the audio thread's engine and the user interface's copy start out the same
        let mut rt_eng = Engine::new(sr);
        let shared = rt_eng.v2_shared.clone();
        let plugin_endpoints = rt_eng.v2_audio.take_plugin_ui_endpoints();
        let (link, rt) = crate::rt::pair(rt_eng);
        let audio_sys = audio::AudioSystem::start(rt);
        if !screenshot {
            crate::health::start(audio_sys.stats.clone(), audio_sys.device.clone());
            // HV-032, soaks only: a thread off CPU 0 that tells a whole-machine stop from CPU 0 held
            crate::witness::start_if_enabled();
            // a hybrid CPU's slow cores and lower clocks are for background work, not a set
            let ok = crate::sys::no_power_throttling();
            crate::health::event("power_throttling", if ok { "off for DECKS" } else { "Windows did not take the request" });
            // HV-032: the audio callback stays off CPU 0 unless a soak asks to compare
            let cpus = crate::sys::plan_audio_cpus(std::env::var("HARVESTA_AUDIO_CPU0").ok().as_deref() == Some("1"));
            crate::health::event("audio_cpus", &cpus);
            // HV-139: the heat and power guard reads the computer every 2 s and sheds optional work (never audio) when it is hot, held back or low on battery
            crate::heatguard::start();
        }
        let mut ui_eng = Engine::new(sr);
        ui_eng.v2_shared = shared.clone();
        let engine = Arc::new(Mutex::new(ui_eng));
        {
            let mut e = engine.lock().unwrap();
            e.routing = settings.routing;
            e.eq_type = settings.eq_type;
            e.auto_fade_secs = settings.auto_fade_secs;
            e.bend_sens = settings.bend_sens;
            e.beat_sync = settings.beat_sync;
            e.phase_sync_on_exit = settings.phase_sync_exit;
            e.sync_to_clock = settings.sync_to_clock;
            e.loop_kl_limit = settings.loop_kl_limit;
            e.snap = settings.snap;
            e.quant = settings.quant;
            for d in 0..NDECKS {
                e.decks[d].xf_side = settings.xf_sides[d];
            }
            for (k, v) in &settings.fx {
                e.fx.load_kv(k, v);
            }
            e.fx.apply_loaded();
            for (k, v) in &settings.mx {
                crate::ui_master::load_mixer_kv(&mut e, k, v);
            }
        }
        track::set_key_open(settings.key_open);
        let prefs = settings.prefs.clone();
        let prefs_update_check = prefs.update_check;

        crate::splash::step("Preparing the decks");
        let mut entries = library::demo_entries();
        // The decks start empty, as in Traktor. Only the screenshot runs load two demo grooves
        // (making them takes seconds), shown part-way into their tracks with a few hot cues set.
        if screenshot {
            let mut eng = engine.lock().unwrap();
            for d in 0..2 {
                let demo = &DEMOS[d];
                let t = track::demo_track(demo.title, demo.bpm, demo.bars, demo.root, demo.style);
                entries[d].bpm = Some(t.bpm);
                entries[d].seconds = Some(t.seconds());
                entries[d].key = t.key;
                eng.decks[d].load(Arc::new(t), Some(d));
            }
            for d in 0..2 {
                let deck = &mut eng.decks[d];
                let t = deck.track.clone().unwrap();
                let b = t.beat_frames();
                deck.pos = t.grid_offset + b * (64.0 + 16.0 * d as f64);
                deck.cue = t.grid_offset;
                for i in 0..(5 + d) {
                    let mut c = CuePoint::new(CueType::Cue, t.grid_offset + b * 32.0 * i as f64, 0.0);
                    c.hotcue = Some(i);
                    deck.cues.push(c);
                }
            }
            // deck A made tempo master by hand, as in the reference pictures
            eng.master_deck = Some(0);
        }

        // HV-044: a plan left switched by a killed run is put back before anything plays
        let mut power = crate::power::PowerPlan::new(crate::power::Real, crate::power::note_path());
        // HV-088: and DJ power mode's settings left changed by a killed run (or a Windows restart)
        let mut dj = crate::djmode::DjMode::new(crate::djmode::Real, crate::djmode::journal_path());
        if !screenshot {
            power.restore_left_over();
            dj.restore_left_over();
        }
        let mut app = App {
            engine,
            link,
            audio_sys,
            power,
            dj,
            dj_test: None,
            dj_ui: Default::default(),
            audio_version: 0,
            audio: None,
            audio_status: "PREVIEW".to_string(),
            audio_banner: None,
            entries,
            search: String::new(),
            selected: Some(1),
            follow_sel: false,
            list_off: 0.0,
            list_view: (0.0, 0.0),
            list_wheel: 0.0,
            view: View::Collection,
            scan_rx: None,
            scanning: false,
            loading: [None, None, None, None],
            dui: DeckUi::default(),
            vinyl: crate::ui_vinyl::Look { mixer: true, ..Default::default() },
            vinyl_fx_saved: None,
            vinyl_peaks: Default::default(),
            ceditor: None,
            cruise: Default::default(),
            mx: Default::default(),
            kb: crate::ui_controller::KbState::load(),
            four_decks: settings.layout.clamp_decks(settings.prefs.decks) == 4,
            layout: settings.layout,
            global: settings.global,
            gpu_backend: None,
            loop_mem_seen: 0,
            seen_kept_clock: 0,
            seen_kl_auto: 0,
            kl_save: false,
            kl_prev: [true; NDECKS],
            message: "Ready… Pick a song and press LOAD A or LOAD B, or turn on CRUISE to let the music play by itself."
                .to_string(),
            crash_notice: None,
            flavor_req: Vec::new(),
            soak_plain: false,
            rmx_ui: Default::default(),
            load_alt: false,
            stem_switch: [false; NDECKS],
            stem_offer: None,
            rec_refusal: None,
            session_closing: false,
            closed_once: false,
            last_crate_sync: 0.0,
            stem_jobs: Default::default(),
            stem_load_t0: [None; NDECKS],
            stem_loading: std::array::from_fn(|_| None),
            live_stems: std::array::from_fn(|_| None),
            live_stems_test: false,
            live_files: std::array::from_fn(|_| None),
            live_eta: Default::default(),
            live_braked: false,
            live_detached: Vec::new(),
            load_gate: Default::default(),
            last_playing: false,
            stems_ready: None,
            stems_lib_at: None,
            stems_info: None,
            stems_moving: None,
            lib: crate::browser_logic::Lib::new(),
            old_analysis: HashMap::new(),
            ctx: ctx.clone(),
            analyse_rx: None,
            analyse_total: 0,
            analyse_done: 0,
            preview_load: None,
            preview_idx: None,
            recording: None,
            rec_ctl: None,
            rec_capture: None,
            last_recording: None,
            cheat_open: false,
            rec_set: None,
            rec_sheets: None,
            rec_auto_done: false,
            show_settings: false,
            settings_page: 0,
            prefs_query: String::new(),
            prefs_index: None,
            prefs_marks: Vec::new(),
            prefs_stale: true,
            prefs_indexed_at: 0.0,
            prefs_full: false,
            prefs,
            devices: Vec::new(),
            default_device: audio::default_output_label(),
            main_device: settings.main_device,
            phones_device: settings.phones_device,
            restart_audio: false,
            phones_devices: Vec::new(),
            dev_mem: settings.devices.clone(),
            watcher: if screenshot { None } else { audio::DeviceWatcher::start() },
            dev_infos: Vec::new(),
            chosen_listed: false,
            pickup: Pickup::default(),
            auto_setup: AutoSetup::default(),
            audio_by_user: settings.audio_by_user,
            db2_asked: false,
            auto_check_at: None,
            ext_offer: None,
            routed_for: None,
            shot_path,
            frames: 0,
            shot_requested: false,
            shot_wait: 0,
            shot_done: Arc::new(AtomicBool::new(false)),
            vis: Vec::new(),
            want_folder_dialog: false,
            want_import: false,
            want_export: false,
            want_rec_dir: false,
            want_perf_save: false,
            confirm_reset_settings: false,
            updater: if screenshot && crate::build_info::env_override("HARVESTA_UPDATE_URL").is_none() { crate::update::Updater::none() } else { crate::update::Updater::start(prefs_update_check, ctx.clone()) },
            update_later: false,
            guide_shot: None,
            play_started: [0; crate::engine::NDECKS],
            play_prev: [false; crate::engine::NDECKS],
            play_seq: 0,
            soak: None,
            test: None,
            win: crate::winstate::Tracker::default(),
            rig: Default::default(),
            deck_bank_eh: false,
            hybrid_bar_open: false,
            hybrid_collapsed: false,
            plugin_rack_open: false,
            drum_fill_on: false,
            drum_fill_density: 0.5,
            drum_fill_div: 2,
            fill_tray_open: false,
            fill_collapsed: false,
            v2_runtime: Box::new(crate::v2_engine_bridge::V2AppRuntime::new(
                shared,
                crate::engine::CLOCK_DEFAULT_BPM as f32,
                sr as u32,
                (!screenshot).then(|| crate::library::data_dir().join("scripts")),
            )),
        };
        app.v2_runtime.attach_plugin_endpoints(plugin_endpoints);
        // First start (no saved preferences yet): open Preferences > Audio Setup so the shop
        // speakers can be chosen, the way the reference picture shows the original.
        let first_start = screenshot || Settings::file().map(|f| !f.exists()).unwrap_or(true);
        // HV-047: the Xone:DB2's mixer on USB and no audio set-up chosen yet (a fresh install):
        // it is set up before the sound card opens, from the device watcher's first list
        let mut auto_done = false;
        if !screenshot && !app.audio_by_user && crate::db2::present() == Some(true) {
            crate::splash::step("Setting up the mixer");
            let until = std::time::Instant::now() + std::time::Duration::from_secs(6);
            let mut list = None;
            while list.is_none() && std::time::Instant::now() < until {
                list = app.watcher.as_ref().and_then(|w| w.poll());
                if list.is_none() {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            }
            let e = app.engine.clone();
            let mut eng = e.lock().unwrap();
            if let Some(list) = list {
                app.take_device_list(list, &mut eng);
            }
            auto_done = app.main_device.is_some() && eng.mixing == MixingMode::External && !app.audio_by_user;
            // the card opens just below
            app.restart_audio = false;
        }
        if screenshot {
            if first_start && !auto_done {
                crate::splash::step("Listing audio devices");
                app.refresh_devices();
            }
        } else if app.shot_path.is_none() {
            // HV-149: the guided set-up opens by itself for a new user only (no settings file and no first-run marker), also on the
            // DB2 shortcut (its sound and mixer steps are then already done); a walk closed half-way is only reminded of
            let progress = crate::firstrun::load();
            match crate::firstrun::start_rule(!first_start, progress.as_ref()) {
                crate::firstrun::Start::Open => {
                    crate::splash::step("Listing audio devices");
                    app.refresh_devices();
                    app.open_rig_guide(0);
                    if auto_done {
                        use crate::firstrun::{State, Step};
                        for st in [Step::Sound, Step::Mixer] {
                            app.rig.progress.set(st, State::Done);
                        }
                    }
                }
                crate::firstrun::Start::Remind(n) => {
                    app.message = format!("Finish setting up: {n} steps left. Help > Set Up DECKS opens the guide.");
                }
                crate::firstrun::Start::Nothing => {}
            }
        }
        // the sound card opens as on any start (silent until a deck plays); the screenshot then
        // shows its real buffer size and latency in Audio Setup
        crate::splash::step("Opening the sound card");
        app.start_audio();
        // Track Collection, playlists and browser preferences (imports music folders on the
        // first run and when "Import Music-Folders at Startup" is on)
        crate::splash::step("Loading the collection");
        app.init_library(&ctx, screenshot);
        if !screenshot && app.soak.is_none() {
            let lib_dir = crate::crate_sync::library_dir();
            crate::crate_sync::poll_deltas(&lib_dir, &mut app.entries);
        }
        crate::splash::step("Drawing the first frame");
        if !screenshot {
            if first_start {
                // remember that setup was shown, so it only opens by itself once
                let e = app.engine.clone();
                let eng = e.lock().unwrap();
                app.save_settings(&eng);
            }
        }
        app
    }
}
pub fn end_notice_text(deck: &str) -> String {
    format!("Deck {deck}: End of the track: press CUE, move the playhead or load a track")
}

/// The health log notes an ignored press at most once a second a deck.
pub fn end_event_due(deck: usize, now: std::time::Instant) -> bool {
    static LAST: std::sync::Mutex<[Option<std::time::Instant>; NDECKS]> = std::sync::Mutex::new([None; NDECKS]);
    let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let due = g[deck.min(NDECKS - 1)].is_none_or(|t| now.saturating_duration_since(t) >= std::time::Duration::from_secs(1));
    if due {
        g[deck.min(NDECKS - 1)] = Some(now);
    }
    due
}

/// HV-214: a separation shows progress on the screen: a background job, a deck's live job, or a live job that left its deck
/// and goes on in the background (its progress used to refresh only at the still screen's one-second tick).
pub fn stems_in_motion(jobs_busy: bool, live_on_deck: bool, live_detached: bool) -> bool {
    jobs_busy || live_on_deck || live_detached
}

/// HV-214: something on the screen moves with the music: a deck plays, or a loop plays or records.
pub fn screen_busy(eng: &Engine) -> bool {
    use crate::looprec::State;
    let live = |r: &crate::looprec::LoopRec| matches!(r.state, State::Armed | State::Recording) || (r.state == State::Ready && r.playing);
    any_playing(eng) || live(&eng.looprec) || eng.loopdecks.iter().flatten().any(|ld| ld.lanes.iter().any(|l| live(&l.rec)))
}

/// A deck is playing (an update is then never offered or installed).
pub fn any_playing(eng: &Engine) -> bool {
    eng.decks.iter().any(|d| d.playing)
}

pub fn deck_name(d: usize) -> &'static str {
    ["A", "B", "C", "D"][d.min(3)]
}

/// Deck letter for 8-deck UI prep (`A-D` when `bank_eh` is false, `E-H` when true).
pub fn deck_bank_name(d: usize, bank_eh: bool) -> &'static str {
    if bank_eh {
        ["E", "F", "G", "H"][d.min(3)]
    } else {
        deck_name(d)
    }
}

impl eframe::App for App {
    /// rc.37: while the window is minimized or hidden eframe calls only this (no `ui`): the
    /// closing work runs here then (a Windows restart or a close from the taskbar).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().visible()) != Some(false) {
            return; // `ui` runs this frame and does it
        }
        let engine = self.engine.clone();
        let mut eng = engine.lock().unwrap();
        self.link.pull(&mut eng);
        self.closing_step(ctx, &mut eng);
        self.link.push(&mut eng);
        if crate::session_end::ending() {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        crate::brand::apply(ui.ctx());
        let ctx = ui.ctx().clone();
        // the window shows once its first frame is drawn: the splash can go
        if ctx.cumulative_frame_nr() >= 1 {
            crate::splash::close();
        }
        // HV-086: the screen's frame rate in the health log, every 10 s
        crate::screen_rate::begin_frame();
        crate::surface_guard::tick();
        ui_frames_tick();
        // rc.40: a slow frame's code is logged with its steps (frameprof.rs)
        crate::frameprof::begin();
        let _prof = crate::frameprof::EndOnDrop;
        // test builds only: HARVESTA_TEST_STALL_MS stalls this frame now and then (teststall.rs)
        crate::teststall::tick();
        if !self.lib.dnd_checked && self.shot_path.is_none() {
            self.lib.dnd_checked = true;
            self.dnd_startup_check();
            if let Some(b) = self.gpu_backend {
                crate::gpu::started(&crate::gpu::data_dir(), b);
                crate::health::event("gpu_backend", &format!("{} drew the first frame", crate::gpu::label(b)));
            }
        }
        let engine = self.engine.clone();
        let mut eng = engine.lock().unwrap();
        // the audio thread's newest status into the mirror (play positions, meters ...)
        crate::frameprof::mark("engine lock");
        self.link.pull(&mut eng);
        // HV-214 step 1: the next frame at the rate the screen needs (screen_rate.rs), not always at once
        crate::screen_rate::request(&ctx, screen_busy(&eng), self.screen_sources(&eng));
        crate::frameprof::mark("audio status in");
        self.audio_status_step(&mut eng);
        self.device_watch_step(&mut eng);
        crate::frameprof::mark("device watch");
        self.poll(&mut eng);
        crate::frameprof::mark("poll (loads, library jobs)");
        self.deck_housekeeping(&mut eng);
        crate::frameprof::mark("deck housekeeping");
        self.refresh_vis(&eng);
        crate::frameprof::mark("track list rows");
        // HV-214 step 6: real seconds, not egui's fixed 1/60 after a delayed repaint
        let dt = crate::screen_rate::frame_dt();
        self.cruise_step(&mut eng, dt);
        // HV-114: the saved loops' storage limit (Preferences > Loop Recorder)
        self.mx.loops.set_limit(self.prefs.loop_limit_bytes());
        // HV-262: a move of the loops to another folder: finish it, remember the new folder; otherwise follow the setting
        self.mx.loops.poll_move();
        if let Some(d) = self.mx.loops.take_new_dir() {
            self.prefs.loop_dir = Some(d);
            self.save_settings(&eng);
        } else {
            self.mx.loops.set_dir(self.prefs.loop_dir.clone());
        }
        // HV-044: the DJ power plan while a stream is open (never in screenshot or soak runs)
        if self.shot_path.is_none() && self.soak.is_none() {
            let open = self.audio_sys.status.lock().map(|s| s.connected).unwrap_or(false);
            self.power.tick(open && self.prefs.power_plan, std::time::Instant::now());
            self.dj_step(&ctx, &eng);
        } else if self.shot_path.is_none() && self.dj_test.is_some() {
            // HV-086/088: a soak with `--dj-mode` runs DJ power mode as a user's set would
            self.dj_step(&ctx, &eng);
        }
        let gig_mode = self.dj_status().on();
        crate::pipe_door_server::set_gig_mode(gig_mode);
        if self.shot_path.is_none() && self.soak.is_none() {
            for ccmd in crate::pipe_door_server::sync_companion_link(eng.decks[0].playing, eng.decks[1].playing) {
                let d_id = match ccmd {
                    crate::pipe_door_server::CompanionBusCmd::PlayPauseDeck(0) => combine_api::DeckId::A,
                    crate::pipe_door_server::CompanionBusCmd::PlayPauseDeck(1) => combine_api::DeckId::B,
                    _ => continue,
                };
                let cmd = combine_api::ControllerCommand::PlayToggle(d_id);
                let _ = self.link.cmd_tx.try_send(combine_api::CommandEnvelope::new(
                    0,
                    combine_api::TimestampNs(0),
                    combine_api::CommandSource::Controller,
                    cmd,
                ));
                eng.apply_controller_command(cmd);
            }
        }
        if !gig_mode {
            if let Some(cmd) = crate::pipe_door_server::take_pending_master_control() {
                eng.apply_master_control(cmd);
            }
        }
        // HV-214 step 5: the script clock counts real time, not egui's fixed 1/60 per delayed frame
        let run_dt = crate::screen_rate::run_dt();
        self.soak_step(&ctx, &mut eng, run_dt);
        self.testrun_step(&ctx, &mut eng, run_dt);
        self.step_v2_runtime(&mut eng, run_dt);
        crate::frameprof::mark("cruise, power, soak");
        // header, tooltips, fullscreen, Input Aux, keyboard mapping (mixer package)
        self.master_frame(&ctx, &mut eng);
        // the Master Clock tempo is kept for the next start: after it settles on a new value
        // and when the program closes
        if self.shot_path.is_none() && self.soak.is_none() {
            let now = ctx.input(|i| i.time);
            let closing = ctx.input(|i| i.viewport().close_requested());
            if self.mx.clock_memo.step(eng.clock_bpm, now) || closing {
                self.save_settings(&eng);
            }
            // the window's place and size, written once it holds still and when it closes
            self.win.step(&ctx, closing);
        }
        crate::frameprof::mark("header, settings memo");
        self.closing_step(&ctx, &mut eng);
        if self.shot_path.is_none() && self.soak.is_none() {
            let now = ctx.input(|i| i.time);
            if now - self.last_crate_sync >= 5.0 {
                self.last_crate_sync = now;
                let lib_dir = crate::crate_sync::library_dir();
                crate::crate_sync::poll_deltas(&lib_dir, &mut self.entries);
            }
        }
        let tel_override = std::env::var_os("COMBINE_TELEMETRY_PATH").is_some_and(|v| !v.is_empty());
        if (self.shot_path.is_none() && self.soak.is_none()) || tel_override {
            let snap = crate::console_telemetry::TelemetrySnapshot {
                api_version: 1,
                timestamp_ms: crate::console_telemetry::now_ms(),
                epoch: 0,
                master_bpm: eng.clock_bpm,
                clock_source: "Master".into(),
                gig_mode,
                recording: false,
                recording_secs: 0,
                audio_device: "Default".into(),
                sample_rate: 48000,
                buffer_frames: 256,
                mixing_mode: "Internal".into(),
                master_level: 0.0,
                limiter_gr_db: 0.0,
                overloaded: false,
                overload_count: 0,
                busy_ratio: 0.0,
                busy_history: vec![],
                xruns: 0,
                late_callbacks: 0,
                link_enabled: false,
                link_peers: 0,
                lufs: -14.0,
                decks: (0..4)
                    .map(|i| crate::console_telemetry::DeckTelemetry {
                        id: match i { 0 => "A", 1 => "B", 2 => "C", _ => "D" }.into(),
                        deck_type: "Track".into(),
                        title: eng.decks[i].track.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
                        playing: eng.decks[i].playing,
                        bpm: eng.decks[i].bpm().unwrap_or(0.0),
                        level_peak: 0.0,
                        cue_active: false,
                        key_lock: false,
                        sync: eng.decks[i].sync,
                        fader: 1.0,
                        filter: eng.decks[i].filter,
                        eq_hi: 0.5,
                        eq_mid: 0.5,
                        eq_lo: 0.5,
                        stems_on: false,
                        route: "1-2".into(),
                    })
                    .collect(),
            };
            let _ = crate::console_telemetry::write_atomic_json(
                &crate::console_telemetry::telemetry_path(),
                &snap.to_json(),
            );
        }
        crate::frameprof::mark("closing (save, recording, sound card off)");

        if self.show_settings && self.prefs_full {
            // first-start setup screen: only Preferences, on the dialog's own background
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(egui::Color32::from_rgb(38, 38, 38)))
                .show(ui, |_ui| {});
            self.settings_window(&ctx, &mut eng);
            self.io_window(&ctx, &mut eng);
            // a multichannel card appeared: the External offer (non-blocking)
            self.ext_offer_window(&ctx, &mut eng);
            self.audio_banner(&ctx);
            self.link.push(&mut eng);
            drop(eng);
            if self.restart_audio && self.shot_path.is_none() {
                self.restart_audio = false;
                self.start_audio();
            }
            self.screenshot_step(&ctx);
            return;
        }
        if !self.mx.fullscreen {
            let bar_bg = grey(20);
            egui::Panel::top("menubar")
                .exact_size(crate::ui_dialogs::MENU_BAR_H)
                .frame(egui::Frame::new().fill(bar_bg))
                .show_separator_line(false)
                .show(ui, |ui| {
                    self.menu_bar(ui, &mut eng);
                    let r = ui.max_rect();
                    ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, grey(10)));
                });
        }
        egui::Panel::top("top")
            .exact_size(33.0)
            // Traktor has no line under its header; the decks' 2 px black line follows
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(DECK_BG))
            .show(ui, |ui| self.top_bar(ui, &mut eng));
        crate::frameprof::mark("menu and top bar");
        // Maximize Browser: the decks shrink to the Browser layout's strips, the mixer and the
        // global section are hidden (manual 673-674)
        let real_layout = self.layout;
        if self.mx.browser_max {
            self.mx.real_layout = Some(real_layout);
            self.layout = Layout::Browser;
        }
        let layout = self.layout;
        self.vinyl_sync(&mut eng, layout == Layout::Vinyl);
        // the global section is the layout's own setting (Preferences > Global Settings); Maximize
        // Browser hides it
        let vinyl = layout == Layout::Vinyl && !self.mx.browser_max;
        if !vinyl && self.prefs.show_global && !self.mx.browser_max {
            egui::Panel::top("fx")
                // 81 px under Traktor's 2 px black line (fx_row draws it)
                .exact_size(83.0)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(grey(18)))
                .show(ui, |ui| self.fx_row(ui, &mut eng));
        }
        let sh = MixerShown::new(layout, eng.mixing, &eng.ext, &self.prefs);
        let xfader_h = if !vinyl && sh.xfader_row { 44.0 } else { 0.0 };
        let avail_h = ui.available_height();
        let tight_four = !vinyl && self.four_decks && avail_h < 1200.0;
        let stacked = if vinyl { 0 } else { self.stacked_decks().len() };
        if stacked > 0 {
            let par_h = if stacked > 2 {
                if tight_four {
                    (avail_h - xfader_h - 210.0 - 220.0).clamp(168.0, 290.0)
                } else {
                    290.0
                }
            } else if stacked == 2 {
                184.0
            } else {
                80.0
            };
            egui::Panel::top("parallel")
                // two rows: Traktor's 1 + 91 + 1 + 91 px (picture 31), then the decks' 2 px line
                .exact_size(par_h)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(grey(10)))
                .show(ui, |ui| self.parallel_waves(ui, &mut eng));
        }
        crate::frameprof::mark("global section");
        if !vinyl {
            let decks_h = if tight_four {
                self.decks_panel_h().min((ui.available_height() - xfader_h - 210.0).max(180.0))
            } else {
                self.decks_panel_h()
            };
            egui::Panel::top("decks")
                .exact_size(decks_h)
                // the decks draw their own 2 px black lines (ui_main.rs)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(grey(10)))
                .show(ui, |ui| self.decks_area(ui, &mut eng));
        }
        crate::frameprof::mark("decks");
        if !vinyl && sh.xfader_row {
            // External mixing: drawn greyed, it does nothing (manual 1530-1531)
            egui::Panel::top("xfader")
                // Traktor: a 42 px row and a 2 px black line under it (ui_main.rs draws both)
                .exact_size(44.0)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(grey(18)))
                .show(ui, |ui| self.xfader_row(ui, &mut eng, sh.xfader_on));
        }
        if vinyl {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(grey(7))).show(ui, |ui| self.vinyl_view(ui, &mut eng));
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(grey(18)))
                .show(ui, |ui| self.browser(ui, &mut eng));
        }
        crate::frameprof::mark("browser");
        if let Some(l) = self.mx.real_layout.take() {
            self.layout = l;
        }
        self.settings_window(&ctx, &mut eng);
        // HV-289: a personal setup saved, loaded or deleted from the Controller Manager page
        self.setups_frame();
        self.rigs_frame(&mut eng);
        self.controller_editor_window(&ctx);
        // a multichannel card appeared: the External offer (non-blocking)
        self.ext_offer_window(&ctx, &mut eng);
        // HV-085: the rig guide and the rig-profile offer
        self.rig_frame(&ctx, &mut eng);
        // browser dialogs (Edit, Smartlist, Analyze, Export, Consistency Check ...)
        self.library_windows(&ctx, &mut eng);
        // about screen, Master Clock tempo entry
        self.master_windows(&ctx, &mut eng);
        // Help > Devices and the pre-gig check (HV-046, HV-049)
        self.devices_window(&ctx, &mut eng);
        // External VST3/CLAP insert rack & native HWND editor launcher
        self.plugin_rack_window(&ctx);
        // the sound card is lost or not responding (non-blocking)
        self.audio_banner(&ctx);
        // HV-088: on battery, the idle close's countdown, the close-other-apps list
        self.dj_banners(&ctx);
        crate::heatguard::banner(&ctx);
        crate::heatguard::apply_to_egui(&ctx);
        // a downloaded update is ready (only while no deck plays)
        self.updater.tick();
        self.update_banner(&ctx, &eng);
        // HV-136: the cheat sheet, then the dark-booth filter over everything
        self.booth_frame(&ctx);
        crate::frameprof::mark("windows and banners");
        // the frame's changes to the audio thread (effect instances for newly assigned channels
        // are made there too, never on the audio thread)
        self.end_notice_step(&mut eng);
        self.link.push(&mut eng);
        self.audio_sys.stats.backlog.store(self.link.backlog() as u64, Ordering::Relaxed);
        // the samples of the loaded tracks, for the health log (memory that is not a leak)
        let tracks: usize = eng.decks.iter().filter_map(|d| d.track.as_ref()).chain(eng.preview.as_ref()).map(|t| t.sample_bytes() as usize).sum();
        self.audio_sys.stats.tracks_bytes.store(tracks as u64, Ordering::Relaxed);
        // HV-144(b): the places a streamed song keeps ready: the cue, the hotcues and cue points, a loop's ends
        for d in eng.decks.iter() {
            if let Some(sb) = d.track.as_ref().and_then(|t| t.stream.as_ref()) {
                let mut pins: Vec<u64> = vec![d.cue.max(0.0) as u64, d.loop_in.max(0.0) as u64, d.loop_out.max(0.0) as u64];
                pins.extend(d.cues.iter().map(|c| c.pos.max(0.0) as u64));
                sb.set_pins(&pins);
            }
        }
        crate::frameprof::mark("changes to the audio thread");
        drop(eng);
        crate::frameprof::mark("engine unlock");

        if self.restart_audio && self.shot_path.is_none() {
            self.restart_audio = false;
            self.start_audio();
        }
        // file choosers run after the frame, so the music keeps playing while they are open
        self.library_file_dialogs(&ctx);
        self.kb_file_dialogs();
        // HV-085: the rig guide's dialogs and rig switches
        self.rig_after_frame();
        if self.want_folder_dialog {
            self.want_folder_dialog = false;
            if let Some(dir) = rfd::FileDialog::new().set_title("Add a music folder").pick_folder() {
                if !self.lib.prefs.music_folders.contains(&dir) {
                    self.lib.prefs.music_folders.push(dir.clone());
                    self.save_browser_prefs();
                }
                self.import_folders(vec![dir], &ctx);
                self.set_view(View::Collection);
            }
        }
        if self.want_rec_dir {
            self.want_rec_dir = false;
            if let Some(dir) = rfd::FileDialog::new().set_title("Folder for mix recordings").pick_folder() {
                // HV-050: a folder inside a music folder is refused
                let music = recorder::music_folders(&self.entries, &self.lib.prefs.music_folders);
                if let Some(why) = recorder::refusal(&dir, &music) {
                    self.message = why;
                } else {
                    self.prefs.rec_dir = Some(dir);
                    let e = self.engine.clone();
                    let eng = e.lock().unwrap();
                    self.save_settings(&eng);
                }
            }
        }
        if self.want_export {
            self.want_export = false;
            // file first, then the category filters (ui_dialogs.rs)
            self.settings_export_start();
        }
        if self.want_import {
            self.want_import = false;
            self.settings_import_start();
        }
        if self.want_perf_save {
            self.want_perf_save = false;
            let default_name = format!("perf_capture_{}.json", crate::recorder::timestamp());
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Save PerfCapture JSON")
                .set_file_name(&default_name)
                .add_filter("PerfCapture JSON", &["json"])
                .save_file()
            {
                match self.v2_runtime.perf.save_json(&path) {
                    Ok(()) => {
                        self.message = format!("Saved PerfCapture ({} events) to {}", self.v2_runtime.perf.script.events.len(), path.display());
                    }
                    Err(e) => {
                        self.message = format!("Could not save PerfCapture: {e}");
                    }
                }
            }
        }

        crate::frameprof::mark("after the frame (dialogs)");
        self.screenshot_step(&ctx);
    }
}

/// HV-251: a --screenshot run asks for the next frame itself on every step, so it does not wait for input or an animation (egui only
/// calls update() again when a repaint is asked for; an idle window never reached 120 frames and the run hung). No-op in a normal run.
pub(crate) fn shot_keep_drawing(ctx: &egui::Context, screenshot_run: bool) {    if screenshot_run {
        ctx.request_repaint();
    }
}


mod prefs;
mod runtime;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use prefs::*;
#[allow(unused_imports)]
pub(crate) use runtime::*;
