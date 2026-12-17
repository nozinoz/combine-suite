use super::*;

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
    pub(crate) pan_ok: bool,    pub pan_on: bool,
    /// The L / R crossfader assign buttons in the channel.
    pub xf_assign: bool,
    /// The crossfader row (crossfader, auto-fade, headphone knobs, AUX, curve).
    pub xfader_row: bool,
    pub xfader_on: bool,
    /// HV-291: the outer column (Filter, FX, Key, Cue, Pan) is shown; GAIN moves to the inner column when it is not.
    pub(crate) outer: bool,}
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
pub(crate) static CLOSE_REASON: Mutex<Option<String>> = Mutex::new(None);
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
            let eh = n > 4;
            a.deck_bank_eh = eh;
            a.hybrid_bar_open = eh;
            a.hybrid_collapsed = false;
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
pub(crate) fn ui_frames_tick() {    use std::sync::Mutex;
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

