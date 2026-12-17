//! Header (manual 629-689), Master Control panel (726-783), AUDIO RECORDER (905-929) and LOOP
//! RECORDER (931-953) panels, the about screen, tooltips / show-value / fullscreen switches and
//! Input Aux. The mixer's settings lines (mx_*) are written and read here too.

use std::time::Instant;

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::app::{App, LAYOUTS, Layout, deck_name};
use crate::engine::{CLOCK_STEP_BPM, Engine, NDECKS, knob_db, master_name};
use crate::looprec::{self, LoopRec};
use crate::mixer::{self, LimiterType};
use crate::rt::{Cmd, LrOp};
use crate::sys::{self, AudioKind};
use crate::ui_controller::{Hub, LinkState};
use crate::wave::fmt_time;
use crate::widgets::*;

/// Deck header warnings stay this long (**estimated**).
const WARN_SECS: f64 = 4.0;
/// Clock TAP: taps more than this apart start again (**estimated**, as the deck's TAP).
const TAP_GAP: f64 = 2.0;
/// HV-075: the External Input clips at this level (after GAIN), and CLIP stays lit this long.
const CLIP_AT: f32 = 0.999;
const CLIP_HOLD_SECS: f64 = 2.0;

/// HV-075: the External Input's level for the recorder display, in dBFS.
fn in_dbfs_text(peak: f32) -> String {
    if peak < 1e-5 { "In  -inf dBFS".into() } else { format!("In  {:.1} dBFS", 20.0 * peak.log10()) }
}

#[derive(Default)]
pub struct MasterUi {
    /// Maximize Browser (header button).
    pub browser_max: bool,
    /// The screen layout while Maximize Browser shows the Browser layout.
    pub real_layout: Option<Layout>,
    pub fullscreen: bool,
    started: bool,
    tooltips_applied: Option<bool>,
    pub about: bool,
    /// HV-114: the list of earlier Loop Recorder loops (open it with `loops.open = true`)
    pub loops: crate::ui_loop_list::LoopListState,
    /// HV-114: the Loop Recorder's state at the last frame (to see the first pass end), the copies of finished loops asked
    /// for (tag, tempo, beats, source, rate) and the ones that came back, to be saved.
    lr_prev: Option<looprec::State>,
    /// HV-156: each Loop Deck loop's state at the last frame (deck * LANES + loop), to see its first pass end
    lane_prev: Vec<Option<looprec::State>>,
    /// HV-156 (sizes): each Loop Deck's panel state (size, selected row, names)
    pub lview: [crate::loopdeck::LoopView; 4],
    /// HV-156 (layout): each deck slot's height as it was last drawn (kept across frames: the Large view of deck A needs deck C's, which is drawn after A)
    pub slot_h: [f32; 4],
    /// HV-156 (layout): a request made in the frame to enter the 4-deck layout for Large (true); leaving Large changes no layout
    pub layout_req: Option<bool>,
    /// HV-156 (delete undo): when each deleted loop was first seen kept (0: none), and whether its release was already asked for
    kept_seq: [[u64; 8]; 4],
    kept_rel: [[bool; 8]; 4],
    kept_counter: u64,
    lr_saves: Vec<(u64, f64, u32, String, u32, Option<u8>)>,
    pub saved_bufs: Vec<(u64, Vec<[f32; 2]>)>,
    lr_tag: u64,
    lr_dub_seq: u32,
    /// HV-155: the loop's output as last logged (a line at the start and at each change).
    lr_out_logged: Option<String>,
    lr_lvl_seq: u32,
    /// The source's level over the loop's bars (rms dBFS of what the Loop Recorder recorded), for the `loop_level` line.
    lr_src_db: f32,
    /// the stored loop the Loop Recorder holds (saved from it or loaded into it): deleting it from the list clears the recorder
    lr_origin: Option<String>,
    /// Master Clock tempo being typed (double-click on the display).
    pub clock_edit: Option<String>,
    clock_taps: Vec<f64>,
    /// Input Aux stream and the device it has open.
    aux_stream: Option<cpal::Stream>,
    aux_open: Option<String>,
    pub aux_status: String,
    pub inputs: Vec<String>,
    /// Deck Header Warnings.
    pub deck_warn: [Option<(String, Instant)>; NDECKS],
    /// Layout Manager: selected row and the Change Name field.
    pub lm_sel: usize,
    pub lm_name: String,
    /// The Change Name field has been filled with the selected layout's name once (LAY-002).
    pub lm_name_set: bool,
    pub(crate) battery: Option<sys::Battery>,
    /// The line under the Layout Manager after a layout is picked ("✓ Vinyl home: 2 decks, Full record.").
    pub(crate) lm_status: String,
    pub(crate) battery_at: Option<Instant>,
    /// VMX-027: a channel's source button reads PHONO after a click and LINE after the next (a label: Harvesta has no phono input).
    pub(crate) vmx_phono: [bool; 4],
    /// Gain reduction shown on the Maximizer page, dB.
    pub gr_db: f32,
    /// Master Clock tempo kept for the next start (see `ClockMemo`).
    pub clock_memo: ClockMemo,
}

/// The Master Clock tempo is kept for the next start (Traktor comes back at the last master tempo,
/// `Status.Master Tempo`). It is saved with the settings when it has settled on a new value for
/// `CLOCK_SAVE_SETTLE` seconds, so a tempo ramp does not write the file every frame, and when the
/// program closes.
#[derive(Default)]
pub struct ClockMemo {
    saved: Option<f64>,
    seen: f64,
    since: f64,
}

pub const CLOCK_SAVE_SETTLE: f64 = 1.0;

impl ClockMemo {
    /// Once per frame with the clock tempo and the time in seconds; true when the settings are to be
    /// saved. The first call only learns the tempo that was loaded.
    pub fn step(&mut self, clock: f64, now: f64) -> bool {
        let Some(saved) = self.saved else {
            (self.saved, self.seen, self.since) = (Some(clock), clock, now);
            return false;
        };
        if (clock - self.seen).abs() > 1e-6 {
            (self.seen, self.since) = (clock, now);
            return false;
        }
        if (clock - saved).abs() >= 5e-4 && now - self.since >= CLOCK_SAVE_SETTLE {
            self.saved = Some(clock);
            return true;
        }
        false
    }
}

// ---- settings lines ----------------------------------------------------------------------------

pub fn mixer_kv(e: &Engine) -> Vec<(String, String)> {
    let b = |v: bool| if v { "1" } else { "0" }.to_string();
    let lr = &e.looprec;
    vec![
        ("mx_filter".to_string(), e.filter_type.name().to_string()),
        ("mx_autogain".into(), b(e.autogain)),
        ("mx_limiter".into(), b(e.limiter_on)),
        ("mx_limiter_type".into(), e.limiter_type.index().to_string()),
        ("mx_headroom".into(), format!("{}", e.headroom_db)),
        ("mx_headroom_meters".into(), b(e.headroom_meters)),
        ("mx_meter_post".into(), b(e.meter_post_fader)),
        ("mx_max_boost".into(), format!("{:.2}", e.max_boost_db)),
        ("mx_max_ceiling".into(), format!("{:.2}", e.max_ceiling_db)),
        ("mx_max_release".into(), e.max_release.to_string()),
        ("mx_master_mono".into(), b(e.master_mono)),
        ("mx_monitor_mono".into(), b(e.monitor_mono)),
        // Output Routing: Mixing Mode and the channel pairs (also remembered per device)
        ("mx_mixing".into(), e.mixing.key().to_string()),
        ("mx_outputs".into(), e.outputs.encode()),
        // Mixer > External Mixing Mode
        ("mx_ext_master_vol".into(), b(e.ext.master_vol)),
        ("mx_ext_eq_gain".into(), b(e.ext.eq_gain)),
        ("mx_ext_mixer_fx".into(), b(e.ext.mixer_fx)),
        ("mx_ext_autogain".into(), b(e.ext.autogain)),
        ("mx_ext_limiter".into(), b(e.ext.limiter)),
        ("mx_ext_limiter_type".into(), e.ext.limiter_type.index().to_string()),
        ("mx_ext_headroom".into(), format!("{}", e.ext.headroom_db)),
        ("mx_ext_headroom_meters".into(), b(e.ext.headroom_meters)),
        ("mx_lr_out".into(), e.ext.loop_output.key()),
        ("mx_rec_gain".into(), format!("{:.3}", e.rec_gain)),
        ("mx_auto_master".into(), b(e.auto_master)),
        ("mx_clock_bpm".into(), format!("{:.3}", e.clock_bpm)),
        ("mx_on_air".into(), b(e.on_air_master)),
        ("mx_lr_size".into(), lr.size.to_string()),
        ("mx_lr_decay".into(), format!("{:.0}", lr.decay)),
        ("mx_lr_source".into(), lr.source.name().to_string()),
        ("mx_lr_dw".into(), format!("{:.3}", lr.dry_wet)),
        ("mx_lr_dubsrc".into(), if lr.dub_from_main { "main".to_string() } else { "ext".to_string() }),
        ("mx_lr_gain".into(), format!("{:.1}", lr.gain_db)),
        ("mx_lr_gain_user".into(), b(lr.gain_user)),
        ("mx_lr_lat".into(), format!("{:.0}", lr.rec_latency)),
        ("mx_aux_vol".into(), format!("{:.3}", e.aux_vol)),
        // Mixer > Crossfader: Smooth .. Sharp (Preferences > Mixer > Smooth .. Sharp)
        ("mx_xf_curve".into(), format!("{:.3}", e.xf_curve)),
        ("mx_gain_view".into(), e.decks.iter().map(|d| if d.gain_view { '1' } else { '0' }).collect()),
        // Audio Setup > Sample Rate (0 = the device's own) and Built-in Soundcard fallback
        ("mx_multicore".into(), b(e.multicore)),
        // Audio Setup: driver (sound system), sample rate, latency (buffer frames, 0 = the
        // driver's own); the device name is the main_device line
        ("mx_driver_name".into(), crate::audio::driver_pref()),
        ("mx_sample_rate".into(), crate::audio::preferred_rate().to_string()),
        ("mx_latency".into(), crate::audio::preferred_buffer().to_string()),
        ("mx_fallback_dev".into(), crate::audio::fallback().unwrap_or_default()),
    ]
}

/// The Audio Setup values kept with the mixer settings (needed before the sound card opens).
pub fn apply_audio_kv(k: &str, v: &str) {
    match k {
        "mx_sample_rate" => crate::audio::set_preferred_rate(v.parse().unwrap_or(0)),
        "mx_driver_name" => crate::audio::set_driver(v),
        "mx_latency" => crate::audio::set_preferred_buffer(v.parse().unwrap_or(0)),
        "mx_fallback_dev" => crate::audio::set_fallback(if v.is_empty() { None } else { Some(v.to_string()) }),
        _ => {}
    }
}

pub fn load_mixer_kv(e: &mut Engine, k: &str, v: &str) {
    let on = v != "0";
    let f = |d: f32| v.parse::<f32>().unwrap_or(d);
    match k {
        "mx_filter" => e.filter_type = mixer::FilterType::from_name(v),
        "mx_autogain" => e.autogain = on,
        "mx_limiter" => e.limiter_on = on,
        "mx_limiter_type" => e.limiter_type = LimiterType::from_index(v.parse().unwrap_or(1)),
        "mx_headroom" => {
            let h = f(mixer::DEFAULT_HEADROOM_DB);
            e.headroom_db = mixer::HEADROOMS.iter().copied().min_by(|a, b| (a - h).abs().total_cmp(&(b - h).abs())).unwrap_or(h);
        }
        "mx_headroom_meters" => e.headroom_meters = on,
        "mx_meter_post" => e.meter_post_fader = on,
        "mx_max_boost" => {
            e.max_boost_db = f(mixer::DEFAULT_BOOST_DB).clamp(0.0, mixer::MAX_BOOST_DB);
            // HV-261 v2: a settings file that has the Boost but no ceiling (the line after it) was saved when the ceiling was fixed at -0.3 dB:
            // it keeps that sound; a new install starts at the new default
            e.max_ceiling_db = mixer::LEGACY_CEILING_DB;
        }
        "mx_max_ceiling" => e.max_ceiling_db = f(mixer::DEFAULT_CEILING_DB).clamp(mixer::MIN_CEILING_DB, 0.0),
        // the earlier two presets: 0 is Fast, 1 (Smooth) is Slow
        "mx_max_preset" => e.max_release = if v.parse::<usize>().unwrap_or(0) == 1 { mixer::REL_SLOW } else { mixer::REL_FAST },
        "mx_max_release" => e.max_release = v.parse::<u8>().unwrap_or(mixer::REL_FAST).min(mixer::REL_SLOW),
        "mx_master_mono" => e.master_mono = on,
        "mx_monitor_mono" => e.monitor_mono = on,
        // older settings: the first channel of the record pair
        "mx_rec_out" => {
            if let Ok(c) = v.parse::<u8>() {
                e.outputs.record = crate::outputs::pair(c);
            }
        }
        "mx_mixing" => e.mixing = crate::outputs::MixingMode::from_key(v),
        "mx_outputs" => {
            if let Some(m) = crate::outputs::OutputMap::decode(v) {
                e.outputs = m;
            }
        }
        "mx_ext_master_vol" => e.ext.master_vol = on,
        "mx_ext_eq_gain" => e.ext.eq_gain = on,
        "mx_ext_mixer_fx" => e.ext.mixer_fx = on,
        "mx_ext_autogain" => e.ext.autogain = on,
        "mx_ext_limiter" => e.ext.limiter = on,
        "mx_ext_limiter_type" => e.ext.limiter_type = LimiterType::from_index(v.parse().unwrap_or(1)),
        "mx_ext_headroom" => {
            let h = f(0.0);
            e.ext.headroom_db = mixer::HEADROOMS.iter().copied().min_by(|a, b| (a - h).abs().total_cmp(&(b - h).abs())).unwrap_or(h);
        }
        "mx_rec_gain" => e.rec_gain = f(0.5).clamp(0.0, 1.0),
        "mx_auto_master" => e.auto_master = on,
        "mx_clock_bpm" => e.clock_bpm = v.parse::<f64>().ok().filter(|b| b.is_finite()).unwrap_or(crate::engine::CLOCK_DEFAULT_BPM).clamp(crate::engine::CLOCK_MIN_BPM, crate::engine::CLOCK_MAX_BPM),
        "mx_on_air" => e.on_air_master = on,
        "mx_lr_size" => e.looprec.size = v.parse::<u32>().ok().filter(|s| looprec::SIZES.contains(s)).unwrap_or(looprec::DEFAULT_SIZE),
        "mx_lr_decay" => e.looprec.decay = f(looprec::DEFAULT_DECAY).clamp(0.0, 100.0),
        "mx_lr_source" => e.looprec.source = looprec::SOURCES.iter().copied().find(|s| s.name() == v).unwrap_or(looprec::Source::Main),
        "mx_lr_dubsrc" => e.looprec.dub_from_main = v == "main",
        "mx_lr_dw" => e.looprec.dry_wet = f(0.5).clamp(0.0, 1.0),
        "mx_lr_gain" => e.looprec.gain_db = f(0.0).clamp(-18.0, 18.0),
        "mx_lr_gain_user" => e.looprec.gain_user = on,
        "mx_lr_lat" => e.looprec.rec_latency = f(crate::looprec::DEFAULT_REC_LATENCY_MS).clamp(0.0, 100.0),
        "mx_aux_vol" => e.aux_vol = f(0.0).clamp(0.0, 1.0),
        "mx_xf_curve" => e.xf_curve = f(0.0).clamp(0.0, 1.0),
        "mx_ext_headroom_meters" => e.ext.headroom_meters = on,
        "mx_lr_out" => e.ext.loop_output = crate::outputs::LoopOutput::from_key(v),
        "mx_sample_rate" | "mx_fallback_dev" | "mx_driver_name" | "mx_latency" => apply_audio_kv(k, v),
        "mx_multicore" => e.multicore = on,
        "mx_gain_view" => {
            for (i, c) in v.chars().take(NDECKS).enumerate() {
                e.decks[i].gain_view = c != '0';
            }
        }
        _ => {}
    }
}

/// Reset Settings to Default for the mixer package's engine settings.
pub fn reset_mixer_settings(e: &mut Engine) {
    let fresh = Engine::new(e.out_sr);
    for (k, v) in mixer_kv(&fresh) {
        load_mixer_kv(e, &k, &v);
    }
}

/// What the key decision needs to know of one deck at the end of a loop's first pass.
#[derive(Clone, Copy, Debug)]
pub struct DeckHeard {
    pub playing: bool,
    pub key: Option<u8>,
    pub keylock: bool,
    pub shift: i32,
    pub fine: f64,
    pub speed: f64,
}

/// The key a new loop is stored with when it is a deck's own sound: the key that deck is HEARD in (not `locked_key`, the highlight
/// reference, which is none while key lock is off). None for any other loop (the detector looks), and for a deck with no known key.
pub fn inherited_loop_key(source: looprec::Source, deck_mix: bool, lock_deck: i8, decks: &[DeckHeard]) -> Option<u8> {
    let playing: Vec<bool> = decks.iter().map(|d| d.playing).collect();
    let d = decks.get(loop_source_deck(source, deck_mix, lock_deck, playing.as_slice().try_into().unwrap_or([false; NDECKS]))?)?;
    d.key.map(|k| crate::keymatch::heard_key(k, d.keylock, d.shift, d.fine, d.speed))
}

/// The deck a Loop Recorder loop is the sound of, when it is one deck's own: the main mix with a deck whose grid the loop plays on (and that
/// is playing), else exactly one deck playing. Cue, Ext and Aux loops, and a mix of several decks, are no deck's: the detector looks for their key.
pub fn loop_source_deck<const N: usize>(source: looprec::Source, deck_mix: bool, lock_deck: i8, playing: [bool; N]) -> Option<usize> {
    // the main mix, or the Ext input with "Deck mix (before the loop)" chosen (the user says the decks are what the mixer sends back)
    if !(source == looprec::Source::Main || (source == looprec::Source::Ext && deck_mix)) {
        return None;
    }
    if lock_deck >= 0 && (lock_deck as usize) < N && playing[lock_deck as usize] {
        return Some(lock_deck as usize);
    }
    let mut it = (0..N).filter(|&i| playing[i]);
    match (it.next(), it.next()) {
        (Some(d), None) => Some(d),
        _ => None,
    }
}

impl App {
    /// A warning in a deck's header (Enable Deck Header Warnings), besides the status bar.
    pub fn deck_warning(&mut self, d: usize, text: &str) {
        if d < NDECKS {
            self.mx.deck_warn[d] = Some((text.to_string(), Instant::now()));
        }
    }

    /// Per frame, before drawing: tooltips, show values, fullscreen on startup, Input Aux and
    /// the keyboard mapping.
    pub fn master_frame(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let tips = self.prefs.show_tooltips;
        if self.mx.tooltips_applied != Some(tips) {
            // the Tooltip button / Show Tooltips: no hover texts at all when off (manual 683, 1811-1819)
            let mut style = (*ctx.global_style()).clone();
            style.interaction.tooltip_delay = if tips { 0.5 } else { 1.0e9 };
            style.interaction.tooltip_grace_time = if tips { 0.2 } else { 0.0 };
            ctx.set_global_style(style);
            self.mx.tooltips_applied = Some(tips);
        }
        set_show_values(self.prefs.show_values);
        if !self.mx.started {
            self.mx.started = true;
            // a screen layout chosen at start (settings, --layout) picks its Personal Layout
            if self.prefs.layouts.current().map(|l| l.base) != Some(self.layout) {
                if let Some(i) = self.prefs.layouts.list.iter().position(|l| l.base == self.layout) {
                    self.prefs.layouts.active = i;
                    // and its settings, so one layout's do not show under another (HV-015)
                    if let Some(c) = self.prefs.layouts.current().cloned() {
                        c.apply(&mut self.prefs, &mut self.global);
                        self.sync_decks();
                    }
                }
            }
            // Switch to Fullscreen on Startup (Misc.Fullscreen.OnStartup = 0)
            if self.prefs.fullscreen_on_startup && self.shot_path.is_none() {
                self.set_fullscreen(ctx, true);
            }
        }
        if self.shot_path.is_none() {
            self.aux_step(eng);
            self.handle_keys(ctx, eng);
        }
        for w in self.mx.deck_warn.iter_mut() {
            if w.as_ref().is_some_and(|(_, t)| t.elapsed().as_secs_f64() > WARN_SECS) {
                *w = None;
            }
        }
        if self.mx.battery_at.is_none_or(|t| t.elapsed().as_secs() >= 10) {
            self.mx.battery = if crate::shotstate::hdr(1) { Some(sys::Battery { ac: false, percent: Some(9) }) } else { sys::battery() };
            self.mx.battery_at = Some(Instant::now());
        }
        // Maximizer gain-reduction meter (peak of the last frame, falling slowly)
        let gr = eng.limiters[0].take_reduction_db();
        self.mx.gr_db = gr.max(self.mx.gr_db - 0.5);
        crate::shotstate::tick(eng);
    }

    pub fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.mx.fullscreen = on;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    /// Open or close the Input Aux device when the choice changes.
    fn aux_step(&mut self, eng: &mut Engine) {
        if self.prefs.aux_device == self.mx.aux_open {
            return;
        }
        self.mx.aux_stream = None;
        self.link.send(Cmd::AuxRing(None));
        self.mx.aux_open = self.prefs.aux_device.clone();
        let Some(name) = self.prefs.aux_device.clone() else {
            self.mx.aux_status = "not connected".into();
            return;
        };
        // half a second of stereo between the input device and the engine
        let (tx, rx) = rtrb::RingBuffer::<f32>::new(eng.out_sr as usize);
        match crate::audio::start_input(&name, eng.out_sr as u32, tx) {
            Ok(s) => {
                self.mx.aux_stream = Some(s);
                self.link.send(Cmd::AuxRing(Some(rx)));
                self.mx.aux_status = format!("on {name}");
            }
            Err(e) => self.mx.aux_status = format!("could not open {name}: {e}"),
        }
    }
    /// The file the AUDIO RECORDER writes now.
    pub fn recording_path(&self) -> Option<std::path::PathBuf> {
        self.recording.as_ref().map(|r| r.path.lock().unwrap().clone())
    }
    /// Seconds recorded in this file (Source External: counted from the file's size).
    pub fn rec_seconds(&self, eng: &Engine) -> f64 {
        if self.recording.is_none() && crate::shotstate::hdr(2) {
            return 754.0;
        }
        match (&self.rec_capture, &self.recording) {
            (Some(_), Some(info)) => info.bytes.load(std::sync::atomic::Ordering::Relaxed).saturating_sub(44) as f64 / 4.0 / eng.out_sr.max(1.0) as f64,
            _ => eng.rec_frames as f64 / eng.out_sr as f64,
        }
    }
    pub fn aux_connected(&self) -> bool {
        self.mx.aux_stream.is_some()
    }

    // ---- header ---------------------------------------------------------------------------------
    //
    // Geometry and colours measured from Traktor Pro 4.4.1 (reference/visual/review.md 3.V2): 33 px
    // on #181818; the status cluster is centred, the controls sit at the right as icons.

    pub fn top_bar(&mut self, ui: &mut Ui, eng: &mut Engine) {
        let r = ui.max_rect();
        let cy = r.center().y;
        ui.painter().rect_filled(r, CornerRadius::ZERO, DECK_BG);
        // logo (HV-244d): the user's square mark (white, scaled only), its drawn box exactly the cap height of "Harvesta" (capital H, Helvetica Light)
        let pt = 17.0;
        // HV-263: the user's mono mark file nearest the drawn size (no scaling up), laid out by its measured opaque box
        let mark_file = crate::brand::mono_mark_for(crate::logo::CAP_EM * pt * ui.ctx().pixels_per_point());
        let l = crate::logo::lockup_box(mark_file.frac(), r.left() + 10.0, cy + crate::logo::CAP_EM * pt * 0.5, pt);
        let mark_tex = crate::brand::texture(ui.ctx(), mark_file.key, mark_file.bytes);
        ui.painter().image(mark_tex.id(), l.mark, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let word = ui.painter().text(l.word, Align2::LEFT_TOP, crate::logo::LOGO_WORD, crate::logo::logo_font(pt), Color32::WHITE);
        let ver = ui.painter().text(pos2(word.right() + 8.0, cy + 1.0), Align2::LEFT_CENTER, format!("v{}", env!("CARGO_PKG_VERSION")), font(10.0), grey(120));
        // a downloaded update is ready: a dot after the version
        let ready = self.updater.ready().map(|(v, _)| v);
        if ready.is_some() {
            ui.painter().circle_filled(pos2(ver.right() + 5.0, ver.top() + 2.0), 2.5, Color32::from_rgb(70, 150, 255));
        }
        let logo = Rect::from_min_max(pos2(r.left() + 6.0, r.top()), pos2(ver.right() + 8.0, r.bottom()));
        let tip = match &ready {
            Some(v) => format!("About DECKS (version {} is ready to install)", crate::update::short(v)),
            None => "About DECKS".to_string(),
        };
        if ui.interact(logo, ui.scope_id().with("logo"), Sense::click()).on_hover_text(tip).clicked() {
            self.mx.about = true;
        }
        // status cluster, centred in the window but never over the logo
        // (Traktor's cluster starts 257 px left of the window centre)
        let compact = self.rig_header_compact(r);
        // the rig header (curated board, 1000 px): the cluster hangs off the Layout box, so meter, Rig box, clock and Layout sit side by side
        let x0 = if compact { r.right() - 352.0 - 440.0 } else { (r.center().x - HDR_CLUSTER_W * 0.5 - 8.0).max(ver.right() + 16.0) };
        let vinyl = self.layout == Layout::Vinyl && !self.mx.browser_max;
        let fx_shown = !vinyl && self.prefs.show_global && !self.mx.browser_max;
        if !vinyl && !fx_shown {
            let cluster_left = if compact { x0 - 46.0 } else { x0 - 10.0 };
            let px = ver.right() + 14.0;
            if cluster_left - px >= 104.0 {
                let eh_open = self.hybrid_bar_expanded();
                let eh_act = self.hybrid_state_active();
                let eh_lbl = if eh_open { "E-H \u{25be}" } else if eh_act { "E-H \u{25b8} \u{2022}" } else { "E-H \u{25b8}" };
                let eh_r = Rect::from_min_size(pos2(px, cy - 9.5), vec2(48.0, 19.0));
                if crate::ui_main::hybrid_pill(ui, eh_r, "hdr_hybrid_eh", eh_lbl, eh_open, eh_act, DECK_BLUE)
                    .on_hover_text("Expand / collapse E-H hybrid bank, Inserts, PerfCap & Macro bar")
                    .clicked()
                {
                    self.toggle_hybrid_bar();
                }
                let fill_open = self.fill_tray_expanded();
                let fill_act = self.fill_state_active();
                let fill_lbl = if fill_open { "FILL \u{25be}" } else if fill_act { "FILL \u{25b8} \u{2022}" } else { "FILL \u{25b8}" };
                let fill_r = Rect::from_min_size(pos2(eh_r.right() + 4.0, cy - 9.5), vec2(50.0, 19.0));
                if crate::ui_main::hybrid_pill(ui, fill_r, "hdr_hybrid_fill", fill_lbl, fill_open, fill_act, FX_ORANGE)
                    .on_hover_text("Expand / collapse Drum Fill & Buildup controls")
                    .clicked()
                {
                    self.toggle_fill_tray();
                }
            }
        }
        self.header_status(ui, eng, x0, r, compact);
        self.header_controls(ui, eng, r);
    }

    /// MIDI, controller, audio, CPU, main meter, clock, battery and recording dot.
    /// With rigs and a window too narrow for the Rig box to sit right of the centred cluster: the board's packed header.
    fn rig_header_compact(&self, r: Rect) -> bool {
        // RHD-009: a window under 900 px keeps the Rig menu in the Controller Manager only
        !self.kb.rigs.list.is_empty() && r.width() >= 900.0 && r.right() - 352.0 - 165.0 <= r.center().x + HDR_CLUSTER_W * 0.5 + 8.0
    }

    fn header_status(&mut self, ui: &mut Ui, eng: &mut Engine, x0: f32, r: Rect, compact: bool) {
        let cy = r.center().y;
        let hub = Hub::global().status();
        if let Some(ms) = hub.midi_flash_ms {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(ms + 5));
        }
        // MIDI: dim without a MIDI device, lit blue while messages arrive
        // (screenshot runs only: --no-devices forces the "none" and "some missing" looks for the booth pictures)
        let shot_dev = crate::darkbooth::SHOT_DEVICES.load(std::sync::atomic::Ordering::Relaxed);
        let midi_none = hub.midi_devices.is_empty() || shot_dev != 0;
        let x1_state = match shot_dev {
            1 => LinkState::Disconnected,
            2 => LinkState::Partial,
            _ => hub.x1.state(),
        };
        let (mcol, mtip) = if hub.midi_flash_ms.is_some() {
            (DECK_BLUE, "MIDI: receiving".to_string())
        } else if midi_none {
            (grey(70), "MIDI: no MIDI input device found".to_string())
        } else {
            (grey(135), format!("MIDI input: {}", hub.midi_devices.join(", ")))
        };
        let mc = pos2(x0 + 7.75, cy);
        draw_icon(ui, mc, 8.0, "midi", mcol);
        crate::darkbooth::mark(ui.painter(), mc + vec2(9.0, 0.0), midi_none, "\u{d7}", 12.0); // HV-136: no MIDI device, a cross
        ui.interact(Rect::from_center_size(mc, vec2(22.0, 24.0)), ui.scope_id().with("midi_ind"), Sense::hover()).on_hover_text(mtip);
        // connection indicator (manual 640-642): blue when all listed controllers are connected,
        // orange when some are, unlit when none is
        let (ccol, ctip) = controller_look(x1_state, &hub.x1.name, &hub.x1.count_text(), &hub.x1.detail);
        let cc = pos2(x0 + 38.5, cy);
        draw_icon(ui, cc, 8.0, "controller", ccol);
        // HV-136: a controller lost shows "!" (only some connected) or a cross (none), when the colour is gone
        crate::darkbooth::mark(ui.painter(), cc + vec2(9.0, 0.0), x1_state != LinkState::Connected, if x1_state == LinkState::Partial { "!" } else { "\u{d7}" }, 12.0);
        ui.interact(Rect::from_center_size(cc, vec2(24.0, 24.0)), ui.scope_id().with("ctrl_ind"), Sense::hover()).on_hover_text(ctip);
        // audio: grey for an external interface, orange built-in sound card, red none
        let ok = self.audio.is_some();
        let dev = self.main_device.clone().or_else(|| self.default_device.clone()).unwrap_or_default();
        let kind = sys::audio_kind(ok, &dev);
        let acol = match kind {
            AudioKind::External => grey(177),
            AudioKind::BuiltIn => LETTER_ORANGE,
            AudioKind::None => Color32::from_rgb(220, 40, 30),
        };
        let ac = pos2(x0 + 71.0, cy);
        draw_icon(ui, ac, 8.5, "speaker", acol);
        crate::darkbooth::bad_mark(ui.painter(), ac + vec2(9.0, 0.0), kind != AudioKind::External); // HV-136: not an audio interface
        ui.interact(Rect::from_center_size(ac, vec2(20.0, 24.0)), ui.scope_id().with("audio_ind"), Sense::hover()).on_hover_text(match kind {
            AudioKind::External => format!("Audio interface: {dev} ({})", self.audio_status),
            AudioKind::BuiltIn => format!("Built-in sound card (orange): {dev} ({})", self.audio_status),
            AudioKind::None => format!("No audio interface (red): {}", self.audio_status),
        });
        // CPU: audio processing time against the buffer time; red near dropouts
        let load = crate::audio::cpu_load();
        label(ui, pos2(x0 + 96.0, r.top() + 13.0), Align2::LEFT_CENTER, "CPU", 11.0, grey(130));
        let lr = Rect::from_min_size(pos2(x0 + 96.0, r.top() + 22.0), vec2(22.0, 3.0));
        ui.painter().rect_filled(lr, CornerRadius::ZERO, grey(41));
        let lc = if load > 0.8 { Color32::from_rgb(230, 50, 30) } else if load > 0.6 { PRELISTEN } else { grey(130) };
        ui.painter().rect_filled(Rect::from_min_size(lr.min, vec2(lr.width() * load.clamp(0.0, 1.0), lr.height())), CornerRadius::ZERO, lc);
        crate::darkbooth::mark(ui.painter(), pos2(lr.right() + 2.0, r.top() + 13.0), load > 0.8, "!", 12.0); // HV-136: near dropouts
        ui.interact(lr.expand2(vec2(2.0, 12.0)), ui.scope_id().with("load"), Sense::hover()).on_hover_text(format!("CPU: audio processing load {:.0} % of the buffer time", load * 100.0));
        // main output meter: two rows of 46 dots, one dB each, the orange marker at 0 dB
        let mx = x0 + HDR_METER_X;
        let mm = eng.master_meter[0].max(eng.master_meter[1]);
        // the packed rig header has the meter 58 px wide: 12 dots of 4 dB, the same range
        let (dots, step) = if compact { (12usize, 4.0f32) } else { (HDR_DOTS, 1.0) };
        let limit = HDR_LIMIT_DOT as f32 / step;
        let mut db = 20.0 * mm.max(1e-5).log10();
        if crate::darkbooth::SHOT_FORCE_CLIP.load(std::sync::atomic::Ordering::Relaxed) {
            db = 3.0; // screenshot runs only (--clip): the meter 3 dB past 0
        }
        let lit = meter_dots(db, dots, step);
        for i in 0..dots {
            let c = if i as f32 >= limit { Color32::from_rgb(200, 50, 40) } else { grey(78) };
            let col = if i < lit { c } else { grey(41) };
            for row in [12.0, 17.0] {
                ui.painter().rect_filled(Rect::from_min_size(pos2(mx + i as f32 * 5.0, r.top() + row), vec2(4.0, 4.0)), CornerRadius::ZERO, col);
            }
        }
        let marker = Rect::from_min_size(pos2(mx + limit * 5.0 + 0.5, r.top() + 9.0), vec2(3.0, 15.0));
        // HV-136: past 0 dB the dots' red is gone in booth mode: the word says it
        crate::darkbooth::mark(ui.painter(), pos2(marker.right() + 3.0, r.top() + 6.0), lit as f32 > limit, "CLIP", 10.0);
        ui.painter().rect_filled(marker, CornerRadius::ZERO, Color32::from_rgb(0xf7, 0x95, 0x25));
        let mrect = Rect::from_min_size(pos2(mx, r.top() + 6.0), vec2(dots as f32 * 5.0, 21.0));
        ui.interact(mrect, ui.scope_id().with("main_meter"), Sense::hover()).on_hover_text("Main output level; the orange marker is 0 dBFS");
        // clock in the system's time format
        let (h, mi) = crate::library::header_clock();
        // a window too narrow for the clock to end before the Layout box leaves it out, not half of it ("9:" under the box)
        let clock_right = x0 + if compact { 431.0 } else { HDR_CLOCK_RIGHT };
        if clock_right < r.right() - 354.0 {
            label(ui, pos2(clock_right, cy + 0.5), Align2::RIGHT_CENTER, sys::time_fmt().format(h as u32, mi as u32), 14.0, grey(216));
        }
        // battery
        // the packed rig header (RigHeaderParts board): the battery sits in the left group, 40 px left of the MIDI icon; the recording dot right of the Layout box
        let br = Rect::from_min_size(if compact { pos2(x0 - 40.0, r.top() + 11.0) } else { pos2(x0 + 445.0, r.top() + 11.0) }, vec2(21.0, 12.0));
        let (bcol, btip) = match self.mx.battery {
            Some(b) => {
                let low = b.percent.is_some_and(|p| p < sys::BATTERY_LOW) && !b.ac;
                let col = if low { Color32::from_rgb(220, 40, 30) } else { grey(200) };
                let t = match b.percent {
                    Some(p) => format!("Battery {p} %{}", if b.ac { ", power supply connected" } else { "" }),
                    None => "No battery: power supply".to_string(),
                };
                (col, t)
            }
            None => (grey(60), "Battery state not available".to_string()),
        };
        ui.painter().rect_stroke(br, CornerRadius::ZERO, Stroke::new(1.0, bcol), egui::StrokeKind::Inside);
        ui.painter().rect_filled(Rect::from_min_size(pos2(br.right() + 0.5, cy - 2.5), vec2(2.5, 5.0)), CornerRadius::ZERO, bcol);
        crate::darkbooth::bad_mark(ui.painter(), pos2(br.right() + 5.0, cy), self.mx.battery.is_some_and(|b| b.percent.is_some_and(|p| p < sys::BATTERY_LOW) && !b.ac));
        let fill = self.mx.battery.and_then(|b| b.percent).unwrap_or(100) as f32 / 100.0;
        ui.painter().rect_filled(Rect::from_min_size(br.min + vec2(2.5, 2.5), vec2((br.width() - 5.0) * fill, br.height() - 5.0)), CornerRadius::ZERO, bcol);
        if self.mx.battery.is_some_and(|b| b.percent.is_some_and(|p| p < sys::BATTERY_LOW) && !b.ac) {
            // RHP-004: a warning mark on the battery itself, in every mode
            ui.painter().text(br.center() + vec2(1.0, 0.5), Align2::CENTER_CENTER, "!", font(11.0), Color32::from_rgb(255, 210, 60));
        }
        if self.mx.battery.is_some_and(|b| b.ac) {
            // power supply connected: Traktor's plug bolt over the bottom-left corner
            let c = pos2(br.left() + 3.5, br.bottom() - 1.0);
            ui.painter().circle_filled(c, 5.5, DECK_BG);
            let bolt = vec![c + vec2(1.5, -5.0), c + vec2(-2.5, 0.5), c + vec2(0.5, 0.5), c + vec2(-1.0, 5.0), c + vec2(3.0, -1.0), c + vec2(0.0, -1.0)];
            ui.painter().add(egui::Shape::convex_polygon(bolt[..3].to_vec(), bcol, Stroke::NONE));
            ui.painter().add(egui::Shape::convex_polygon(vec![bolt[2], bolt[3], bolt[4], bolt[5]], bcol, Stroke::NONE));
            ui.painter().add(egui::Shape::convex_polygon(vec![bolt[0], bolt[1], bolt[5]], bcol, Stroke::NONE));
        }
        ui.interact(br.expand(3.0), ui.scope_id().with("battery"), Sense::hover()).on_hover_text(btip);
        // recording dot: red while the AUDIO RECORDER records, with the time beside it
        let recording = self.recording.is_some() || crate::shotstate::hdr(2);
        let rc = if compact { pos2(r.right() - 352.0 + 97.0 + 10.0, cy + 0.5) } else { pos2(x0 + 489.0, cy + 0.5) };
        ui.painter().circle_filled(rc, 7.0, if recording { Color32::from_rgb(230, 30, 30) } else { grey(135) });
        let mut rr = Rect::from_center_size(rc, vec2(18.0, 18.0));
        let mut tip = "AUDIO RECORDER: lights red while recording. Click to show the Audio Recorder.".to_string();
        if recording {
            let t = fmt_time(self.rec_seconds(eng));
            // the packed rig header has no room beside the dot (Strategy's ruling): the time is in the tooltip there
            if compact {
                tip = format!("Recording {t}. {tip}");
            } else {
                let tr = ui.painter().text(pos2(rc.x + 12.0, cy), Align2::LEFT_CENTER, t, font(11.0), PLAY_RED);
                rr = rr.union(tr);
            }
        }
        let rec_resp = ui.interact(rr, ui.scope_id().with("rec_ind"), Sense::click());
        let rec_resp = if crate::shotstate::hdr(4) {
            // screenshots only (`--shot-state rec=hover`): the tooltip as it shows with the mouse over the dot
            egui::Tooltip::for_widget(&rec_resp).show(|ui| ui.label(tip.clone()));
            rec_resp
        } else {
            rec_resp.on_hover_text(tip)
        };
        if rec_resp.clicked() {
            self.global[1] = crate::app::GlobalPanel::AudioRecorder;
            self.prefs.show_global = true;
        }
    }

    /// Right side: layout menu, Maximize Browser, Preferences, Cruise, Tooltips, Fullscreen.
    fn header_controls(&mut self, ui: &mut Ui, eng: &mut Engine, r: Rect) {
        let cy = r.center().y;
        let right = r.right();
        // icon centres at Traktor's x from the right edge (its NI logo takes the last 55 px)
        let fs_on = self.mx.fullscreen;
        let fs = header_art(ui, r, "fullscreen", (297.0, 7.0), &ART_FULLSCREEN, fs_on);
        if fs.on_hover_text("Fullscreen").clicked() {
            let ctx = ui.ctx().clone();
            self.set_fullscreen(&ctx, !fs_on);
        }
        let tt = header_art(ui, r, "tooltips", (259.0, 6.0), &ART_TOOLTIP, self.prefs.show_tooltips);
        if tt.on_hover_text("Tooltips on / off").clicked() {
            self.prefs.show_tooltips = !self.prefs.show_tooltips;
            self.save_settings(eng);
        }
        let cr = header_art(ui, r, "cruise_top", (221.0, 8.0), &ART_CRUISE, self.cruise.on);
        if cr.on_hover_text("Cruise: plays the list by itself. Start a track first.").clicked() {
            self.toggle_cruise(eng);
        }
        let gear = header_art(ui, r, "settings", (187.0, 6.0), &ART_COG, self.show_settings);
        if gear.on_hover_text("Preferences").clicked() {
            self.show_settings = !self.show_settings;
            if self.show_settings {
                self.refresh_devices();
            }
        }
        let mb = header_icon(ui, pos2(right - 224.0, cy), "max_browser", "list", 7.0, self.mx.browser_max);
        if mb.on_hover_text("Maximize Browser").clicked() {
            self.mx.browser_max = !self.mx.browser_max;
        }
        // layout menu: the Personal Layouts in the Layout Manager's order (105 x 25, #323232)
        // with rigs the box says "Layout: <name>" (the Rig board), so it is a little wider, to the right (to the list icon)
        let has_rigs = !self.kb.rigs.list.is_empty() && r.width() >= 900.0;
        let lay = Rect::from_min_size(pos2(right - if has_rigs { 352.0 } else { 354.0 }, r.top() + 4.0), vec2(if has_rigs { 97.0 } else { 105.0 }, 25.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(lay));
        {
            let v = child.visuals_mut();
            for (w, fill) in [(&mut v.widgets.inactive, 50), (&mut v.widgets.hovered, 58), (&mut v.widgets.active, 58), (&mut v.widgets.open, 50)] {
                w.weak_bg_fill = grey(fill);
                w.bg_fill = grey(fill);
                w.bg_stroke = Stroke::NONE;
                w.corner_radius = CornerRadius::same(2);
                w.fg_stroke = Stroke::new(1.0, Color32::from_rgb(184, 185, 187));
            }
            // flat list: square corners, highlight #3a3a3a (review 3.V4)
            v.menu_corner_radius = CornerRadius::ZERO;
            v.selection.bg_fill = grey(0x3a);
            child.spacing_mut().interact_size.y = 25.0;
        }
        let cur = self.prefs.layouts.current().map(|l| l.name.clone()).unwrap_or_else(|| self.layout.name().to_string());
        let mut pick: Option<usize> = None;
        egui::ComboBox::from_id_salt("layout_menu")
            .width(lay.width() - 1.0)
            .truncate()
            .selected_text(cur)
            // Traktor's thin chevron instead of egui's filled triangle
            .icon(move |ui, _r, _v, _open| {
                // Traktor: a 10 x 5 px chevron 12 px from the box's right edge
                let c = pos2(lay.right() - 12.5, lay.center().y + 0.5);
                ui.painter().add(egui::Shape::line(vec![c + vec2(-4.2, -1.8), c + vec2(0.0, 2.3), c + vec2(4.2, -1.8)], Stroke::new(1.8, grey(240))));
            })
            .show_ui(&mut child, |ui| {
            for (i, l) in self.prefs.layouts.list.iter().enumerate() {
                if ui.selectable_label(i == self.prefs.layouts.active, &l.name).clicked() {
                    pick = Some(i);
                }
            }
        });
        if let Some(i) = pick {
            self.activate_layout(i, eng);
        }
        // HV-289 (Rig board): the rig in use, next to the layout menu
        // (left of the Layout box and right of the status cluster, so it covers neither the clock nor the meter; a window too narrow for that has it on the Controller Manager page only)
        let rr = Rect::from_min_size(pos2(lay.left() - if self.rig_header_compact(r) { 230.0 } else { 165.0 }, lay.top()), vec2(157.0, 25.0));
        if has_rigs {
            let mut rc = ui.new_child(egui::UiBuilder::new().max_rect(rr));
            let blue = Color32::from_rgb(0x3F, 0x85, 0xF5);
            let v = rc.visuals_mut();
            for (w, fill) in [(&mut v.widgets.inactive, blue), (&mut v.widgets.hovered, blue.gamma_multiply(1.15)), (&mut v.widgets.active, blue), (&mut v.widgets.open, blue)] {
                w.weak_bg_fill = fill;
                w.bg_fill = fill;
                w.bg_stroke = Stroke::NONE;
                w.corner_radius = CornerRadius::same(2);
                w.fg_stroke = Stroke::new(1.0, Color32::WHITE);
            }
            rc.spacing_mut().interact_size.y = 25.0;
            self.rig_menu(&mut rc);
        }
    }

    /// Switch to a Personal Layout: its screen layout and its settings.
    pub fn activate_layout(&mut self, i: usize, eng: &mut Engine) {
        // what is shown now is kept in the layout being left
        let a = self.prefs.layouts.active;
        let prefs = self.prefs.clone();
        if let Some(l) = self.prefs.layouts.list.get_mut(a) {
            l.base = self.layout;
            l.capture(&prefs, self.global);
        }
        let Some(l) = self.prefs.layouts.list.get(i).cloned() else { return };
        self.prefs.layouts.active = i;
        l.apply(&mut self.prefs, &mut self.global);
        // HV-289: a layout that holds a skin puts it on
        if let Some(s) = l.skin {
            s.apply(&mut self.vinyl);
        }
        // HV-289: a layout that holds a rig switches to its controllers
        if let Some(r) = &l.rig {
            self.rig_use_controllers(r);
        }
        self.layout = l.base;
        self.sync_decks();
        // LAY-017: one line in the status bar, "tick Vinyl home: 2 decks, Full record, Booth rig mapped." (a part the layout keeps as it is is left out)
        self.mx.lm_status = layout_status_line(&l, self.prefs.decks);
        self.message = self.mx.lm_status.clone();
        self.mx.browser_max = false;
        self.save_settings(eng);
    }

    // ---- Master Control panel -------------------------------------------------------------------

    pub fn master_panel(&mut self, ui: &mut Ui, m: Rect, eng: &mut Engine) {
        // Traktor's master panel: plain black, no border (Mixer capture)
        ui.painter().rect_filled(m, CornerRadius::from(2.0), Color32::BLACK);
        let time = ui.input(|i| i.time);
        // Positions from Traktor's panel (layouts/mixer.png, a 239x73 box at 1800, 82): SNAP a
        // 40x15 box at (5, 2); QUANT and LINK labels centred 25 px in (33.5 and 60.5 down); the
        // tempo (caps 13 px) at (116.5, 32.5); AUTO and MASTER 56x19 boxes at (63, 52) and (121, 52);
        // MAIN a 17.5 px knob at (213.5, 20.5), its label and LIMITER / BOOST under it (7 px caps).
        let small = 7.0 / 0.693;
        // (1) SNAP (a blue box when on), (8) QUANT (a text label, blue when on) (manual 742-743, 762-765)
        let sn = sub(m, 5.0, 2.0, 40.0, 15.0);
        let qn = Rect::from_center_size(pos2(m.left() + 25.0, m.top() + 33.5), vec2(40.0, 15.0));
        let mut changed = false;
        if deck_btn_up(ui, sn, "snap", "SNAP", eng.snap, DeckBtn::Lit, DECK_BLUE, small, DECK_BTN_TEXT, 0.0).tip("Snap", "Cue points and loops are set to the closest beat.").clicked() {
            eng.snap = !eng.snap;
            changed = true;
        }
        let qresp = ui.interact(qn, ui.scope_id().with("quant"), Sense::click());
        let qc = if eng.quant { crate::darkbooth::lit(DECK_BLUE) } else if qresp.hovered() { Color32::WHITE } else { grey(0xb4) };
        label(ui, qn.center(), Align2::CENTER_CENTER, "QUANT", small, qc);
        if qresp.tip("Quant", "Jumps to cue points, loops and beat jumps keep the beat.").clicked() {
            eng.quant = !eng.quant;
            changed = true;
        }
        // LINK (Ableton Link) is not implemented yet: shown greyed, as a tracked gap (review 2.V7).
        // The LFO RESET of the old panel (manual 7735-7739) is in the clock display's context menu.
        let lr = Rect::from_center_size(pos2(m.left() + 25.0, m.top() + 60.5), vec2(40.0, 12.0));
        let lresp = ui.interact(lr, ui.scope_id().with("link"), Sense::hover());
        label(ui, lr.center(), Align2::CENTER_CENTER, "LINK", small, grey(0x55));
        lresp.tip("Link", "Tempo sync with other Link applications. Not part of Harvesta yet.");
        // (2) MASTER CLOCK tempo display; hover shows TAP, Bend, Tempo Up / Down, TICK
        // the tempo on the panel's black, no box (the hover controls appear in this area)
        let cb = Rect::from_min_max(pos2(m.left() + 63.0, m.top() + 18.0), pos2(m.left() + 177.0, m.top() + 50.0));
        let resp = ui.interact(cb, ui.scope_id().with("clock_box"), Sense::click());
        let hover = ui.rect_contains_pointer(cb.expand(2.0));
        let bpm = eng.master_bpm();
        let src = master_name(eng.master_deck);
        if let Some(text) = self.mx.clock_edit.as_mut() {
            let er = Rect::from_center_size(pos2(cb.center().x, cb.top() + 12.0), vec2(cb.width() - 10.0, 16.0));
            let te = ui.put(er, egui::TextEdit::singleline(text).font(font(12.0)).align(egui::Align2::CENTER_CENTER));
            te.request_focus();
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if te.lost_focus() || enter {
                if let Ok(v) = text.trim().replace(',', ".").parse::<f64>() {
                    eng.set_clock_bpm(v);
                    changed = true;
                }
                self.mx.clock_edit = None;
            }
        } else {
            // regular-weight digits like Traktor's Master Clock (13 px tall)
            ui.painter().text(pos2(m.left() + 116.5, m.top() + 34.0), Align2::CENTER_CENTER, format!("{bpm:.2}"), tempo_font(13.0), Color32::WHITE);
        }
        let _ = src;
        if resp.double_clicked() {
            self.mx.clock_edit = Some(format!("{bpm:.2}"));
        }
        let cresp = resp.tip("Master clock", "The tempo of the Master Clock. Double-click to type a tempo; right-click to reset the FX LFOs.");
        egui::Popup::context_menu(&cresp).show(|ui| {
            if ui.button("Reset FX LFOs").on_hover_text("Restart the LFOs of all FX units at their highest point").clicked() {
                eng.fx.lfo_reset_all();
                ui.close();
            }
        });
        if hover && self.mx.clock_edit.is_none() {
            // further Master Clock controls (manual 767-783)
            let row = cb.bottom() - 9.0;
            let b = |x: f32, w: f32| Rect::from_min_size(pos2(x, row - 6.0), vec2(w, 12.0));
            let tap = b(cb.left() + 2.0, 24.0);
            if flat(ui, tap, "clock_tap", "TAP", false, DECK_BLUE).on_hover_text("TAP: tap in the Master Clock tempo").clicked() {
                self.clock_tap(time, eng);
            }
            let tick = b(cb.left() + 28.0, 24.0);
            if flat(ui, tick, "clock_tick", "TICK", eng.clock_tick, DECK_BLUE).on_hover_text("Metronome: a beat tick from the Master Clock").clicked() {
                eng.clock_tick = !eng.clock_tick;
            }
            let bd = b(cb.right() - 50.0, 11.0);
            let bu = b(cb.right() - 38.0, 11.0);
            let (rd, _, _) = hold_btn(ui, bd, "clock_bd", "@left", false, DECK_BLUE);
            let (ru, _, _) = hold_btn(ui, bu, "clock_bu", "@right", false, DECK_BLUE);
            eng.clock_bend = if rd.is_pointer_button_down_on() {
                -1.0
            } else if ru.is_pointer_button_down_on() {
                1.0
            } else {
                0.0
            };
            let td = b(cb.right() - 25.0, 11.0);
            let tu = b(cb.right() - 13.0, 11.0);
            if flat(ui, td, "clock_dn", "-", false, grey(80)).on_hover_text("Master Clock tempo down").clicked() {
                eng.set_clock_bpm(eng.clock_bpm - CLOCK_STEP_BPM);
                changed = true;
            }
            if flat(ui, tu, "clock_up", "+", false, grey(80)).on_hover_text("Master Clock tempo up").clicked() {
                eng.set_clock_bpm(eng.clock_bpm + CLOCK_STEP_BPM);
                changed = true;
            }
        } else {
            eng.clock_bend = 0.0;
        }
        // (6) AUTO and (5) MASTER
        let au = sub(m, 63.0, 52.0, 56.0, 19.0);
        let ma = sub(m, 121.0, 52.0, 56.0, 19.0);
        if lit_box(ui, au, "auto_master", "AUTO", eng.auto_master, DECK_BLUE, 9.0 / 0.693)
            .tip("Auto", "A deck is picked as tempo master by itself; the Master Clock takes over when nothing plays.")
            .clicked()
        {
            eng.auto_master = !eng.auto_master;
            changed = true;
        }
        if lit_box(ui, ma, "clock_master", "MASTER", eng.master_deck.is_none(), DECK_BLUE, 9.0 / 0.693)
            .tip("Master", "The Master Clock is the tempo master; synced decks follow its tempo.")
            .clicked()
        {
            eng.clock_as_master();
            changed = true;
        }
        // (3) MAIN knob and (4) LIMITER / BOOST (review 2.V7: BOOST with the Maximizer)
        let kc = pos2(m.left() + 213.5, m.top() + 20.5);
        label(ui, pos2(m.left() + 213.5, m.top() + 43.7), Align2::CENTER_CENTER, "MAIN", small, grey(0x8b));
        knob(ui, kc, 17.5, "main", &mut eng.master_vol, 0.5, "", DECK_BLUE, false).knob_tip(
            "Main knob",
            "Adjusts the level of the main output. Double-click to reset.",
            format!("{:+.1} dB", knob_db(eng.master_vol)),
        );
        let lr = Rect::from_center_size(pos2(m.left() + 213.5, m.top() + 60.5), vec2(46.0, 12.0));
        let lresp = ui.interact(lr, ui.scope_id().with("limiter"), Sense::click());
        if lresp.hovered() {
            ui.painter().rect_filled(lr, CornerRadius::from(1.0), DECK_BTN_HOVER);
        }
        // the limiter of the mixing mode in use; the label reads BOOST when it is the Maximizer
        // (manual 747-750)
        let ext = eng.mixing == crate::outputs::MixingMode::External;
        let (lim_on, lim_t) = eng.active_limiter();
        let (name, title) = if lim_t == LimiterType::Maximizer { ("BOOST", "Boost") } else { ("LIMITER", "Limiter") };
        label(ui, lr.center(), Align2::CENTER_CENTER, name, small, if *lim_on { FX_ORANGE } else { grey(0x6a) });
        let what = if ext { "The limiter of each deck output on / off (Preferences > Mixer)." } else { "The limiter of the main output on / off (Preferences > Mixer)." };
        if lresp.tip(title, what).clicked() {
            *lim_on = !*lim_on;
            changed = true;
        }
        if changed {
            self.save_settings(eng);
        }
    }

    /// TAP on the Master Clock: the tempo of the last taps (as the deck's TAP).
    pub fn clock_tap(&mut self, now: f64, eng: &mut Engine) {
        if self.mx.clock_taps.last().is_some_and(|&t| now - t > TAP_GAP) {
            self.mx.clock_taps.clear();
        }
        self.mx.clock_taps.push(now);
        if self.mx.clock_taps.len() > 8 {
            self.mx.clock_taps.remove(0);
        }
        if let Some(b) = crate::grid::tap_bpm(&self.mx.clock_taps) {
            if eng.master_deck.is_some() && eng.auto_master {
                // tapping a tempo makes the clock the tempo master
                eng.clock_as_master();
            }
            eng.set_clock_bpm(b);
        }
    }

    // ---- AUDIO RECORDER ---------------------------------------------------------------------------

    /// AUDIO RECORDER panel (manual 905-929, review 3.V7): the broadcast and record buttons stacked
    /// on the left, the GAIN knob, a "Not Rec." display with the L / R meters under it, CUT.
    pub fn audio_recorder_panel(&mut self, ui: &mut Ui, fr: Rect, eng: &mut Engine) {
        ui.painter().rect_filled(fr, CornerRadius::from(2.0), grey(24));
        label(ui, pos2(fr.left() + 10.0, fr.top() + 9.0), Align2::LEFT_CENTER, "AUDIO  RECORDER", 9.0, grey(160));
        let recording = self.recording.is_some();
        // broadcast (not built) above the record button
        let bc = Rect::from_min_size(pos2(fr.left() + 10.0, fr.top() + 20.0), vec2(30.0, 20.0));
        ui.add_enabled_ui(false, |ui| {
            flat(ui, bc, "ar_cast", "((•))", false, SELECT_BLUE);
        });
        ui.interact(bc, ui.scope_id().with("ar_cast_tip"), Sense::hover()).on_hover_text(format!("Broadcasting is not part of DECKS v{}", crate::version()));
        let rb = Rect::from_min_size(pos2(fr.left() + 10.0, fr.top() + 44.0), vec2(30.0, 22.0));
        if flat(ui, rb, "ar_rec", "●", recording, Color32::from_rgb(190, 30, 30)).on_hover_text("Record: starts and stops recording into the recordings folder").clicked() {
            self.toggle_recording(eng);
        }
        // HV-075: with Source External the right half goes up to +24 dB
        let ext = self.prefs.rec_external;
        let gain_db = if ext { crate::engine::rec_ext_db(eng.rec_gain) } else { knob_db(eng.rec_gain) };
        knob(ui, pos2(fr.left() + 62.0, fr.top() + 29.0), 11.0, "ar_gain", &mut eng.rec_gain, 0.5, "GAIN", HOTCUE_BLUE, false)
            .value_tip(format!("Recording gain {gain_db:+.1} dB"));
        // display: file size and recorded time, "Not Rec." while idle
        let dx = fr.left() + 90.0;
        let dw = (fr.width() - 90.0 - 62.0).max(80.0);
        let (size, t) = match &self.recording {
            Some(info) => {
                let bytes = info.bytes.load(std::sync::atomic::Ordering::Relaxed);
                (format!("{:.1} MB", bytes as f64 / 1048576.0), fmt_time(self.rec_seconds(eng)))
            }
            None => ("Not Rec.".to_string(), String::new()),
        };
        // Source External: the meter shows the input (the engine's shows its own record bus)
        let ext_meter = self.rec_capture.is_some().then(|| {
            let g = crate::engine::rec_ext_gain(eng.rec_gain);
            crate::recorder::set_capture_gain(g);
            let id = ui.scope_id().with("ar_in_meter");
            let peak = crate::recorder::capture_peak() * g;
            let m = peak.max(ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0) * 0.85);
            ui.data_mut(|d| d.insert_temp(id, m));
            // HV-075: a sample at full scale lights CLIP for a while
            let cid = ui.scope_id().with("ar_in_clip");
            let now = ui.input(|i| i.time);
            if peak >= CLIP_AT {
                ui.data_mut(|d| d.insert_temp(cid, now));
            }
            let clipped = ui.data(|d| d.get_temp::<f64>(cid)).is_some_and(|t| now - t < CLIP_HOLD_SECS);
            (m, clipped)
        });
        let dr = Rect::from_min_size(pos2(dx, fr.top() + 18.0), vec2(dw, 24.0));
        ui.painter().rect_filled(dr, CornerRadius::from(1.0), grey(14));
        let clip = ui.painter().with_clip_rect(dr);
        if recording {
            clip.text(pos2(dr.left() + 6.0, dr.center().y), Align2::LEFT_CENTER, size, font(11.0), PLAY_RED);
            clip.text(pos2(dr.right() - 6.0, dr.center().y), Align2::RIGHT_CENTER, t, font(11.0), Color32::WHITE);
        } else {
            clip.text(dr.center(), Align2::CENTER_CENTER, size, font(11.0), Color32::WHITE);
        }
        // HV-075: the External Input's level in dBFS (after GAIN), or CLIP
        if let Some((m, clipped)) = ext_meter {
            let (txt, col) = if clipped { ("CLIP".to_string(), Color32::from_rgb(230, 60, 30)) } else { (in_dbfs_text(m), grey(170)) };
            clip.text(dr.center(), Align2::CENTER_CENTER, txt, font(9.0), col);
        }
        let split = self.prefs.rec_split_mb;
        // HV-031: where the file goes, and a click opens its folder
        let file = self.recording_path().or_else(|| self.last_recording.clone()).unwrap_or_else(|| self.rec_dir());
        let disp_tip = format!("File size and recorded time. A file is split at {split} MB (Preferences > Mix Recorder).\n{}\nClick: open the folder.", file.to_string_lossy());
        if ui.interact(dr, ui.scope_id().with("ar_disp"), Sense::click()).on_hover_text(disp_tip).clicked() {
            self.open_recordings_folder();
        }
        // L / R meters under the display
        for (c, y) in [(0usize, fr.top() + 49.0), (1, fr.top() + 58.0)] {
            label(ui, pos2(dx - 6.0, y + 2.0), Align2::CENTER_CENTER, if c == 0 { "L" } else { "R" }, 8.0, grey(150));
            let db = 20.0 * ext_meter.map_or(eng.rec_meter[c], |(m, _)| m).max(1e-5).log10();
            let lit = ((db + 36.0) / 42.0).clamp(0.0, 1.0);
            let segs = 48;
            let sw = dw / segs as f32;
            for i in 0..segs {
                let sr = Rect::from_min_size(pos2(dx + i as f32 * sw, y), vec2((sw - 1.0).max(1.0), 4.0));
                let on = (i as f32 / segs as f32) < lit;
                let col = if i >= segs - 4 { Color32::from_rgb(230, 60, 30) } else if i >= segs - 12 { Color32::from_rgb(230, 170, 40) } else { HOTCUE_BLUE };
                ui.painter().rect_filled(sr, CornerRadius::ZERO, if on { col } else { grey(40) });
            }
        }
        let cut = Rect::from_min_size(pos2(fr.right() - 52.0, fr.top() + 48.0), vec2(42.0, 15.0));
        if flat(ui, cut, "ar_cut", "CUT", false, SELECT_BLUE).on_hover_text("CUT: saves the file so far and goes on seamlessly in a new file").clicked() && recording {
            self.cut_recording(eng);
        }
    }

    // ---- LOOP RECORDER ----------------------------------------------------------------------------

    /// LOOP RECORDER panel (manual 931-953, review 3.V7), drawn from Traktor 4.4.1's capture (Extended
    /// layout, 02-main-4decks-loaded.png): DRY/WET, a display of four beat cells with the length in
    /// beats (filled by the progress), SIZE and DEL / UNDO / REDO on one row, then the SOURCE drop-down,
    /// Record and Play. `fr` is the whole panel (361 px wide, the section's full height); the
    /// coordinates below are Traktor's, counted from the panel's top left.
    pub fn loop_recorder_panel(&mut self, ui: &mut Ui, fr: Rect, eng: &mut Engine) {
        ui.painter().rect_filled(fr, CornerRadius::ZERO, grey(0x1b));
        // the panel's right edge is a 1 px black line
        ui.painter().rect_filled(Rect::from_min_size(pos2(fr.right(), fr.top()), vec2(1.0, fr.height())), CornerRadius::ZERO, grey(3));
        label(ui, pos2(fr.left() + 13.0, fr.top() + 10.0), Align2::LEFT_CENTER, "LOOP  RECORDER", 10.5, grey(141));
        let sr = eng.out_sr;
        let bpm = eng.master_bpm();
        let aux = self.aux_connected();
        let external = eng.mixing == crate::outputs::MixingMode::External;
        let (eng_out_sel, eng_out_map) = (eng.ext.loop_output, eng.outputs);
        let lr: &mut LoopRec = &mut eng.looprec;
        // HV-155: the loop shares a deck's mixer channel: that deck's fader is the loop's too
        if external {
            if let Some(d) = crate::outputs::loop_shared_deck(eng_out_sel, &eng_out_map, lr.lock_deck) {
                let wr = Rect::from_min_size(pos2(fr.left() + 240.0, fr.top() + 3.0), vec2(120.0, 15.0));
                let w = ui.interact(wr, ui.scope_id().with("lr_shared"), Sense::hover());
                label(ui, pos2(wr.left(), wr.center().y), Align2::LEFT_CENTER, format!("SHARES DECK {}", deck_name(d)), 9.5, Color32::from_rgb(220, 120, 30));
                w.on_hover_text(format!("The loop plays on deck {}'s mixer channel: that channel's fader, EQ and mute also act on the loop. Preferences > Output Routing > Loop Recorder output can give it its own channel.", deck_name(d)));
            }
        }
        // HV-147: the deck the loop plays on (its tempo and beat grid), or the Master Clock; click to change it
        {
            let (txt, col, tip) = lock_text(lr.lock_deck, lr.lock_lost);
            let lk = Rect::from_min_size(pos2(fr.left() + 118.0, fr.top() + 3.0), vec2(118.0, 15.0));
            let lresp = ui.interact(lk, ui.scope_id().with("lr_lock"), Sense::click());
            label(ui, pos2(lk.left() + 2.0, lk.center().y), Align2::LEFT_CENTER, txt, 9.5, if lresp.hovered() { Color32::WHITE } else { col });
            egui::Popup::menu(&lresp.on_hover_text(tip)).show(|ui| {
                if ui.selectable_label(lr.lock_deck < 0, "Master Clock").clicked() {
                    self.link.send(Cmd::LoopOp(LrOp::Lock(-1)));
                }
                for d in 0..NDECKS {
                    if ui.selectable_label(lr.lock_deck == d as i8, format!("Deck {}", deck_name(d))).clicked() {
                        self.link.send(Cmd::LoopOp(LrOp::Lock(d as i8)));
                    }
                }
            });
        }
        knob(ui, pos2(fr.left() + 30.25, fr.top() + 47.5), 17.5, "lr_dw", &mut lr.dry_wet, 0.5, "DRY/WET", HOTCUE_BLUE, true)
            .value_tip(format!("DRY/WET {:.0} %", lr.dry_wet * 100.0));
        // GAIN: the loop's playback level, -18 .. +18 dB (centre 0 dB = as recorded)
        lr.gain_db = looprec::default_gain_db(external, lr.gain_user, lr.gain_db);
        let mut gv = lr.gain_db / 36.0 + 0.5;
        knob(ui, pos2(fr.left() + 78.0, fr.top() + 47.5), 11.0, "lr_gain", &mut gv, 0.5, "GAIN", HOTCUE_BLUE, true).value_tip(format!("GAIN {:+.1} dB
With External mixing the loop's GAIN starts at +2.5 dB to match a mixer with faders and EQs open; adjust the GAIN dial (-18...+18 dB) for your rig.", (gv - 0.5) * 36.0));
        let turned = ((gv - 0.5) * 36.0 * 2.0).round() / 2.0;
        if (turned - lr.gain_db).abs() > 1e-3 {
            lr.gain_user = true;
            lr.gain_db = turned;
        }
        let btn = grey(0x33);
        let btn_hover = grey(0x40);
        // display: four beat cells between 1 px #3e3d3c ticks, 32 px apart; the progress fills from the left
        let disp = sub(fr, 108.0, 34.0, 129.0, 16.0);
        let col = match lr.state {
            looprec::State::Recording => Color32::from_rgb(220, 40, 30),
            looprec::State::Armed => Color32::from_rgb(220, 120, 30),
            _ if lr.overdub => Color32::from_rgb(220, 120, 30),
            _ => HOTCUE_BLUE,
        };
        if lr.progress() > 0.0 {
            let filled = Rect::from_min_size(disp.min, vec2(disp.width() * lr.progress(), disp.height()));
            ui.painter().rect_filled(filled, CornerRadius::ZERO, col.gamma_multiply(if lr.state == looprec::State::Recording { 0.55 } else { 0.3 }));
        }
        for i in 0..5 {
            ui.painter().rect_filled(Rect::from_min_size(pos2(disp.left() + 32.0 * i as f32, disp.top()), vec2(1.0, 16.0)), CornerRadius::ZERO, grey(0x3e));
        }
        label(ui, pos2(disp.left() + 64.5, disp.center().y - 2.0), Align2::CENTER_CENTER, format!("{}", lr.size), 12.5, Color32::WHITE);
        let secs = lr.seconds(sr);
        if secs > 0.0 {
            label(ui, pos2(disp.right() - 4.0, disp.bottom() - 3.0), Align2::RIGHT_CENTER, format!("{secs:.1} s"), 8.0, grey(170));
        }
        // SIZE
        let sz = sub(fr, 241.0, 33.0, 36.0, 19.0);
        let sresp = ui.interact(sz, ui.scope_id().with("lr_size"), Sense::click());
        ui.painter().rect_filled(sz, CornerRadius::from(2.0), if sresp.hovered() { btn_hover } else { btn });
        label(ui, sz.center(), Align2::CENTER_CENTER, "SIZE", 10.5, grey(0xa0));
        egui::Popup::menu(&sresp.on_hover_text("SIZE: length of the recording in beats of the Master Clock")).show(|ui| {
            for s in looprec::SIZES {
                if ui.selectable_label(lr.size == s, format!("{s} beats")).clicked() {
                    lr.size = s;
                }
            }
        });
        // DEL always clears the loop (to Empty, so a new one can be recorded) and ends an overdub; UNDO / REDO is its own
        // button (rc.60: with one shared button the label turned into UNDO after any overdub and the recorder could not
        // be cleared with a click)
        let (can_del, undo_label, can_undo) = loop_buttons(lr.state, lr.has_undo, lr.has_redo);
        let del = sub(fr, 282.0, 33.0, 36.0, 19.0);
        let dresp = ui.interact(del, ui.scope_id().with("lr_del"), Sense::click());
        ui.painter().rect_filled(del, CornerRadius::from(2.0), if dresp.hovered() && can_del { btn_hover } else { btn });
        label(ui, del.center(), Align2::CENTER_CENTER, "DEL", 10.5, if can_del { grey(0xa0) } else { grey(0x55) });
        let dresp = dresp.on_hover_text("DEL clears the Loop Recorder (any overdub ends); then Record makes a new loop");
        if dresp.clicked() && can_del {
            self.link.send(Cmd::LoopOp(LrOp::Delete));
        }
        let un = sub(fr, 324.0, 56.0, 36.0, 19.0);
        let uresp = ui.interact(un, ui.scope_id().with("lr_undo"), Sense::click());
        ui.painter().rect_filled(un, CornerRadius::from(2.0), if uresp.hovered() && can_undo { btn_hover } else { btn });
        label(ui, un.center(), Align2::CENTER_CENTER, undo_label, 10.5, if can_undo { grey(0xa0) } else { grey(0x55) });
        if uresp.on_hover_text("UNDO the last overdub, then REDO it").clicked() && can_undo {
            self.link.send(Cmd::LoopOp(LrOp::UndoRedo));
        }
        // LIST: the loops recorded before (HV-114)
        let li = sub(fr, 324.0, 33.0, 36.0, 19.0);
        let lresp = ui.interact(li, ui.scope_id().with("lr_list"), Sense::click());
        ui.painter().rect_filled(li, CornerRadius::from(2.0), if lresp.hovered() { btn_hover } else { btn });
        label(ui, li.center(), Align2::CENTER_CENTER, "LIST", 10.5, grey(0xa0));
        if lresp.on_hover_text("The loops recorded before: bring one back, or drag it onto a Remix Deck cell").clicked() {
            self.mx.loops.open = !self.mx.loops.open;
        }
        // SOURCE drop-down: the whole box opens the menu, a chevron at its right end
        let so = sub(fr, 108.0, 56.0, 129.0, 19.0);
        let soresp = ui.interact(so, ui.scope_id().with("lr_src"), Sense::click());
        ui.painter().rect_filled(so, CornerRadius::from(2.0), if soresp.hovered() { btn_hover } else { btn });
        label(ui, pos2(so.left() + 7.0, so.center().y), Align2::LEFT_CENTER, "SOURCE:", 10.0, grey(0x8d));
        label(ui, pos2(so.left() + 53.0, so.center().y), Align2::LEFT_CENTER, lr.source.name().to_uppercase(), 10.5, grey(0xc8));
        ui.painter().add(egui::Shape::line(
            vec![pos2(so.left() + 113.5, so.top() + 8.4), pos2(so.left() + 117.0, so.top() + 12.0), pos2(so.left() + 120.5, so.top() + 8.4)],
            Stroke::new(1.5, grey(0xa5)),
        ));
        egui::Popup::menu(&soresp.on_hover_text("SOURCE: what the Loop Recorder records")).show(|ui| {
            for s in looprec::SOURCES {
                // External mixing: only the input pair (EXT) can be recorded; Internal: the rest
                let enabled = match s {
                    looprec::Source::Main | looprec::Source::Cue => !external,
                    looprec::Source::Aux => aux && !external,
                    looprec::Source::Ext => external,
                };
                let r = ui.add_enabled(enabled, egui::Button::selectable(lr.source == s, s.name()));
                let r = if s == looprec::Source::Ext {
                    r.on_disabled_hover_text("Ext records the External Input pair (Preferences > Mix Recorder), so it needs External Mixing Mode")
                } else if external {
                    r.on_disabled_hover_text("In External Mixing Mode only Ext (the External Input) can be recorded")
                } else {
                    r.on_disabled_hover_text("Connect an Input Aux in Preferences > Input Routing first")
                };
                if r.clicked() {
                    lr.source = s;
                    // the input pair is opened with the sound card: once, when Ext is chosen
                    if s == looprec::Source::Ext && crate::recorder::capture_input().is_none() {
                        self.restart_audio = true;
                    }
                }
            }
            ui.separator();
            ui.label(egui::RichText::new("Overdub from (External)").small().color(grey(0x90)));
            if ui.selectable_label(!lr.dub_from_main, "Mixer input, echo cancelled").clicked() {
                lr.dub_from_main = false;
            }
            if ui.selectable_label(lr.dub_from_main, "Deck mix (before the loop)").on_hover_text("Never records the loop's own return; use it when the return cannot be cancelled cleanly").clicked() {
                lr.dub_from_main = true;
            }
        });
        // Record: a round dot, red while recording or overdubbing
        let rc = sub(fr, 241.0, 56.0, 36.0, 19.0);
        let rec_on = matches!(lr.state, looprec::State::Recording | looprec::State::Armed) || lr.overdub;
        let rresp = ui.interact(rc, ui.scope_id().with("lr_rec"), Sense::click());
        ui.painter().rect_filled(rc, CornerRadius::from(2.0), if rresp.hovered() { btn_hover } else { btn });
        ui.painter().circle_filled(pos2(rc.left() + 18.0, rc.top() + 9.5), 5.0, if rec_on { Color32::from_rgb(230, 40, 30) } else { grey(0xa0) });
        if crate::darkbooth::active() && rec_on {
            // HV-136: the colour is gone: the word says recording, armed or overdubbing
            let w = if lr.state == looprec::State::Armed { "ARM" } else if lr.overdub && lr.state != looprec::State::Recording { "DUB" } else { "REC" };
            ui.painter().text(pos2(rc.left() + 26.0, rc.center().y), Align2::LEFT_CENTER, w, font(8.0), Color32::WHITE);
        }
        if rresp.on_hover_text("Record; on a recorded loop: overdub on / off").clicked() {
            self.link.send(Cmd::LoopOp(LrOp::Record { bpm, sr }));
        }
        // Play: a triangle, two bars (pause) while it plays
        let pl = sub(fr, 282.0, 56.0, 36.0, 19.0);
        let presp = ui.interact(pl, ui.scope_id().with("lr_play"), Sense::click());
        ui.painter().rect_filled(pl, CornerRadius::from(2.0), if presp.hovered() { btn_hover } else { btn });
        let ink = if lr.playing { Color32::from_rgb(60, 200, 80) } else { grey(0xa0) };
        let c = pos2(pl.left() + 18.0, pl.top() + 9.5);
        if lr.playing {
            for dx in [-3.5, 1.5] {
                ui.painter().rect_filled(Rect::from_min_size(c + vec2(dx, -3.5), vec2(2.5, 7.0)), CornerRadius::ZERO, ink);
            }
        } else {
            ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-3.0, -3.5), c + vec2(-3.0, 3.5), c + vec2(3.0, 0.0)], ink, Stroke::NONE));
        }
        if presp.on_hover_text("Play / stop the recorded loop").clicked() {
            self.link.send(Cmd::LoopOp(LrOp::Play));
        }
    }

    // ---- windows ------------------------------------------------------------------------------------

    /// HV-114: when the Loop Recorder's first pass ends, the loop is copied on the audio side (`Cmd::LoopGrab`) and, when
    /// the copy is back, queued for the store's worker (`loops.save`): saving never touches the audio thread.
    pub(crate) fn keep_finished_loops(&mut self, eng: &Engine) {
        // HV-156 (layout): a Large request made while the screen was drawn is carried out between frames
        if self.mx.layout_req.take() == Some(true) {
            self.ensure_layout_for_large();
        }

        let lr = &eng.looprec;
        if first_pass_finished(self.mx.lr_prev, lr.state) && lr.len > 1 {
            self.mx.lr_tag += 1;
            let tag = LOOP_SAVE_TAG + self.mx.lr_tag;
            let bpm = loop_bpm(lr.size, lr.len, eng.out_sr);
            // a loop of a deck's own sound inherits the key that deck is heard in (no detector run); anything else is left to the detector
            let decks: [DeckHeard; NDECKS] = std::array::from_fn(|i| {
                let dk = &eng.decks[i];
                DeckHeard { playing: dk.playing && dk.track.is_some(), key: dk.track.as_ref().and_then(|t| t.key), keylock: dk.keylock, shift: dk.key_shift, fine: dk.key_fine, speed: dk.speed() }
            });
            let key = inherited_loop_key(lr.source, lr.dub_from_main, lr.lock_deck, &decks);
            self.mx.lr_saves.push((tag, bpm, lr.size, lr.source.name().to_string(), eng.out_sr.round() as u32, key));
            self.link.send(Cmd::LoopGrab(Box::new(vec![[0.0; 2]; lr.len]), tag));
            crate::health::event("loop_save", &format!("first pass ended: copy asked ({} frames, {} beats, {:.1} BPM)", lr.len, lr.size, bpm));
        }
        // HV-156 (delete undo): the deleted loops that can still be brought back: over 512 MB in all, the oldest are let go (their light goes off)
        {
            let mut items: Vec<(u64, u64)> = Vec::new();
            let mut who: Vec<(usize, usize)> = Vec::new();
            for d in 0..NDECKS {
                for k in 0..crate::loopdeck::LANES {
                    let kept = eng.loopdecks[d].as_ref().map(|l| (l.lanes[k].rec.has_kept, l.lanes[k].rec.capacity() as u64 * 24));
                    match kept {
                        Some((true, bytes)) => {
                            if self.mx.kept_seq[d][k] == 0 {
                                self.mx.kept_counter += 1;
                                self.mx.kept_seq[d][k] = self.mx.kept_counter;
                            }
                            items.push((self.mx.kept_seq[d][k], bytes));
                            who.push((d, k));
                        }
                        _ => {
                            self.mx.kept_seq[d][k] = 0;
                            self.mx.kept_rel[d][k] = false;
                        }
                    }
                }
            }
            for i in crate::loopdeck::kept_to_release(&items, crate::loopdeck::KEPT_CAP_BYTES) {
                let (d, k) = who[i];
                if !self.mx.kept_rel[d][k] {
                    self.mx.kept_rel[d][k] = true;
                    self.link.lane_op(d, k, crate::rt::LaneOp::ReleaseKept, 0);
                    crate::health::event("loop_kept_release", &format!("Loop Deck {} loop {}: the kept deleted loops passed {} MB: the oldest was let go", crate::app::deck_name(d), k + 1, crate::loopdeck::KEPT_CAP_BYTES / (1024 * 1024)));
                }
            }
        }
        // HV-156: a Loop Deck loop's first pass ending is kept the same way (no new button): the copy asked is tagged, and comes back to `loops.save`
        let lanes = crate::loopdeck::LANES;
        self.mx.lane_prev.resize(NDECKS * lanes, None);
        for d in 0..NDECKS {
            let Some(ld) = eng.loopdecks[d].as_ref() else {
                for k in 0..lanes {
                    self.mx.lane_prev[d * lanes + k] = None;
                }
                continue;
            };
            for k in 0..lanes {
                let (rec, prev) = (&ld.lanes[k].rec, self.mx.lane_prev[d * lanes + k]);
                if first_pass_finished(prev, rec.state) && rec.len > 1 {
                    self.mx.lr_tag += 1;
                    let tag = LOOP_SAVE_TAG + self.mx.lr_tag;
                    let bpm = loop_bpm(rec.size, rec.len, eng.out_sr);
                    // the key a deck's loop inherits: its source deck's song key (the main mix has none)
                    let lkey = ld.lanes[k].src_deck.and_then(|s| eng.decks[s].track.as_ref().and_then(|t| t.key));
                    let src = lane_source_text(d, k, rec.source.name(), lkey);
                    self.mx.lr_saves.push((tag, bpm, rec.size, src, eng.out_sr.round() as u32, lkey));
                    self.link.send(Cmd::LaneGrab(d, k, Box::new(vec![[0.0; 2]; rec.len]), tag));
                    crate::health::event("loop_save", &format!("Loop Deck {} loop {}: first pass ended: copy asked ({} frames, {} beats, {:.1} BPM)", crate::app::deck_name(d), k + 1, rec.len, rec.size, bpm));
                }
                // HV-156 (sizes): the loop's picture is asked for (a copy; the audio thread only copies) when a loop is ready and its length, or
                // an overdub's end, makes the last picture stale
                if rec.state == looprec::State::Ready && rec.len > 1 {
                    let sig = (rec.len, rec.overdub, rec.has_undo as u8);
                    if self.mx.lview[d].peaks_sig[k] != sig {
                        self.mx.lview[d].peaks_sig[k] = sig;
                        self.link.send(Cmd::LaneGrab(d, k, Box::new(vec![[0.0; 2]; rec.len]), crate::loopdeck::peaks_tag(d, k)));
                    }
                } else if rec.state == looprec::State::Empty {
                    self.mx.lview[d].peaks[k].clear();
                    self.mx.lview[d].peaks_sig[k] = (0, false, 0);
                }
                self.mx.lane_prev[d * lanes + k] = Some(rec.state);
            }
        }
        if eng.mixing == crate::outputs::MixingMode::External {
            // HV-155: a line at the start and at each change of where the loop plays
            let text = loop_output_text(eng.ext.loop_output, &eng.outputs, lr.lock_deck);
            if self.mx.lr_out_logged.as_deref() != Some(text.as_str()) {
                crate::health::event("loop_output", &format!("loop output = {text}"));
                self.mx.lr_out_logged = Some(text);
            }
        }
        if lr.lvl_seq != self.mx.lr_lvl_seq {
            self.mx.lr_lvl_seq = lr.lvl_seq;
            let (play, src) = (lr.lvl_play_db, self.mx.lr_src_db);
            crate::health::event("loop_level", &format!("playback {:.1} dBFS, source {:.1} dBFS, diff {:+.1} dB (MAIN {:.2}, gain {:+.1}{})", play, src, play - src, eng.master_vol, lr.gain_db, if eng.mixing == crate::outputs::MixingMode::External { format!(", loop output {}", loop_output_text(eng.ext.loop_output, &eng.outputs, lr.lock_deck)) } else { String::new() }));
        }
        if lr.dub_seq != self.mx.lr_dub_seq {
            self.mx.lr_dub_seq = lr.dub_seq;
            // an overdub ended: the numbers for the user's check (with nothing new played, ERLE is how far the loop's own
            // echo was taken down), and a notice when the deck mix had to stand in for the Ext input
            let src = if lr.dub_fell_back { "deck mix before the loop (the echo could not be cancelled)" } else if lr.dub_from_main { "deck mix before the loop (setting)" } else if lr.dub_no_echo { "Ext" } else { "Ext, loop cancelled" };
            let text = if lr.dub_no_echo {
                format!("ended: no echo detected (the loop does not come back on the Ext input), source {src}")
            } else {
                format!("ended: echo cancelled by {:.1} dB (estimated), return gain {:+.1} dB, source {src}", fin(lr.dub_erle_db), fin(lr.dub_return_db))
            };
            crate::health::event("loop_overdub", &text);
            if lr.dub_fell_back {
                self.message = "Overdub: the loop's return could not be cancelled, the deck mix before the loop was recorded instead".into();
            }
        }
        if lr.state == looprec::State::Empty || first_pass_finished(self.mx.lr_prev, lr.state) {
            self.mx.lr_origin = None; // a cleared recorder, or a new loop that is not saved yet, holds no stored loop
        }
        self.mx.lr_prev = Some(lr.state);
        for (tag, samples) in std::mem::take(&mut self.mx.saved_bufs) {
            let Some(k) = self.mx.lr_saves.iter().position(|x| x.0 == tag) else { continue };
            let (_, bpm, beats, source, sample_rate, key) = self.mx.lr_saves.remove(k);
            let peak = samples.iter().fold(0.0f32, |m, v| m.max(v[0].abs()).max(v[1].abs()));
            let rms = (samples.iter().map(|v| ((v[0] * v[0] + v[1] * v[1]) / 2.0) as f64).sum::<f64>() / samples.len().max(1) as f64).sqrt();
            self.mx.lr_src_db = 20.0 * rms.max(1e-9).log10() as f32;
            crate::health::event("loop_save", &format!("copy back ({} frames, source {source}, recorded level peak {:.3} rms {:.3} = {:.1} dBFS): queued for the loops folder", samples.len(), peak, rms, 20.0 * rms.max(1e-9).log10()));
            self.mx.loops.save(crate::loop_store::NewLoop { samples, sample_rate, bpm, beats, source, name: None, key, detect_key: true });
        }
        if let Some(id) = self.mx.loops.take_saved().pop() {
            crate::health::event("loop_save", &format!("written: {id}"));
            if eng.looprec.state != looprec::State::Empty {
                self.mx.lr_origin = Some(id);
            }
        }
        if let Some(e) = self.mx.loops.take_error() {
            crate::health::event("loop_save", &format!("FAILED: {e}"));
            self.message = format!("The loop could not be kept: {e}");
        }
    }

    /// HV-114: bring a stored loop back into the Loop Recorder, fitted to the Master Clock's tempo and playing on its beat.
    pub(crate) fn load_stored_loop(&mut self, id: &str, eng: &Engine) {
        let Some(store) = self.mx.loops.store() else { return };
        match store.load(id) {
            Ok(l) => {
                let fit = looprec::fit_loop(&l.samples, l.info.beats as f64, eng.master_bpm(), eng.out_sr);
                self.link.load_loop(fit, l.info.beats as f64);
                let msq = l.samples.iter().map(|v| ((v[0] * v[0] + v[1] * v[1]) / 2.0) as f64).sum::<f64>() / l.samples.len().max(1) as f64;
                self.mx.lr_src_db = 10.0 * msq.max(1e-18).log10() as f32;
                self.mx.lr_origin = Some(id.to_string());
                crate::health::event("loop_load", &format!("{} ({}) into the Loop Recorder, {} beats", l.info.name, id, l.info.beats));
                self.message = format!("{} is in the Loop Recorder ({} beats)", l.info.name, l.info.beats);
            }
            Err(e) => self.message = format!("The loop could not be loaded: {e}"),
        }
    }

    /// HV-156 (6): a stored loop into loop `k` of the Loop Deck on deck `d`, fitted to the Master Clock as the Loop Recorder's load is; the
    /// other three loops are not touched.
    pub(crate) fn load_stored_loop_to_lane(&mut self, id: &str, d: usize, k: usize, eng: &Engine) {
        let Some(store) = self.mx.loops.store() else { return };
        let Some(cap) = eng.loopdecks[d].as_ref().map(|l| l.lanes[k].rec.capacity()) else {
            self.message = "That deck is not a Loop Deck any more".to_string();
            return;
        };
        match store.load(id) {
            Ok(l) if !crate::loopdeck::loop_fits(l.info.beats) => {
                self.message = format!("{} is {} beats: a Loop Deck takes loops up to {} beats", l.info.name, l.info.beats, crate::loopdeck::MAX_CYCLE_BEATS);
            }
            Ok(l) => {
                let fit = looprec::fit_loop(&l.samples, l.info.beats as f64, eng.master_bpm(), eng.out_sr);
                let trim = store.trim_of(id);
                self.link.load_lane_trim(d, k, fit, l.info.beats as f64, cap, trim);
                self.mx.lview[d].names[k] = l.info.name.clone();
                self.mx.lview[d].selected = k;
                crate::health::event("loop_load", &format!("{} ({}) into loop {} of Loop Deck {}, {} beats", l.info.name, id, k + 1, crate::app::deck_name(d), l.info.beats));
                self.message = format!("{} is in loop {} of Loop Deck {} ({} beats)", l.info.name, k + 1, crate::app::deck_name(d), l.info.beats);
            }
            Err(e) => self.message = format!("The loop could not be loaded: {e}"),
        }
    }

    /// What the loops list asks for: bring a loop back, or the recorder is cleared when the loop it holds is deleted.
    pub(crate) fn on_list_action(&mut self, act: crate::ui_loop_list::ListAction, eng: &Engine) {
        match act {
            crate::ui_loop_list::ListAction::Load(id) => match self.mx.loops.pick.take() {
                Some((d, k)) => {
                    self.load_stored_loop_to_lane(&id, d, k, eng);
                    // (the user, 23 Nov: "close it after the pick")
                    self.mx.loops.open = false;
                }
                None => self.load_stored_loop(&id, eng),
            },
            crate::ui_loop_list::ListAction::Deleted(id) => {
                crate::health::event("loop_delete", &id);
                if clear_on_delete(self.mx.lr_origin.as_deref(), &id) {
                    // the loop the recorder holds is gone from the list: the recorder is cleared too
                    self.mx.lr_origin = None;
                    self.link.send(Cmd::LoopOp(LrOp::Delete));
                    crate::health::event("loop_delete", "the Loop Recorder held it: cleared");
                }
            }
            _ => {}
        }
    }

    pub fn master_windows(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        self.keep_finished_loops(eng);
        // HV-114: Load / Dragged are for the Loop Recorder's load-back (DEV5, after HV-079); rename and delete happen inside
        for act in self.mx.loops.show(ctx) {
            self.on_list_action(act, eng);
        }
        if !self.mx.about {
            return;
        }
        let mut open = true;
        egui::Window::new("About DECKS").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.add(egui::Image::new(&logo_texture(ctx)).fit_to_exact_size(vec2(64.0, 64.0)));
            ui.label(egui::RichText::new(crate::logo::LOGO_TEXT).font(crate::logo::logo_font(26.0)).color(Color32::WHITE));
            ui.label(egui::RichText::new(format!("Version {}", crate::version())).color(grey(190)));
            ui.add_space(6.0);
            ui.label("DJ software: decks, mixer, effects, browser, recorders.");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Credits").strong());
            ui.label("Built in Rust with egui / eframe (user interface), cpal (sound) and symphonia (audio files).");
            ui.label("ASIO is a trademark and software of Steinberg Media Technologies GmbH.");
            ui.label("Traktor command numbers for the .tsi import: Interaktiv Audio, licence CC BY 4.0.");
            ui.hyperlink_to("interaktivaudio.com/traktor-commands", "https://interaktivaudio.com/traktor-commands");
            ui.label(crate::pattern::KIT_CREDIT);
            ui.hyperlink_to("github.com/tidalcycles/sounds-tr808-fischer", "https://github.com/tidalcycles/sounds-tr808-fischer");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Updates").strong());
            self.update_controls(ui, eng);
            ui.add_space(6.0);
            ui.label(egui::RichText::new(format!("Layouts: {}", LAYOUTS.iter().map(|l| l.name()).collect::<Vec<_>>().join(", "))).small().color(TEXT_DIM));
            ui.label(egui::RichText::new(format!("Decks: {}", (0..NDECKS).map(deck_name).collect::<Vec<_>>().join(" "))).small().color(TEXT_DIM));
            ui.label(egui::RichText::new(build_features_line()).small().color(TEXT_DIM));
            ui.label(egui::RichText::new(build_commit_line()).small().color(TEXT_DIM));
            if let Some(t) = test_build_line(crate::build_info::test_build()) {
                ui.label(egui::RichText::new(t).small().color(TEXT_DIM));
            }
        });
        self.mx.about = open;
    }
}

/// The About box line naming what this build was compiled with, e.g. `Build features: asio=on stems=on`.
pub fn build_features_line() -> String {
    format!("Build features: {}", crate::build_info::summary())
}

/// HV-151: the About box line naming the commit this build was made from, e.g. `Commit: 4bf32740`.
pub fn build_commit_line() -> String {
    format!("Commit: {}", crate::build_info::commit_words())
}

/// HV-116: the About box line for a test or rc build, which never updates itself; None for a release.
pub fn test_build_line(test_build: bool) -> Option<&'static str> {
    test_build.then_some("Test build: updates off")
}

// ---- header helpers --------------------------------------------------------------------------------

/// Width of the centred status cluster (MIDI icon's left edge to the recording dot's right edge).
const HDR_CLUSTER_W: f32 = 496.0;
/// Main meter: left edge inside the cluster, dot count (pitch 5 px) and the dot at 0 dBFS.
const HDR_METER_X: f32 = 144.0;
const HDR_DOTS: usize = 46;
const HDR_LIMIT_DOT: usize = 42;
/// The clock ends here, so a wider "12:45 PM" grows to the left.
const HDR_CLOCK_RIGHT: f32 = 438.0;

/// Lit dots of the header meter for a level in dB: one dot per dB, 0 dBFS at `HDR_LIMIT_DOT`.
fn meter_dots(db: f32, dots: usize, step: f32) -> usize {
    ((db + HDR_LIMIT_DOT as f32) / step).clamp(0.0, dots as f32) as usize
}

/// A flat icon button of the header's right side: grey, lighter on hover, white while on.
/// The white logo mark (reference/brand), made into a texture on first use.
pub fn logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::unique("harvesta_logo_mark");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = image::load_from_memory(crate::brand::MARK_WHITE_2X).map(|i| i.to_rgba8()).unwrap_or_default();
    let size = [img.width() as usize, img.height() as usize];
    let t = ctx.load_texture("harvesta_logo_mark", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR });
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Pixel art of Traktor 4.4.1's header icons, cut from its capture at 3840 px: `0`-`9` is the
/// share of the icon colour (9 = full), `.` nothing. Its icons are hand-hinted bitmaps, so they
/// are drawn the same way.
// ART_CRUISE: x 221..244 y 8..22, peak 160
const ART_CRUISE: [&str; 15] = [
    "..1479999999999999973...",
    ".1899999999999999999981.",
    ".89821.............38981",
    "3981................1894",
    "793..................297",
    "99...................199",
    "991...................99",
    "792.....594.1894.....397",
    "4981....1881.2881...1893",
    "18983....1881.498112898.",
    ".189999999994..79999981.",
    "...3799999995..6999741..",
    ".........1881.4981......",
    "........1881.1981.......",
    "........594.1894........",
];
// ART_TOOLTIP: x 259..276 y 6..24, peak 255
const ART_TOOLTIP: [&str; 19] = [
    "389999999999999983",
    "899999999999999998",
    "99..............99",
    "99..............99",
    "99......99......99",
    "99......99......99",
    "99..............99",
    "99......99......99",
    "99......99......99",
    "99......99......99",
    "99......99......99",
    "99......99......99",
    "99..............99",
    "99..............99",
    "89999994..49999998",
    "389999999999999983",
    "......499994......",
    ".......4994.......",
    "........44........",
];
// ART_FULLSCREEN: x 297..312 y 7..22, peak 160
const ART_FULLSCREEN: [&str; 16] = [
    "99999......99999",
    "99999......99999",
    "99............99",
    "99............99",
    "99............99",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "99............99",
    "99............99",
    "99............99",
    "99999......99999",
    "99999......99999",
];
// ART_COG: x 187..204 y 6..23, peak 160
const ART_COG: [&str; 18] = [
    ".......1991.......",
    ".......3993.......",
    "..27314899861482..",
    "..89999999999997..",
    "..4999721.269993..",
    "..1994......4991..",
    "..696........794..",
    "13892........29831",
    "9999.........19999",
    "99991.........9999",
    "13892........29831",
    "..497........696..",
    "..1994......4991..",
    "..399962.1279994..",
    "..79999999999998..",
    "..28416899841372..",
    ".......3993.......",
    ".......1991.......",
];

/// Draws `rows` with its top-left corner at `tl` (whole pixels).
fn pixel_art(ui: &Ui, tl: egui::Pos2, rows: &[&str], col: Color32) {
    let (tx, ty) = (tl.x.round(), tl.y.round());
    let level = |ch: u8| if ch.is_ascii_digit() { (ch - b'0') as f32 / 9.0 } else { 0.0 };
    // raw quads: rect_filled feathers its edges, which blurs or drops 1 and 2 px wide strokes
    let mut mesh = egui::epaint::Mesh::default();
    for (y, row) in rows.iter().enumerate() {
        // one quad per horizontal run of the same level
        let b = row.as_bytes();
        let mut x = 0;
        while x < b.len() {
            let k = level(b[x]);
            let mut e = x + 1;
            while e < b.len() && level(b[e]) == k {
                e += 1;
            }
            if k > 0.0 {
                let r = Rect::from_min_max(pos2(tx + x as f32, ty + y as f32), pos2(tx + e as f32, ty + y as f32 + 1.0));
                mesh.add_colored_rect(r, Color32::from_rgb(24, 24, 24).lerp_to_gamma(col, k));
            }
            x = e;
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// A header icon drawn as pixel art; `crop` is its top-left in the 384 px wide capture of the
/// header's right end (x from the window's right edge - 384, y from the header top + 2).
fn header_art(ui: &mut Ui, r: Rect, id: &str, crop: (f32, f32), rows: &[&str], on: bool) -> egui::Response {
    let tl = pos2(r.right() - 384.0 + crop.0, r.top() + 2.0 + crop.1);
    let size = vec2(rows[0].len() as f32, rows.len() as f32);
    let resp = ui.interact(Rect::from_min_size(tl, size).expand2(vec2(7.0, 4.0)), ui.scope_id().with(id), Sense::click());
    let col = if on { Color32::WHITE } else if resp.hovered() { grey(215) } else { grey(160) };
    pixel_art(ui, tl, rows, col);
    resp
}

fn header_icon(ui: &mut Ui, c: egui::Pos2, id: &str, icon: &str, s: f32, on: bool) -> egui::Response {
    let resp = ui.interact(Rect::from_center_size(c, vec2(30.0, 25.0)), ui.scope_id().with(id), Sense::click());
    let col = if on { Color32::WHITE } else if resp.hovered() { grey(215) } else { grey(160) };
    draw_icon(ui, c, s, icon, col);
    resp
}

/// Colour and tooltip of the header's connection indicator (manual 640-642): blue when all
/// listed controllers are connected, orange when some are, unlit when none is.
pub fn controller_look(state: LinkState, name: &str, count: &str, detail: &str) -> (Color32, String) {
    match state {
        LinkState::Connected => (DECK_BLUE, format!("{name}: {count} connected ({detail})")),
        LinkState::Partial => (LETTER_ORANGE, format!("{name}: only {count} connected")),
        LinkState::Disconnected => (grey(70), format!("{name}: not connected")),
    }
}

#[cfg(test)]
mod header_tests {
    use super::*;

    #[test]
    fn the_external_recorder_gain_reaches_24_db_and_the_input_reads_in_dbfs() {
        // HV-075: unity in the middle as before, +24 dB at full; the left half is unchanged
        use crate::engine::{knob_gain, rec_ext_db, rec_ext_gain};
        assert!((rec_ext_db(0.5)).abs() < 0.01);
        assert!((rec_ext_db(1.0) - 24.0).abs() < 0.01);
        assert!((rec_ext_db(0.75) - 12.0).abs() < 0.01);
        for x in [0.0, 0.1, 0.25, 0.4, 0.5] {
            assert_eq!(rec_ext_gain(x), knob_gain(x));
        }
        assert!(rec_ext_gain(0.51) > rec_ext_gain(0.5) && rec_ext_gain(0.49) < 1.0, "it rises through the middle");
        assert_eq!(in_dbfs_text(0.5), "In  -6.0 dBFS");
        assert_eq!(in_dbfs_text(0.0), "In  -inf dBFS");
        assert!(1.0 >= CLIP_AT && 0.99 < CLIP_AT);
    }

    #[test]
    fn connection_indicator_is_blue_orange_or_unlit() {
        assert_eq!(controller_look(LinkState::Connected, "X1", "2 of 2", "").0, DECK_BLUE);
        assert_eq!(controller_look(LinkState::Partial, "X1", "1 of 2", "").0, LETTER_ORANGE);
        assert_eq!(controller_look(LinkState::Disconnected, "X1", "0 of 2", "").0, grey(70));
    }

    #[test]
    fn meter_dots_follow_db() {
        assert_eq!(meter_dots(-100.0, HDR_DOTS, 1.0), 0);
        assert_eq!(meter_dots(-42.0, HDR_DOTS, 1.0), 0);
        assert_eq!(meter_dots(-10.0, HDR_DOTS, 1.0), 32);
        // 0 dBFS lights the dots below the orange marker, not the marker's own
        assert_eq!(meter_dots(0.0, HDR_DOTS, 1.0), HDR_LIMIT_DOT);
        assert_eq!(meter_dots(1.5, HDR_DOTS, 1.0), HDR_LIMIT_DOT + 1);
        assert_eq!(meter_dots(20.0, HDR_DOTS, 1.0), HDR_DOTS);
    }

    #[test]
    fn cluster_fits_its_pieces() {
        // the recording dot (centre 489, radius 7) ends the cluster; the meter ends before the clock
        assert!(489.0 + 7.0 <= HDR_CLUSTER_W);
        assert!(HDR_METER_X + HDR_DOTS as f32 * 5.0 < HDR_CLOCK_RIGHT - 60.0);
    }

    /// The About box names the build features, as the start-up log does.
    #[test]
    fn the_about_box_line_names_every_build_feature() {
        let l = build_features_line();
        assert!(l.starts_with("Build features: "), "{l}");
        for f in crate::build_info::features() {
            assert!(l.contains(&format!("{}={}", f.name, if f.on { "on" } else { "off" })), "{l}");
        }

    /// HV-116: only a test or rc build says "Test build: updates off"; a release says nothing.
    #[test]
    fn the_about_box_says_a_test_build_has_updates_off() {
        assert_eq!(test_build_line(true), Some("Test build: updates off"));
        assert_eq!(test_build_line(false), None);
        // it follows the build's version: rc and 0.x are test builds, 1.0.0 is not
        assert_eq!(test_build_line(crate::build_info::test_build()).is_some(), crate::build_info::test_build());
    }
    }
}

/// The Loop Recorder's DEL and UNDO / REDO buttons: (DEL is usable, the second button's label, it is usable). DEL works
/// on any loop, whatever overdub history it has.
pub fn loop_buttons(state: looprec::State, has_undo: bool, has_redo: bool) -> (bool, &'static str, bool) {
    (state != looprec::State::Empty, if has_redo && !has_undo { "REDO" } else { "UNDO" }, state == looprec::State::Ready && (has_undo || has_redo))
}

impl MasterUi {
    /// Tests: the stored loop the Loop Recorder holds.
    #[cfg(test)]
    pub fn lr_origin_for_test(&self) -> Option<String> {
        self.lr_origin.clone()
    }
}

/// Where the loop plays in External mixing, for the log: "pair 1/2 (main output), shares deck 1's mixer channel".
pub fn loop_output_text(sel: crate::outputs::LoopOutput, o: &crate::outputs::OutputMap, lock_deck: i8) -> String {
    use crate::outputs::{loop_pair, loop_shared_deck, LoopOutput, NONE};
    let p = loop_pair(sel, o, lock_deck);
    let ch = |c: Option<u8>| c.map(|c| (c as u32 + 1).to_string()).unwrap_or_else(|| "-".into());
    let how = match sel {
        LoopOutput::AsNow => if o.send != NONE { "Output Send" } else { "main output" }.to_string(),
        LoopOutput::Own(_) => "its own channel".to_string(),
        LoopOutput::Deck(d) => format!("chosen: deck {}'s channel", d + 1),
        LoopOutput::Source => "follows its source deck".to_string(),
    };
    let shared = loop_shared_deck(sel, o, lock_deck).map(|d| format!(", shares deck {}'s mixer channel", d + 1)).unwrap_or_default();
    format!("pair {}/{} ({how}){shared}", ch(p[0]), ch(p[1]))
}

/// The Loop Recorder's lock label, its colour and its tooltip (HV-147).
pub fn lock_text(lock_deck: i8, lost: bool) -> (String, Color32, &'static str) {
    if lock_deck >= 0 {
        (format!("LOCKED TO DECK {}", deck_name(lock_deck as usize)), HOTCUE_BLUE, "The loop plays on this deck's tempo and beat grid, however the deck is pitched. Click to change it.")
    } else if lost {
        ("CLOCK (STOPPED)".to_string(), Color32::from_rgb(220, 120, 30), "The deck the loop was recorded from stopped, was ejected or loaded another track: the loop follows the Master Clock. Click to lock it to a deck.")
    } else {
        ("MASTER CLOCK".to_string(), grey(0x88), "The loop plays on the Master Clock. With a deck playing when Record is pressed, it locks to that deck. Click to choose.")
    }
}

/// A number for the log: never NaN or infinite (0 when it is not).
fn fin(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

/// HV-114: deleting a loop from the list clears the Loop Recorder when it holds that loop.
pub fn clear_on_delete(held: Option<&str>, deleted: &str) -> bool {
    held == Some(deleted)
}

/// HV-114: tags of the Loop Recorder copies that are for the loop store (Remix captures use the small ones).
pub const LOOP_SAVE_TAG: u64 = 1 << 40;

/// The first pass of the Loop Recorder just ended (it was armed or recording and is playing now).
pub fn first_pass_finished(prev: Option<looprec::State>, now: looprec::State) -> bool {
    matches!(prev, Some(looprec::State::Armed | looprec::State::Recording)) && now == looprec::State::Ready
}

/// HV-156: where a Loop Deck loop came from, for the Loops view: the deck and loop, what it listened to, and the key it inherits from the deck
/// whose sound it recorded (when that deck has a track with a known key).
pub fn lane_source_text(deck: usize, lane: usize, source: &str, key: Option<u8>) -> String {
    let mut s = format!("Loop Deck {} loop {}, {}", crate::app::deck_name(deck), lane + 1, source);
    if let Some(k) = key {
        s.push_str(&format!(", key {}", crate::track::key_export_label(k)));
    }
    s
}

/// The tempo a loop of `size` beats and `len` frames was recorded at.
pub fn loop_bpm(size: u32, len: usize, sr: f32) -> f64 {
    size as f64 * 60.0 * sr as f64 / len.max(1) as f64
}

#[cfg(test)]
mod loop_save_tests {
    use super::*;
    use looprec::State;

    #[test]
    fn a_loop_is_kept_when_its_first_pass_ends_and_at_no_other_change() {
        assert!(first_pass_finished(Some(State::Recording), State::Ready));
        assert!(first_pass_finished(Some(State::Armed), State::Ready));
        assert!(!first_pass_finished(Some(State::Ready), State::Ready), "overdub and play are not new loops");
        assert!(!first_pass_finished(Some(State::Recording), State::Empty), "a cancelled pass keeps nothing");
        assert!(!first_pass_finished(None, State::Ready), "a loop loaded before the first frame is not recorded");
    }

    #[test]
    fn the_log_names_the_pair_and_whether_a_deck_channel_is_shared() {
        use crate::outputs::LoopOutput;
        let o = crate::outputs::OutputMap::for_device("Xone:DB2 USB ASIO driver", 8);
        let t = loop_output_text(LoopOutput::AsNow, &o, -1);
        assert_eq!(t, "pair 1/2 (main output), shares deck 1's mixer channel");
        let t = loop_output_text(LoopOutput::Deck(3), &o, -1);
        assert!(t.starts_with("pair 7/8 (chosen: deck 4's channel)"), "{t}");
        let mut own = o;
        own.decks[3] = crate::outputs::NONE;
        let t = loop_output_text(LoopOutput::Own([Some(6), Some(7)]), &own, -1);
        assert_eq!(t, "pair 7/8 (its own channel)");
    }

    #[test]
    fn the_lock_label_names_the_deck_or_the_clock() {
        assert_eq!(lock_text(0, false).0, "LOCKED TO DECK A");
        assert_eq!(lock_text(2, false).0, "LOCKED TO DECK C");
        assert_eq!(lock_text(-1, false).0, "MASTER CLOCK");
        assert!(lock_text(-1, true).0.contains("STOPPED"), "it says so when the source stopped");
        // the label sits in 118 px next to the "SHARES DECK X" warning: no longer than the longest of the others, so they never overlap
        let longest = ["LOCKED TO DECK A", "MASTER CLOCK"].iter().map(|t| t.len()).max().unwrap();
        for lost in [false, true] {
            for d in [-1i8, 0, 3] {
                assert!(lock_text(d, lost).0.len() <= longest, "{}", lock_text(d, lost).0);
            }
        }
    }

    #[test]
    fn del_stays_a_del_after_an_overdub_and_undo_is_its_own_button() {
        use looprec::State::*;
        assert_eq!(loop_buttons(Ready, false, false), (true, "UNDO", false), "a plain loop: DEL, nothing to undo");
        assert_eq!(loop_buttons(Ready, true, false), (true, "UNDO", true), "after an overdub DEL still deletes");
        assert_eq!(loop_buttons(Ready, false, true), (true, "REDO", true));
        assert_eq!(loop_buttons(Empty, false, false), (false, "UNDO", false));
        assert!(loop_buttons(Recording, false, false).0, "DEL also cancels a first pass");
    }

    #[test]
    fn the_stored_tempo_is_the_one_the_loop_was_recorded_at() {
        // 4 beats in 2 s at 48 kHz are 120 BPM
        assert!((loop_bpm(4, 96000, 48000.0) - 120.0).abs() < 1e-9);
        assert!((loop_bpm(8, 192000, 48000.0) - 120.0).abs() < 1e-9);
    }

    #[test]
    fn a_loop_of_one_decks_own_sound_has_that_decks_key_and_the_rest_go_to_the_detector() {
        use looprec::Source::*;
        assert_eq!(loop_source_deck(Ext, true, 0, [true, false, false, false]), Some(0), "Deck mix on the Ext input is a deck's sound");
        assert_eq!(loop_source_deck(Ext, false, 0, [true, false, false, false]), None, "plain Ext goes to the detector");
        // the heard key with key lock OFF is the song's own key (the old rule used the highlight reference, which is none then)
        assert_eq!(crate::keymatch::heard_key(3, false, 0, 0.0, 1.0), 3);
        assert_eq!(loop_source_deck(Main, false, -1, [true, false, false, false]), Some(0), "one deck playing");
        assert_eq!(loop_source_deck(Main, false, -1, [true, true, false, false]), None, "a mix of two decks is no deck's");
        assert_eq!(loop_source_deck(Main, false, 1, [true, true, false, false]), Some(1), "the deck whose grid the loop plays on");
        assert_eq!(loop_source_deck(Main, false, 1, [true, false, false, false]), Some(0), "the locked deck stopped: the one playing");
        assert_eq!(loop_source_deck(Main, false, -1, [false; 4]), None, "no deck playing: no key");
        for s in [Cue, Ext, Aux] {
            assert_eq!(loop_source_deck(s, false, 0, [true; 4]), None);
        }
    }

    #[test]
    fn the_key_decision_to_the_saved_manifest_for_the_yoga_cases() {
        use looprec::Source::*;
        let deck = |playing: bool, key: Option<u8>| DeckHeard { playing, key, keylock: false, shift: 0, fine: 0.0, speed: 1.0 };
        let three_d = crate::track::parse_key("3d").unwrap();
        let none = deck(false, None);
        let a = deck(true, Some(three_d));
        let save = |source, deck_mix, decks: [DeckHeard; NDECKS]| {
            let dir = std::env::temp_dir().join(format!("hv_e2e_{}_{}", std::process::id(), decks.iter().filter(|d| d.playing).count()));
            let _ = std::fs::remove_dir_all(&dir);
            let s = crate::loop_store::LoopStore::open(&dir, crate::loop_store::DEFAULT_LIMIT).unwrap();
            let key = inherited_loop_key(source, deck_mix, -1, &decks);
            let id = s.keep(&crate::loop_store::NewLoop { samples: vec![[0.0; 2]; 8000 * 14], sample_rate: 8000, bpm: 116.0, beats: 32, source: format!("{source:?}"), key, detect_key: true, ..Default::default() }).unwrap();
            let i = s.list().into_iter().find(|i| i.id == id).unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            (i.key, i.key_conf)
        };
        // deck A plays a 3d song, key lock off, Deck mix on, source Ext: the song's key, marked inherited (no detector score)
        assert_eq!(save(Ext, true, [a, none, none, none]), (Some(three_d), None));
        // Main with exactly one deck playing
        assert_eq!(save(Main, false, [a, none, none, none]), (Some(three_d), None));
        // two decks playing: the detector path (silence gives it nothing)
        assert_eq!(save(Main, false, [a, deck(true, Some(5)), none, none]), (None, None));
        // the deck has no known key
        assert_eq!(save(Ext, true, [deck(true, None), none, none, none]), (None, None));
    }
}

#[cfg(test)]
mod lane_save_tests {
    use super::*;
    #[test]
    fn a_loop_deck_loop_is_kept_when_its_first_pass_ends_and_named_by_its_row_and_inherited_key() {
        // the first pass ending is the trigger (Armed or Recording -> Ready); a load into an empty row or an overdub is not
        assert!(first_pass_finished(Some(looprec::State::Recording), looprec::State::Ready));
        assert!(first_pass_finished(Some(looprec::State::Armed), looprec::State::Ready));
        assert!(!first_pass_finished(Some(looprec::State::Empty), looprec::State::Ready));
        assert!(!first_pass_finished(Some(looprec::State::Ready), looprec::State::Ready));
        assert_eq!(lane_source_text(1, 2, "Main", None), "Loop Deck B loop 3, Main");
        let with_key = lane_source_text(0, 0, "Cue", Some(3));
        assert!(with_key.starts_with("Loop Deck A loop 1, Cue, key "), "{with_key}");
    }
}

#[cfg(test)]
mod maximizer_settings_tests {
    use super::*;
    use crate::engine::Engine;

    fn load(e: &mut Engine, lines: &[(&str, &str)]) {
        for (k, v) in lines {
            load_mixer_kv(e, k, v);
        }
    }

    /// HV-261 v2: a new install has the new ceiling; a settings file from before the control keeps the old fixed -0.3 dB and its preset
    /// (0 Fast, 1 Smooth = Slow); a new file's ceiling and release are read back.
    #[test]
    fn the_ceiling_and_release_settings_default_migrate_and_round_trip() {
        let fresh = Engine::new(44100.0);
        assert_eq!((fresh.max_ceiling_db, fresh.max_release), (mixer::DEFAULT_CEILING_DB, mixer::REL_FAST));
        // an old file: Boost and preset, no ceiling
        let mut old = Engine::new(44100.0);
        load(&mut old, &[("mx_max_boost", "6.00"), ("mx_max_preset", "1")]);
        assert_eq!((old.max_ceiling_db, old.max_release, old.max_boost_db), (mixer::LEGACY_CEILING_DB, mixer::REL_SLOW, 6.0), "the sound it was saved with");
        let mut old0 = Engine::new(44100.0);
        load(&mut old0, &[("mx_max_boost", "3.00"), ("mx_max_preset", "0")]);
        assert_eq!((old0.max_ceiling_db, old0.max_release), (mixer::LEGACY_CEILING_DB, mixer::REL_FAST));
        // a new file saved by this build reads back exactly (the ceiling line comes after the boost line and wins)
        let mut a = Engine::new(44100.0);
        (a.max_boost_db, a.max_ceiling_db, a.max_release) = (5.0, -4.5, mixer::REL_AUTO);
        let kv = mixer_kv(&a);
        let mut b = Engine::new(44100.0);
        for (k, v) in &kv {
            load_mixer_kv(&mut b, k, v);
        }
        assert_eq!((b.max_boost_db, b.max_ceiling_db, b.max_release), (5.0, -4.5, mixer::REL_AUTO));
        // out-of-range values are pulled in
        let mut c = Engine::new(44100.0);
        load(&mut c, &[("mx_max_ceiling", "-99"), ("mx_max_release", "9")]);
        assert_eq!((c.max_ceiling_db, c.max_release), (mixer::MIN_CEILING_DB, mixer::REL_SLOW));
    }

    /// The peak the Maximizer holds a hot tone at with the engine's own ceiling conversion (what Engine::render does once per block).
    fn held_peak(e: &Engine) -> f32 {
        let ceiling = mixer::ceiling_linear(e.max_ceiling_db);
        let boost = 10f32.powf(e.max_boost_db.clamp(0.0, mixer::MAX_BOOST_DB) / 20.0);
        let mut l = mixer::Limiter::default();
        let mut top = 0.0f32;
        for i in 0..30_000 {
            // a slow tone, so its sample peaks are its true peaks
            let x = 1.2 * (2.0 * std::f32::consts::PI * 0.013 * i as f32).sin();
            let y = l.tick_ex([x, x], mixer::LimiterType::Maximizer, boost, ceiling, e.max_release, 44100.0);
            if i > 5000 {
                top = top.max(y[0].abs());
            }
        }
        top
    }

    /// HV-261 v2, through the settings loader as the app does it (Settings text -> mx lines -> load_mixer_kv): an existing file without a
    /// ceiling really plays at -0.3 dB (0.966), a file saved by this build keeps its ceiling, and a fresh engine plays at -1.0 dB (0.891).
    #[test]
    fn an_existing_settings_file_without_a_ceiling_plays_at_minus_0_3_db_and_a_fresh_install_at_minus_1() {
        let from_file = |text: &str| {
            let s = crate::app::Settings::from_text(text);
            let mut e = Engine::new(44100.0);
            for (k, v) in &s.mx {
                load_mixer_kv(&mut e, k, v);
            }
            e
        };
        let old = from_file("mx_limiter_type=2\nmx_max_boost=3.00\nmx_max_preset=0\n");
        assert_eq!(old.max_ceiling_db, mixer::LEGACY_CEILING_DB);
        let top = held_peak(&old);
        assert!((top - mixer::LIMIT_CEILING).abs() < 0.002, "an old file holds the peaks at the old ceiling: {top}");
        assert_eq!(mixer::ceiling_linear(old.max_ceiling_db).to_bits(), mixer::LIMIT_CEILING.to_bits(), "exactly the old constant, bit for bit");
        let new = from_file("mx_max_boost=3.00\nmx_max_ceiling=-3.00\nmx_max_release=1\n");
        assert_eq!(new.max_ceiling_db, -3.0);
        assert!((held_peak(&new) - 10f32.powf(-3.0 / 20.0)).abs() < 0.002, "a new file keeps its ceiling");
        let fresh = Engine::new(44100.0);
        assert_eq!(fresh.max_ceiling_db, mixer::DEFAULT_CEILING_DB);
        assert!((held_peak(&fresh) - 10f32.powf(-1.0 / 20.0)).abs() < 0.002, "a fresh install holds the peaks at -1.0 dB");
    }
}


/// LAY-017: the status-bar line after a Personal Layout is picked, "tick Vinyl home: 2 decks, Full record, Booth rig mapped." (a part the
/// layout keeps as it is is left out).
pub(crate) fn layout_status_line(l: &crate::layouts::PersonalLayout, decks: u8) -> String {
    let mut parts = vec![format!("{} deck{}", decks, if decks == 1 { "" } else { "s" })];
    if let Some(sk) = l.skin {
        parts.push(sk.row_name());
    }
    if let Some(r) = &l.rig {
        parts.push(format!("{r} mapped"));
    }
    format!("\u{2713} {}: {}.", l.name, parts.join(", "))
}
