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

/// Screen layouts, as in the original's layout menu (reference pictures 26-32).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Layout {
    Essential,
    Extended,
    Browser,
    Mixer,
    Parallel,
    Preparation,
    /// HV-288 / HV-108: two big records, no mixer (skin 3).
    Vinyl,
}
pub const LAYOUTS: [Layout; 7] =
    [Layout::Essential, Layout::Extended, Layout::Browser, Layout::Mixer, Layout::Parallel, Layout::Preparation, Layout::Vinyl];
impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Layout::Essential => "Essential",
            Layout::Extended => "Extended",
            Layout::Mixer => "Mixer",
            Layout::Parallel => "Parallel",
            Layout::Preparation => "Preparation",
            Layout::Browser => "Browser",
            Layout::Vinyl => "Vinyl",
        }
    }
    pub fn from_name(s: &str) -> Option<Layout> {
        LAYOUTS.iter().copied().find(|l| l.name() == s)
    }
    // what each layout holds by default (deck count, global section, mixer layout): layouts.rs
    /// Layouts that draw a mixer between the decks (Browser, Essential and Preparation have none).
    pub fn has_mixer(self) -> bool {
        !matches!(self, Layout::Browser | Layout::Essential | Layout::Preparation | Layout::Vinyl)
    }
}

/// Which mixer controls are drawn, and which of them work, for a screen layout, the mixing mode
/// and Preferences > Mixer > Mixer Layout. The ticks decide what is drawn in every layout that
/// has a mixer (the Extended layout starts with EQ + Fader and Crossfader off, layouts.rs). A
/// control that does nothing in External mixing is drawn greyed, not left out, so the screen
/// does not change shape (manual 1530-1531: the channel faders, the crossfader and the headphone
/// cue are deactivated; EQ + GAIN and Mixer FX work only when their External options are on,
/// 7130-7138). HV-016 M1, M2.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MixerShown {
    /// GAIN knob with its GAIN View button (dark in External mixing without EQ + GAIN, as in
    /// Traktor Pro 4).
    pub gain_knob: bool,
    pub gain_on: bool,
    pub eq: bool,
    pub eq_on: bool,
    pub fader: bool,
    pub fader_on: bool,
    pub filter: bool,
    pub filter_on: bool,
    pub key: bool,
    pub cue: bool,
    pub cue_on: bool,
    /// PAN, when the pair's Advanced panel is open (see `pan`).
    pan_ok: bool,
    pub pan_on: bool,
    /// The L / R crossfader assign buttons in the channel.
    pub xf_assign: bool,
    /// The crossfader row (crossfader, auto-fade, headphone knobs, AUX, curve).
    pub xfader_row: bool,
    pub xfader_on: bool,
    /// HV-291: the outer column (Filter, FX, Key, Cue, Pan) is shown; GAIN moves to the inner column when it is not.
    outer: bool,
}
impl MixerShown {
    pub fn new(layout: Layout, mixing: MixingMode, ext: &ExtOptions, p: &Prefs) -> MixerShown {
        let internal = mixing != MixingMode::External;
        // External: the GAIN knob and EQ only with "Enable EQ + GAIN", Mixer FX with "Enable Mixer FX"
        let eq_gain = internal || ext.eq_gain;
        let xf = layout.has_mixer() && p.mixer_xfader;
        MixerShown {
            gain_knob: p.mixer_fkgcb,
            gain_on: eq_gain,
            eq: p.mixer_eq_fader,
            eq_on: eq_gain,
            fader: p.mixer_eq_fader,
            fader_on: internal,
            filter: p.mixer_fkgcb,
            filter_on: internal || ext.mixer_fx,
            key: p.mixer_fkgcb,
            cue: p.mixer_fkgcb,
            cue_on: internal,
            pan_ok: p.mixer_fkgcb,
            pan_on: internal,
            xf_assign: xf,
            xfader_row: xf,
            xfader_on: internal,
            outer: p.mixer_outer,
        }
    }
    /// PAN is drawn only while the pair's Advanced deck panel is open (manual 1579-1580).
    pub fn pan(&self, advanced: bool) -> bool {
        self.pan_ok && advanced
    }
    /// Whether the outer column is drawn: the setting (HV-291), and always when there is no inner column.
    pub fn outer_col(&self) -> bool {
        // the user, 3 Dec: the default mixer has Traktor's three ticks only; HV-291's outer-column hide is gone (the saved key stays, unused)
        let _ = self.outer;
        self.filter || self.key || self.cue || self.gain_knob
    }
    /// Whether the channel has an inner column (EQ, fader).
    pub fn inner_column(&self) -> bool {
        self.eq || self.fader
    }
    /// Mixer Layout has EQ + Fader and Filter + Key + Gain + Cue + Balance both off: no channel
    /// controls at all, so no mixer column; the decks take the width, as in Traktor set up that
    /// way for an external mixer.
    pub fn no_channels(&self) -> bool {
        !self.eq && !self.fader && !self.filter && !self.key && !self.cue && !self.gain_knob
    }
}

/// Draws `f` greyed and not clickable when `active` is false (a control that does nothing now).
pub fn dimmed<R>(ui: &mut egui::Ui, active: bool, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        if !active {
            ui.disable();
            ui.multiply_opacity(0.35);
        }
        f(ui)
    })
    .inner
}
/// What a slot of the top "global section" shows (Preferences > Global Settings, pictures 15, 33):
/// the left slot FX Unit 1 or the LOOP RECORDER, the right slot FX Unit 2 or the AUDIO RECORDER
/// (manual 693-698, 7181-7187).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GlobalPanel {
    Fx(usize),
    AudioRecorder,
    LoopRecorder,
}
pub const GLOBAL_PANELS: [GlobalPanel; 4] = [GlobalPanel::Fx(0), GlobalPanel::Fx(1), GlobalPanel::AudioRecorder, GlobalPanel::LoopRecorder];
impl GlobalPanel {
    pub fn name(self) -> &'static str {
        match self {
            GlobalPanel::Fx(0) => "Effect 1",
            GlobalPanel::Fx(_) => "Effect 2",
            GlobalPanel::AudioRecorder => "Audio Recorder",
            GlobalPanel::LoopRecorder => "Loop Recorder",
        }
    }
    pub fn from_name(s: &str) -> Option<GlobalPanel> {
        GLOBAL_PANELS.iter().copied().find(|g| g.name() == s)
    }
    /// Name shown in Preferences > Global Settings (capture 13: "Loop Recorder" and "Recorder").
    pub fn label(self) -> &'static str {
        match self {
            GlobalPanel::Fx(0) => "FX Unit 1",
            GlobalPanel::Fx(_) => "FX Unit 2",
            GlobalPanel::AudioRecorder => "Recorder",
            GlobalPanel::LoopRecorder => "Loop Recorder",
        }
    }
    /// The two choices of a slot (0 = left, 1 = right).
    pub fn choices(slot: usize) -> [GlobalPanel; 2] {
        if slot == 0 { [GlobalPanel::Fx(0), GlobalPanel::LoopRecorder] } else { [GlobalPanel::Fx(1), GlobalPanel::AudioRecorder] }
    }
}

pub use crate::collection::View;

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
    power: crate::power::PowerPlan<crate::power::Real>,
    /// HV-088: DJ power mode (djmode.rs) and its frame state.
    pub dj: crate::djmode::DjMode<crate::djmode::Real>,
    /// HV-086/088: DJ power mode's settings for this soak run only (`--dj-mode`); never saved.
    pub dj_test: Option<crate::djmode::DjSettings>,
    pub dj_ui: crate::djmode::DjUi,
    /// Last sound card status shown.
    audio_version: u64,
    pub audio: Option<AudioOut>,
    pub audio_status: String,
    /// While the sound card is lost or not responding: the banner over the decks.
    audio_banner: Option<String>,
    pub entries: Vec<Entry>,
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
    stem_load_t0: [Option<std::time::Instant>; NDECKS],
    pub stem_loading: [Option<(Arc<crate::track::Track>, std::sync::mpsc::Receiver<Result<(crate::stemdeck::Stems, Option<crate::livestems::LiveJob>), String>>)>; NDECKS],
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
    chosen_listed: bool,
    pickup: Pickup,
    /// HV-047: the Xone:DB2 set up by itself until the user chooses the audio set-up themselves
    /// (`audio_by_user`, saved); `db2_asked`: "Use the Xone:DB2 set-up" was pressed.
    auto_setup: AutoSetup,
    pub audio_by_user: bool,
    pub db2_asked: bool,
    auto_check_at: Option<std::time::Instant>,
    /// A multichannel card offered External mixing (its prompt shows while this is set).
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
    /// Part 1 #6 UI prep: beat-locked drum fill trigger & controls.
    pub drum_fill_on: bool,
    pub drum_fill_density: f32,
    pub drum_fill_div: u8,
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
        let (link, rt) = crate::rt::pair(Engine::new(sr));
        let audio_sys = audio::AudioSystem::start(rt);
        if !screenshot {
            crate::health::start(audio_sys.stats.clone(), audio_sys.device.clone());
            // HV-032, soaks only: a thread off CPU 0 that tells a whole-machine stop from CPU 0 held
            crate::witness::start_if_enabled();
            // a hybrid CPU's slow cores and lower clocks are for background work, not a set
            let ok = crate::sys::no_power_throttling();
            crate::health::event("power_throttling", if ok { "off for Harvesta" } else { "Windows did not take the request" });
            // HV-032: the audio callback stays off CPU 0 unless a soak asks to compare
            let cpus = crate::sys::plan_audio_cpus(std::env::var("HARVESTA_AUDIO_CPU0").ok().as_deref() == Some("1"));
            crate::health::event("audio_cpus", &cpus);
            // HV-139: the heat and power guard reads the computer every 2 s and sheds optional work (never audio) when it is hot, held back or low on battery
            crate::heatguard::start();
        }
        let engine = Arc::new(Mutex::new(Engine::new(sr)));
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
            drum_fill_on: false,
            drum_fill_density: 0.5,
            drum_fill_div: 2,
        };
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

    pub fn start_audio(&mut self) {
        // HV-065: the visual tests build an App with no sound card (visual_tests.rs)
        if HEADLESS.load(Ordering::SeqCst) {
            return;
        }
        self.audio = None;
        {
            // the audio engine gets every change first (headphone routing ...), then the
            // supervisor closes the old streams and opens the new ones
            let e = self.engine.clone();
            let mut eng = e.lock().unwrap();
            // the chosen device's output routing, when its channel count is known
            let drv = audio::driver();
            let want = self.main_device.clone();
            if let Some(d) = self.dev_infos.iter().find(|d| d.host == drv && Some(&d.name) == want.as_ref()).cloned() {
                self.route_for_device(&mut eng, &d.name, d.outputs);
            }
            self.link.push(&mut eng);
        }
        // HV-031: Mix Recorder > Source External opens its input pair with the device
        // HV-079: the Loop Recorder's External source also takes that input pair
        let lr_ext = {
            let eng = self.engine.lock().unwrap();
            eng.mixing == MixingMode::External
                && (eng.looprec.source == crate::looprec::Source::Ext
                    // HV-156 (iv): a Loop Deck loop that records Ext takes the same input pair
                    || eng.loopdecks.iter().flatten().any(|ld| ld.lanes.iter().any(|l| l.src_deck.is_none() && l.rec.source == crate::looprec::Source::Ext)))
        };
        recorder::set_capture_input((self.prefs.rec_external || lr_ext).then_some(self.prefs.rec_input));
        let r = self.audio_sys.open(self.main_device.as_deref(), self.phones_device.as_deref());
        self.audio_version = self.audio_sys.status.lock().map(|s| s.version).unwrap_or(0);
        match r {
            Ok(a) => {
                self.audio_status = a.description.clone();
                if self.engine.lock().unwrap().routing != Routing::Off {
                    self.message = format!("Headphones: {}", a.phones_status);
                }
                self.audio = Some(a);
            }
            Err(e) => {
                // the supervisor keeps trying (until another device is chosen) and says what it
                // is waiting for: "Waiting for <device>: <reason>"
                let s = self.audio_sys.status.lock().map(|s| s.clone()).unwrap_or_default();
                self.audio_status = if s.description.is_empty() { format!("NO AUDIO ({e})") } else { s.description };
                self.audio_banner = s.banner;
                if let Some(m) = s.message {
                    self.message = m;
                }
            }
        }
    }

    /// The output routing of `device` (remembered, or its default) into the engine.
    pub fn route_for_device(&mut self, eng: &mut Engine, device: &str, outputs: u16) {
        eng.outputs = self.dev_mem.map_for(device, outputs);
        self.routed_for = Some(device.to_string());
    }

    /// Output channels of the open sound card (2 while none is open).
    pub fn out_channels(&self) -> u16 {
        let n = self.audio_sys.status.lock().map(|s| s.channels).unwrap_or(0);
        if n > 0 { n } else { 2 }
    }

    /// The device list for Audio Setup: the watcher's when it has looked, else listed here.
    pub fn refresh_devices(&mut self) {
        let drv = audio::driver();
        let known: Vec<String> = self.dev_infos.iter().filter(|d| d.host == drv).map(|d| d.name.clone()).collect();
        self.devices = if known.is_empty() { audio::list_outputs() } else { known };
        self.phones_devices = audio::list_default_outputs();
    }

    /// The device watcher's newest list: Audio Setup's devices, and the External offer when a
    /// multichannel card appears while mixing internally (manual 318-330).
    fn device_watch_step(&mut self, eng: &mut Engine) {
        match self.watcher.as_ref().and_then(|w| w.poll()) {
            Some(list) => self.take_device_list(list, eng),
            None => {
                if self.db2_asked || self.auto_recheck_due(eng.mixing) {
                    self.auto_setup_step(eng, "the mixer is there and no audio set-up was chosen yet");
                }
            }
        }
    }

    /// HV-047: while the DB2's driver is listed but not set up (its mixer not on USB yet, or
    /// just arriving), look again every second: the device list may not change once more when
    /// the mixer is plugged in.
    fn auto_recheck_due(&mut self, mixing: MixingMode) -> bool {
        if self.audio_by_user || self.watcher.is_none() {
            return false;
        }
        let now = std::time::Instant::now();
        if self.auto_check_at.is_some_and(|t| now < t) {
            return false;
        }
        self.auto_check_at = Some(now + std::time::Duration::from_secs(1));
        let seen = self.seen_devices();
        let Some(db2) = crate::outputs::db2_asio(&seen) else { return false };
        let drv = audio::driver();
        !CurrentSetup { driver: &drv, device: self.main_device.as_deref(), mixing }.is_db2_setup(db2)
    }

    fn seen_devices(&self) -> Vec<SeenDevice> {
        self.dev_infos.iter().map(|d| SeenDevice { host: d.host.clone(), name: d.name.clone(), outputs: d.outputs }).collect()
    }

    /// HV-047: set up the Xone:DB2 by itself (outputs::AutoSetup) from the newest device list,
    /// or as asked by "Use the Xone:DB2 set-up". True when it was set up.
    pub fn auto_setup_step(&mut self, eng: &mut Engine, why: &str) -> bool {
        let seen = self.seen_devices();
        if std::mem::take(&mut self.db2_asked) {
            let Some(d) = crate::outputs::db2_asio(&seen).cloned() else {
                crate::health::event("auto_setup", "Use the Xone:DB2 set-up: its ASIO driver is not listed; nothing changed");
                self.message = "The mixer's ASIO driver is not listed: is it installed? Nothing changed.".into();
                return false;
            };
            // the user hands the choice back: the DB2's own routing again, and set up by itself
            // from now on (also after a replug)
            self.audio_by_user = false;
            self.dev_mem.remember_map(&d.name, crate::outputs::OutputMap::for_device(&d.name, d.outputs));
            self.apply_db2_setup(eng, &d, "asked for in Preferences (Use the mixer set-up)");
            return true;
        }
        // the mixer's USB presence (a SetupAPI query, nothing opened), asked only when its
        // driver is listed
        let on_usb = if crate::outputs::db2_asio(&seen).is_some() { crate::db2::present() } else { None };
        let drv = audio::driver();
        let now = CurrentSetup { driver: &drv, device: self.main_device.as_deref(), mixing: eng.mixing };
        match self.auto_setup.step(&seen, on_usb, self.audio_by_user, now) {
            AutoStep::Apply(d) => {
                self.apply_db2_setup(eng, &d, why);
                true
            }
            AutoStep::KeepUsers(d) => {
                let main = self.main_device.clone().unwrap_or_else(|| "the system default".into());
                crate::health::event("auto_setup", &format!("{} is there; the user's own audio set-up stays ({main} on {drv}, {} mixing)", d.name, eng.mixing.key()));
                false
            }
            AutoStep::Nothing => false,
        }
    }

    /// The DB2 set-up: its ASIO driver, External mixing, 48 kHz, 512 frames and its routing
    /// (remembered, else A 1/2, C 3/4, B 5/6, D 7/8). The supervisor opens it (and waits for it
    /// while its mixer is not on USB).
    fn apply_db2_setup(&mut self, eng: &mut Engine, d: &SeenDevice, why: &str) {
        let map = self.dev_mem.map_for(&d.name, d.outputs);
        let driver_changed = audio::driver() != d.host;
        audio::set_driver(&d.host);
        audio::set_preferred_rate(crate::outputs::DB2_RATE);
        audio::set_preferred_buffer(crate::outputs::DB2_BUFFER);
        self.main_device = Some(d.name.clone());
        eng.mixing = MixingMode::External;
        eng.outputs = map;
        self.dev_mem.remember_map(&d.name, map);
        self.dev_mem.remember_answer(&d.name, true);
        self.routed_for = Some(d.name.clone());
        if self.ext_offer.as_ref().is_some_and(|o| o.name == d.name) {
            self.ext_offer = None;
        }
        if driver_changed {
            // no ASIO stream is open while another driver plays: listing its devices is safe
            self.default_device = audio::default_output_label();
            self.refresh_devices();
        }
        self.restart_audio = true;
        crate::health::event(
            "auto_setup",
            &format!("{why}: {} on {}, External mixing, {} Hz, {} frames, {}", d.name, d.host, crate::outputs::DB2_RATE, crate::outputs::DB2_BUFFER, map.deck_summary()),
        );
        self.message = format!("Mixer set up: External mixing, {}.", map.deck_summary());
        self.save_settings(eng);
    }

    /// A new device list from the watcher: Audio Setup's devices, the DB2 auto set-up (HV-047)
    /// and the External offer when a multichannel card appears while mixing internally (manual
    /// 318-330).
    fn take_device_list(&mut self, list: Vec<audio::DevInfo>, eng: &mut Engine) {
        let seen: Vec<SeenDevice> = list.iter().map(|d| SeenDevice { host: d.host.clone(), name: d.name.clone(), outputs: d.outputs }).collect();
        self.dev_infos = list;
        self.auto_setup_step(eng, "the mixer is there and no audio set-up was chosen yet");
        let drv = audio::driver();
        let names: Vec<String> = self.dev_infos.iter().filter(|d| d.host == drv).map(|d| d.name.clone()).collect();
        // the chosen card is back while another plays in its place (it was not there at the last
        // try): open it again
        let listed = self.main_device.as_ref().is_some_and(|m| names.contains(m));
        if listed && !self.chosen_listed {
            let (connected, open) = self.audio_sys.status.lock().map(|s| (s.connected, s.device.clone())).unwrap_or_default();
            if connected && self.main_device.as_deref() != Some(open.as_str()) {
                crate::health::event("device_returned", &format!("{}: back while {open} plays in its place; switching to it", self.main_device.as_deref().unwrap_or_default()));
                self.restart_audio = true;
            }
        }
        self.chosen_listed = listed;
        if !names.is_empty() {
            self.devices = names;
        }
        if self.ext_offer.is_none() {
            if let Some(d) = self.pickup.step(&seen, eng.mixing, &self.dev_mem) {
                crate::health::event("device_appeared", &format!("{}: {}, {} outputs: External mixing offered", d.host, d.name, d.outputs));
                self.ext_offer = Some(d);
            }
        }
    }

    /// The offer to switch to External mixing (a small window; the app plays on meanwhile).
    pub fn ext_offer_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(d) = self.ext_offer.clone() else { return };
        let map = self.dev_mem.map_for(&d.name, d.outputs);
        let mut answer: Option<bool> = None;
        egui::Window::new("Multichannel sound card")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -48.0])
            .show(ctx, |ui| {
                ui.set_max_width(360.0);
                ui.label(egui::RichText::new(format!("{}  ({}, {} outputs)", d.name, d.host, d.outputs)).strong());
                ui.label("Switch Mixing Mode to External? Each deck then plays on its own output pair, and the outside mixer does EQ, faders and crossfader.");
                ui.label(egui::RichText::new(format!("Routing: {}", map.deck_summary())).color(TEXT_DIM));
                ui.horizontal(|ui| {
                    if ui.button("Switch to External").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Keep Internal").clicked() {
                        answer = Some(false);
                    }
                });
            });
        let Some(yes) = answer else { return };
        self.ext_offer = None;
        self.dev_mem.remember_answer(&d.name, yes);
        // the user's own answer: the DB2 auto set-up leaves the audio set-up alone (HV-047)
        self.audio_by_user = true;
        if yes {
            // this card on its driver, External mixing with its routing
            audio::set_driver(&d.host);
            self.main_device = Some(d.name.clone());
            eng.mixing = MixingMode::External;
            eng.outputs = map;
            self.dev_mem.remember_map(&d.name, map);
            self.routed_for = Some(d.name.clone());
            self.default_device = audio::default_output_label();
            self.refresh_devices();
            self.restart_audio = true;
            self.message = format!("External mixing on {}: {}.", d.name, map.deck_summary());
        }
        self.save_settings(eng);
    }

    /// The sound card was lost or came back (the audio supervisor reopens it by itself).
    fn audio_status_step(&mut self, eng: &mut Engine) {
        let s = match self.audio_sys.status.lock() {
            Ok(s) if s.version != self.audio_version => s.clone(),
            _ => return,
        };
        self.audio_version = s.version;
        // another card took over (or the chosen one opened): its own routing
        if s.connected && !s.device.is_empty() && self.routed_for.as_deref() != Some(s.device.as_str()) {
            self.route_for_device(eng, &s.device, s.channels);
        }
        self.audio_status = s.description.clone();
        self.audio = s.connected.then(|| AudioOut { description: s.description.clone(), phones_status: s.phones_status.clone() });
        self.audio_banner = s.banner.clone();
        if let Some(m) = s.message {
            self.message = m;
        }
    }

    /// The banner while the sound card is lost or not responding. It blocks nothing: every
    /// control still works on the mirror, and the audio engine takes the changes in meanwhile
    /// (a deck started now plays as soon as the sound is back).
    fn audio_banner(&self, ctx: &egui::Context) {
        let Some(text) = &self.audio_banner else { return };
        egui::Area::new(egui::Id::unique("audio_banner"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 30.0])
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new().fill(egui::Color32::from_rgb(170, 30, 22)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7)).show(ui, |ui| {
                    // HV-136: in booth mode the screen is one colour, so a warning also ends with " !"
                    let text = crate::darkbooth::cue_word(true, self.prefs.booth_on, text);
                    ui.label(egui::RichText::new(text).color(egui::Color32::WHITE).size(15.0).strong());
                });
            });
    }

    /// HV-088: DJ power mode in the frame: the ticks applied when they change (the first frame
    /// starts it), the battery and plan followed, and the idle close's clock.
    /// HV-237: WHEN the ticked DJ power mode features are applied. Today: from the first frame, for every start
    /// (A1). Only while a deck plays would be `any_playing(eng)` (A2); once a stream is open, the audio status
    /// (A3, as the HV-044 plan tick). The one place to change it.
    fn dj_apply_moment(&self, _eng: &Engine) -> bool {
        true
    }

    fn dj_step(&mut self, ctx: &egui::Context, eng: &Engine) {
        use crate::djmode::{Feature, Idle};
        let now = std::time::Instant::now();
        // a soak's `--dj-mode` settings, else the user's
        let s = self.dj_test.clone().unwrap_or_else(|| self.prefs.dj.clone());
        let ticks = s.ticks;
        if self.dj_ui.applied != Some(ticks) && self.dj_apply_moment(eng) {
            let mut before = crate::djmode::DjSettings::none();
            if let Some(t) = self.dj_ui.applied {
                before.ticks = t;
            } else if self.dj_test.is_some() {
                crate::health::event("dj_mode", &format!("on for this test run only (--dj-mode): {} features applied, put back at the end of the run", crate::djmode::ALL.iter().filter(|f| s.on(**f)).count()));
            } else if s.any_on() {
                crate::health::event("dj_mode", "on: Harvesta started, the ticked features are applied");
            }
            self.dj.apply(&s);
            self.dj_ui.applied = Some(ticks);
            // Close other apps never runs by itself: its list is shown for confirmation
            if s.on(Feature::CloseApps) && !before.on(Feature::CloseApps) {
                self.dj_ui.close_list = Some(self.dj.close_candidates(&s.keep));
            }
        }
        self.dj.tick(now);
        let playing = any_playing(eng);
        crate::track::DECKS_PLAYING.store(playing, std::sync::atomic::Ordering::Relaxed);
        let recording = self.recording.is_some();
        let input = ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving() || i.pointer.any_down());
        if input || playing || recording {
            self.dj_ui.last_input = now;
        }
        let d = &s;
        self.dj_ui.idle = crate::djmode::idle_decision(d.idle_close, playing, recording, self.dj_ui.last_input, now, d.idle_minutes);
        if self.dj_ui.idle == Idle::Close && !self.dj_ui.closing {
            self.dj_ui.closing = true;
            crate::health::event("dj_mode", &format!("idle close: no deck played, nothing was recorded and there was no input for {} min: Harvesta closes", d.idle_minutes));
            note_close("DJ power mode's idle close (no deck played and no input for the set time)");
            crate::crash::clean_exit();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }

    /// HV-088: what DJ power mode shows over the decks: on battery, the idle close's countdown
    /// (with Cancel) and the close-other-apps list for confirmation.
    fn dj_banners(&mut self, ctx: &egui::Context) {
        let white = |t: &str| egui::RichText::new(t).color(egui::Color32::WHITE).size(15.0).strong();
        let frame = |fill| egui::Frame::new().fill(fill).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7));
        if self.dj.on_battery() {
            egui::Area::new(egui::Id::unique("dj_battery")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP, [0.0, 64.0]).interactable(false).show(ctx, |ui| {
                frame(egui::Color32::from_rgb(190, 110, 10)).show(ui, |ui| {
                    ui.label(white(&crate::darkbooth::cue_word(true, self.prefs.booth_on, "On battery: the charger is unplugged. Plug it in before the set (Windows saves power on battery).")));
                });
            });
        }
        if let crate::djmode::Idle::Countdown(left) = self.dj_ui.idle {
            let mut cancel = false;
            let text = format!("Nothing has played for {} min: Harvesta closes in {left} s.", self.prefs.dj.idle_minutes);
            egui::Area::new(egui::Id::unique("dj_idle")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP, [0.0, 98.0]).show(ctx, |ui| {
                frame(egui::Color32::from_rgb(28, 84, 150)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(white(&text));
                        ui.add_space(10.0);
                        cancel = ui.button("Cancel").clicked();
                    });
                });
            });
            if cancel {
                self.dj_ui.last_input = std::time::Instant::now();
                self.dj_ui.idle = crate::djmode::Idle::Waiting;
                crate::health::event("dj_mode", "idle close: cancelled");
            }
        }
        let Some(list) = self.dj_ui.close_list.clone() else { return };
        let mut open = true;
        let mut confirm = false;
        let mut done = false;
        egui::Window::new("Close other apps").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            if list.is_empty() {
                ui.label("No other app would be closed (Windows, security software, DECKS and the keep list are never touched).");
                done = ui.button("OK").clicked();
                return;
            }
            ui.label("These apps would be asked to close, the way their own close button does.\nAn app with unsaved work asks you first; nothing is force-closed.");
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for w in &list {
                    ui.label(format!("{}  —  {}", w.exe_name(), w.title));
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                confirm = ui.button(egui::RichText::new(format!("Close these {} app window(s)", list.len())).strong()).clicked();
                if ui.button("Not now").clicked() {
                    crate::health::event("dj_mode", "close other apps: the list was shown; Not now was chosen");
                    done = true;
                }
            });
        });
        if confirm {
            let n = self.dj.close_confirmed(&list, &self.prefs.dj.keep);
            self.message = format!("Close other apps: {n} app window(s) were asked to close.");
            done = true;
        }
        if done || !open {
            self.dj_ui.close_list = None;
        }
    }

    /// HV-088: DJ power mode's status (the Power page and the pre-gig check).
    pub fn dj_status(&self) -> crate::djmode::Status {
        // soak and screenshot runs leave Windows alone: say so rather than "nothing ticked".
        // rc.42: also while the soak is taken out for its own frame (`soak_step`), which is when
        // its unattended pre-gig check (HARVESTA_PREGIG=1) asks: the run-wide test-run flag
        // (`NO_SAVE`, set by main for every soak and screenshot run) says so then
        // a soak with `--dj-mode` has it on: its real state
        if self.dj_test.is_some() && self.shot_path.is_none() {
            return self.dj.status();
        }
        if self.shot_path.is_some() || self.soak.is_some() || !saving_allowed() {
            let n = crate::djmode::ALL.iter().filter(|f| self.prefs.dj.on(**f)).count() + self.prefs.dj.idle_close as usize;
            return crate::djmode::Status { items: Vec::new(), test_run_ticks: n, test_run: true };
        }
        self.dj.status()
    }

    /// The reminder that a downloaded update is ready (update.rs). It shows only while no deck
    /// plays, so it never appears in the middle of a set; Later hides it until the next start.
    fn update_banner(&mut self, ctx: &egui::Context, eng: &Engine) {
        if self.update_later || self.audio_banner.is_some() || any_playing(eng) {
            return;
        }
        // HV-159: a newer version is found but its download is held (DJ mode on all session): say so, one click downloads
        if let Some(version) = self.updater.waiting() {
            egui::Area::new(egui::Id::unique("update_available_banner"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_TOP, [0.0, 30.0])
                .show(ctx, |ui| {
                    egui::Frame::new().fill(egui::Color32::from_rgb(28, 84, 150)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("DECKS v{} is available. Download now?", crate::update::short(&version))).color(egui::Color32::WHITE).size(15.0).strong());
                            ui.add_space(10.0);
                            if ui.button("Download now").clicked() {
                                self.updater.download_now();
                            }
                            if ui.button("Later").on_hover_text("Reminds you again at the next start.").clicked() {
                                self.update_later = true;
                            }
                        });
                    });
                });
            return;
        }
        let Some((version, notes)) = self.updater.ready() else { return };
        egui::Area::new(egui::Id::unique("update_banner"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 30.0])
            .show(ctx, |ui| {
                egui::Frame::new().fill(egui::Color32::from_rgb(28, 84, 150)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let text = format!("DECKS v{} is ready to install.", crate::update::short(&version));
                        let l = ui.label(egui::RichText::new(text).color(egui::Color32::WHITE).size(15.0).strong());
                        if !notes.is_empty() {
                            l.on_hover_text(format!("What's new:
{}", notes.join("
")));
                        }
                        ui.add_space(10.0);
                        if ui.button("Install and restart").clicked() {
                            self.install_update(ctx);
                        }
                        if ui.button("Later").on_hover_text("Reminds you again at the next start.").clicked() {
                            self.update_later = true;
                        }
                    });
                });
            });
    }

    /// Update status, Check Now and Install and restart (Preferences > Global Settings, About).
    pub fn update_controls(&mut self, ui: &mut egui::Ui, eng: &Engine) {
        let state = self.updater.state();
        ui.label(state.text());
        ui.horizontal(|ui| {
            let busy = matches!(state, crate::update::State::Checking | crate::update::State::Downloading { .. });
            if ui.add_enabled(!busy, egui::Button::new("Check Now")).clicked() {
                self.updater.check_now();
            }
            if matches!(state, crate::update::State::Ready { .. }) {
                let playing = any_playing(eng);
                let b = ui.add_enabled(!playing, egui::Button::new("Install and restart"));
                if b.on_disabled_hover_text("Stop all decks first.").clicked() {
                    self.install_update(ui.ctx());
                }
                if let crate::update::State::Ready { version, .. } = &state {
                    if ui.button("Skip this version").on_hover_text("Never offer this version again (not downloaded, not installed).").clicked() {
                        crate::rollback::skip(version);
                        self.updater.check_now();
                    }
                }
            }
            // HV-119: the kept earlier version, one click away (reads one small file)
            if let Some(words) = crate::rollback::row() {
                let playing = any_playing(eng);
                let b = ui.add_enabled(!playing, egui::Button::new(words));
                if b.on_disabled_hover_text("Stop all decks first.").clicked() {
                    // a version older than 1.0.1 offers the update again: say so first
                    match crate::rollback::go_back_ask() {
                        Some(text) => self.ask(&text, crate::ui_dialogs::Confirm::GoBackVersion),
                        None => self.go_back_version(ui.ctx()),
                    }
                }
            }
            if ui.link("Release notes").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::update::RELEASES_PAGE));
            }
        });
    }

    /// HV-119: puts the kept version back and restarts into it.
    pub(crate) fn go_back_version(&mut self, ctx: &egui::Context) {
        match crate::rollback::go_back() {
            Ok(v) => {
                crate::update::request_restart();
                self.message = format!("Going to v{}: DECKS restarts.", crate::update::short(&v));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.message = e,
        }
    }

    /// Puts the downloaded update in place and closes the app; main() starts the new version
    /// once the collection is saved and the sound card is closed.
    fn install_update(&mut self, ctx: &egui::Context) {
        match crate::update::install() {
            Ok(v) => {
                self.message = format!("Installing v{}: DECKS restarts.", crate::update::short(&v));
                note_close("Install and restart (an update was put in place)");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.message = format!("The update could not be installed: {e}"),
        }
    }

    pub fn save_settings(&self, eng: &Engine) {
        let mut xf_sides = [XfSide::Left; NDECKS];
        for d in 0..NDECKS {
            xf_sides[d] = eng.decks[d].xf_side;
        }
        Settings {
            four_decks: self.four_decks,
            layout: self.mx.real_layout.unwrap_or(self.layout),
            global: self.global,
            eq_type: eng.eq_type,
            routing: eng.routing,
            main_device: self.main_device.clone(),
            phones_device: self.phones_device.clone(),
            xf_sides,
            bpm_preset: track::bpm_preset(),
            auto_fade_secs: eng.auto_fade_secs,
            bend_sens: eng.bend_sens,
            beat_sync: eng.beat_sync,
            key_open: track::key_open(),
            phase_sync_exit: eng.phase_sync_on_exit,
            sync_to_clock: eng.sync_to_clock,
            loop_kl_limit: eng.loop_kl_limit,
            snap: eng.snap,
            quant: eng.quant,
            prefs: {
                // Layout Manager: preference changes are saved into the active layout
                let mut p = self.prefs.clone();
                let a = p.layouts.active;
                if let Some(l) = p.layouts.list.get_mut(a) {
                    l.base = self.mx.real_layout.unwrap_or(self.layout);
                    l.capture(&self.prefs, self.global);
                }
                p
            },
            fx: eng.fx.save_kv(),
            mx: crate::ui_master::mixer_kv(eng),
            devices: {
                // the routing being edited belongs to the open card
                let mut m = self.dev_mem.clone();
                if let Some(d) = &self.routed_for {
                    m.remember_map(d, eng.outputs);
                }
                m
            },
            audio_by_user: self.audio_by_user,
        }
        .save();
    }

    /// Use loaded preferences (after Import).
    /// rc.34: `e` is the engine the frame already holds (Import runs inside the frame); locking
    /// `self.engine` here again waited for ever on the frame's own lock.
    pub fn apply_settings(&mut self, s: Settings, e: &mut Engine) {
        {
            e.routing = s.routing;
            e.eq_type = s.eq_type;
            e.auto_fade_secs = s.auto_fade_secs;
            e.bend_sens = s.bend_sens;
            e.beat_sync = s.beat_sync;
            e.phase_sync_on_exit = s.phase_sync_exit;
            e.sync_to_clock = s.sync_to_clock;
            e.loop_kl_limit = s.loop_kl_limit;
            e.snap = s.snap;
            e.quant = s.quant;
            for d in 0..NDECKS {
                e.decks[d].xf_side = s.xf_sides[d];
                e.decks[d].stems_debleed = s.prefs.stems_debleed;
            }
            e.fx.reset_prefs();
            for (k, v) in &s.fx {
                e.fx.load_kv(k, v);
            }
            e.fx.apply_loaded();
            for (k, v) in &s.mx {
                crate::ui_master::load_mixer_kv(e, k, v);
            }
        }
        track::set_bpm_preset(s.bpm_preset);
        track::set_key_open(s.key_open);
        self.layout = s.layout;
        self.global = s.global;
        self.four_decks = s.layout.clamp_decks(s.prefs.decks) == 4;
        self.main_device = s.main_device;
        self.phones_device = s.phones_device;
        self.prefs = s.prefs;
        self.dev_mem = s.devices;
        self.audio_by_user = s.audio_by_user;
        self.routed_for = None;
        self.restart_audio = true;
    }

    /// Decks the screen layout draws now: the layout's deck count (Preferences > Decks Layout),
    /// or the most of them it can draw (the Browser layout of Maximize Browser has 2).
    pub fn shown_decks(&self) -> usize {
        self.layout.clamp_decks(self.prefs.decks) as usize
    }
    /// Keep `four_decks` in step with the deck count after a layout or count change.
    pub fn sync_decks(&mut self) {
        self.four_decks = self.shown_decks() == 4;
    }
    /// Show a screen layout with the settings of its (first) Personal Layout (--layout).
    pub fn set_screen_layout(&mut self, l: Layout) {
        let layouts = &mut self.prefs.layouts;
        if let Some(i) = layouts.list.iter().position(|x| x.base == l) {
            layouts.active = i;
        }
        if let Some(c) = layouts.current().cloned() {
            c.apply(&mut self.prefs, &mut self.global);
            if let Some(s) = c.skin {
                s.apply(&mut self.vinyl);
            }
        }
        self.layout = l;
        self.sync_decks();
    }

    /// Where mix recordings go (Preferences > Mix Recorder > Directory).
    pub fn rec_dir(&self) -> PathBuf {
        self.prefs.rec_dir.clone().unwrap_or_else(recorder::default_folder)
    }

    pub fn spawn_track_load(&self, idx: usize) -> Receiver<Result<Track, String>> {
        let e = self.entries[idx].clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::sys::load_thread_priority();
            let r = match e.source {
                Source::Demo(i) => {
                    let d = &DEMOS[i];
                    Ok(track::demo_track(d.title, d.bpm, d.bars, d.root, d.style))
                }
                Source::File => match &e.path {
                    // (the preview player plays from the whole song in memory, never a stream)
                    Some(p) => track::load_file_whole(p, e.title.clone(), e.artist.clone()),
                    None => Err("missing file".into()),
                },
            };
            let _ = tx.send(r);
        });
        rx
    }

    /// rc.41 (rc.40 soak on the Yoga: a 107-180 ms frame at every load, all in "load: prepare"):
    /// a deck load whose track the collection will take a new analysis from (Analyze on load,
    /// or not analysed yet: `prepare_loaded`) gets that result made on the load worker, the
    /// auto gain's loudness over the whole song, the overview stripe and its file, instead of on
    /// the user interface's thread when the track arrives.
    pub fn spawn_deck_load(&self, idx: usize, stems_wanted: bool) -> Receiver<Result<(Track, Option<crate::library::AnalysisResult>), String>> {
        let e = self.entries[idx].clone();
        let on_load = self.lib.prefs.analyze_on_load;
        let markers = self.lib.prefs.auto_markers;
        let want = crate::browser_logic::new_analysis_wanted(&e, on_load);
        let stripe_key = crate::library::entry_ref(&e);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::sys::load_thread_priority();
            let r = match e.source {
                Source::Demo(i) => {
                    let d = &DEMOS[i];
                    Ok(track::demo_track(d.title, d.bpm, d.bars, d.root, d.style))
                }
                Source::File => match &e.path {
                    // HV-144(b): a song over 10 minutes streams, unless stems are wanted on it and it is short enough for stems (20
                    // minutes, HV-098): the stems path stays whole-song, as before
                    Some(p) if track::probe_seconds(p).is_some_and(|s| crate::stream::keep_whole_for_stems(stems_wanted, s)) => track::load_file_whole(p, e.title.clone(), e.artist.clone()),
                    Some(p) => track::load_file(p, e.title.clone(), e.artist.clone()),
                    None => Err("missing file".into()),
                },
            };
            let r = r.map(|mut t| {
                let res = want.then(|| {
                    // as prepare_loaded does before it takes the result
                    if markers == 0 {
                        t.grid_offset = 0.0;
                    }
                    let res = crate::library::result_of(&t);
                    crate::library::save_stripe(&stripe_key, &res.stripe);
                    res
                });
                // the stripe the first frame draws (a pass over the whole song, 1 to 3 s): made here, on the
                // loader's thread, so the user interface thread finds it in the cache (HV-021)
                crate::stripe::precompute(&t, crate::widgets::wave_mode().index());
                (t, res)
            });
            let _ = tx.send(r);
        });
        rx
    }

    pub fn request_load(&mut self, deck: usize, idx: usize, eng: &mut Engine, autoplay: bool) {
        if self.prefs.loading_only_stopped && eng.decks[deck].playing {
            self.message = format!("Deck {} is playing. Stop it first (or load into another deck).", deck_name(deck));
            self.deck_warning(deck, "Deck is playing: loading only into stopped decks");
            return;
        }
        // HV-020: a Remix Deck takes the file into a cell (or a Remix Set as its set)
        if self.prefs.remix_flavor[deck] && self.remix_load_entry(deck, idx, eng) {
            return;
        }
        if self.prefs.live_flavor[deck] {
            self.message = format!("Deck {} is a Live Input deck: set it to Track Deck to load a track", deck_name(deck));
            return;
        }
        if self.prefs.loop_flavor[deck] {
            self.message = format!("Deck {} is a Loop Deck: set it to Track Deck to load a track (a saved loop loads from the Loop Recorder's list)", deck_name(deck));
            return;
        }
        // Duplicate Deck when loading same track: the track and its playback position are
        // copied from the deck that has it (manual 6729-6732)
        if self.prefs.duplicate_same {
            if let Some(src) = (0..NDECKS).find(|&s| s != deck && eng.decks[s].lib_idx == Some(idx) && eng.decks[s].track.is_some()) {
                self.duplicate_deck(src, deck, eng);
                return;
            }
        }
        self.start_load(deck, idx, autoplay, false);
    }

    /// HV-087: the facts that decide whether files can be dragged in from Explorer, logged once
    /// from the first frame (the window's thread, after winit has set up its window and OLE):
    /// an elevated ("run as administrator") process gets no drops from Explorer, and the window
    /// thread must be an STA.
    fn dnd_startup_check(&mut self) {
        let elevated = crate::sys::process_elevated();
        let el = match elevated {
            Some(true) => "elevated (run as administrator): Windows blocks drops from Explorer",
            Some(false) => "not elevated",
            None => "elevation not known",
        };
        crate::health::event("startup_dnd", &format!("{el}; window thread COM apartment {}", crate::sys::com_apartment()));
        if elevated == Some(true) {
            self.message = "Harvesta is running as administrator: Windows blocks dragging files in from Explorer".into();
        }
    }

    /// A track dropped on a deck (drag and drop from the browser): loads it and moves the deck
    /// focus there. A load by menu or button leaves the focus where it was (1.F10, refined).
    pub fn drop_load(&mut self, deck: usize, idx: usize, eng: &mut Engine) {
        self.request_load(deck, idx, eng, false);
        if self.loading[deck].as_ref().is_some_and(|p| p.idx == idx) || eng.decks[deck].lib_idx == Some(idx) {
            self.lib.focus_deck = deck;
        }
    }

    pub(crate) fn start_load(&mut self, deck: usize, idx: usize, autoplay: bool, force: bool) {
        // the stem gesture, as `poll` reads it when the load is done: stems (or live stems) may be wanted on this song
        let alt0 = self.load_alt;
        let as_stem = if self.soak_plain { self.prefs.stem_flavor[deck] } else { alt0 == self.prefs.stem_on_alt };
        let stems_wanted = as_stem || self.prefs.stem_flavor[deck];  // (stems_live was folded into stems_speed on integration; its old default was off, so the streaming gate stays as before)
        let rx = self.spawn_deck_load(idx, stems_wanted);
        self.message = format!("Loading \"{}\" into deck {}…", self.entries[idx].title, deck_name(deck));
        let alt = std::mem::take(&mut self.load_alt);
        self.loading[deck] = Some(PendingLoad { idx, rx, autoplay, force, alt });
    }

    /// Duplicate Deck (drag from a deck header onto another deck, or loading the same track).
    pub fn duplicate_deck(&mut self, from: usize, to: usize, eng: &mut Engine) {
        if from == to || eng.decks[from].track.is_none() {
            return;
        }
        if self.prefs.loading_only_stopped && eng.decks[to].playing {
            self.message = format!("Deck {} is playing. Stop it first (or load into another deck).", deck_name(to));
            return;
        }
        eng.duplicate(from, to);
        self.dui.edits_seen[to] = eng.decks[to].edits;
        self.loading[to] = None;
        self.message = format!("Deck {} duplicated to deck {}.", deck_name(from), deck_name(to));
    }

    /// HV-144(b): a streamed song that has no saved analysis is analysed whole, once, in a background job: the song is decoded,
    /// tempo, grid and key are found as for any song, the result is saved, and the buffer is freed. The job waits (and the song
    /// keeps its neutral grid) when the decode would take the decks over 60 % of the computer's RAM.
    fn start_stream_analysis(&mut self, t: &Track, idx: usize, d: usize, eng: &mut Engine) {
        let Some(path) = self.entries.get(idx).and_then(|e| e.path.clone()) else { return };
        if crate::track::has_saved_analysis_and_wave(&path) {
            return;
        }
        // until the analysis lands the grid is a neutral one: SYNC, QUANT, SNAP, beat jumps and beat loops stay off, and a SYNC that
        // was on does not stay on to engage itself later (not when only the waveform is missing: the saved grid is the song's)
        if crate::track::saved_analysis_version(&path) != Some(crate::track::CURRENT_ANALYSIS_VERSION) {
            eng.decks[d].analysing = true;
            eng.decks[d].sync = false;
        }
        // the decode, and the copies the analysis makes of it, at about three times the song
        let need = crate::memguard::track_bytes(t.frames) * 3;
        if let Some(total) = crate::sys::total_ram_bytes() {
            if need as f64 > total as f64 * 0.6 {
                crate::health::event("stream_analysis", &format!("{}: not started, it would need about {:.1} GB of {:.0} GB", path.display(), need as f64 / 1e9, total as f64 / 1e9));
                self.message = format!("Deck {}: \"{}\" is not analysed: that needs about {:.1} GB of memory. SYNC and beat tools stay off. Analyse it later: right-click it in the browser > Analyze.", deck_name(d), t.title, need as f64 / 1e9);
                return;
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.lib.reanalyse.stream.push(rx);
        std::thread::spawn(move || {
            crate::sys::load_thread_priority();
            let t0 = std::time::Instant::now();
            let before = crate::sys::process_peak_commit_bytes().unwrap_or(0);
            match crate::track::reanalyse_file_with_gain(&path) {
                Some((d, sr, gain)) => {
                    let peak = crate::sys::process_peak_commit_bytes().unwrap_or(0);
                    crate::health::event("stream_analysis", &format!("{}: {:.2} bpm, key {:?}, in {:.1} s; the process peak commit went from {:.2} to {:.2} GB", path.display(), d.bpm, d.key, t0.elapsed().as_secs_f64(), before as f64 / 1e9, peak as f64 / 1e9));
                    let _ = tx.send((path, d, sr, Some(gain)));
                }
                None => {
                    crate::health::event("stream_analysis", &format!("{}: could not be analysed", path.display()));
                    let _ = tx.send((path, crate::track::Detected { bpm: 0.0, grid_offset: 0.0, key: None }, 0, None));
                }
            }
        });
    }

    /// A finished whole-song analysis of a streamed song: into its collection entry (a BPM Lock keeps its own), and onto a deck that
    /// still has the song's own grid.
    fn poll_stream_analysis(&mut self, eng: &mut Engine) {
        let mut got = Vec::new();
        self.lib.reanalyse.stream.retain(|rx| match rx.try_recv() {
            Ok(x) => {
                got.push(x);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        got.extend(std::mem::take(&mut self.lib.reanalyse.stream_landed));
        let autogain = if eng.mixing == MixingMode::External { eng.ext.autogain } else { eng.autogain };
        for (path, d, sr, gain) in got {
            let Some(i) = self.index_of_ref(&path.to_string_lossy()) else { continue };
            if d.bpm <= 0.0 {
                // the analysis failed: the song stays on its neutral grid, with the beat tools off
                self.message = format!("\"{}\" could not be analysed: SYNC and the beat tools stay off for it.", self.entries[i].title);
                continue;
            }
            // (the Analyze dialog's result, sr 0, is in the entry already)
            if sr > 0 {
                crate::browser_logic::apply_reanalysis(&mut self.entries[i], &d, Some(sr));
                if !self.entries[i].bpm_locked {
                    self.entries[i].gain_db = gain;
                }
                self.lib.needs.touch(&self.entries, i);
                self.mark_dirty();
            }
            let locked = self.entries[i].bpm_locked;
            if land_on_streamed_decks(eng, i, &path, &d, sr, locked, gain, autogain) > 0 {
                self.message = format!("\"{}\": auto gain ready (click the note on the deck to apply it now; it applies the next time the song is loaded)", self.entries[i].title);
            }
        }
    }

    /// HV-214 step 4: what the engine and the app step once per frame, so the screen must not drop to a still tick while it runs.
    pub fn frame_stepped_sources(eng: &Engine, cruise_on: bool, test_run: bool) -> crate::screen_rate::Sources {
        crate::screen_rate::Sources { gliding: eng.decks.iter().any(|d| d.gain_target.is_some()), cruising: cruise_on, testing: test_run, ..Default::default() }
    }

    /// HV-214 step 3: background work whose progress shows on the screen (screen_rate.rs `Sources`).
    fn screen_sources(&self, eng: &Engine) -> crate::screen_rate::Sources {
        let stepped = Self::frame_stepped_sources(eng, self.cruise.on, self.soak.is_some() || self.test.is_some());
        crate::screen_rate::Sources {
            gliding: stepped.gliding,
            cruising: stepped.cruising,
            testing: stepped.testing,
            loading: self.loading.iter().any(|l| l.is_some()),
            scanning: self.scanning || self.scan_rx.is_some(),
            analysing: self.analyse_rx.is_some() || !self.lib.analysis_queue.is_empty() || !self.lib.reanalyse.stream.is_empty(),
            stems: stems_in_motion(self.stem_jobs.busy(), self.live_stems.iter().any(|j| j.as_ref().is_some_and(|j| !j.state().finished)), self.live_detached.iter().any(|(_, j, _)| !j.state().finished)),
            recording: self.recording.is_some(),
        }
    }

    /// A PLAY press at the end of a track that stops there did nothing (by design); the status line says so, each press, and the
    /// health log notes it at most once a second a deck (the press is the user's, never a timer).
    fn end_notice_step(&mut self, eng: &mut Engine) {
        for (i, d) in eng.decks.iter_mut().enumerate() {
            if std::mem::take(&mut d.end_refused) {
                self.message = end_notice_text(deck_name(i));
                if end_event_due(i, std::time::Instant::now()) {
                    crate::health::event("deck_play", &format!("deck {}: a press of PLAY was ignored: end of the track", deck_name(i)));
                }
            }
        }
    }

    /// Per frame: preferences into the engine, cue and grid edits into the collection, Load next
    /// at end of track.
    pub fn deck_housekeeping(&mut self, eng: &mut Engine) {
        self.poll_stream_analysis(eng);
        crate::audioprobe::drain();
        // a streamed song's reader gives way to heavy background work: a stems job, live stems, a whole-song analysis
        crate::stream::set_heavy_background(self.stem_jobs.busy() || !self.lib.reanalyse.stream.is_empty() || self.live_stems.iter().any(|j| j.as_ref().is_some_and(|j| !j.state().finished)));
        for d in eng.decks.iter_mut() {
            d.step_gain_ramp(crate::screen_rate::frame_dt());
        }
        for (i, d) in eng.decks.iter_mut().enumerate() {
            if std::mem::take(&mut d.refused) {
                self.message = format!("Deck {}: analysing this long song: SYNC, QUANT, SNAP, beat jumps and beat loops wait until it is done.", deck_name(i));
            }
        }
        // HV-168: a stab released in the frame of its press is released now
        for d in eng.decks.iter_mut() {
            d.release_stab_if_due();
        }
        // HV-168 trace (test builds, HARVESTA_STAB_TRACE=1): the audio side's records, and a deck's change of state
        if crate::stabtrace::enabled() {
            crate::stabtrace::drain();
            thread_local! {
                static LAST: std::cell::RefCell<[(bool, bool, bool); NDECKS]> = const { std::cell::RefCell::new([(false, false, false); NDECKS]) };
            }
            LAST.with(|l| {
                let mut l = l.borrow_mut();
                for (i, d) in eng.decks.iter().enumerate() {
                    let now = (d.playing, d.hold.is_some(), d.sync);
                    if now != l[i] {
                        l[i] = now;
                        crate::health::event("stab_trace", &format!("ui deck {i}: state playing {} hold {} sync {} pos {:.0}", now.0, now.1, now.2, d.pos));
                    }
                }
            });
        }
        // the stems capability, once, in words (a build without the stems feature made every live stems start "rough only" in rc.53 and rc.54)
        static STEMS_LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !STEMS_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            crate::health::event("build_features", &crate::build_info::summary());
            crate::health::event("build_commit", &crate::build_info::commit_words());
            if let Some(b) = crate::sys::simulated_ram_bytes() {
                crate::health::event("sim_ram", &format!("HARVESTA_SIM_RAM_MB: the memory notice measures against {} MB instead of the real {} MB (test build only)", b >> 20, crate::sys::real_ram_mb()));
            }
            crate::health::event("stems_runtime_plan", &crate::stems::runtime_plan());
            match crate::stems::separate_blocker() {
                None => crate::health::event("stems", &format!("HT-Demucs available: models in {}", crate::stems::models_dir().display())),
                Some(why) => crate::health::event("stems_unavailable", &format!("stems cannot be made by this build here: {why}")),
            }
        }
        let p = &self.prefs;
        eng.stop_at_end = p.stop_at_end;
        eng.cup_release = p.cup_release;
        eng.cue_stab_glide = p.cue_stab_glide;
        eng.keylock_scratch = p.keylock_scratch;
        // Cruise handles Fade In / Fade Out markers itself (cruise.rs)
        eng.fade_markers = p.fade_markers && !self.cruise.on;
        eng.autodetect_secs = p.autodetect_secs as f64;
        eng.mute_cd = !self.four_decks;
        eng.push_switches();
        for d in 0..NDECKS {
            let deck = &eng.decks[d];
            if deck.edits != self.dui.edits_seen[d] {
                self.dui.edits_seen[d] = deck.edits;
                if let (Some(i), Some(_)) = (deck.lib_idx, deck.track.as_ref()) {
                    if let Some(e) = self.entries.get_mut(i) {
                        deck.store_edits(e);
                        self.mark_dirty();
                    }
                }
            }
        }
        if let Some((a, b)) = eng.fade_started.take() {
            self.message = format!("Fade Out marker on deck {}: deck {} starts from its Fade In marker.", deck_name(a), deck_name(b));
        }
        // Load next at end of track: the next track of the list the deck's track is in
        // (manual 6735-6736)
        for d in 0..NDECKS {
            if !eng.decks[d].ended {
                continue;
            }
            eng.decks[d].ended = false;
            if !self.prefs.load_next_at_end || self.loading[d].is_some() {
                continue;
            }
            let Some(cur) = eng.decks[d].lib_idx else { continue };
            let list: Vec<usize> = self.vis.iter().copied().filter(|&i| !self.entries[i].failed).collect();
            if let Some(p) = list.iter().position(|&i| i == cur) {
                if let Some(&next) = list.get(p + 1) {
                    let play = eng.decks[d].playing;
                    self.start_load(d, next, play, true);
                }
            }
        }
    }

    pub fn poll(&mut self, eng: &mut Engine) {
        self.note_play_starts(eng);
        self.poll_rec_set(eng);
        // imports, analysis, History, background jobs (browser_logic.rs)
        self.poll_library(eng);
        crate::frameprof::mark("poll: library");
        self.poll_remix(eng);
        self.poll_stems(eng);
        crate::frameprof::mark("poll: stems");
        for d in 0..NDECKS {
            let done = match &self.loading[d] {
                Some(p) => p.rx.try_recv().ok().map(|r| (p.idx, p.autoplay, p.force, p.alt, r)),
                None => None,
            };
            if let Some((idx, autoplay, force, alt, r)) = done {
                self.loading[d] = None;
                match r {
                    Ok((t, res)) => {
                        crate::frameprof::mark("poll: decks");
                        let t = self.prepare_loaded(idx, t, res);
                        crate::frameprof::mark("load: prepare");
                        self.message = format!("Deck {}: {} ({:.1} BPM)", deck_name(d), t.title, t.bpm);
                        // HV-144 (a): what the decks hold with this track on deck d; over 60 % of the computer's RAM says so
                        let held = t.sample_bytes()
                            + (0..NDECKS)
                                .filter(|&k| k != d)
                                .map(|k| eng.decks[k].track.as_ref().map_or(0, |x| x.sample_bytes()) + eng.decks[k].stems.as_ref().map_or(0, |s| s.iter().map(|p| p.bytes() as u64).sum::<u64>()))
                                .sum::<u64>()
                            // HV-156: the loops that are armed in the Loop Decks
                            + loops_held_bytes(eng);
                        if let Some(n) = crate::memguard::load_notice(held, crate::sys::total_ram_bytes()) {
                            crate::health::event("memory_notice", &format!("deck {}: {}: {n}", deck_name(d), t.title));
                            self.message = format!("{} {n}", self.message);
                        }
                        // HV-068: a deck that started playing during the load keeps its track only
                        // while "Loading only into stopped Deck" is on (the manual's Preferences >
                        // Loading); with it off the new track goes in, stopped at its cue
                        if force || !self.prefs.loading_only_stopped || !eng.decks[d].playing {
                            eng.push_switches();
                            let streamed = t.stream.is_some();
                            let tr = Arc::new(t);
                            eng.decks[d].load(tr.clone(), Some(idx));
                            if streamed {
                                self.start_stream_analysis(&tr, idx, d, eng);
                            }
                            crate::frameprof::mark("load: onto the deck (the old track freed)");
                            // Preferences > Loading > Loading to Deck: which gesture loads the
                            // stems (rc.33; manual 3096-3110, 6745-6755)
                            let as_stem = if self.soak_plain { self.prefs.stem_flavor[d] } else { alt == self.prefs.stem_on_alt };
                            self.after_deck_load(d, idx, eng, as_stem);
                            crate::frameprof::mark("load: grid, cues, stems");
                            if self.prefs.reset_deck_on_load {
                                // Preferences > Loading > Reset all deck controls when loading track
                                eng.decks[d].reset_controls();
                            }
                            // Reset all mixer controls, then Enable Autogain (the gain knob goes to
                            // the track's analysed gain)
                            let g = self.entries.get(idx).and_then(|e| e.gain_db);
                            let ag = if eng.mixing == MixingMode::External { eng.ext.autogain } else { eng.autogain };
                            crate::health::event("auto_gain", &format!("deck {}: load: the song's stored gain is {} (autogain {}, knob goes to {})", deck_name(d), g.map_or("none".to_string(), |v| format!("{v:+.2} dB")), if ag { "on" } else { "off" }, if ag && g.is_some() { "the stored gain" } else { "unchanged" }));
                            crate::mixer::on_load(&mut eng.decks[d], ag, g, self.prefs.reset_mixer_on_load);
                            if autoplay && !eng.decks[d].covered {
                                eng.decks[d].playing = true;
                            }
                        }
                    }
                    Err(e) => {
                        if let Some(en) = self.entries.get_mut(idx) {
                            en.failed = true;
                            crate::health::event("track_load_failed", &format!("deck {}: {}: {e}", deck_name(d), en.title));
                        }
                        self.message = format!("Could not load that song: {e}");
                        self.deck_warning(d, "Could not load the track");
                    }
                }
            }
        }
        // preview player
        let pdone = match &self.preview_load {
            Some((idx, rx)) => rx.try_recv().ok().map(|r| (*idx, r)),
            None => None,
        };
        if let Some((idx, r)) = pdone {
            self.preview_load = None;
            match r {
                Ok(t) => {
                    // the Preview Player never changes the play count or played state
                    if let Some(e) = self.entries.get_mut(idx) {
                        e.seconds = Some(t.seconds());
                    }
                    eng.preview = Some(Arc::new(t));
                    eng.preview_pos = 0.0;
                    // a track dropped on the Preview Player waits for its play button
                    eng.preview_playing = self.lib.ui.preview_autoplay;
                    self.preview_idx = Some(idx);
                    self.lib.ui.preview_stripe = None;
                }
                Err(e) => self.message = format!("Could not preview that song: {e}"),
            }
        }
        if eng.preview.is_none() && self.preview_load.is_none() {
            self.preview_idx = None;
        }
    }

    /// Cruise (manual 4844-4883, cruise.rs): plays the visible list one track after the other on
    /// the playing deck and the opposite deck.
    pub fn cruise_step(&mut self, eng: &mut Engine, dt: f64) {
        if !self.cruise.on {
            return;
        }
        let list: Vec<usize> = self.vis.iter().copied().filter(|&i| !self.entries[i].failed).collect();
        // Preferences > Loading > Cruise loops playlist: start again at the top, or stop at the end
        let loops = self.prefs.cruise_loops;
        let next_after = |cur: Option<usize>| -> Option<usize> {
            match cur.and_then(|c| list.iter().position(|&x| x == c)) {
                Some(p) if p + 1 < list.len() => Some(list[p + 1]),
                Some(_) => loops.then(|| list[0]).filter(|&f| Some(f) != cur),
                None => list.first().copied(),
            }
        };
        let loading: [bool; NDECKS] = std::array::from_fn(|d| self.loading[d].is_some());
        match self.cruise.step(eng, dt, next_after, loading) {
            Some(crate::cruise::Ask::Load(d, idx)) => self.start_load(d, idx, false, false),
            Some(crate::cruise::Ask::End) => self.message = "Cruise reached the end of the list.".into(),
            None => {}
        }
    }

    /// The header's (and the browser's) Cruise button.
    pub fn toggle_cruise(&mut self, eng: &mut Engine) {
        if self.cruise.on {
            self.cruise.stop();
            self.message = "Cruise is off.".into();
            return;
        }
        match self.cruise.start(eng) {
            Ok(d) => {
                self.message = format!("Cruise is on: deck {} plays on, the next track of the list goes into deck {}.", deck_name(d), deck_name(d ^ 1));
            }
            Err(e) => self.message = e.into(),
        }
    }

    pub fn toggle_recording(&mut self, eng: &mut Engine) {
        if self.recording.is_some() {
            // the engine (or the input's pump) lets go of its feed; the writer then finishes the file
            let stats = match self.rec_capture.take() {
                Some(c) => {
                    let (frames, lost) = c.finish();
                    format!("{frames} frames from the input, {lost} lost to a full ring")
                }
                None => {
                    self.link.send(crate::rt::Cmd::RecFeed(None));
                    format!("{} frames, {} samples dropped so far this run", eng.rec_frames, eng.dropped)
                }
            };
            self.rec_ctl = None;
            let info = self.recording.take().unwrap();
            // HV-126: the tracklist, the .cue sheets and the markers, once the writer has finished its files
            if let Some(set) = self.rec_set.take() {
                self.finish_set_sheets(info.clone(), set, eng.out_sr as u32);
            }
            let p = info.path.lock().unwrap().clone();
            crate::health::event("recorder", &format!("stop: {}; {stats}", p.to_string_lossy()));
            self.message = format!("Recording saved: {}", p.to_string_lossy());
            self.last_recording = Some(p);
            // HV-071: the new file shows in Audio Recordings at once, without Refresh
            self.refresh_recordings();
        } else {
            // HV-050: never into a music folder
            let dir = self.rec_dir();
            let music = recorder::music_folders(&self.entries, &self.lib.prefs.music_folders);
            if let Some(why) = recorder::refusal(&dir, &music) {
                crate::health::event("recorder", &format!("refused: {why}"));
                // rc.33: a window, not only the status line (rc.32 review item 11: "nothing at all")
                self.rec_refusal = Some(why.clone());
                self.message = why;
                return;
            }
            // Source External: the input pair must be open with the sound card
            let external = self.prefs.rec_external;
            if external {
                if let Err(e) = recorder::capture_ready() {
                    crate::health::event("recorder", &format!("refused: {e}"));
                    self.message = format!("Could not start recording from the External Input: {e}");
                    self.rec_refusal = Some(self.message.clone());
                    return;
                }
            }
            let split = self.prefs.rec_split_mb.clamp(1, recorder::MAX_SPLIT_MB) as u64 * 1024 * 1024;
            match recorder::start(&dir, &self.prefs.rec_prefix, eng.out_sr as u32, split) {
                Ok((tx, info)) => {
                    let source = if external {
                        recorder::set_capture_gain(crate::engine::rec_ext_gain(eng.rec_gain));
                        match recorder::capture_feed(tx.clone()) {
                            Ok(c) => self.rec_capture = Some(c),
                            Err(e) => {
                                self.message = format!("Could not start recording from the External Input: {e}");
                                return;
                            }
                        }
                        format!("External Input ({})", recorder::capture_status())
                    } else {
                        self.link.send(crate::rt::Cmd::RecFeed(Some(recorder::feed(tx.clone(), eng.out_sr as u32))));
                        "Internal".to_string()
                    };
                    self.rec_ctl = Some(tx);
                    eng.rec_frames = 0;
                    let p = info.path.lock().unwrap().clone();
                    crate::health::event("recorder", &format!("start: {}; source {source}; {} Hz", p.to_string_lossy(), eng.out_sr as u32));
                    self.message = format!("Recording the mix to {}", p.to_string_lossy());
                    self.recording = Some(info);
                    let mut set = crate::rectracklist::RecSession::new(std::time::Instant::now(), recorder::timestamp(), &self.rec_deck_now(eng, None));
                    set.by_play = crate::rectracklist::listed_by_play(eng.mixing == crate::outputs::MixingMode::External, external);
                    self.rec_set = Some(set);
                }
                Err(e) => self.message = format!("Could not start recording: {e}"),
            }
        }
    }

    /// Open folder (HV-031): Explorer on the recordings folder, with the last recording selected.
    /// The folder is made first, unless it is inside a music folder (HV-050).
    pub fn open_recordings_folder(&mut self) {
        if let Some(f) = self.last_recording.clone().filter(|f| f.is_file()) {
            let _ = std::process::Command::new("explorer").arg(format!("/select,{}", f.to_string_lossy())).spawn();
            return;
        }
        let d = self.rec_dir();
        let music = recorder::music_folders(&self.entries, &self.lib.prefs.music_folders);
        if let Some(why) = recorder::refusal(&d, &music) {
            self.message = why;
            return;
        }
        let _ = std::fs::create_dir_all(&d);
        let _ = std::process::Command::new("explorer").arg(d).spawn();
    }

    /// HV-080 (rc.33): a recording running when the app closes is stopped, and the close waits
    /// (up to `wait`) for the writer to finish the WAV file's header, so the file is whole.
    pub fn stop_recording_and_wait(&mut self, eng: &mut Engine, wait: std::time::Duration) -> bool {
        let Some(finished) = self.recording.as_ref().map(|i| i.finished.clone()) else { return true };
        self.toggle_recording(eng);
        let t0 = std::time::Instant::now();
        while !finished.load(std::sync::atomic::Ordering::SeqCst) && t0.elapsed() < wait {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // HV-126: the sheets are written after the files; the close waits for them within the same time
        while self.rec_sheets.as_ref().is_some_and(|(_, h)| !h.is_finished()) && t0.elapsed() < wait {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.take_rec_markers(eng);
        let ok = finished.load(std::sync::atomic::Ordering::SeqCst);
        crate::health::event("recorder", if ok { "closing: the recording is finished and its file whole" } else { "closing: the recording's writer did not finish in time" });
        ok
    }

    /// CUT: the file so far is saved and recording goes on seamlessly in a new file (manual 922-923).
    pub fn cut_recording(&mut self, eng: &mut Engine) {
        if let (Some(tx), Some(info)) = (&self.rec_ctl, &self.recording) {
            let old = info.path.lock().unwrap().clone();
            if tx.send(recorder::RecMsg::Cut).is_ok() {
                eng.rec_frames = 0;
                self.message = format!("Saved {}; recording goes on in a new file.", old.to_string_lossy());
            }
        }
    }

    /// PREVIEW button: preview the selected track in the headphones, or stop the preview.
    /// The Preview Player never changes the play count or played state.
    pub fn toggle_preview(&mut self, eng: &mut Engine) {
        if eng.preview_playing || self.preview_load.is_some() {
            eng.preview_playing = false;
            self.preview_load = None;
            return;
        }
        // HV-053: the Preview Player needs Output Preview (External) or Output Monitor (Internal)
        if let Some(why) = crate::outputs::preview_unassigned(eng.mixing, eng.routing, &eng.outputs) {
            self.message = why.into();
            return;
        }
        match self.selected.or(self.preview_idx) {
            Some(i) if self.preview_idx == Some(i) && eng.preview.is_some() => {
                if let Some(t) = &eng.preview {
                    if eng.preview_pos as usize >= t.frames {
                        eng.preview_pos = 0.0;
                    }
                }
                eng.preview_playing = true;
            }
            Some(i) => {
                self.start_preview(i, true, eng);
                self.message = format!("Previewing \"{}\" in the headphones.", self.entries[i].title);
            }
            None => {}
        }
    }
}

/// What the status line says when PLAY is pressed at the end of a track.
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

/// Saved preferences.
pub struct Settings {
    pub four_decks: bool,
    pub layout: Layout,
    /// Left and right slot of the top global section.
    pub global: [GlobalPanel; 2],
    pub eq_type: EqType,
    pub routing: Routing,
    pub main_device: Option<String>,
    pub phones_device: Option<String>,
    pub xf_sides: [XfSide; NDECKS],
    /// Index into track::BPM_PRESETS.
    pub bpm_preset: usize,
    pub auto_fade_secs: f32,
    pub bend_sens: f32,
    pub beat_sync: bool,
    pub key_open: bool,
    /// Transport.Loops.PhaseSyncOnExit (original default on)
    pub phase_sync_exit: bool,
    /// HV-089: SYNC on the tempo master hands it to the Master Clock (on by default).
    pub sync_to_clock: bool,
    /// HV-230 stage 2: how many loops of the Loop Decks may keep their pitch (key lock) at once, 0 to 16 (6 by default); more switch the deck to
    /// follow the tempo by plain speed change.
    pub loop_kl_limit: u8,
    /// SNAP and QUANT of the Master panel.
    pub snap: bool,
    pub quant: bool,
    pub prefs: Prefs,
    /// Effects preferences, unit set-up and snapshots (fx_* / mfx_* lines, fx.rs FxRack::save_kv).
    pub fx: Vec<(String, String)>,
    /// Mixer, limiter, master clock and output routing (mx_* lines, ui_master.rs mixer_kv).
    pub mx: Vec<(String, String)>,
    /// Routing and External answers per sound card (out_dev lines).
    pub devices: DeviceMemory,
    /// HV-047: the user chose the audio set-up themselves (device, driver, rate, buffer, mixing
    /// mode or routing), so the Xone:DB2 auto set-up leaves it alone (`audio_by_user` line; a
    /// file from before it counts a chosen Audio Device as the user's choice).
    pub audio_by_user: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            four_decks: false,
            layout: Layout::Mixer,
            global: [GlobalPanel::Fx(0), GlobalPanel::Fx(1)],
            eq_type: EqType::Classic,
            routing: Routing::Off,
            main_device: None,
            phones_device: None,
            xf_sides: [XfSide::Left, XfSide::Right, XfSide::Left, XfSide::Right],
            // rc.40: Traktor's default, Automatic (a saved file keeps its bpm_range line)
            bpm_preset: track::BPM_AUTOMATIC,
            auto_fade_secs: AUTO_FADE_SECS,
            bend_sens: BEND_SENS,
            beat_sync: true,
            key_open: true,
            phase_sync_exit: true,
            sync_to_clock: true,
            loop_kl_limit: 4,
            snap: true,
            quant: true,
            prefs: Prefs::default(),
            fx: Vec::new(),
            mx: Vec::new(),
            devices: DeviceMemory::default(),
            audio_by_user: false,
        }
    }
}

/// Mix Recorder split size of a new install, MB (the Split File at Size list in Traktor Pro 4.4.1).
pub const REC_SPLIT_MB: u32 = 650;
/// Why the app closes (21:13 on 16 Nov: a close nobody could explain): the first reason noted wins and goes
/// into the health log as "close_reason". Everything Harvesta closes itself for calls `note_close`; a
/// close no Harvesta code asked for is logged as such when the window's close request arrives.
static CLOSE_REASON: Mutex<Option<String>> = Mutex::new(None);

pub fn note_close(reason: &str) {
    if let Ok(mut g) = CLOSE_REASON.lock() {
        if g.is_none() {
            *g = Some(reason.to_string());
            crate::health::event("close_reason", reason);
        }
    }
}

/// The reason noted so far (tests).
#[cfg(test)]
pub fn close_reason() -> Option<String> {
    CLOSE_REASON.lock().ok().and_then(|g| g.clone())
}

/// Version of the defaults a settings file was written with (`defaults_v` line). Version 2 changed
/// the defaults for a new install to Traktor Pro 4.4.1's (B19); a file without the line was saved
/// before and keeps the old defaults for every setting it does not state itself. Version 3
/// (HV-078, the rc.32 review's 16.1-16.3, 16.6, 16.7): Traktor 4.4.1's starting values for loading,
/// deck count, Mixer Layout and limiter type; a file of version 2 keeps the version 2 ones.
/// Version 5 (HV-155, the user's answer (a)): External overdub records the deck mix by default.
pub const DEFAULTS_V: u32 = 6;

/// App-side preferences from the Preferences window (pages as in the original).
/// HV-145: the speed a soak runs with: Live (the default path) unless HARVESTA_SOAK_STEMS_SPEED names another.
pub fn soak_stem_speed(env: Option<&str>) -> StemSpeed {
    env.and_then(|v| StemSpeed::from_key(v.trim())).unwrap_or(StemSpeed::Live)
}

/// HV-145 (Instant is a fix, 19 Nov 2026): does a song without stems queue behind the separation running (true: it plays as
/// the full mix and its stems follow), or start now (false)? Under Instant the rough pass starts AT ONCE for every such
/// song, ahead of the queue, even while a full job runs: only the FULL jobs queue, one at a time.
pub fn queue_behind_running(speed: StemSpeed, other_live: bool, user_busy: bool, can_separate: bool) -> bool {
    speed != StemSpeed::Instant && can_separate && !crate::livestems::may_start_live(other_live, user_busy)
}

/// HV-145 "Speed while playing": what a Stem Deck does with a song that has no stems yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StemSpeed {
    /// The rough split (plain signal processing, about 1 s per minute of song) at once, and no more.
    Instant,
    /// HT-Demucs window by window ahead of the playhead, then the finished stems (the default: what a Stem Deck did before).
    #[default]
    Live,
    /// The song plays as the full mix while its stems are made in the background; the deck switches when they are in.
    Wait,
}

impl StemSpeed {
    pub fn key(self) -> &'static str {
        match self {
            StemSpeed::Instant => "instant",
            StemSpeed::Live => "live",
            StemSpeed::Wait => "wait",
        }
    }
    pub fn from_key(k: &str) -> Option<StemSpeed> {
        [StemSpeed::Instant, StemSpeed::Live, StemSpeed::Wait].into_iter().find(|s| s.key() == k)
    }
    pub fn label(self) -> &'static str {
        match self {
            StemSpeed::Instant => "Instant",
            StemSpeed::Live => "Live",
            StemSpeed::Wait => "Wait for full",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            StemSpeed::Instant => "A song with no stems gets rough stems in a few seconds from a fast split, and its full stems follow in the background: about a minute per minute of song on a laptop like the test one (other computers differ). The rough stems are not as clean as the full stems.",
            StemSpeed::Live => "A song with no stems gets stems while it plays: HT-Demucs works ahead of the playhead and the deck switches to them as they come, then to the finished stems, kept for next time. Uses the processor while a deck plays.",
            StemSpeed::Wait => "A song with no stems plays as the full mix while its stems are made in the background; the deck switches to them when they are done. The lightest choice for a slower computer.",
        }
    }
}

#[derive(Clone)]
pub struct Prefs {
    /// Decks Layout > Deck Header
    pub show_cover: bool,
    pub show_phase: bool,
    /// HV-136: the dark-booth display mode: on, its colour (`darkbooth::Tint::index`) and text size (index into `SCALES`).
    pub booth_on: bool,
    pub booth_tint: u8,
    pub booth_scale: u8,
    /// Transport > Play Count > Min. Playtime (Transport.Played... default 10.0, sub_140c04fe0)
    pub min_playtime: f64,
    /// Loading (defaults: sub_140c04fe0 Loading.Security.* / Loading.Advanced.* / Loading.Reset.*)
    pub loading_only_stopped: bool,
    /// HV-081 (Preferences > Harvesta): a song's prepared stems are loaded with it (off by
    /// default, HV-084), and which
    /// models make them (false: HT-Demucs alone; true: with the vocal model).
    /// rc.33: no longer used (Preferences > Loading > Load as Stem replaces it); kept so a saved
    /// value stays as it was.
    pub stems_load: bool,
    pub stems_vocal: bool,
    /// Preferred stem separation backend (`Auto | Photon | HtDemucsOnnx`).
    pub stems_backend: crate::stems::StemsBackend,
    /// Preferred stem separation algorithm (`Music4Stems | Music4Ultra | HtDemucs4`).
    pub stems_algorithm: combine_engine::stems::StemAlgorithm,
    /// Post-separation 4-stem de-bleed / dereverb conditioning preset.
    pub stems_debleed: combine_engine::stems::DeBleedPreset,
    /// HV-084: make stems for the whole library, one song at a time while no deck plays.
    pub stems_library: bool,
    /// HV-145 "Speed while playing": what a Stem Deck does with a song that has no stems yet (the old
    /// `stems_live` checkbox is folded into this).
    pub stems_speed: StemSpeed,
    /// HV-145 "Saved format": false = 16-bit FLAC (the default), true = Compact (HV-084 phase C: masks,
    /// about 16 times smaller, a little more bleed). Saved as `stems_format=flac|compact`.
    pub stems_compact: bool,
    /// HV-194 "Stem Files Location": the folder new stems are kept in; None = the default (the data folder's `Stems`). Saved as `stems_dir=`.
    pub stems_dir: Option<PathBuf>,
    /// HV-173: songs the library-wide option makes are compact (the user's own requests follow `stems_compact`); off by default
    pub stems_library_compact: bool,
    /// HV-222 "Eco stems (fewer threads)": separation uses at most 4 threads (less heat, a longer wait); off by default. Saved as `stems_eco=`.
    pub stems_eco: bool,
    /// rc.33 Preferences > Loading > Loading to Deck: false = Load as Stem on "Drag-drop / Push
    /// (controller default)" (Traktor's default), Load as Track on Shift; true = the other way.
    pub stem_on_alt: bool,
    /// rc.33 ("Yes, like Traktor"): each deck's flavour, true = Stem Deck (Preferences > Decks >
    /// Deck Flavor and the deck letter menu). A Stem Deck plays its song's stems.
    pub stem_flavor: [bool; NDECKS],
    /// HV-020: Remix Deck flavour per deck (saved in deck_flavors as "remix").
    pub remix_flavor: [bool; NDECKS],
    /// HV-020: Live Input flavour per deck ("live").
    pub live_flavor: [bool; NDECKS],
    /// HV-156: Loop Deck flavour per deck (the Loop Recorder tool in a deck slot).
    pub loop_flavor: [bool; NDECKS],
    /// HV-230 stage 2: each Loop Deck's key lock switch (on by default), saved per deck.
    pub loop_keylock: [bool; NDECKS],
    pub stop_at_end: bool,
    pub duplicate_same: bool,
    pub load_next_at_end: bool,
    pub cue_to_load: bool,
    /// HV-166: a track with no cue of its own loads cued on its first beat with sound.
    pub cue_first_beat: bool,
    pub fade_markers: bool,
    pub cruise_loops: bool,
    /// HV-114: the saved Loop Recorder loops' storage limit in GB (default 2; oldest loops go first).
    pub loop_limit_gb: f32,
    /// HV-262: the folder of the saved loops (None: <data folder>\Loops).
    pub loop_dir: Option<PathBuf>,
    pub reset_deck_on_load: bool,
    pub reset_mixer_on_load: bool,
    /// Transport (Transport.PitchBend.Progressive, TimeStretch.KeyLockRange / ShowResultingKey,
    /// Transport.Loops.AutodetectSize, Bars per Phrase, Mouse Control, CUP mode)
    pub bend_progressive: bool,
    pub keylock_scratch: bool,
    pub show_result_key: bool,
    pub autodetect_secs: u32,
    pub bars_per_phrase: u32,
    pub mouse_snap: bool,
    /// HV-294: a touch lands in the master deck's phrase position (B, default) or on the nearest phrase start (A).
    pub touch_master: bool,
    /// HV-294: touch-jump phrase of 16 beats (else the default 32).
    pub touch_phrase16: bool,
    pub cup_release: bool,
    /// Preferences > Transport > Cue stab on a synced deck: false = Performative (the default), true = Glide.
    pub cue_stab_glide: bool,
    /// Decks Layout: deck size per screen layout (LAYOUTS order) and deck pair (A&B, C&D)
    pub deck_sizes: [[DeckSize; 2]; 7],
    /// Decks Layout > Decks: 1, 2 or 4 (kept in the active layout).
    pub decks: u8,
    pub tempo_fader: [bool; NDECKS],
    /// Grid Mode: 0 Full, 1 Dim, 2 Ticks, 3 Invisible (WaveDisplay.GridMode = 1)
    pub grid_mode: u8,
    pub minute_markers: bool,
    pub bar_markers: bool,
    pub grid_contrast: u32,
    pub grid_reset_downbeat: bool,
    /// rc.33 (HV-077): Overview Stripe > Cue Point Visibility, 0 Always, 1 Minimized in GRID mode,
    /// 2 Hidden in GRID mode (Wavedisplay.Stripe.CueVisibility = 0; capture 12 Nov 2026)
    pub stripe_cue_vis: u8,
    /// Overview Stripe > Grid Marker Visibility, 0 Always, 1 Minimized in CUE and MOVE mode,
    /// 2 Hidden in CUE and MOVE mode (Wavedisplay.Stripe.GridVisibility = 0)
    pub stripe_grid_vis: u8,
    /// Track Decks: header rows, Advanced Tabs, Track End Warning, PlayMarker, Default Zoom
    pub header: [[HeaderField; 3]; 3],
    pub adv_tabs: [AdvPage; NDECKS],
    pub warning_secs: u32,
    pub playmarker: u32,
    pub default_zoom: f32,
    /// Mix Recorder > File
    pub rec_dir: Option<PathBuf>,
    pub rec_prefix: String,
    /// Mix Recorder > Split File at Size, MB (650 as in Traktor Pro 4.4.1; the most is 2048).
    pub rec_split_mb: u32,
    /// Mix Recorder > Source: External (an input pair) instead of Internal (Recording.Source = 0,
    /// as in the user's Traktor), and its External Input pair's first channel (0-based; inputs
    /// 1/2 until the DB2's return pair is checked, HV-031).
    pub rec_external: bool,
    pub rec_input: u8,
    /// HV-126: start recording when the first deck plays (off by default).
    pub rec_auto_start: bool,
    /// Global Settings (manual 7179-7216; defaults sub_140c04fe0: Misc.Fullscreen.OnStartup = 0,
    /// UltraControl.ShowValue = 1, Informer.On = 1, View.DeckFocusMode)
    pub show_global: bool,
    pub show_tooltips: bool,
    pub deck_focus: bool,
    /// Deck Focus "Hardware": the focus follows the controller, not a click in a deck
    /// (`deck_focus` stays true: the focus is shown).
    pub deck_focus_hw: bool,
    /// File Management > Directories > Sample Dir (None = the default, ui_prefs2::default_sample_dir).
    pub sample_dir: Option<PathBuf>,
    pub show_values: bool,
    pub header_warnings: bool,
    pub fullscreen_on_startup: bool,
    /// Dialogs hidden with "Don't show this again" (Reset Hidden Dialogs).
    pub hidden_dialogs: Vec<String>,
    /// Mixer > Mixer Layout: EQ + Fader; Filter + Key + Gain + Cue + Balance; Crossfader.
    pub mixer_eq_fader: bool,
    pub mixer_fkgcb: bool,
    /// HV-291: the mixer's outer column (Filter, FX, Key, Cue, Pan) is shown.
    pub mixer_outer: bool,
    pub mixer_xfader: bool,
    /// Input Routing > Input Aux device (None = not connected).
    pub aux_device: Option<String>,
    /// Layout Manager: the Personal Layouts.
    pub layouts: crate::layouts::Layouts,
    /// Global Settings > Updates: check by itself; install a downloaded update at the next start
    /// without asking (update.rs reads `g_update_install` itself, before the settings load).
    pub update_check: bool,
    pub update_install: bool,
    /// HV-044: the "DJ USB audio" power plan is active while a stream is open.
    pub power_plan: bool,
    /// HV-088: DJ power mode's ticks, idle close and keep list (Lid and USB power saving on by default, HV-237).
    pub dj: crate::djmode::DjSettings,
    /// HV-172: the Preferences panels the user opened or closed (`prefs_tidy::save`); empty = every panel as its page starts.
    pub panels: String,
}
impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            show_cover: true,
            show_phase: true,
            booth_on: false,
            booth_tint: 0,
            booth_scale: 0,
            min_playtime: PLAYED_SECS,
            // HV-078 fresh-install defaults as Traktor 4.4.1 starts (the user's choices, rc.32 review 16.1-16.3, 16.6, 16.7)
            loading_only_stopped: false,
            // off in the gig build (HV-084: stems stay off by default; a saved choice is kept)
            stems_load: false,
            // HV-122: a plain load gives a Track Deck; Load as Stem is on the alternative gesture (Shift)
            stem_on_alt: true,
            stems_vocal: false,
            stems_backend: crate::stems::StemsBackend::Auto,
            stems_algorithm: combine_engine::stems::StemAlgorithm::Music4Stems,
            stems_debleed: combine_engine::stems::DeBleedPreset::Off,
            stems_library: false,
            stems_speed: StemSpeed::Live,
            stems_compact: false,
            stems_dir: None,
            stems_library_compact: false,
            stems_eco: false,
            stem_flavor: [false; NDECKS],
            remix_flavor: [false; NDECKS],
            live_flavor: [false; NDECKS],
            loop_flavor: [false; NDECKS],
            loop_keylock: [true; NDECKS],
            stop_at_end: true,
            duplicate_same: true,
            load_next_at_end: false,
            cue_to_load: true,
            cue_first_beat: true,
            fade_markers: true,
            cruise_loops: true,
            loop_limit_gb: 2.0,
            loop_dir: None,
            reset_deck_on_load: true,
            reset_mixer_on_load: false,
            bend_progressive: false,
            keylock_scratch: false,
            show_result_key: true,
            autodetect_secs: 10,
            bars_per_phrase: 4,
            mouse_snap: true,
            touch_master: true,
            touch_phrase16: false,
            cup_release: false,
            cue_stab_glide: false,
            deck_sizes: LAYOUTS.map(crate::ui_deck::default_sizes),
            decks: 4,
            tempo_fader: [true; NDECKS],
            grid_mode: 1,
            minute_markers: false,
            bar_markers: true,
            grid_contrast: 60,
            grid_reset_downbeat: true,
            stripe_cue_vis: 0,
            stripe_grid_vis: 0,
            header: DEFAULT_HEADER,
            adv_tabs: [AdvPage::Cue; NDECKS],
            warning_secs: 30,
            playmarker: 50,
            default_zoom: crate::ui_deck::DEFAULT_ZOOM,
            rec_dir: None,
            rec_prefix: String::new(),
            rec_split_mb: REC_SPLIT_MB,
            rec_auto_start: false,
            rec_external: false,
            rec_input: 0,
            show_global: true,
            show_tooltips: true,
            deck_focus: true,
            deck_focus_hw: false,
            sample_dir: None,
            show_values: true,
            header_warnings: true,
            fullscreen_on_startup: false,
            hidden_dialogs: Vec::new(),
            mixer_eq_fader: false,
            mixer_fkgcb: true,
            mixer_outer: true,
            mixer_xfader: false,
            aux_device: None,
            layouts: Default::default(),
            update_check: true,
            update_install: false,
            panels: String::new(),
            power_plan: true,
            dj: Default::default(),
        }
    }
}
impl Prefs {
    /// Effective stem separation algorithm accounting for backend choice and legacy `stems_vocal`.
    pub fn effective_stem_algorithm(&self) -> combine_engine::stems::StemAlgorithm {
        if self.stems_backend == crate::stems::StemsBackend::HtDemucsOnnx {
            combine_engine::stems::StemAlgorithm::HtDemucs4
        } else if self.stems_vocal && self.stems_algorithm == combine_engine::stems::StemAlgorithm::Music4Stems {
            combine_engine::stems::StemAlgorithm::Music4Ultra
        } else {
            self.stems_algorithm
        }
    }

    /// HV-114: the saved loops' storage limit in bytes.
    pub fn loop_limit_bytes(&self) -> u64 {
        (self.loop_limit_gb.clamp(0.25, 50.0) as f64 * 1024.0 * 1024.0 * 1024.0) as u64
    }
    /// Global Settings, Mixer Layout and recorder preferences as g_* lines of the settings file.
    pub fn global_kv(&self) -> Vec<(String, String)> {
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        vec![
            ("g_rec_split".to_string(), self.rec_split_mb.to_string()),
            ("g_rec_auto".to_string(), if self.rec_auto_start { "1" } else { "0" }.to_string()),
            ("g_rec_source".into(), if self.rec_external { "external" } else { "internal" }.into()),
            ("g_rec_input".into(), (self.rec_input as u32 + 1).to_string()),
            ("g_show_global".into(), b(self.show_global)),
            ("g_tooltips".into(), b(self.show_tooltips)),
            ("g_deck_focus".into(), if !self.deck_focus { "None" } else if self.deck_focus_hw { "Hardware" } else { "Software" }.into()),
            ("g_sample_dir".into(), self.sample_dir.as_ref().map(|d| d.to_string_lossy().to_string()).unwrap_or_default()),
            ("g_show_values".into(), b(self.show_values)),
            ("g_header_warnings".into(), b(self.header_warnings)),
            ("g_fullscreen".into(), b(self.fullscreen_on_startup)),
            ("g_hidden".into(), self.hidden_dialogs.join(",")),
            ("g_panels".into(), self.panels.clone()),
            ("g_mixer_eq".into(), b(self.mixer_eq_fader)),
            ("g_mixer_fkgcb".into(), b(self.mixer_fkgcb)),
            ("g_mixer_outer".into(), b(self.mixer_outer)),
            ("g_mixer_xf".into(), b(self.mixer_xfader)),
            ("g_aux_device".into(), self.aux_device.clone().unwrap_or_default()),
            ("g_layouts".into(), self.layouts.text()),
            ("g_update_check".into(), b(self.update_check)),
            ("g_update_install".into(), b(self.update_install)),
            ("g_power_plan".into(), b(self.power_plan)),
        ]
        .into_iter()
        .chain(self.dj.kv())
        .collect()
    }
    pub fn load_global_kv(&mut self, k: &str, v: &str) {
        let on = v != "0";
        match k {
            "g_rec_auto" => self.rec_auto_start = v == "1",
            "g_rec_split" => self.rec_split_mb = v.parse::<u32>().unwrap_or(recorder::MAX_SPLIT_MB).clamp(1, recorder::MAX_SPLIT_MB),
            "g_rec_source" => self.rec_external = v == "external",
            "g_rec_input" => self.rec_input = v.parse::<u8>().ok().filter(|&n| n >= 1).map(|n| n - 1).unwrap_or(0),
            "g_show_global" => self.show_global = on,
            "g_tooltips" => self.show_tooltips = on,
            "g_deck_focus" => {
                self.deck_focus = v != "None";
                self.deck_focus_hw = v == "Hardware";
            }
            "g_sample_dir" => self.sample_dir = (!v.is_empty()).then(|| PathBuf::from(v)),
            "g_show_values" => self.show_values = on,
            "g_header_warnings" => self.header_warnings = on,
            "g_fullscreen" => self.fullscreen_on_startup = on,
            "g_hidden" => self.hidden_dialogs = v.split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
            "g_panels" => self.panels = v.to_string(),
            "g_mixer_eq" => self.mixer_eq_fader = on,
            "g_mixer_fkgcb" => self.mixer_fkgcb = on,
            "g_mixer_outer" => self.mixer_outer = on,
            "g_mixer_xf" => self.mixer_xfader = on,
            "g_aux_device" => self.aux_device = (!v.is_empty()).then(|| v.to_string()),
            "g_update_check" => self.update_check = on,
            "g_update_install" => self.update_install = on,
            "g_power_plan" => self.power_plan = on,
            k if k.starts_with("g_dj_") => self.dj.load_kv(k, v),
            "g_layouts" => {
                if let Some(l) = crate::layouts::Layouts::parse(v, [GlobalPanel::Fx(0), GlobalPanel::Fx(1)]) {
                    self.layouts = l;
                }
            }
            _ => {}
        }
    }
}
impl Prefs {
    /// Deck preferences as deck_* lines of the settings file.
    pub fn deck_kv(&self) -> Vec<(String, String)> {
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        let mut o = vec![
            ("deck_stop_at_end".to_string(), b(self.stop_at_end)),
            ("deck_duplicate_same".into(), b(self.duplicate_same)),
            ("deck_load_next".into(), b(self.load_next_at_end)),
            ("deck_cue_to_load".into(), b(self.cue_to_load)),
            ("booth_on".into(), b(self.booth_on)),
            ("booth_tint".into(), self.booth_tint.to_string()),
            ("booth_scale".into(), self.booth_scale.to_string()),
            ("deck_cue_first_beat".into(), b(self.cue_first_beat)),
            ("deck_fade_markers".into(), b(self.fade_markers)),
            ("deck_reset_mixer".into(), b(self.reset_mixer_on_load)),
            ("deck_bend_progressive".into(), b(self.bend_progressive)),
            ("deck_keylock_scratch".into(), b(self.keylock_scratch)),
            ("deck_show_result_key".into(), b(self.show_result_key)),
            ("deck_autodetect".into(), self.autodetect_secs.to_string()),
            ("deck_bars_per_phrase".into(), self.bars_per_phrase.to_string()),
            ("deck_mouse_snap".into(), b(self.mouse_snap)),
            ("deck_touch_master".into(), b(self.touch_master)),
            ("deck_touch_phrase16".into(), b(self.touch_phrase16)),
            ("deck_cup_release".into(), b(self.cup_release)),
            ("deck_cue_stab_glide".into(), b(self.cue_stab_glide)),
            ("deck_count".into(), self.decks.to_string()),
            ("deck_tempo_fader".into(), self.tempo_fader.iter().map(|&v| if v { '1' } else { '0' }).collect()),
            ("deck_grid_mode".into(), self.grid_mode.to_string()),
            ("deck_minute_markers".into(), b(self.minute_markers)),
            ("deck_bar_markers".into(), b(self.bar_markers)),
            ("deck_grid_contrast".into(), self.grid_contrast.to_string()),
            ("deck_grid_downbeat".into(), b(self.grid_reset_downbeat)),
            ("deck_stripe_cues".into(), self.stripe_cue_vis.to_string()),
            ("deck_stripe_grid".into(), self.stripe_grid_vis.to_string()),
            ("deck_adv_tabs".into(), self.adv_tabs.iter().map(|p| p.name()).collect::<Vec<_>>().join(",")),
            ("deck_flavors".into(), (0..NDECKS).map(|i| if self.remix_flavor[i] { "remix" } else if self.live_flavor[i] { "live" } else if self.loop_flavor[i] { "loop" } else if self.stem_flavor[i] { "stem" } else { "track" }).collect::<Vec<_>>().join(",")),
            ("deck_loop_keylock".into(), self.loop_keylock.iter().map(|&k| if k { "1" } else { "0" }).collect::<Vec<_>>().join(",")),
            ("deck_warning".into(), self.warning_secs.to_string()),
            ("deck_playmarker".into(), self.playmarker.to_string()),
            ("deck_zoom".into(), format!("{:.2}", self.default_zoom)),
        ];
        for (i, l) in LAYOUTS.iter().enumerate() {
            o.push((format!("deck_size_{}", l.name()), format!("{},{}", self.deck_sizes[i][0].name(), self.deck_sizes[i][1].name())));
        }
        for r in 0..3 {
            o.push((format!("deck_header{r}"), self.header[r].iter().map(|f| f.name()).collect::<Vec<_>>().join(",")));
        }
        o
    }
    pub fn load_deck_kv(&mut self, k: &str, v: &str) {
        let on = v != "0";
        let num = |d: u32| v.parse().unwrap_or(d);
        match k {
            "deck_stop_at_end" => self.stop_at_end = on,
            "deck_duplicate_same" => self.duplicate_same = on,
            "deck_load_next" => self.load_next_at_end = on,
            "deck_cue_to_load" => self.cue_to_load = on,
            "booth_on" => self.booth_on = on,
            "booth_tint" => self.booth_tint = v.parse::<u8>().unwrap_or(0).min(2),
            "booth_scale" => self.booth_scale = v.parse::<u8>().unwrap_or(0).min(2),
            "deck_cue_first_beat" => self.cue_first_beat = on,
            "deck_fade_markers" => self.fade_markers = on,
            "deck_reset_mixer" => self.reset_mixer_on_load = on,
            "deck_bend_progressive" => self.bend_progressive = on,
            "deck_keylock_scratch" => self.keylock_scratch = on,
            "deck_show_result_key" => self.show_result_key = on,
            "deck_autodetect" => self.autodetect_secs = num(10).min(600),
            "deck_bars_per_phrase" => self.bars_per_phrase = num(4).min(64),
            "deck_mouse_snap" => self.mouse_snap = on,
            "deck_touch_master" => self.touch_master = on,
            "deck_touch_phrase16" => self.touch_phrase16 = on,
            "deck_cup_release" => self.cup_release = on,
            "deck_cue_stab_glide" => self.cue_stab_glide = on,
            "deck_count" => self.decks = match v { "1" => 1, "4" => 4, _ => 2 },
            "deck_tempo_fader" => {
                for (i, c) in v.chars().take(NDECKS).enumerate() {
                    self.tempo_fader[i] = c != '0';
                }
            }
            "deck_grid_mode" => self.grid_mode = (num(1) as u8).min(3),
            "deck_minute_markers" => self.minute_markers = on,
            "deck_bar_markers" => self.bar_markers = on,
            "deck_grid_contrast" => self.grid_contrast = num(60).min(100),
            "deck_grid_downbeat" => self.grid_reset_downbeat = on,
            "deck_stripe_cues" => self.stripe_cue_vis = (num(0) as u8).min(2),
            "deck_stripe_grid" => self.stripe_grid_vis = (num(0) as u8).min(2),
            "deck_adv_tabs" => {
                for (i, t) in v.split(',').take(NDECKS).enumerate() {
                    if let Some(p) = AdvPage::from_name(t) {
                        self.adv_tabs[i] = p;
                    }
                }
            }
            "deck_flavors" => {
                for (i, t) in v.split(',').take(NDECKS).enumerate() {
                    // HV-122: every deck starts as a Track Deck, STEM off: a saved Stem Deck is not restored
                    self.stem_flavor[i] = false;
                    self.remix_flavor[i] = t == "remix";
                    self.live_flavor[i] = t == "live";
                    self.loop_flavor[i] = loop_flavor_restored(t, crate::build_info::loop_deck_offered());
                }
            }
            "deck_loop_keylock" => {
                for (i, t) in v.split(',').take(NDECKS).enumerate() {
                    self.loop_keylock[i] = t != "0";
                }
            }
            "deck_warning" => self.warning_secs = num(30).min(120),
            "deck_playmarker" => self.playmarker = num(50).min(100),
            "deck_zoom" => self.default_zoom = v.parse::<f32>().unwrap_or(crate::ui_deck::DEFAULT_ZOOM).clamp(-1.0, 1.0),
            k if k.starts_with("deck_size_") => {
                if let Some(i) = LAYOUTS.iter().position(|l| l.name() == &k[10..]) {
                    for (pair, n) in v.split(',').take(2).enumerate() {
                        if let Some(sz) = DeckSize::from_name(n) {
                            self.deck_sizes[i][pair] = sz;
                        }
                    }
                }
            }
            k if k.starts_with("deck_header") => {
                if let Some(r) = k[11..].parse::<usize>().ok().filter(|&r| r < 3 && !crate::ui_deck::is_old_default_header_row(r, v)) {
                    for (c, n) in v.split(',').take(3).enumerate() {
                        if let Some(f) = HeaderField::from_name(n) {
                            self.header[r][c] = f;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    /// Deck size of a deck pair (0 = A & B, 1 = C & D) in a screen layout.
    pub fn deck_size(&self, l: Layout, pair: usize) -> DeckSize {
        let i = LAYOUTS.iter().position(|&x| x == l).unwrap_or(0);
        self.deck_sizes[i][pair.min(1)]
    }
    pub fn set_deck_size(&mut self, l: Layout, pair: usize, sz: DeckSize) {
        let i = LAYOUTS.iter().position(|&x| x == l).unwrap_or(0);
        self.deck_sizes[i][pair.min(1)] = sz;
    }
}

impl Settings {
    pub fn file() -> Option<PathBuf> {
        Some(crate::library::data_dir().join("settings.txt"))
    }
    pub fn load() -> Self {
        // a damaged settings file falls back to its finished temp file or `.bak` copy (HV-052)
        let s = match Settings::file().and_then(|f| crate::safe_write::read_recovering(&f, |t| !t.trim().is_empty())) {
            Some(text) => Settings::from_text(&text),
            None => Settings::default(),
        };
        // HV-194: the chosen stems folder is used from the start (the saved file is only read here, so tests that parse text leave it alone)
        crate::stems::set_store_override(s.prefs.stems_dir.clone());
        s
    }
    pub fn from_text(text: &str) -> Self {
        let mut s = Settings::default();
        // a file saved before defaults version 2 holds the person's settings; whatever it does
        // not state keeps the old default (lines it does hold are read below and win)
        let saved_v = text.lines().find_map(|l| l.strip_prefix("defaults_v=")).map(|v| v.trim().parse::<u32>().unwrap_or(0));
        if !text.trim().is_empty() && saved_v.is_none() {
            s.use_legacy_defaults();
        }
        if !text.trim().is_empty() && saved_v.unwrap_or(0) < 3 {
            s.use_v2_defaults();
        }
        let migrate_stem_alt = !text.trim().is_empty() && saved_v.unwrap_or(0) < 4;
        // settings from before the layout definitions: "Show Deck C & D" (deck_show_cd) and one
        // pair of global panels for all layouts; they are migrated once all lines are read
        let (mut old_cd, mut has_count, mut layouts_text) = (None, false, None);
        let mut by_user = None;
        let mut has_algo = false;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k {
                "four_decks" => {
                    s.four_decks = v == "1";
                    if s.four_decks {
                        s.layout = Layout::Extended;
                    }
                }
                "global_left" => {
                    if let Some(g) = GlobalPanel::from_name(v) {
                        s.global[0] = g;
                    }
                }
                "global_right" => {
                    if let Some(g) = GlobalPanel::from_name(v) {
                        s.global[1] = g;
                    }
                }
                "layout" => {
                    if let Some(l) = Layout::from_name(v) {
                        s.layout = l;
                    }
                }
                "eq" => s.eq_type = EqType::from_key(v),
                "routing" => {
                    s.routing = match v {
                        "34" => Routing::Outputs34,
                        "split" => Routing::Split,
                        "device" => Routing::Device,
                        _ => Routing::Off,
                    }
                }
                "main_device" if !v.is_empty() => s.main_device = Some(v.to_string()),
                "phones_device" if !v.is_empty() => s.phones_device = Some(v.to_string()),
                "bpm_range" => s.bpm_preset = track::bpm_preset_from(v),
                "auto_fade" => s.auto_fade_secs = v.parse().unwrap_or(AUTO_FADE_SECS),
                "bend_sens" => s.bend_sens = v.parse().unwrap_or(BEND_SENS),
                "beat_sync" => s.beat_sync = v != "0",
                "key_open" => s.key_open = v != "0",
                "phase_sync_exit" => s.phase_sync_exit = v != "0",
                "sync_to_clock" => s.sync_to_clock = v != "0",
                "loop_kl_limit" => s.loop_kl_limit = v.trim().parse::<u8>().unwrap_or(4).min(16),
                "snap" => s.snap = v != "0",
                "quant" => s.quant = v != "0",
                "deck_show_cd" => old_cd = Some(v != "0"),
                "g_layouts" => layouts_text = Some(v.to_string()),
                k if k.starts_with("deck_") => {
                    has_count |= k == "deck_count";
                    s.prefs.load_deck_kv(k, v)
                }
                k if k.starts_with("g_") => s.prefs.load_global_kv(k, v),
                k if k.starts_with("mx_") => s.mx.push((k.to_string(), v.to_string())),
                "show_cover" => s.prefs.show_cover = v != "0",
                "show_phase" => s.prefs.show_phase = v != "0",
                "min_playtime" => s.prefs.min_playtime = v.parse().unwrap_or(PLAYED_SECS),
                "only_stopped" => s.prefs.loading_only_stopped = v != "0",
                "stems_load" => s.prefs.stems_load = v != "0",
                "load_stem_alt" => s.prefs.stem_on_alt = v != "0",
                "stems_vocal" => s.prefs.stems_vocal = v != "0",
                "stems_backend" => {
                    if let Some(b) = crate::stems::StemsBackend::from_key(v) {
                        s.prefs.stems_backend = b;
                    }
                }
                "stems_algorithm" => {
                    if let Some(a) = crate::stems::parse_algorithm(v) {
                        s.prefs.stems_algorithm = a;
                        has_algo = true;
                    }
                }
                "stems_debleed" => {
                    if let Some(db) = crate::stems::parse_debleed(v) {
                        s.prefs.stems_debleed = db;
                    }
                }
                "stems_library" => s.prefs.stems_library = v != "0",
                "stems_library_compact" => s.prefs.stems_library_compact = v != "0",
                "stems_eco" => s.prefs.stems_eco = v != "0",
                // HV-145: the old checkbox (rough pass first, then HT-Demucs ahead of the playhead) is folded into
                // "Speed while playing": both of its states are Live (the default); the rough pass is Instant's
                "stems_live" => {
                    // said once: the file is saved with the new keys at its next save
                    if v != "0" && !text.lines().any(|l| l.starts_with("stems_speed=")) {
                        crate::health::event("settings_migrated", "stems_live=1 -> stems_speed=live: the rough first pass is Instant's now");
                    }
                }
                "stems_speed" => {
                    if let Some(sp) = StemSpeed::from_key(v.trim()) {
                        s.prefs.stems_speed = sp;
                    }
                }
                "stems_format" => s.prefs.stems_compact = v.trim() == "compact",
                "stems_dir" if !v.trim().is_empty() => {
                    s.prefs.stems_dir = Some(PathBuf::from(v.trim()));
                }
                // HV-103 ruling: Signalsmith is the key lock engine; a saved Rubber Band choice (the bench build had a Preferences radio) is read as Signalsmith. Rubber Band only with HARVESTA_KEYLOCK_ENGINE=rubberband (stretch.rs).
                "keylock_engine" => {}
                // HV-145: the old "Keep stems compact" checkbox is the Saved format (a newer `stems_format` line wins)
                "stems_compact" => {
                    if !text.lines().any(|l| l.starts_with("stems_format=")) {
                        s.prefs.stems_compact = v != "0";
                    }
                }
                "cruise_loops" => s.prefs.cruise_loops = v != "0",
                "loop_dir" if !v.is_empty() => s.prefs.loop_dir = Some(PathBuf::from(v)),
                "loop_limit_gb" => s.prefs.loop_limit_gb = v.parse::<f32>().ok().filter(|g| g.is_finite()).map_or(2.0, |g| g.clamp(0.25, 50.0)),
                "reset_on_load" => s.prefs.reset_deck_on_load = v != "0",
                // HV-050: the two folders earlier builds made inside Music give way to the default
                "rec_dir" if !v.is_empty() => {
                    let d = PathBuf::from(v);
                    s.prefs.rec_dir = (d != library::recordings_folder() && d != library::legacy_recordings_folder() && d != library::renamed_recordings_folder()).then_some(d);
                }
                "rec_prefix" => s.prefs.rec_prefix = v.to_string(),
                "xf" => {
                    for (d, c) in v.chars().take(NDECKS).enumerate() {
                        s.xf_sides[d] = match c {
                            'L' => XfSide::Left,
                            'R' => XfSide::Right,
                            _ => XfSide::Thru,
                        };
                    }
                }
                k if k.starts_with("fx_") || k.starts_with("mfx_") => s.fx.push((k.to_string(), v.to_string())),
                "out_dev" => s.devices.load_line(v),
                "audio_by_user" => by_user = Some(v != "0"),
                _ => {}
            }
        }
        if let Some(l) = layouts_text.and_then(|t| crate::layouts::Layouts::parse(&t, s.global)) {
            s.prefs.layouts = l;
        } else if !has_count {
            s.prefs.layouts = crate::layouts::Layouts::default().with_old_global(s.global);
            if !text.trim().is_empty() && saved_v.unwrap_or(0) < 3 {
                // a file from before defaults version 3: its layout starts as version 2's did
                let a = s.prefs.layouts.active;
                if let Some(l) = s.prefs.layouts.list.get_mut(a) {
                    l.decks = l.base.default_decks();
                    l.mixer = l.base.default_mixer();
                }
            }
        }
        if !has_count {
            s.migrate_layouts(old_cd);
        }
        // HV-122, once: a file saved before defaults version 4 holds the old default (a plain load makes a
        // Stem Deck), which was never the person's own choice; it becomes the new one. After the next
        // save (defaults_v=4) the person's own choice is kept.
        if migrate_stem_alt {
            s.prefs.stem_on_alt = true;
        }
        // HV-155, once: a file saved before defaults version 5 holds `mx_lr_dubsrc=ext`, the old default, never the person's own
        // choice; it becomes the deck mix. After the next save (defaults_v=5) a choice of the mixer input is kept.
        let mut dub_migrated = false;
        if !text.trim().is_empty() && saved_v.unwrap_or(0) < 5 {
            for (k, v) in s.mx.iter_mut() {
                if k == "mx_lr_dubsrc" && v == "ext" {
                    *v = "main".to_string();
                    dub_migrated = true;
                }
            }
        }
        // HV-179, once: a file saved before defaults version 6 holds `mx_multicore=1`, the old default, which could not be told from the person's own
        // choice; Multi-Core Processing becomes off (the safest for live use: a stem job finishing could make a short glitch with it on). After the next
        // save (defaults_v=6) a choice of on is kept across restarts.
        if !text.trim().is_empty() && saved_v.unwrap_or(0) < 6 {
            let mut moved = false;
            for (k, v) in s.mx.iter_mut() {
                if k == "mx_multicore" && v == "1" {
                    *v = "0".to_string();
                    moved = true;
                }
            }
            if moved {
                crate::health::event("multicore_migrated", "Multi-Core Processing switched off once for live safety (1.0.2); you can switch it back in Preferences");
            }
        }
        // an older file (defaults_v below the current one) was read: say so once, with what it became
        if !text.trim().is_empty() && saved_v.unwrap_or(0) < DEFAULTS_V {
            crate::health::event("settings_migrated", &format!("from_v={} to_v={DEFAULTS_V} load_stem_alt={} (Load as Stem is on {}) overdub_source={}", saved_v.map_or("none".to_string(), |v| v.to_string()), s.prefs.stem_on_alt as u8, if s.prefs.stem_on_alt { "Shift" } else { "the plain gesture" }, if dub_migrated { "deck mix (was the mixer input, the old default)" } else { "kept" }));
        }
        // Legacy mapping: old configs with `stems_vocal=1` and no explicit `stems_algorithm` use Music4Ultra.
        if s.prefs.stems_vocal && !has_algo {
            s.prefs.stems_algorithm = combine_engine::stems::StemAlgorithm::Music4Ultra;
        }
        s.audio_by_user = by_user.unwrap_or(s.main_device.is_some());
        s
    }
    /// The defaults of before `DEFAULTS_V` 2, for the settings a saved file leaves out.
    fn use_legacy_defaults(&mut self) {
        let p = &mut self.prefs;
        p.cue_to_load = false;
        p.fade_markers = false;
        p.mouse_snap = false;
        p.minute_markers = true;
        p.rec_split_mb = recorder::MAX_SPLIT_MB;
        self.auto_fade_secs = crate::engine::LEGACY_AUTO_FADE_SECS;
        // engine settings travel as mx lines, read in order: a line in the file overrides these
        self.mx.push(("mx_on_air".into(), "1".into()));
        self.mx.push(("mx_lr_decay".into(), format!("{:.0}", crate::looprec::LEGACY_DECAY)));
    }
    /// The defaults of `DEFAULTS_V` 2, for the settings a file saved before version 3 leaves out:
    /// a person's Harvesta keeps behaving as it did (HV-078: "your saved settings don't change").
    fn use_v2_defaults(&mut self) {
        let p = &mut self.prefs;
        p.loading_only_stopped = true;
        p.reset_deck_on_load = false;
        p.decks = 2;
        [p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader] = [true; 3];
        let a = p.layouts.active;
        if let Some(l) = p.layouts.list.get_mut(a) {
            *l = crate::layouts::PersonalLayout::standard(l.base);
        }
        // engine settings travel as mx lines, read in order: a line in the file overrides this
        self.mx.push(("mx_limiter_type".into(), crate::mixer::LimiterType::Transparent.index().to_string()));
        // the BPM Range before rc.40's Automatic (every saved file states its own)
        self.bpm_preset = 0;
    }
    /// Settings saved before each layout had its own deck count and global panels: the layouts
    /// were migrated by `Layouts::parse`; the screen layout shown now takes its definition, so
    /// what is on screen after the update is what the layout now defines (Extended with Show
    /// Deck C & D off keeps 2 decks).
    fn migrate_layouts(&mut self, old_cd: Option<bool>) {
        let l = &mut self.prefs.layouts;
        if l.current().map(|c| c.base) != Some(self.layout) {
            if let Some(i) = l.list.iter().position(|x| x.base == self.layout) {
                l.active = i;
            }
        }
        let a = l.active;
        if let Some(c) = l.list.get_mut(a) {
            if c.base == Layout::Extended && old_cd == Some(false) {
                c.decks = 2;
            }
            let c = c.clone();
            c.apply(&mut self.prefs, &mut self.global);
        }
        self.four_decks = self.layout.clamp_decks(self.prefs.decks) == 4;
    }
    /// The settings of a standard screen layout with its default definition (screenshots).
    pub fn for_layout(layout: Layout) -> Settings {
        let mut s = Settings { layout, ..Settings::default() };
        // screenshots and the visual tests keep the version 2 starting values their references
        // were drawn with (all Mixer Layout rows, 2 decks unless the layout says otherwise)
        s.use_v2_defaults();
        s.migrate_layouts(None);
        s
    }
    pub fn save(&self) {
        if !saving_allowed() {
            return;
        }
        let Some(f) = Settings::file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::safe_write::write_atomic(&f, self.to_text().as_bytes(), true);
    }
    /// The settings file's text.
    pub fn to_text(&self) -> String {
        let routing = match self.routing {
            Routing::Off => "off",
            Routing::Outputs34 => "34",
            Routing::Split => "split",
            Routing::Device => "device",
        };
        let xf: String = self
            .xf_sides
            .iter()
            .map(|s| match s {
                XfSide::Left => 'L',
                XfSide::Right => 'R',
                XfSide::Thru => 'T',
            })
            .collect();
        let text = format!(
            "defaults_v={}\nfour_decks={}\neq={}\nrouting={}\nmain_device={}\nphones_device={}\nxf={}\nbpm_range={}\n",
            DEFAULTS_V,
            if self.four_decks { 1 } else { 0 },
            self.eq_type.key(),
            routing,
            self.main_device.clone().unwrap_or_default(),
            self.phones_device.clone().unwrap_or_default(),
            xf,
            self.bpm_preset,
        );
        let b = |v: bool| if v { 1 } else { 0 };
        let p = &self.prefs;
        let text = text
            + &format!(
                "layout={}\nglobal_left={}\nglobal_right={}\nauto_fade={}\nbend_sens={}\nbeat_sync={}\nkey_open={}\nshow_cover={}\nshow_phase={}\nmin_playtime={}\nonly_stopped={}\ncruise_loops={}\nreset_on_load={}\nrec_dir={}\nrec_prefix={}\n",
                self.layout.name(),
                self.global[0].name(),
                self.global[1].name(),
                self.auto_fade_secs,
                self.bend_sens,
                b(self.beat_sync),
                b(self.key_open),
                b(p.show_cover),
                b(p.show_phase),
                p.min_playtime,
                b(p.loading_only_stopped),
                b(p.cruise_loops),
                b(p.reset_deck_on_load),
                p.rec_dir.as_ref().map(|d| d.to_string_lossy().to_string()).unwrap_or_default(),
                p.rec_prefix.replace('\n', " "),
            );
        let mut text = text + &format!("phase_sync_exit={}\nsync_to_clock={}\nsnap={}\nquant={}\nstems_load={}\nstems_vocal={}\nstems_library={}\nload_stem_alt={}\n", b(self.phase_sync_exit), b(self.sync_to_clock), b(self.snap), b(self.quant), b(p.stems_load), b(p.stems_vocal), b(p.stems_library), b(p.stem_on_alt));
        text += &format!("loop_kl_limit={}\n", self.loop_kl_limit);
        text += &format!("stems_speed={}\nstems_format={}\nstems_library_compact={}\nstems_eco={}\n", p.stems_speed.key(), if p.stems_compact { "compact" } else { "flac" }, b(p.stems_library_compact), b(p.stems_eco));
        text += &format!(
            "stems_backend={}\nstems_algorithm={}\nstems_debleed={}\n",
            p.stems_backend.key(),
            crate::stems::algorithm_key(p.stems_algorithm),
            crate::stems::debleed_key(p.stems_debleed),
        );
        if let Some(d) = &p.stems_dir {
            text += &format!("stems_dir={}\n", d.to_string_lossy().replace('\n', " "));
        }
        text += &format!("loop_limit_gb={}\n", p.loop_limit_gb);
        if let Some(d) = &p.loop_dir {
            text += &format!("loop_dir={}\n", d.to_string_lossy().replace('\n', " "));
        }
        for (k, v) in p.deck_kv().into_iter().chain(p.global_kv()).chain(self.mx.iter().cloned()) {
            text += &format!("{k}={}\n", v.replace('\n', " "));
        }
        for (k, v) in &self.fx {
            text += &format!("{k}={}\n", v.replace('\n', " "));
        }
        for l in self.devices.lines() {
            text += &format!("out_dev={l}\n");
        }
        text += &format!("audio_by_user={}\n", b(self.audio_by_user));
        text
    }
}

/// HV-065: set by the visual tests before they build an `App`: no sound card is opened.
pub static HEADLESS: AtomicBool = AtomicBool::new(false);

/// rc.40: a test run (screenshot or soak, with or without the test commands) saves none of the
/// user's files: settings, browser and controller preferences, the collection. Set by `main`.
pub static NO_SAVE: AtomicBool = AtomicBool::new(false);

/// The user's files may be written (not in a test run).
pub fn saving_allowed() -> bool {
    !NO_SAVE.load(Ordering::SeqCst)
}

/// The screenshot options that shape the screen (`--layout`, `--decks`, `--deck-size`,
/// `--no-mixer`, `--external`), shared by the `--screenshot` runs (main.rs) and the visual tests.
#[derive(Clone, Debug, Default)]
pub struct ShotOpts {
    pub layout: Option<String>,
    pub decks: Option<u8>,
    pub deck_size: Option<String>,
    pub external: bool,
    pub no_mixer: bool,
    pub wave_mode: Option<crate::widgets::WaveMode>,
}

impl ShotOpts {
    pub fn apply(&self, a: &mut App) {
        if let Some(m) = self.wave_mode {
            crate::widgets::set_wave_mode_unsaved(m);
        }
        if let Some(l) = self.layout.as_deref().and_then(Layout::from_name) {
            a.set_screen_layout(l);
        }
        if let Some(ds) = &self.deck_size {
            let mut names = ds.split('/');
            let ab = names.next().and_then(DeckSize::from_name);
            let cd = names.next().and_then(DeckSize::from_name).or(ab);
            for (pair, sz) in [ab, cd].into_iter().enumerate() {
                if let Some(sz) = sz {
                    let l = a.layout;
                    a.prefs.set_deck_size(l, pair, sz);
                }
            }
        }
        if self.no_mixer {
            a.prefs.mixer_eq_fader = false;
            a.prefs.mixer_fkgcb = false;
        }
        if let Some(n) = self.decks {
            // the deck count, e.g. for screenshots
            a.prefs.decks = n;
            a.sync_decks();
        }
        if self.external {
            // Mixing Mode External at start (screenshots of the External screens)
            if let Ok(mut e) = a.engine.lock() {
                e.mixing = MixingMode::External;
            }
        }
        if self.layout.is_some() {
            // --layout skips the first-start set-up screen
            a.show_settings = false;
            a.prefs_full = false;
        }
    }
}

/// HV-086: counts frames; every 10 s logs "ui_fps" with the average rate and the slowest frame.
fn ui_frames_tick() {
    use std::sync::Mutex;
    use std::time::Instant;
    static S: Mutex<Option<(Instant, Instant, u32, f64)>> = Mutex::new(None);
    let now = Instant::now();
    let mut g = S.lock().unwrap();
    let (start, last, n, worst) = g.get_or_insert((now, now, 0, 0.0));
    let dt = now.duration_since(*last).as_secs_f64() * 1000.0;
    if *n > 0 {
        *worst = worst.max(dt);
    }
    *last = now;
    *n += 1;
    let span = now.duration_since(*start).as_secs_f64();
    if span >= 10.0 {
        crate::health::event("ui_fps", &format!("{:.1} fps over {:.0} s, slowest frame {:.1} ms", (*n - 1) as f64 / span, span, worst));
        *g = Some((now, now, 1, 0.0));
    }
}

impl App {
    /// HV-080: Windows ending the session closes the app the normal way (session_end.rs), and a
    /// close (however asked for) finishes the recording, saves and closes the sound card. Runs
    /// in every frame, and (rc.37) in `logic` while the window is minimized or hidden, when
    /// eframe draws no frame: the Yoga, 12 Nov 2026, a Windows Update restart with Harvesta
    /// minimized held the restart with no frame to close in, and Windows ended it unsaved.
    fn closing_step(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        if self.shot_path.is_none() {
            crate::session_end::install(ctx);
            if crate::session_end::ending() && !self.session_closing {
                self.session_closing = true;
                note_close("Windows is ending the session (shutdown, restart or sign-out)");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.closed_once {
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("decks_preferences"), egui::ViewportCommand::Close);
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("harvesta_preferences"), egui::ViewportCommand::Close);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closed_once {
            self.closed_once = true;
            self.show_settings = false;
            self.prefs_full = false;
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("harvesta_preferences"), egui::ViewportCommand::Close);
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("decks_preferences"), egui::ViewportCommand::Close);
            // a close request no Harvesta code asked for: the window's close button, Alt+F4, the taskbar or
            // another program (a WM_CLOSE); the log says so, with what was going on
            let playing = self.last_playing;
            // who may have asked: how long ago a person last touched the keyboard or mouse, and which
            // program is in front (a close with no input for 40 minutes was not a person)
            let input = crate::sys::seconds_since_input().map(|s| format!("{s:.0} s since the last keyboard or mouse input")).unwrap_or_else(|| "last input unknown".into());
            let front = crate::sys::foreground_program().unwrap_or_else(|| "none or unknown".into());
            note_close(&format!("a close request DECKS did not ask for (the window's close button, Alt+F4, the taskbar or another program); a deck was {}; {input}; the program in front: {front}", if playing { "playing" } else { "not playing" }));
            // a recording is finished first: its WAV file gets its header (HV-080, rc.33)
            if self.shot_path.is_none() {
                self.stop_recording_and_wait(eng, std::time::Duration::from_secs(3));
            }
            // the collection is saved (with a backup) and History stored when the app closes
            self.on_close();
            if self.shot_path.is_none() && self.soak.is_none() {
                self.save_settings(eng);
            }
            // and the sound card is stopped and closed now, not left to the process's end
            // (the Xone:DB2 stays silent at the next start otherwise, HV-023)
            if self.shot_path.is_none() {
                self.audio_sys.shutdown();
                // HV-088: DJ power mode's changes go back before the power plan does
                self.dj.stop();
                self.power.shutdown();
                // HV-081: a separation running is stopped (politely; the job object ends it
                // with the app otherwise)
                self.stem_jobs.shutdown();
                // rc.40 (item 23): a close Windows asked for has saved and put everything back;
                // the process may be ended before main returns, so the marker goes now
                if self.session_closing {
                    crate::crash::clean_exit();
                    crate::health::event("session_end", "saved and closed for Windows");
                }
            }
            crate::crash::clean_exit();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }
}

/// HV-144(b): a streamed song's analysis (from the background job, or the Analyze dialog with `sr` 0 and the grid in seconds)
/// lands on the decks that hold the song: the header stops saying "Analysing...", the key and the waveform the analysis saved
/// go onto the track, and the grid and BPM too unless the user edited the grid or the entry has a BPM Lock.
pub(crate) fn land_on_streamed_decks(eng: &mut Engine, entry: usize, path: &std::path::Path, d: &crate::track::Detected, sr: u32, locked: bool, gain_db: Option<f32>, autogain: bool) -> usize {
    let mut ready = 0;
    for (i, dk) in eng.decks.iter_mut().enumerate() {
        if dk.lib_idx != Some(entry) || !dk.track.as_ref().is_some_and(|t| t.stream.is_some()) {
            continue;
        }
        dk.analysing = false;
        dk.analysed_key = d.key;
        // the song's auto gain (a streamed song could not be measured at load): the deck knows it, and with Autogain on the knob
        // waits as a note (`gain_ready`) for the click that glides it in
        if let (Some(g), false) = (gain_db, locked) {
            dk.auto_gain_db = Some(g);
            crate::health::event("auto_gain", &format!("deck {}: found {g:+.2} dB after the streamed load (autogain {}, {}): applied at the next load of the song", deck_name(i), if autogain { "on" } else { "off" }, if autogain { "note on the deck" } else { "kept" }));
            // Traktor's rule: a gain found after the load is applied at the NEXT LOAD of the song (the entry holds it); the deck in hand keeps
            // its knob, whatever it is doing. The note on the deck applies it now (with the glide) when the user wants it.
            if autogain {
                dk.gain_ready = Some(g);
                ready += 1;
            }
        }
        if let Some(nt) = dk.track.as_ref().and_then(|t| crate::track::upgraded_streamed(t, path)) {
            dk.track = Some(Arc::new(nt));
        }
        if !locked && dk.edits == 0 && !dk.grid_locked {
            if let Some(t) = dk.track.as_ref() {
                let off = if sr == 0 { d.grid_offset * t.sr as f64 } else { d.grid_offset };
                dk.grid = crate::grid::Grid::single(off, d.bpm, t.sr as f64, t.frames as f64);
            }
            // a deck still at its load position (not played, no cue of its own) is placed now, as a load would have done
            if !dk.playing && dk.pos <= 0.0 && dk.cue <= 0.0 && dk.cues.is_empty() {
                dk.place_on_grid();
            }
        }
    }
    ready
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
            egui::Panel::top("menubar")
                .exact_size(crate::ui_dialogs::MENU_BAR_H)
                .frame(egui::Frame::new().fill(egui::Color32::WHITE))
                .show_separator_line(false)
                .show(ui, |ui| {
                    self.menu_bar(ui, &mut eng);
                    // the two light lines under a Windows menu bar (#f2f2f2, #f0f0f0)
                    let r = ui.max_rect();
                    ui.painter().hline(r.x_range(), r.bottom() - 1.5, egui::Stroke::new(1.0, grey(0xf2)));
                    ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, grey(0xf0)));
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
        let stacked = if vinyl { 0 } else { self.stacked_decks().len() };
        if stacked > 0 {
            egui::Panel::top("parallel")
                // two rows: Traktor's 1 + 91 + 1 + 91 px (picture 31), then the decks' 2 px line
                .exact_size(if stacked > 2 { 290.0 } else if stacked == 2 { 184.0 } else { 80.0 })
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(grey(10)))
                .show(ui, |ui| self.parallel_waves(ui, &mut eng));
        }
        crate::frameprof::mark("global section");
        if !vinyl {
        egui::Panel::top("decks")
            .exact_size(self.decks_panel_h())
            // the decks draw their own 2 px black lines (ui_main.rs)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(grey(10)))
            .show(ui, |ui| self.decks_area(ui, &mut eng));
        }
        crate::frameprof::mark("decks");
        let sh = MixerShown::new(layout, eng.mixing, &eng.ext, &self.prefs);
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

        crate::frameprof::mark("after the frame (dialogs)");
        self.screenshot_step(&ctx);
    }
}

/// HV-251: a --screenshot run asks for the next frame itself on every step, so it does not wait for input or an animation (egui only
/// calls update() again when a repaint is asked for; an idle window never reached 120 frames and the run hung). No-op in a normal run.
fn shot_keep_drawing(ctx: &egui::Context, screenshot_run: bool) {
    if screenshot_run {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod shot_repaint_tests {
    use super::*;

    /// With no input at all, frames driven like screenshot_step's reach 120 only if each step asks for the next one; a normal run asks for none.
    #[test]
    fn a_screenshot_run_gets_its_frames_without_any_input_and_a_normal_run_asks_for_none() {
        let frames_for = |screenshot_run: bool| {
            let ctx = egui::Context::default();
            let mut frames = 0u32;
            for _ in 0..400 {
                // like eframe: the next frame only when a repaint was asked for (the first always runs)
                if frames > 0 && !ctx.has_requested_repaint() {
                    break;
                }
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    frames += 1;
                    shot_keep_drawing(ui.ctx(), screenshot_run);
                });
            }
            frames
        };
        assert!(frames_for(true) >= 120, "the screenshot run stalled after {} frames", frames_for(true));
        assert!(frames_for(false) < 10, "a normal run must not ask for extra frames");
    }
}

impl App {
    /// --screenshot: draw ~120 frames, save the picture, then quit.
    fn screenshot_step(&mut self, ctx: &egui::Context) {
        shot_keep_drawing(ctx, self.shot_path.is_some());
        if let Some(path) = self.shot_path.clone() {
            // rc.40: the test commands' loads are on their decks first, and (rc.42) a Stem Deck's
            // stems, which come about 3 s after its track (at most 1,800 frames)
            let stems_coming = self.stem_loading.iter().any(|s| s.is_some());
            if (self.test.as_ref().is_some_and(|t| !t.settled()) || stems_coming) && self.shot_wait < 1800 {
                self.shot_wait += 1;
                return;
            }
            self.frames += 1;
            if self.frames >= 120 && !self.shot_requested {
                self.shot_requested = true;
                let done = self.shot_done.clone();
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.size;
                    let mut bytes = Vec::with_capacity(w * h * 4);
                    for c in &img.pixels {
                        bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                    }
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        Some(im) => {
                            if let Err(e) = im.save(&path) {
                                eprintln!("could not save screenshot: {e}");
                            }
                        }
                        None => eprintln!("screenshot had an unexpected size"),
                    }
                    done.store(true, Ordering::SeqCst);
                });
            }
            if self.shot_done.load(Ordering::SeqCst) || self.frames > 900 {
                note_close("a screenshot run is done");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

#[cfg(test)]
mod mixer_shown_tests {
    use super::*;

    fn shown(layout: Layout, mixing: MixingMode, ext: ExtOptions) -> MixerShown {
        // all three Mixer Layout rows ticked (a fresh install ticks only the middle one: HV-078)
        let mut p = Prefs::default();
        [p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader] = [true; 3];
        MixerShown::new(layout, mixing, &ext, &p)
    }
    fn ext_on() -> ExtOptions {
        ExtOptions { eq_gain: true, mixer_fx: true, ..ExtOptions::default() }
    }

    /// 3 Dec ruling: no outer-column setting in the default mixer (Traktor has three ticks only); the outer column is always there.
    #[test]
    fn the_outer_column_is_always_drawn() {
        let mut p = Prefs::default();
        for (eq, outer) in [(true, true), (true, false), (false, false)] {
            p.mixer_eq_fader = eq;
            p.mixer_outer = outer;
            assert!(MixerShown::new(Layout::Mixer, MixingMode::Internal, &ExtOptions::default(), &p).outer_col());
        }
    }

    #[test]
    fn the_mixer_layout_ticks_decide_in_every_layout_with_a_mixer() {
        // HV-016 M1: Mixer, Parallel and Extended draw what Preferences > Mixer > Mixer Layout
        // ticks (Extended starts with EQ + Fader and Crossfader off: layouts.rs)
        let int = MixingMode::Internal;
        for l in [Layout::Mixer, Layout::Parallel, Layout::Extended] {
            let s = shown(l, int, ExtOptions::default());
            assert!(s.gain_knob && s.eq && s.fader && s.filter && s.key && s.cue, "{l:?}");
            assert!(s.xf_assign && s.xfader_row && s.inner_column(), "{l:?}");
            assert!(s.gain_on && s.eq_on && s.fader_on && s.filter_on && s.cue_on && s.pan_on && s.xfader_on, "{l:?}");
        }
        let mut p = Prefs::default();
        [p.mixer_eq_fader, p.mixer_fkgcb, p.mixer_xfader] = Layout::Extended.default_mixer();
        let s = MixerShown::new(Layout::Extended, int, &ExtOptions::default(), &p);
        assert!(!s.eq && !s.fader && !s.inner_column() && !s.xfader_row, "Extended's own ticks: the compact mixer");
        assert!(s.gain_knob && s.filter && s.key && s.cue);
        // no mixer in these layouts: no crossfader row either
        for l in [Layout::Browser, Layout::Essential, Layout::Preparation] {
            assert!(!shown(l, int, ExtOptions::default()).xfader_row, "{l:?}");
        }
    }

    #[test]
    fn external_mixing_greys_what_does_nothing() {
        // HV-016 M2: drawn as in Internal mode (the screen keeps its shape), but deactivated
        let ext = MixingMode::External;
        for l in [Layout::Mixer, Layout::Parallel, Layout::Extended] {
            let s = shown(l, ext, ExtOptions::default());
            assert!(s.fader && s.cue && s.xf_assign && s.xfader_row && s.eq && s.filter && s.key, "{l:?}: still drawn");
            assert!(!s.fader_on && !s.cue_on && !s.xfader_on && !s.pan_on, "{l:?}: faders, cue, balance and crossfader are bypassed");
            assert!(!s.eq_on && !s.filter_on, "{l:?}: EQ and Mixer FX need their External options");
            assert!(s.gain_knob && !s.gain_on, "{l:?}: the GAIN knob, dark (Traktor Pro 4)");
        }
        // Enable EQ + GAIN and Enable Mixer FX make those work; the faders still do not
        let s = shown(Layout::Mixer, ext, ext_on());
        assert!(s.eq_on && s.gain_knob && s.gain_on && s.filter_on);
        assert!(!s.fader_on && !s.cue_on && !s.xfader_on);
        // no autogain: the GAIN knob, greyed
        let s = shown(Layout::Mixer, ext, ExtOptions { autogain: false, ..ExtOptions::default() });
        assert!(s.gain_knob && !s.gain_on);
    }

    #[test]
    fn pan_only_with_the_advanced_panel_open() {
        let s = shown(Layout::Mixer, MixingMode::Internal, ExtOptions::default());
        assert!(s.pan(true) && !s.pan(false));
        let mut p = Prefs::default();
        p.mixer_fkgcb = false;
        let s = MixerShown::new(Layout::Mixer, MixingMode::Internal, &ExtOptions::default(), &p);
        assert!(!s.pan(true) && !s.gain_knob && !s.filter && !s.key && !s.cue);
    }

    #[test]
    fn both_channel_groups_off_leaves_no_mixer_column() {
        let mut p = Prefs::default();
        p.mixer_eq_fader = false;
        p.mixer_fkgcb = false;
        for mixing in [MixingMode::Internal, MixingMode::External] {
            assert!(MixerShown::new(Layout::Mixer, mixing, &ExtOptions::default(), &p).no_channels());
        }
        p.mixer_fkgcb = true;
        assert!(!MixerShown::new(Layout::Mixer, MixingMode::External, &ExtOptions::default(), &p).no_channels());
    }

    #[test]
    fn preferences_mixer_layout_hides_groups() {
        let mut p = Prefs::default();
        p.mixer_eq_fader = false;
        p.mixer_xfader = false;
        let s = MixerShown::new(Layout::Mixer, MixingMode::Internal, &ExtOptions::default(), &p);
        assert!(!s.eq && !s.fader && !s.xfader_row && !s.xf_assign && s.gain_knob);
    }
}

impl App {
    /// HV-081: which models make the stems (Preferences > Harvesta).
    pub fn stems_mode(&self) -> crate::stems::Mode {
        if self.prefs.stems_vocal || self.prefs.stems_algorithm == combine_engine::stems::StemAlgorithm::Music4Ultra {
            crate::stems::Mode::VocalModel
        } else {
            crate::stems::Mode::Standard
        }
    }

    /// HV-084: queue every song of the collection that has no stems (in the chosen mode) yet, apart
    /// from those the user removed and those that failed. Returns how many.
    pub fn queue_library_stems(&mut self) -> usize {
        let Some((_, ready)) = self.stems_ready.as_ref() else { return 0 };
        let idxs: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.source == crate::library::Source::File && !crate::library::entry_is_stem(e))
            .filter(|(_, e)| {
                let Some(p) = e.path.as_ref() else { return false };
                let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                !ready.contains(&p.display().to_string()) && !ready.contains(&name) && !self.stem_jobs.skip.contains(p)
            })
            .map(|(i, _)| i)
            .collect();
        let n = idxs.len();
        if n > 0 {
            self.queue_stems(&idxs, false);
        }
        n
    }

    /// HV-084 "Remove Stems": the songs' stems are deleted from Harvesta's store (the songs stay).
    pub fn remove_stems(&mut self, idxs: &[usize]) {
        let store = crate::stems::cache_dir();
        let mut gone = 0;
        for &i in idxs {
            let Some(p) = self.entries.get(i).and_then(|e| e.path.clone()) else { continue };
            gone += crate::stems::remove(&store, &p);
            // the library-wide option leaves this song alone from now on (this session)
            self.stem_jobs.skip.insert(p);
        }
        self.stems_ready = None;
        self.message = if gone > 0 { format!("Removed the stems of {} song(s).", idxs.len()) } else { "These songs have no stems to remove.".into() };
    }

    /// HV-081: songs of the collection the user asked stems for ("Generate Stems", the Stem Deck
    /// offer): made now, while decks play too (the user, 15 Nov 2026).
    pub fn prepare_stems(&mut self, idxs: &[usize]) {
        // HV-146: one song starts at once; a list says how many songs and how much space first
        if idxs.len() > 1 && crate::stems::can_separate() {
            let (n, secs) = self.stems_request_size(idxs);
            if n > 1 {
                let text = crate::stems_store::request_question(n, secs, self.prefs.stems_compact);
                self.ask(&text, crate::ui_dialogs::Confirm::MakeStems(idxs.to_vec()));
                return;
            }
        }
        self.queue_stems(idxs, true);
    }

    /// HV-146: how many of these songs would get stems made (not Stems files, no stems yet) and how long they
    /// last in all (a song with no known length counts as 4 minutes).
    pub fn stems_request_size(&self, idxs: &[usize]) -> (usize, f64) {
        let ready = self.stems_ready.as_ref().map(|(_, s)| s);
        let mut n = 0;
        let mut secs = 0.0;
        for e in idxs.iter().filter_map(|&i| self.entries.get(i)) {
            if crate::library::entry_is_stem(e) || e.path.is_none() {
                continue;
            }
            let have = e.path.as_ref().is_some_and(|p| ready.is_some_and(|r| r.contains(&p.display().to_string())));
            if !have {
                n += 1;
                secs += e.seconds.unwrap_or(240.0);
            }
        }
        (n, secs)
    }

    /// HV-146: the question when "Make stems for the whole library" is switched on: the library's size now,
    /// what it becomes, and the time it takes. It stays off unless the user confirms.
    pub fn ask_stems_library(&mut self) {
        let all: Vec<usize> = (0..self.entries.len()).collect();
        let (n, secs) = self.stems_request_size(&all);
        let lib_bytes: u64 = self.entries.iter().filter_map(|e| e.path.as_ref()).filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
        let text = crate::stems_store::library_warning(lib_bytes, n, secs, self.prefs.stems_compact);
        self.ask(&text, crate::ui_dialogs::Confirm::StemsLibrary);
    }

    /// HV-173: the compact stems an upgrade could redo (song still where it was), and how long those songs last
    /// (the compact entry's frames at 44.1 kHz; the rate is only for the estimate).
    pub fn stems_upgrade_size(&self) -> (usize, f64) {
        let v = crate::stems::compact_entries(&crate::stems::cache_dir());
        (v.len(), v.iter().map(|c| c.frames as f64 / 44_100.0).sum())
    }

    /// HV-173: the question before the compact stems are made again as 16-bit FLAC (time and disk first).
    pub fn ask_stems_upgrade(&mut self) {
        let (n, secs) = self.stems_upgrade_size();
        if n == 0 {
            self.message = "There are no compact stems to upgrade.".into();
            return;
        }
        self.ask(&crate::stems_store::upgrade_question(n, secs), crate::ui_dialogs::Confirm::UpgradeStems);
    }

    /// HV-173: after the yes: every compact entry's song is queued as an upgrade (a library-kind job: one at a time,
    /// never while a deck plays, behind the user's own requests). The compact stems stay until the new ones check out.
    pub fn start_stems_upgrade(&mut self) -> usize {
        if !crate::stems::can_separate() {
            self.message = crate::model_dl::NO_MODEL_LINE.into();
            return 0;
        }
        let _ = crate::stems::recover_interrupted(&crate::stems::cache_dir());
        let jobs: Vec<crate::stemjobs::Job> = crate::stems::compact_entries(&crate::stems::cache_dir())
            .into_iter()
            .map(|c| crate::stemjobs::Job { title: c.file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), file: c.file, now: false, list: false })
            .collect();
        let n = jobs.len();
        crate::health::event("stems_queue", &format!("upgrade: {n} compact song(s) queued to be made again as 16-bit FLAC, while no deck plays"));
        self.stem_jobs.enqueue_upgrade(jobs);
        self.stems_info = None;
        self.message = format!("Stems: {n} song(s) will be made again as 16-bit FLAC, one at a time while no deck plays.");
        n
    }

    /// HV-146: the stems store's size for the storage display, read at most every 10 seconds.
    pub fn stems_store_info(&mut self) -> crate::stems_store::StoreInfo {
        if self.stems_info.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= 10) {
            self.stems_info = Some((std::time::Instant::now(), crate::stems_store::info(&crate::stems::cache_dir())));
        }
        self.stems_info.as_ref().map(|(_, i)| i.clone()).unwrap_or_default()
    }

    /// Queue songs for their stems: `now`, the user asked (made at once, decks playing or not), or
    /// the library-wide option's (made while no deck plays). Always says what happened.
    pub fn queue_stems(&mut self, idxs: &[usize], now: bool) {
        self.queue_stems_opts(idxs, now, false);
    }

    /// `allow_long`: songs over 20 minutes too (the person confirmed the dialog).
    pub fn queue_stems_opts(&mut self, idxs: &[usize], now: bool, allow_long: bool) {
        self.queue_stems_full(idxs, now, allow_long, false);
    }

    /// `list`: the songs are a list request (a selection, a playlist): they wait for DJ power mode (HV-146).
    pub fn queue_stems_full(&mut self, idxs: &[usize], now: bool, allow_long: bool, list: bool) {
        if !crate::stems::can_separate() {
            self.message = crate::model_dl::NO_MODEL_LINE.into();
            return;
        }
        // songs a deck is making live stems for already are left to it
        let live: Vec<PathBuf> = (0..NDECKS).filter(|&d| self.live_stems[d].is_some()).filter_map(|d| self.live_files[d].clone()).collect();
        let mut on_deck = 0;
        let mut stem_files = 0;
        // a recording or a mix over 20 minutes would hold the one separation for hours: never made in the
        // background; a right-click asks first, with the time it takes (a dialog)
        let secs_of = |i: usize| self.entries.get(i).and_then(|e| e.seconds);
        let (idxs_ok, idxs_long) = crate::stems::split_long(idxs, secs_of);
        let (idxs, too_long): (Vec<usize>, usize) = if allow_long { (idxs.to_vec(), 0) } else { (idxs_ok, idxs_long.len()) };
        let idxs = &idxs[..];
        if !allow_long && now && !idxs_long.is_empty() {
            let secs = secs_of(idxs_long[0]).unwrap_or(0.0);
            let title = self.entries.get(idxs_long[0]).map(|e| e.title.clone()).unwrap_or_default();
            let text = crate::stems::long_ask_text(&title, secs, idxs_long.len());
            self.ask(&text, crate::ui_dialogs::Confirm::MakeLongStems(idxs_long));
        }
        let jobs: Vec<crate::stemjobs::Job> = idxs
            .iter()
            .filter_map(|&i| self.entries.get(i))
            // rc.40: a Stems file has its stems already (they load from the file)
            .filter(|e| {
                let is = crate::library::entry_is_stem(e);
                stem_files += is as usize;
                !is
            })
            .filter_map(|e| e.path.clone().map(|p| crate::stemjobs::Job { file: p, title: e.title.clone(), now, list }))
            .filter(|j| {
                let l = live.contains(&j.file);
                on_deck += l as usize;
                !l
            })
            .collect();
        let n = jobs.len();
        // never invisible (Saturday 14 Nov: queued songs left no trace in the health log): what was
        // asked, and whether decks were playing at the time
        let playing = self.last_playing;
        crate::health::event("stems_queue", &format!("{}: {n} song(s) queued{}; {on_deck} already getting stems on a deck, {stem_files} Stems file(s); decks {}", if now { "asked for" } else { "library" }, if now { " to be made now" } else { " for when no deck plays" }, if playing { "playing" } else { "stopped" }));
        self.stem_jobs.enqueue(jobs);
        if now {
            let mut parts = Vec::new();
            if n > 0 {
                parts.push(if n == 1 { "Stems: making them now (the decks keep playing; progress below).".to_string() } else { format!("Stems: making {n} songs' stems now, one at a time (the decks keep playing).") });
            }
            if on_deck > 0 {
                parts.push(format!("{on_deck} song(s) are getting their stems on a deck already."));
            }
            if stem_files > 0 {
                parts.push(format!("{stem_files} Stems file(s) have their stems in the file."));
            }
            if too_long > 0 {
                parts.push(format!("{too_long} song(s) over 20 minutes wait for your answer."));
            }
            self.message = if parts.is_empty() { "Stems: nothing to make for these songs.".into() } else { parts.join(" ") };
        }
    }

    /// HV-081: read the stems of the song now on deck `d` from the store, off this thread, when
    /// they were made in the chosen mode and "Load prepared stems" is on.
    /// rc.33: `as_stem` (the song was loaded as stem): the deck becomes a Stem Deck when the
    /// stems are there; otherwise they are read only for a Stem Deck.
    pub fn start_stem_load(&mut self, d: usize, eng: &Engine, as_stem: bool) {
        self.stem_loading[d] = None;
        self.stem_switch[d] = as_stem;
        // this deck's earlier wish for stems ends here; the deck next in line may go
        if let Some((nd, nas)) = self.load_gate.cancel(d) {
            self.start_stem_load(nd, eng, nas);
        }
        let Some(song) = eng.decks[d].track.clone() else { return };
        // HV-144(b): a song over 10 minutes is read from its file, not held whole: the stems need the whole song (they come later)
        if song.stream.is_some() {
            crate::health::event("stream_stems", &format!("deck {}: {}: a song over 10 minutes plays without stems for now", deck_name(d), song.title));
            return;
        }
        if !as_stem && !self.prefs.stem_flavor[d] {
            return;
        }
        let Some(path) = eng.decks[d].lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.path.clone()) else { return };
        // one stem load at a time: a second one waits for the first (logged "load_gate")
        if !self.load_gate.request(d, as_stem, std::time::Instant::now()) {
            crate::health::event("load_gate", &format!("deck {}: {}: its stems wait for another deck's to be loaded", deck_name(d), song.title));
            return;
        }
        crate::health::event("load_gate", &format!("deck {}: {}: its stems load now (nobody ahead)", deck_name(d), song.title));
        let mode = self.stems_mode();
        self.stem_load_t0[d] = Some(std::time::Instant::now());
        let (tx, rx) = std::sync::mpsc::channel();
        let s2 = song.clone();
        // rc.40: a Stems file (NI's .stem.mp4) carries its four stems: they are read from it
        // (no separation, nothing from the store), with the file's names, colours and mastering
        if crate::library::is_stem_file(&path) {
            let deck = deck_name(d);
            let spawned = std::thread::Builder::new().name("stems load".into()).spawn(move || {
                crate::sys::load_thread_priority();
                let r = crate::nistem::load(&path, &s2).map(|l| {
                    let names: Vec<String> = l.labels.iter().map(|x| x.name.clone()).collect();
                    let file = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let fitted = l.decoded.iter().filter(|(sr, n)| *sr != s2.sr || *n != s2.frames).count();
                    crate::health::event("stems_load", &format!("deck {deck}: {file}: 4 stems from the file ({}), {} Hz, {} frames, {fitted} fitted to the mix; {}", names.join(", "), s2.sr, s2.frames, crate::nistem::describe_mastering(&l.mastering)));
                    (l.stems, None)
                });
                let _ = tx.send(r.map_err(|e| format!("Stems file: {e}")));
            });
            if spawned.is_ok() {
                self.stem_loading[d] = Some((song, rx));
            }
            return;
        }
        // the store is keyed by the song's content (portable stems): finding its entry reads the
        // song through, so it is done here, off the user interface's thread
        let pos = eng.decks[d].pos;
        let spawned = std::thread::Builder::new().name("stems load".into()).spawn(move || {
                crate::sys::load_thread_priority();
            let store = crate::stems::cache_dir();
            let Some(dir) = crate::stems::cached(&store, &path, mode) else {
                let why = if crate::stems::stale(&store, &path, mode) { "its stems are stale (the song changed since they were made)".to_string() } else { String::new() };
                let _ = tx.send(Err(why));
                return;
            };
            let r = crate::stems::cache_is_masks(&dir).and_then(|masks| {
                if masks {
                    // HV-084 phase C: compact stems are made from the song itself (they cannot be out
                    // of line with it), from the playhead outwards while the deck already plays
                    let crate::stems::Stored::Masks(m) = crate::stems::read_cache(&dir)? else { return Err("the compact stems could not be read".into()) };
                    if m.sr != s2.sr || m.frames != s2.frames {
                        return Err("the compact stems do not fit the song (made from another version of the file?)".into());
                    }
                    let stems = crate::stemdeck::stems_blank(&s2);
                    let job = crate::livestems::LiveJob::start_masks(s2.clone(), stems.clone(), pos, m);
                    Ok((stems, Some(job)))
                } else {
                    // HV-094 (overnight soak): the four stems are read one at a time, as 16-bit, so a load
                    // never holds all four in 32-bit; rc.37's alignment check is made on them
                    let (data, sr) = crate::stems::read_cache_packed(&dir)?;
                    Ok((crate::stemdeck::stems_of_packed(&s2, sr, data)?, None))
                }
            });
            let _ = tx.send(r);
        });
        if spawned.is_ok() {
            self.stem_loading[d] = Some((song, rx));
        }
    }

    /// HV-084 phase D: deck `d`'s song has no stems: it gets blank ones at once (the song, all in
    /// "other", so it sounds the same) that live stems fill in while it plays.
    /// The user, 15 Nov 2026: a song without stems on a Stem Deck plays the full mix at once,
    /// its stems are made straight away (decks playing or not), and the deck switches to them,
    /// click-free, as they come (HT-Demucs from the playhead on, then the finished stems). The
    /// rough signal-processing stems first only with Preferences > Loading's setting for them.
    pub fn start_live_stems(&mut self, d: usize, eng: &mut Engine) {
        crate::ui_deck::recheck_stems_model(crate::ui_deck::ModelCheck::StemPress);
        let Some(song) = eng.decks[d].track.clone() else { return };
        if song.stream.is_some() {
            self.message = format!("Deck {}: \"{}\": a song over 10 minutes plays without stems for now. The full song plays.", deck_name(d), song.title);
            crate::health::event("stream_stems", &format!("deck {}: {}: a song over 10 minutes plays without stems for now", deck_name(d), song.title));
            return;
        }
        // a recording or a mix over 20 minutes gets no stems (it would hold the one separation for hours)
        if crate::stems::too_long(song.frames as f64 / song.sr.max(1) as f64) {
            self.message = format!("Deck {}: \"{}\": {} The full song plays.", deck_name(d), song.title, crate::stems::too_long_words());
            crate::health::event("live_stems", &format!("deck {}: {}: over {:.0} minutes: no stems, the full song plays", deck_name(d), song.title, crate::stems::MAX_SONG_SECS / 60.0));
            return;
        }
        let file = eng.decks[d].lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.path.clone());
        let speed = if self.live_stems_test { StemSpeed::Live } else { self.prefs.stems_speed };
        // the soak's test switch keeps the rough pass first, as before
        let rough = speed == StemSpeed::Instant || self.live_stems_test;
        // HV-145 "Wait for full": no live fill-in; the song plays as the mix and its stems come from the background job
        if speed == StemSpeed::Wait && crate::stems::can_separate() {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                self.message = format!("Deck {}: \"{}\" plays as the full mix; its stems are made in the background and the deck switches to them when they are in.", deck_name(d), song.title);
                crate::health::event("live_stems", &format!("deck {}: {}: speed wait for full: queued, the full mix plays meanwhile", deck_name(d), song.title));
                return;
            }
        }
        // one separation at a time (HV-086, the Yoga's benchmark): while another deck's stems or a
        // queued song are being made, this song waits in the queue and plays as the full mix; its
        // stems load when its turn is done
        let other_live = (0..NDECKS).any(|k| k != d && self.live_stems[k].as_ref().is_some_and(|j| !j.state().finished)) || self.live_detached.iter().any(|(_, j, _)| !j.state().finished);
        if queue_behind_running(speed, other_live, self.stem_jobs.user_busy(), crate::stems::can_separate()) {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                self.message = format!("Deck {}: another song's stems are being made; \"{}\" plays as the full mix and its stems follow.", deck_name(d), song.title);
                crate::health::event("live_stems", &format!("deck {}: {}: waits for the stems being made (one separation at a time): queued", deck_name(d), song.title));
                return;
            }
        }
        // HV-145 "Instant": the rough pass at once, then the full stems from the background job (the deck switches when they are in)
        if speed == StemSpeed::Instant && crate::stems::can_separate() {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                crate::health::event("live_stems", &format!("deck {}: {}: speed instant: rough stems now, the full stems follow from the background job", deck_name(d), song.title));
            }
        }
        // Live separation (`--separate-live`) uses ONNX models; if only Photon is installed, queue the job via `StemJobs` (`--separate-photon`) while playing the full mix.
        if !crate::stems::onnx_models_ready() && crate::stems::can_separate() {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                self.message = format!("Deck {}: \"{}\" plays as the full mix while Photon prepares its stems.", deck_name(d), song.title);
                return;
            }
        }
        let ml = file.clone().filter(|_| crate::stems::onnx_models_ready() && speed != StemSpeed::Instant).map(|file| crate::livestems::MlPlan { file, mode: self.stems_mode(), models: crate::stems::models_dir(), store: crate::stems::cache_dir(), compact: self.prefs.stems_compact });
        if ml.is_none() && speed != StemSpeed::Instant {
            // never silent: say why there is no HT-Demucs plan (a build without the stems feature, or models missing)
            let why = crate::stems::separate_blocker().unwrap_or_else(|| "the song has no file".into());
            crate::health::event("stems_unavailable", &format!("deck {}: {}: no HT-Demucs plan: {why}", deck_name(d), song.title));
        }
        if ml.is_none() && !rough {
            self.message = crate::model_dl::no_stems_line(deck_name(d));
            crate::health::event("live_stems", &format!("deck {}: {}: no stems and no models: the full song plays", deck_name(d), song.title));
            return;
        }
        // the song itself first (all of it in "other"): the deck sounds as the song meanwhile
        let stems = crate::stemdeck::stems_blank(&song);
        eng.decks[d].stems = Some(stems.clone());
        // one separation at a time: a library song being made gives way (it is queued again)
        if let Some(f) = file.as_ref() {
            self.stem_jobs.skip.remove(f);
        }
        if ml.is_some() {
            // a library song being made gives way to a song the user is playing (stopped, queued again)
            self.stem_jobs.preempt_library();
        }
        crate::health::event("live_stems", &format!("deck {}: {}: stems started on the deck ({})", deck_name(d), song.title, match (rough, ml.is_some()) { (true, true) => "rough, then HT-Demucs", (true, false) => "rough only", _ => "the full song, then HT-Demucs" }));
        self.message = format!("Deck {}: making the stems of \"{}\" now; the full song plays until they are in.", deck_name(d), song.title);
        self.live_files[d] = file;
        self.live_stems[d] = Some(crate::livestems::LiveJob::start_with(song, stems, eng.decks[d].pos, ml, rough));
    }

    /// A soak starts from a defined deck setup (HV-086, 15 Nov 2026: the Yoga's one-hour benchmark
    /// read the saved settings, where the decks were still Stem Decks from HV-098 runs, so every
    /// load started a separation): every deck a Track Deck, nothing made in the background, unless
    /// HARVESTA_SOAK_STEMDECKS=<n> asks for the first n decks to be Stem Decks.
    pub fn soak_deck_setup(&mut self) {
        let n: usize = std::env::var("HARVESTA_SOAK_STEMDECKS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        for d in 0..NDECKS {
            self.prefs.stem_flavor[d] = d < n;
            self.prefs.remix_flavor[d] = false;
            self.prefs.live_flavor[d] = false;
            self.prefs.loop_flavor[d] = false;
        }
        self.prefs.stems_library = false;
        // HV-145: a soak runs the DEFAULT path (Live: HT-Demucs ahead of the playhead, as the old stems_live=false did);
        // HARVESTA_SOAK_LIVE_STEMS=1 adds the rough first pass (live_stems_test), and Wait / Instant only when asked for
        // with HARVESTA_SOAK_STEMS_SPEED
        self.prefs.stems_speed = soak_stem_speed(std::env::var("HARVESTA_SOAK_STEMS_SPEED").ok().as_deref());
        // rc.53: the default Load as Stem gesture made every plain load a Stem Deck (a separation per load)
        self.soak_plain = true;
        crate::health::event("soak_decks", &format!("every deck a Track Deck{}; stems in the background off", if n > 0 { format!(" except the first {n} (Stem Decks)") } else { String::new() }));
    }

    /// HV-112: every song with stems queued or being made, each once: the separation running now,
    /// then the queue in order, then the decks' live passes (and detached ones) not yet finished.
    pub fn stem_job_files(&self) -> Vec<PathBuf> {
        let mut v = self.stem_jobs.files();
        let live = (0..NDECKS).filter_map(|d| self.live_stems[d].as_ref().zip(self.live_files[d].as_ref())).filter(|(j, _)| !j.state().finished).map(|(_, f)| f.clone());
        let detached = self.live_detached.iter().filter(|(_, j, _)| !j.state().finished).map(|(f, _, _)| f.clone());
        for f in live.chain(detached) {
            if !v.contains(&f) {
                v.push(f);
            }
        }
        v
    }

    /// HV-098: where a song's stems stand, for the deck's "preparing stems x %, about m:ss left" and the
    /// track list's column. Ready from the store's marks (`stems_ready`, read once per mode), running
    /// from the separation child or a deck's live pass (HT-Demucs share), queued with its place.
    pub fn stems_status(&self, file: &std::path::Path) -> crate::stemjobs::StemStatus {
        use crate::stemjobs::StemStatus;
        // rc.40: a Stems file carries its stems
        if crate::library::is_stem_file(file) {
            return StemStatus::Ready;
        }
        let ready = self.stems_ready.as_ref().is_some_and(|(_, set)| set.contains(&file.display().to_string()) || file.file_name().is_some_and(|n| set.contains(&n.to_string_lossy().to_lowercase())));
        if ready {
            return StemStatus::Ready;
        }
        if let Some(r) = self.stem_jobs.running_info().filter(|r| r.file == file) {
            return StemStatus::Running { pct: r.progress, eta_secs: r.eta_secs, paused: r.paused };
        }
        for d in 0..NDECKS {
            if let (Some(job), Some(f)) = (self.live_stems[d].as_ref(), self.live_files[d].as_ref()) {
                if f == file && !job.state().finished {
                    let ml = job.state().ml;
                    return StemStatus::Running { pct: ml, eta_secs: self.live_eta[d].secs_left(ml), paused: false };
                }
            }
        }
        if let Some((_, job, eta)) = self.live_detached.iter().find(|(f, j, _)| f == file && !j.state().finished) {
            let ml = job.state().ml;
            return StemStatus::Running { pct: ml, eta_secs: eta.secs_left(ml), paused: false };
        }
        match self.stem_jobs.position(file) {
            Some(position) => StemStatus::Queued { position },
            None => StemStatus::None,
        }
    }

    /// The live stems' words for the status line, None when none are being made.
    pub fn live_stems_status(&self) -> Option<String> {
        let parts: Vec<String> = (0..NDECKS)
            .filter_map(|d| {
                let st = self.live_stems[d].as_ref()?.state();
                Some(if st.note == "compact stems" {
                    format!("deck {} {:.0} %", deck_name(d), 100.0 * st.rough)
                } else if st.ml > 0.0 || st.full || st.rough == 0.0 {
                    match self.live_eta[d].secs_left(st.ml) {
                        Some(s) => format!("deck {} preparing {:.0} %, {}", deck_name(d), 100.0 * st.ml, crate::stemjobs::eta_words(s)),
                        None => format!("deck {} preparing {:.0} %", deck_name(d), 100.0 * st.ml),
                    }
                } else {
                    format!("deck {} rough {:.0} %, preparing {:.0} %", deck_name(d), 100.0 * st.rough, 100.0 * st.ml)
                })
            })
            .collect();
        (!parts.is_empty()).then(|| format!("Stems: {}", parts.join(", ")))
    }

    /// rc.33: deck `d` becomes a Stem Deck (its song's stems play; a song without stems gets the
    /// offer to make them) or a Track Deck (the full song plays), as Traktor 4's Deck Flavor.
    pub fn set_flavor(&mut self, d: usize, stem: bool, eng: &mut Engine) {
        if d >= NDECKS || self.prefs.stem_flavor[d] == stem {
            return;
        }
        self.prefs.stem_flavor[d] = stem;
        eng.decks[d].stems_off = !stem;
        crate::health::event("deck_flavor", &format!("deck {}: {}", deck_name(d), if stem { "Stem Deck" } else { "Track Deck" }));
        if stem && eng.decks[d].track.is_some() && eng.decks[d].stems.is_none() {
            self.start_stem_load(d, eng, false);
        }
        self.save_settings(eng);
    }

    /// HV-081, once per frame: stems read for a deck go onto it (if it still has that song),
    /// and the separation queue moves on (paused while any deck plays).
    fn poll_stems(&mut self, eng: &mut Engine) {
        for (d, stem) in std::mem::take(&mut self.flavor_req) {
            self.set_flavor(d, stem, eng);
        }
        for d in 0..NDECKS {
            let got = self.stem_loading[d].as_ref().and_then(|(song, rx)| rx.try_recv().ok().map(|r| (song.clone(), r)));
            let Some((song, r)) = got else { continue };
            self.stem_loading[d] = None;
            // this load is over: the deck waiting longest may load its stems now
            if let Some((nd, nas, waited)) = self.load_gate.finish(d, std::time::Instant::now()) {
                crate::health::event("load_gate", &format!("deck {}: its stems waited {:.0} ms for deck {}'s to be loaded", deck_name(nd), waited.as_secs_f64() * 1000.0, deck_name(d)));
                self.start_stem_load(nd, eng, nas);
            }
            let same = eng.decks[d].track.as_ref().is_some_and(|t| Arc::ptr_eq(t, &song));
            match r {
                Ok((stems, job)) if same => {
                    let mb = stems.iter().map(|s| s.bytes()).sum::<usize>() as f64 / 1e6;
                    // HV-145: from the start of the load to the stems being ready (read from the store, off the screen thread;
                    // a compact entry reads only its masks and is then made from the song as it plays)
                    let ms = self.stem_load_t0[d].take().map(|t| t.elapsed().as_secs_f64() * 1000.0);
                    let format = if job.is_some() { "compact" } else { "flac" };
                    let took = ms.map(|m| format!(" in {m:.0} ms")).unwrap_or_default();
                    crate::health::event("stems_load", &format!("deck {}: {} stems loaded ({mb:.0} MB, format {format}{}){took}", deck_name(d), song.title, if job.is_some() { ", compact: made from the song as it plays" } else { "" }));
                    eng.decks[d].stems = Some(stems);
                    self.live_stems[d] = job;
                    // loaded as stem: the deck becomes a Stem Deck (manual 3100)
                    if std::mem::take(&mut self.stem_switch[d]) {
                        self.set_flavor(d, true, eng);
                        eng.decks[d].stems_off = false;
                    }
                }
                Ok(_) => {}
                // no stems for this song: a Stem Deck (or a song loaded as stem) makes them now and
                // plays the full song until they are in (the user, 15 Nov 2026)
                Err(e) if e.is_empty() => {
                    if same && (self.prefs.stem_flavor[d] || self.stem_switch[d]) {
                        if std::mem::take(&mut self.stem_switch[d]) {
                            self.set_flavor(d, true, eng);
                            eng.decks[d].stems_off = false;
                        }
                        if eng.decks[d].stems.is_none() {
                            self.start_live_stems(d, eng);
                        }
                    }
                }
                Err(e) => {
                    crate::health::event("stems_load", &format!("deck {}: {}: {e}", deck_name(d), song.title));
                    // never silent: stale or unusable stems are made again on a Stem Deck
                    if same {
                        self.message = format!("Deck {}: the stems of \"{}\" could not be used ({e}); making them again.", deck_name(d), song.title);
                        if self.prefs.stem_flavor[d] || std::mem::take(&mut self.stem_switch[d]) {
                            self.start_live_stems(d, eng);
                        }
                    }
                }
            }
        }
        if let Some(msg) = self.stems_moving.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.stems_moving = None;
            // the marks are read again (imported stems show)
            self.stems_ready = None;
            self.message = msg;
        }
        // HV-094 (16 Nov rulings): three or more Stem Decks playing with key lock is the heavy case: a
        // song the user asked for is made at half pace then (the library's songs wait for the decks anyway)
        let heavy = (0..NDECKS).filter(|&k| eng.decks[k].playing && eng.decks[k].stems.is_some() && !eng.decks[k].stems_off && eng.decks[k].keylock_pitch(eng.decks[k].speed()).is_some()).count() >= 3;
        // HV-240: a hot machine slows a deck's own live separation to half pace too (never pauses it, never touches the sound)
        let brake = crate::heatguard::live_brake(crate::heatguard::slope_pause(), crate::heatguard::shed_level());
        let live_slow = heavy || brake.is_some();
        if brake.is_some() != self.live_braked && (self.live_stems.iter().any(Option::is_some) || !self.live_detached.is_empty()) {
            self.live_braked = brake.is_some();
            crate::health::event("live_stems_pace", &crate::heatguard::live_brake_line(brake, crate::heatguard::hold_temp()));
        }
        if brake.is_none() && self.live_stems.iter().all(Option::is_none) && self.live_detached.is_empty() {
            self.live_braked = false;
        }
        // HV-084 phase D: live stems follow their deck's playhead and stop when its song goes
        let mut live_busy = false;
        for d in 0..NDECKS {
            let Some(job) = self.live_stems[d].as_ref() else { continue };
            let same = eng.decks[d].track.as_ref().is_some_and(|t| Arc::ptr_eq(t, &job.song)) && eng.decks[d].stems.as_ref().is_some_and(|s| Arc::ptr_eq(s, &job.stems));
            if !same {
                // another song came onto the deck before its stems were in. HV-098 (rulings of 16 Nov):
                // a pass that is 50 % or more done goes on in the background and its stems are stored
                // for the song; an earlier one is dropped and the song is queued again as a song the user
                // asked for (it starts at once, ahead of the library's songs), from the start
                let st = job.state();
                if !st.finished {
                    let file = self.live_files[d].take();
                    if crate::livestems::keeps_going(st.ml) && file.is_some() {
                        let f = file.unwrap();
                        let job = self.live_stems[d].take().unwrap();
                        job.detach();
                        crate::health::event("live_stems", &format!("deck {}: {}: left the deck at {:.0} % of the HT-Demucs pass: the pass goes on in the background", deck_name(d), job.song.title, 100.0 * st.ml));
                        let eta = std::mem::take(&mut self.live_eta[d]);
                        self.live_detached.push((f, job, eta));
                        self.live_files[d] = None;
                        continue;
                    }
                    if let Some(f) = file {
                        self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: job.song.title.clone(), now: true, list: false }]);
                        crate::health::event("live_stems", &format!("deck {}: {}: left the deck at {:.0} % of the HT-Demucs pass: queued again, first in line", deck_name(d), job.song.title, 100.0 * st.ml));
                    }
                }
                self.live_stems[d] = None;
                self.live_files[d] = None;
                self.live_eta[d] = Default::default();
                continue;
            }
            job.set_pos(eng.decks[d].pos);
            job.set_slow(live_slow);
            let st = job.state();
            self.live_eta[d].push(job.elapsed_secs(), st.ml);
            live_busy |= !st.finished;
            if st.finished {
                if st.full {
                    // done: the stems are in the store too (the browser's mark)
                    self.message = format!("Deck {}: the stems of \"{}\" are in.", deck_name(d), job.song.title);
                } else if !st.note.is_empty() && st.note != "compact stems" {
                    self.message = format!("Deck {}: the stems could not be made: {} (the full song plays).", deck_name(d), st.note);
                }
                self.stems_ready = None;
                self.live_stems[d] = None;
                self.live_files[d] = None;
            }
        }
        // passes that went on in the background: pace them, take in the finished ones
        let mut finished_bg: Vec<(PathBuf, String)> = Vec::new();
        for (f, job, eta) in self.live_detached.iter_mut() {
            job.set_slow(live_slow);
            let st = job.state();
            eta.push(job.elapsed_secs(), st.ml);
            if st.finished {
                finished_bg.push((f.clone(), job.song.title.clone()));
            } else {
                live_busy = true;
            }
        }
        for (f, title) in finished_bg {
            self.live_detached.retain(|(g, _, _)| *g != f);
            self.stems_ready = None;
            self.stem_jobs.mark_done(f);
            crate::health::event("live_stems", &format!("{title}: the pass that went on in the background is done: the stems are stored"));
            self.message = format!("The stems of \"{title}\" are ready.");
        }
        let playing = eng.decks.iter().any(|d| d.playing);
        // HV-118: the updater downloads nothing while a deck plays or DJ power mode is on
        crate::update::set_busy_why(playing, self.dj.status().on());
        self.last_playing = playing;
        let mode = self.stems_mode();
        if self.stems_ready.as_ref().is_none_or(|(m, _)| *m != mode) {
            self.stems_ready = Some((mode, crate::stems::ready(&crate::stems::cache_dir(), mode)));
        }
        // one separation at a time: the queue waits while live stems are being made
        for d in 0..NDECKS {
            eng.decks[d].stems_debleed = self.prefs.stems_debleed;
        }
        self.stem_jobs.compact = self.prefs.stems_compact;
        self.stem_jobs.eco = self.prefs.stems_eco;
        self.stem_jobs.library_compact = self.prefs.stems_compact || self.prefs.stems_library_compact;
        self.stem_jobs.backend = self.prefs.stems_backend;
        self.stem_jobs.algorithm = self.prefs.effective_stem_algorithm();
        self.stem_jobs.step(mode, playing, live_busy, heavy, self.dj.status().on());
        // never silent: a separation that failed says so
        if let Some(e) = self.stem_jobs.take_error() {
            self.message = format!("Stems could not be made: {e}");
        }
        // HV-084: the whole library, once the queue has run dry and again as songs come in
        if self.prefs.stems_library && !playing && !self.stem_jobs.busy() && crate::stems::can_separate() && self.stems_lib_at.is_none_or(|t| t.elapsed().as_secs() >= 60) {
            self.stems_lib_at = Some(std::time::Instant::now());
            self.queue_library_stems();
        }
        // a song whose stems were just made, already on a deck: they load now
        for file in self.stem_jobs.take_done() {
            if let Some((_, set)) = self.stems_ready.as_mut() {
                set.insert(file.display().to_string());
                if let Some(n) = file.file_name() {
                    set.insert(n.to_string_lossy().to_lowercase());
                }
            }
            for d in 0..NDECKS {
                let on = eng.decks[d].lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.path.as_ref()) == Some(&file);
                if on && eng.decks[d].stems.is_none() {
                    self.start_stem_load(d, eng, false);
                }
            }
        }
    }
}

impl App {
    /// Portable stems, "Export Stems…": the songs' stems (every mode made) into a folder the
    /// user picks (a USB stick for the gig laptop), off this thread. Nothing next to the songs.
    pub fn export_stems(&mut self, idxs: &[usize]) {
        if self.stems_moving.is_some() {
            self.message = "Stems are being copied already.".into();
            return;
        }
        let files: Vec<std::path::PathBuf> = idxs.iter().filter_map(|&i| self.entries.get(i)).filter_map(|e| e.path.clone()).collect();
        let Some(dest) = rfd::FileDialog::new().set_title("Export the stems to").pick_folder() else { return };
        let dest = dest.join("Harvesta Stems");
        self.stems_moving = Self::move_stems("export", move || crate::stems::export(&crate::stems::cache_dir(), &files, &dest).map(|m| (m, dest)));
        self.message = "Stems: exporting…".into();
    }

    /// Portable stems, "Import Stems…": an export's folder into the data folder's store; an
    /// entry whose song here differs (same name and size, other content) is skipped and reported.
    pub fn import_stems(&mut self) {
        if self.stems_moving.is_some() {
            self.message = "Stems are being copied already.".into();
            return;
        }
        let Some(src) = rfd::FileDialog::new().set_title("Import stems from (the \"Harvesta Stems\" folder)").pick_folder() else { return };
        let songs: Vec<std::path::PathBuf> = self.entries.iter().filter_map(|e| e.path.clone()).collect();
        self.stems_moving = Self::move_stems("import", move || crate::stems::import(&src, &crate::stems::cache_dir(), &songs).map(|m| (m, src)));
        self.message = "Stems: importing…".into();
    }

    fn move_stems(what: &'static str, job: impl FnOnce() -> Result<(crate::stems::Moved, std::path::PathBuf), String> + Send + 'static) -> Option<std::sync::mpsc::Receiver<String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name(format!("stems {what}"))
            .spawn(move || {
                let msg = match job() {
                    Ok((m, dir)) => {
                        let mut msg = format!("Stems {what}: {} folder(s) copied ({}).", m.copied, dir.display());
                        if !m.skipped.is_empty() {
                            msg += &format!(" {} skipped: {}", m.skipped.len(), m.skipped.join("; "));
                        }
                        msg
                    }
                    Err(e) => format!("Stems {what} failed: {e}"),
                };
                crate::health::event("stems", &msg);
                let _ = tx.send(msg);
            })
            .ok()
            .map(|_| rx)
    }

}

#[cfg(test)]
mod stems_default_tests {
    use super::*;

    #[test]
    fn stems_load_as_traktor_by_default_and_standard_is_the_model() {
        // rc.33: Load as Stem on the default gesture (Traktor's default); stems only exist for
        // songs whose stems were made (Generate Stems); Standard is the model
        let p = Prefs::default();
        // HV-122: a plain load gives a Track Deck; Load as Stem is on Shift
        assert!(p.stem_on_alt);
        assert!(!p.stems_vocal);
        assert_eq!(p.stem_flavor, [false; NDECKS]);
    }

    /// HV-145: two settings (Speed while playing, Saved format) replace "Make stems live" and "Keep stems compact":
    /// a new install is Live + 16-bit FLAC (what a Stem Deck did before), an old file's choices map to them, and
    /// the new keys are the only ones written.
    #[test]
    fn the_stem_settings_replace_the_old_options_and_old_choices_map_to_them() {
        let fresh = Settings::from_text("");
        assert_eq!(fresh.prefs.stems_speed, StemSpeed::Live);
        assert!(!fresh.prefs.stems_compact, "16-bit FLAC by default");
        assert!(!fresh.prefs.stems_eco, "Eco stems (HV-222) is off by default");
        assert!(Settings::from_text("stems_eco=1
").prefs.stems_eco);
        assert!(Settings::from_text("stems_eco=1
").to_text().contains("stems_eco=1"), "Eco stems is saved");
        // an old file: the live checkbox (either way) is Live, Keep stems compact is Compact
        let on = Settings::from_text("stems_live=1\nstems_compact=1\n");
        assert_eq!(on.prefs.stems_speed, StemSpeed::Live);
        assert!(on.prefs.stems_compact);
        let off = Settings::from_text("stems_live=0\nstems_compact=0\n");
        assert_eq!((off.prefs.stems_speed, off.prefs.stems_compact), (StemSpeed::Live, false));
        // the new keys, and a newer format line beats an old compact line
        let new = Settings::from_text("stems_speed=wait\nstems_format=flac\nstems_compact=1\n");
        assert_eq!((new.prefs.stems_speed, new.prefs.stems_compact), (StemSpeed::Wait, false));
        let inst = Settings::from_text("stems_speed=instant\nstems_format=compact\n");
        assert_eq!((inst.prefs.stems_speed, inst.prefs.stems_compact), (StemSpeed::Instant, true));
        // an unknown speed leaves the default
        assert_eq!(Settings::from_text("stems_speed=turbo\n").prefs.stems_speed, StemSpeed::Live);
        // saved: the new keys only, and they read back
        let text = inst.to_text();
        assert!(text.contains("stems_speed=instant\n") && text.contains("stems_format=compact\n"), "{text}");
        assert!(!text.contains("stems_live=") && !text.contains("stems_compact="), "the old keys are no longer written");
        let back = Settings::from_text(&text);
        assert_eq!((back.prefs.stems_speed, back.prefs.stems_compact), (StemSpeed::Instant, true));
        // the vocal model stays a setting (never remove an option) and maps cleanly to Music4Ultra
        let vocal = Settings::from_text("stems_vocal=1\n");
        assert!(vocal.prefs.stems_vocal);
        assert_eq!(vocal.prefs.stems_algorithm, combine_engine::stems::StemAlgorithm::Music4Ultra);
    }

    #[test]
    fn stems_backend_algorithm_and_debleed_round_trip() {
        use combine_engine::stems::{DeBleedPreset, StemAlgorithm};
        use crate::stems::StemsBackend;

        let fresh = Settings::from_text("");
        assert_eq!(fresh.prefs.stems_backend, StemsBackend::Auto);
        assert_eq!(fresh.prefs.stems_algorithm, StemAlgorithm::Music4Stems);
        assert_eq!(fresh.prefs.stems_debleed, DeBleedPreset::Off);

        let mut custom = Settings::default();
        custom.prefs.stems_backend = StemsBackend::Photon;
        custom.prefs.stems_algorithm = StemAlgorithm::Music4Ultra;
        custom.prefs.stems_debleed = DeBleedPreset::VocalFocus;
        let text = custom.to_text();
        assert!(text.contains("stems_backend=photon\n"), "{text}");
        assert!(text.contains("stems_algorithm=music4ultra\n"), "{text}");
        assert!(text.contains("stems_debleed=vocal_focus\n"), "{text}");

        let back = Settings::from_text(&text);
        assert_eq!(back.prefs.stems_backend, StemsBackend::Photon);
        assert_eq!(back.prefs.stems_algorithm, StemAlgorithm::Music4Ultra);
        assert_eq!(back.prefs.stems_debleed, DeBleedPreset::VocalFocus);

        // Explicit stems_algorithm wins over legacy stems_vocal=1
        let explicit = Settings::from_text("stems_vocal=1\nstems_algorithm=htdemucs4\nstems_backend=htdemucs_onnx\nstems_debleed=balanced_4stem\n");
        assert_eq!(explicit.prefs.stems_backend, StemsBackend::HtDemucsOnnx);
        assert_eq!(explicit.prefs.stems_algorithm, StemAlgorithm::HtDemucs4);
        assert_eq!(explicit.prefs.stems_debleed, DeBleedPreset::Balanced4Stem);
        assert_eq!(explicit.prefs.effective_stem_algorithm(), StemAlgorithm::HtDemucs4);
    }

    /// HV-194: Stem Files Location is saved as `stems_dir=`, reads back, and is not written when it is the default.
    #[test]
    fn stems_dir_pref_round_trips() {
        assert_eq!(Settings::from_text("").prefs.stems_dir, None);
        let s = Settings::from_text("stems_dir=D:/Stems Elsewhere\n");
        assert_eq!(s.prefs.stems_dir, Some(PathBuf::from("D:/Stems Elsewhere")));
        let text = s.to_text();
        assert!(text.contains("stems_dir=D:/Stems Elsewhere\n"), "{text}");
        assert_eq!(Settings::from_text(&text).prefs.stems_dir, s.prefs.stems_dir);
        assert!(!Settings::default().to_text().contains("stems_dir="));
        assert_eq!(Settings::from_text("stems_dir=\n").prefs.stems_dir, None);
    }

    /// HV-145: a soak keeps testing the default (Live) stems path; Wait or Instant only when explicitly asked for.
    #[test]
    fn a_soak_runs_live_stems_unless_another_speed_is_asked_for() {
        assert_eq!(soak_stem_speed(None), StemSpeed::Live);
        assert_eq!(soak_stem_speed(Some("live")), StemSpeed::Live);
        assert_eq!(soak_stem_speed(Some("wait")), StemSpeed::Wait);
        assert_eq!(soak_stem_speed(Some(" instant ")), StemSpeed::Instant);
        assert_eq!(soak_stem_speed(Some("nonsense")), StemSpeed::Live, "an unknown word does not switch the default path off");
        // Instant: the rough pass goes ahead of a running full job (another deck's live stems, or a queued/running library job)
        for (other_live, user_busy) in [(true, false), (false, true), (true, true)] {
            assert!(!queue_behind_running(StemSpeed::Instant, other_live, user_busy, true), "Instant starts at once while a full job runs ({other_live} {user_busy})");
            assert!(queue_behind_running(StemSpeed::Live, other_live, user_busy, true), "Live still queues behind it ({other_live} {user_busy})");
        }
        assert!(!queue_behind_running(StemSpeed::Instant, false, false, true) && !queue_behind_running(StemSpeed::Live, false, false, true), "nothing running: nobody queues");
        assert!(!queue_behind_running(StemSpeed::Live, true, true, false), "without a separator there is nothing to queue");
    }

    /// HV-122: the start state. Every deck starts as a Track Deck with STEM off, whatever was saved; a fresh
    /// install has Load as Stem on the Shift gesture; an old file's old default is migrated once and the
    /// person's own later choice sticks across restarts.
    #[test]
    fn decks_start_as_track_decks_and_load_as_stem_is_off_by_default() {
        let fresh = Settings::from_text("");
        assert!(fresh.prefs.stem_on_alt && fresh.prefs.stem_flavor == [false; NDECKS]);
        // a saved Stem Deck flavour is not restored (remix and live flavours are)
        let s = Settings::from_text(&format!("defaults_v={DEFAULTS_V}
deck_flavors=stem,remix,stem,live
"));
        assert_eq!(s.prefs.stem_flavor, [false; NDECKS]);
        assert!(s.prefs.remix_flavor[1] && s.prefs.live_flavor[3]);
        // an old file (defaults_v=3) with the old default saved: migrated to off once
        let old = Settings::from_text("defaults_v=3
load_stem_alt=0
");
        assert!(old.prefs.stem_on_alt, "the old default became the new one");
        assert!(crate::health::take_events().iter().any(|(k, d)| k == "settings_migrated" && d.contains("from_v=3 to_v=6 load_stem_alt=1")), "the migration is logged once");
        // saved now with defaults_v=6: the person turns Load as Stem back to the plain gesture: it sticks
        let mut chosen = old;
        chosen.prefs.stem_on_alt = false;
        let text = chosen.to_text();
        assert!(text.contains("defaults_v=6") && text.contains("load_stem_alt=0"), "{text}");
        assert!(!Settings::from_text(&text).prefs.stem_on_alt, "the person's own choice is respected after the migration");
        // a file with no defaults_v at all (oldest) also migrates
        assert!(Settings::from_text("four_decks=1
load_stem_alt=0
").prefs.stem_on_alt);
    }

    /// HV-155 (the user's answer (a)): the overdub source of a file from before defaults version 5 was the old default, not a
    /// choice: it becomes the deck mix once; a choice saved under version 5 is respected.
    #[test]
    fn the_old_overdub_source_default_migrates_once_to_the_deck_mix() {
        let old = Settings::from_text("defaults_v=4
mx_lr_dubsrc=ext
");
        assert!(old.mx.iter().any(|(k, v)| k == "mx_lr_dubsrc" && v == "main"), "{:?}", old.mx);
        assert!(crate::health::take_events().iter().any(|(k, d)| k == "settings_migrated" && d.contains("overdub_source=deck mix")), "logged");
        // a file with no defaults_v at all migrates too
        assert!(Settings::from_text("four_decks=1
mx_lr_dubsrc=ext
").mx.iter().any(|(k, v)| k == "mx_lr_dubsrc" && v == "main"));
        // the person picks the mixer input now (saved under version 5): it stays
        let mut chosen = Settings::from_text("defaults_v=5
");
        chosen.mx.push(("mx_lr_dubsrc".into(), "ext".into()));
        let back = Settings::from_text(&chosen.to_text());
        assert!(back.mx.iter().any(|(k, v)| k == "mx_lr_dubsrc" && v == "ext"), "{:?}", back.mx);
        // a new install: the deck mix
        assert!(crate::looprec::LoopRec::default().dub_from_main);
    }

    /// HV-103 ruling: a saved keylock_engine=rubberband (the bench build's Preferences radio) loads as
    /// Signalsmith, and no setting names Rubber Band.
    #[test]
    fn a_saved_rubber_band_engine_loads_as_signalsmith() {
        let _ = Settings::from_text("keylock_engine=rubberband\n");
        if std::env::var_os("HARVESTA_KEYLOCK_ENGINE").is_none() {
            assert_eq!(crate::stretch::key_engine(), crate::stretch::KeyEngine::Signalsmith);
        }
    }
}

#[cfg(test)]
mod close_reason_tests {
    use crate::app::Settings;
    /// The first reason wins: a later one (the close request that follows a File > Exit, say) does not
    /// replace it.
    #[test]
    fn the_first_close_reason_is_kept() {
        // the reason is process-wide: another test may have noted one already, and then it stays
        let before = super::close_reason();
        super::note_close("File > Exit");
        super::note_close("a close request Harvesta did not ask for");
        assert_eq!(super::close_reason(), before.or(Some("File > Exit".to_string())));
    }

    /// HV-179: Multi-Core Processing is off by default; a file saved with the old default (on) moves to off exactly ONCE (the file cannot tell the old
    /// default from a choice), and a person's own later choice of on sticks across restarts; a file with off stays off.
    #[test]
    fn multi_core_processing_is_off_by_default_and_an_old_saved_on_moves_to_off_once() {
        let engine_from = |s: &Settings| {
            let mut e = crate::engine::Engine::new(44100.0);
            for (k, v) in &s.mx {
                crate::ui_master::load_mixer_kv(&mut e, k, v);
            }
            e
        };
        // a fresh install: off, nothing saved about it yet
        let fresh = Settings::from_text("");
        assert!(!engine_from(&fresh).multicore && !crate::engine::Engine::new(48000.0).multicore);
        let _ = crate::health::take_events();
        // an old file (defaults_v=5) with the old default saved: off once, logged once
        let old = Settings::from_text("defaults_v=5
mx_multicore=1
");
        assert!(!engine_from(&old).multicore, "moved to off");
        assert!(crate::health::take_events().iter().any(|(k, d)| k == "multicore_migrated" && d.contains("switched off once for live safety")), "logged");
        // saved now (defaults_v=6): the person turns it on: it stays on across restarts, and nothing moves it again
        let mut chosen = old;
        let mut e = engine_from(&chosen);
        e.multicore = true;
        chosen.mx = crate::ui_master::mixer_kv(&e);
        let text = chosen.to_text();
        assert!(text.contains("defaults_v=6") && text.contains("mx_multicore=1"), "{text}");
        let again = Settings::from_text(&text);
        assert!(engine_from(&again).multicore, "the person's own choice sticks");
        assert!(!crate::health::take_events().iter().any(|(k, _)| k == "multicore_migrated"), "never logged again");
        // an old file with off saved stays off; a file of the oldest kind (no defaults_v) with on moves too
        assert!(!engine_from(&Settings::from_text("defaults_v=5
mx_multicore=0
")).multicore);
        assert!(!engine_from(&Settings::from_text("four_decks=1
mx_multicore=1
")).multicore);
    }

}

#[cfg(test)]
mod stems_motion_tests {
    use super::stems_in_motion;

    #[test]
    fn a_detached_live_job_keeps_the_busy_tier() {
        assert!(!stems_in_motion(false, false, false), "nothing running: the screen may rest");
        assert!(stems_in_motion(false, false, true), "a job that left its deck is still making stems");
        assert!(stems_in_motion(true, false, false) && stems_in_motion(false, true, false));
        let s = crate::screen_rate::Sources { stems: stems_in_motion(false, false, true), ..Default::default() };
        assert!(s.any(), "and it keeps the screen out of the one-frame-a-second tick");
    }
}

#[cfg(test)]
mod end_notice_text_tests {
    use super::*;

    #[test]
    fn the_notice_says_what_to_do_and_the_event_is_throttled_to_once_a_second() {
        assert_eq!(end_notice_text("A"), "Deck A: End of the track: press CUE, move the playhead or load a track");
        let t0 = std::time::Instant::now();
        // deck 3 only: the other tests use no throttle
        assert!(end_event_due(3, t0));
        assert!(!end_event_due(3, t0 + std::time::Duration::from_millis(500)), "a second press within a second: the message shows, the log line does not");
        assert!(end_event_due(3, t0 + std::time::Duration::from_millis(1200)));
        assert!(end_event_due(2, t0), "another deck has its own clock");
    }
}
