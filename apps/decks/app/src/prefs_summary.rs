//! HV-172: the one-line summary a closed Preferences panel shows, and whether a value in the panel differs from the default.
//!
//! One table for all pages, keyed `Page/Section` (the key `prefs_tidy::panel` builds), so the page code only says "this is a
//! panel" and what it holds stays here, in plain words (HV-148: names of what is set; hardware-agnostic, no device brand). Every
//! panel has an entry (a test checks that the pages' panels are all here). "Changed" compares with the defaults of a new
//! install: `Prefs::default()`, a fresh `Engine` and `BrowserPrefs::default()`. Nothing here changes any setting.

use std::collections::HashMap;

use crate::app::{App, Prefs};
use crate::collection::BrowserPrefs;
use crate::engine::{Engine, Routing};
use crate::outputs::MixingMode;
use crate::outputs::Pair;

thread_local! {
    static DEFAULT_ENGINE: Engine = Engine::new(48000.0);
}

fn on(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn pair_text(p: &Pair) -> String {
    let c = |x: Option<u8>| x.map(|n| format!("Out {}", n as u32 + 1)).unwrap_or_else(|| "not connected".into());
    format!("{} and {}", c(p[0]), c(p[1]))
}

fn folders(n: usize) -> String {
    match n {
        0 => "no music folders yet".into(),
        1 => "1 music folder".into(),
        n => format!("{n} music folders"),
    }
}

fn routing_text(r: Routing) -> &'static str {
    match r {
        Routing::Off => "no headphones",
        Routing::Outputs34 => "headphones on outputs 3 and 4",
        Routing::Split => "headphones split (left ear main, right ear cue)",
        Routing::Device => "headphones on another sound card",
    }
}

/// Summaries for every panel: key -> (text, changed from default).
pub fn build(app: &App, eng: &Engine) -> HashMap<String, (String, bool)> {
    DEFAULT_ENGINE.with(|de| build_with(app, eng, de))
}

fn build_with(app: &App, eng: &Engine, de: &Engine) -> HashMap<String, (String, bool)> {
    let p = &app.prefs;
    let d = Prefs::default();
    let bp = &app.lib.prefs;
    let bd = BrowserPrefs::default();
    let mut m: HashMap<String, (String, bool)> = HashMap::new();
    let mut put = |key: &str, text: String, changed: bool| {
        m.insert(key.to_string(), (text, changed));
    };
    let not_yet = |_: ()| "Not available yet in Harvesta".to_string();

    // ---- Audio Setup
    let dev = app.main_device.clone().unwrap_or_else(|| "system default sound card".into());
    put("Audio Setup/Audio Setup", format!("{dev}, buffer {} frames", crate::audio::buffer_frames()), app.main_device.is_some());
    put("Audio Setup/Phono / Line", "Input channel: not supported yet".into(), false);
    put("Audio Setup/Routing", "Swap which output pair each deck plays on".into(), eng.outputs != de.outputs);
    let fb = crate::audio::fallback();
    put("Audio Setup/Built-in Soundcard", format!("Fall back to: {}", fb.clone().unwrap_or_else(|| "nothing chosen".into())), fb.is_some());
    put("Audio Setup/This Rig", "Guided set-up of music folders, sound card, mixer and controllers".into(), false);
    put("Audio Setup/Multi-Core", format!("Multi-Core Processing {}", on(eng.multicore)), eng.multicore != de.multicore);
    put("Audio Setup/Graphics", "A graphics mode was turned off on this computer".into(), false);

    // ---- Output Routing
    put("Output Routing/Mixing Mode", format!("{} mixing", if eng.mixing == MixingMode::External { "External" } else { "Internal" }), eng.mixing != de.mixing);
    for (i, n) in ["Output Deck A", "Output Deck B", "Output Deck C", "Output Deck D"].iter().enumerate() {
        put(&format!("Output Routing/{n}"), pair_text(&eng.outputs.decks[i]), eng.outputs.decks[i] != de.outputs.decks[i]);
    }
    put("Output Routing/Output Preview", pair_text(&eng.outputs.preview), eng.outputs.preview != de.outputs.preview);
    put("Output Routing/Output FX Return", pair_text(&eng.outputs.send), eng.outputs.send != de.outputs.send);
    put("Output Routing/Loop Recorder output", "Where the Loop Recorder plays in External mixing".into(), eng.ext.loop_output != de.ext.loop_output);
    put("Output Routing/Output Monitor", format!("{}{}", routing_text(eng.routing), if eng.monitor_mono { ", mono" } else { "" }), eng.routing != de.routing || eng.monitor_mono != de.monitor_mono || eng.outputs.monitor != de.outputs.monitor);
    put("Output Routing/Output Master", format!("{}{}", pair_text(&eng.outputs.master), if eng.master_mono { ", mono" } else { "" }), eng.outputs.master != de.outputs.master || eng.master_mono != de.master_mono);
    put("Output Routing/Output Record", pair_text(&eng.outputs.record), eng.outputs.record != de.outputs.record);

    // ---- Input Routing
    for n in ["Input Deck A", "Input Deck B", "Input Deck C", "Input Deck D", "Input FX Send (Ext)"] {
        put(&format!("Input Routing/{n}"), "Not connected (not available yet)".into(), false);
    }
    put("Input Routing/Input Aux", format!("Aux input: {}", p.aux_device.clone().unwrap_or_else(|| "not connected".into())), p.aux_device != d.aux_device);

    // ---- placeholder pages (greyed in Traktor's look)
    for k in ["External Sync/External Clock Source", "External Sync/MIDI Clock Settings", "Timecode Setup/Timecode Inputs", "Timecode Setup/Tracking", "Remix Decks/Remix Deck Layout", "Remix Decks/Behaviors", "Remix Decks/Saving", "Streaming/Beatport Streaming", "Streaming/Beatsource Streaming", "Broadcasting/Proxy Settings", "Broadcasting/Server Settings", "Broadcasting/Metadata Settings"] {
        put(k, not_yet(()), false);
    }

    // ---- Loading
    put("Loading/Loading", format!("Only into a stopped deck {}, stop at end {}, next at end {}", on(p.loading_only_stopped), on(p.stop_at_end), on(p.load_next_at_end)), [p.loading_only_stopped != d.loading_only_stopped, p.stop_at_end != d.stop_at_end, p.duplicate_same != d.duplicate_same, p.load_next_at_end != d.load_next_at_end, p.cue_to_load != d.cue_to_load, p.cue_first_beat != d.cue_first_beat, p.fade_markers != d.fade_markers, p.cruise_loops != d.cruise_loops].contains(&true));
    put("Loading/Loading to Deck", format!("Stems load on {}", if p.stem_on_alt { "Shift" } else { "the usual gesture" }), p.stem_on_alt != d.stem_on_alt);
    put("Loading/Resetting Controls", format!("Reset deck controls {}, mixer controls {}", on(p.reset_deck_on_load), on(p.reset_mixer_on_load)), p.reset_deck_on_load != d.reset_deck_on_load || p.reset_mixer_on_load != d.reset_mixer_on_load);

    // ---- Transport
    put("Transport/Tempo", format!("Tempo range {} %", eng.decks[0].range as i32), eng.decks[0].range != de.decks[0].range);
    put("Transport/Tempo Bend", format!("Sensitivity {:.0} %, progressive {}", eng.bend_sens, on(p.bend_progressive)), p.bend_progressive != d.bend_progressive || (eng.bend_sens - de.bend_sens).abs() > 1e-3);
    put("Transport/Sync Mode", format!("{} Sync, hand over to Master Clock {}", if eng.beat_sync { "Beat" } else { "Tempo" }, on(eng.sync_to_clock)), eng.beat_sync != de.beat_sync || eng.sync_to_clock != de.sync_to_clock || eng.on_air_master != de.on_air_master);
    put("Transport/Key Lock", format!("Key lock {} when scratching, resulting key {}", if p.keylock_scratch { "stays on" } else { "turns off" }, on(p.show_result_key)), p.keylock_scratch != d.keylock_scratch || p.show_result_key != d.show_result_key);
    put("Transport/Loops", format!("Auto-detect size {} sec", p.autodetect_secs), p.autodetect_secs != d.autodetect_secs);
    put("Transport/Play Count", format!("Minimum playtime {:.1} sec", p.min_playtime), (p.min_playtime - d.min_playtime).abs() > 1e-6);
    put("Transport/Beat Counter", format!("{} bars per phrase", p.bars_per_phrase), p.bars_per_phrase != d.bars_per_phrase);
    put("Transport/Mouse Control", format!("Mode: {}", if p.mouse_snap { "Snap" } else { "Free" }), p.mouse_snap != d.mouse_snap);
    put("Transport/Cue Play (CUP) Mode", format!("Mode: {}", if p.cup_release { "Release" } else { "Hold" }), p.cup_release != d.cup_release);
    put("Transport/Harvesta", format!("Phase sync on loop exit {}, cue stab {}", on(eng.phase_sync_on_exit), if p.cue_stab_glide { "glides" } else { "performative" }), eng.phase_sync_on_exit != de.phase_sync_on_exit || p.cue_stab_glide != d.cue_stab_glide);

    // ---- Decks Layout
    put("Decks Layout/Deck Flavor", "Which kind of deck each deck is".into(), p.stem_flavor != d.stem_flavor || p.remix_flavor != d.remix_flavor || p.live_flavor != d.live_flavor || p.loop_flavor != d.loop_flavor);
    put("Decks Layout/Deck Layout", format!("{} decks", p.decks), p.decks != d.decks);
    put("Decks Layout/Tempo Fader", "Which decks show a tempo fader".into(), p.tempo_fader != d.tempo_fader);
    put("Decks Layout/Platter / Scope", "Not available yet in Harvesta".into(), false);
    put("Decks Layout/Waveform", format!("Grid {}, minute markers {}, bar markers {}", ["full", "dim", "ticks", "invisible"][p.grid_mode.min(3) as usize], on(p.minute_markers), on(p.bar_markers)), p.grid_mode != d.grid_mode || p.minute_markers != d.minute_markers || p.bar_markers != d.bar_markers || p.grid_contrast != d.grid_contrast || p.grid_reset_downbeat != d.grid_reset_downbeat);
    put("Decks Layout/Overview Stripe", format!("Cue points: {}; grid: {}", crate::ui_settings::STRIPE_CUE_CHOICES[(p.stripe_cue_vis as usize).min(2)].to_lowercase(), crate::ui_settings::STRIPE_GRID_CHOICES[(p.stripe_grid_vis as usize).min(2)].to_lowercase()), p.stripe_cue_vis != d.stripe_cue_vis || p.stripe_grid_vis != d.stripe_grid_vis);
    put("Decks Layout/Deck Header", format!("Cover art {}, phase meter {}", on(p.show_cover), on(p.show_phase)), p.show_cover != d.show_cover || p.show_phase != d.show_phase);

    // ---- Track Decks
    put("Track Decks/Deck Header", "Which three fields each header row shows".into(), p.header != d.header);
    put("Track Decks/Advanced Tabs", "Which page each deck's advanced tab opens".into(), p.adv_tabs != d.adv_tabs);
    put("Track Decks/Miscellaneous", format!("End warning {} sec, zoom {:.0}", p.warning_secs, p.default_zoom), p.warning_secs != d.warning_secs || p.playmarker != d.playmarker || (p.default_zoom - d.default_zoom).abs() > 1e-6);

    // ---- Mixer
    put("Mixer/EQ/Filter Selection", format!("EQ {}, filter {}", eng.eq_type.name(), eng.filter_type.name()), eng.eq_type != de.eq_type || eng.filter_type != de.filter_type);
    put("Mixer/Mixer FX", "Mixer effect choices".into(), false);
    put("Mixer/Crossfader", format!("Auto crossfade {:.1} sec, curve {:.0}", eng.auto_fade_secs, eng.xf_curve), (eng.auto_fade_secs - de.auto_fade_secs).abs() > 1e-3 || (eng.xf_curve - de.xf_curve).abs() > 1e-3);
    put("Mixer/Mixer Layout", format!("EQ/fader {}, key-lock/gain/cue {}, crossfader {}", on(p.mixer_eq_fader), on(p.mixer_fkgcb), on(p.mixer_xfader)), p.mixer_eq_fader != d.mixer_eq_fader || p.mixer_fkgcb != d.mixer_fkgcb || p.mixer_xfader != d.mixer_xfader);
    put("Mixer/Internal Mixing Mode", format!("Limiter {}, {}, headroom {:.0} dB, autogain {}, meters {}", on(eng.limiter_on), eng.limiter_type.name(), eng.headroom_db, on(eng.autogain), if eng.meter_post_fader { "after fader" } else { "before fader" }), eng.meter_post_fader != de.meter_post_fader || eng.limiter_on != de.limiter_on || eng.limiter_type != de.limiter_type || (eng.headroom_db - de.headroom_db).abs() > 1e-3 || eng.autogain != de.autogain || eng.headroom_meters != de.headroom_meters);
    put("Mixer/External Mixing Mode", format!("Limiter {}, headroom {:.0} dB, autogain {}", on(eng.ext.limiter), eng.ext.headroom_db, on(eng.ext.autogain)), eng.ext.limiter != de.ext.limiter || (eng.ext.headroom_db - de.ext.headroom_db).abs() > 1e-3 || eng.ext.autogain != de.ext.autogain || eng.ext.eq_gain != de.ext.eq_gain);

    // ---- Maximizer
    put("Maximizer/Maximizer", format!("Boost {:.1} dB, ceiling {:.1} dB, release {}", eng.max_boost_db, eng.max_ceiling_db, crate::mixer::MAX_RELEASES[eng.max_release.min(2) as usize].0), (eng.max_boost_db - de.max_boost_db).abs() > 1e-3 || (eng.max_ceiling_db - de.max_ceiling_db).abs() > 1e-3 || eng.max_release != de.max_release);

    // ---- Global Settings
    put("Global Settings/Global Section", format!("Global section {}", on(p.show_global)), p.show_global != d.show_global);
    put("Global Settings/Miscellaneous", format!("Tooltips {}, deck header warnings {}, fullscreen at start {}", on(p.show_tooltips), on(p.header_warnings), on(p.fullscreen_on_startup)), p.show_tooltips != d.show_tooltips || p.header_warnings != d.header_warnings || p.deck_focus != d.deck_focus || p.fullscreen_on_startup != d.fullscreen_on_startup || p.show_values != d.show_values);
    put("Global Settings/Usage Data Tracking", "Harvesta sends no usage data".into(), false);
    let th = crate::heatguard::thresholds();
    put("Global Settings/Heat and power guard", format!("Reduce at {:.0} C, or on battery under {} %", th.hot_c, th.low_battery_pct), th != crate::heatguard::Thresholds::default());
    put("Global Settings/Power", format!("DJ power plan while playing: {}", on(p.power_plan)), p.power_plan != d.power_plan);
    put("Global Settings/Updates", format!("Check for updates {}, install at next start {}", on(p.update_check), on(p.update_install)), p.update_check != d.update_check || p.update_install != d.update_install);
    put("Global Settings/DJ Power Mode", format!("{} features on, close when idle {}", p.dj.ticks.iter().filter(|b| **b).count(), on(p.dj.idle_close)), p.dj != d.dj);
    put("Global Settings/Advanced", if p.hidden_dialogs.is_empty() { "No hidden dialogs to show again".into() } else { format!("{} hidden dialog(s) can be shown again", p.hidden_dialogs.len()) }, !p.hidden_dialogs.is_empty());
    put("Global Settings/Dark booth", format!("Dark booth mode {}", on(p.booth_on)), p.booth_on != d.booth_on || p.booth_tint != d.booth_tint || p.booth_scale != d.booth_scale);

    // ---- Effects
    put("Effects/FX Unit Routing", format!("{} effect units, restore parameters {}", if eng.fx.four { 4 } else { 2 }, on(eng.fx.restore_on_switch)), eng.fx.four != de.fx.four || eng.fx.restore_on_switch != de.fx.restore_on_switch);
    let ab = (crate::fx::PORT_RAMP.load(std::sync::atomic::Ordering::Relaxed), crate::fx::PORT_TAPE.load(std::sync::atomic::Ordering::Relaxed));
    put("Effects/Advanced", format!("Ramp Delay Traktor port {}, Tape Delay Traktor port {}", on(ab.0), on(ab.1)), ab.0 || ab.1);
    put("Effects/FX Panel Mode", "Single, Group or Pattern Player for each unit".into(), false);
    put("Effects/FX Pre-Selection", format!("{} effects in the pre-selection list", eng.fx.presel.len()), eng.fx.presel != de.fx.presel);

    // ---- Mix Recorder
    put("Mix Recorder/Source", format!("{} source", if p.rec_external { "External" } else { "Internal" }), p.rec_external != d.rec_external || p.rec_input != d.rec_input);
    put("Mix Recorder/File", format!("Prefix {}, split at {} MB", p.rec_prefix, p.rec_split_mb), p.rec_prefix != d.rec_prefix || p.rec_split_mb != d.rec_split_mb || p.rec_dir != d.rec_dir || p.rec_auto_start != d.rec_auto_start);

    // ---- Loop Recorder
    put("Loop Recorder/Latency", format!("Recording latency {:.0} ms", eng.looprec.rec_latency), (eng.looprec.rec_latency - de.looprec.rec_latency).abs() > 1e-3);
    put("Loop Recorder/Saved loops", format!("Storage limit {:.0} GB", p.loop_limit_gb), (p.loop_limit_gb - d.loop_limit_gb).abs() > 1e-6);
    put("Loop Recorder/Overdubbing", format!("Decay {:.0} %, overdub from {}", eng.looprec.decay * 100.0, if eng.looprec.dub_from_main { "the main mix" } else { "the loop's own source" }), (eng.looprec.decay - de.looprec.decay).abs() > 1e-6 || eng.looprec.dub_from_main != de.looprec.dub_from_main);

    // ---- Browser Details
    put("Browser Details/Editing", format!("Font {} {:.0} pt, row height {:.0}", bp.font_face, bp.font_size, bp.row_height), bp.font_face != bd.font_face || (bp.font_size - bd.font_size).abs() > 1e-3 || (bp.row_height - bd.row_height).abs() > 1e-3 || bp.inline_edit != bd.inline_edit);
    put("Browser Details/Browser Details", format!("Cover {}, favorites {}, status {}", on(bp.show_cover), on(bp.show_favorites), on(bp.show_status)), bp.show_cover != bd.show_cover || bp.show_favorites != bd.show_favorites || bp.show_status != bd.show_status || bp.show_preview != bd.show_preview || bp.show_track_info != bd.show_track_info || bp.key_highlight != bd.key_highlight || bp.key_ref_focus != bd.key_ref_focus);
    put("Browser Details/Beatport Search", "Number of results retrieved".into(), false);

    // ---- Layout Manager
    put("Layout Manager/Layout Manager", format!("{} personal layout{}", p.layouts.list.len(), if p.layouts.list.len() == 1 { "" } else { "s" }), !p.layouts.list.is_empty());

    // ---- File Management
    put("File Management/File Management", format!("Import at start {}, determine track time {}, analyse new tracks {}", on(bp.import_at_startup), on(bp.read_time), on(bp.analyze_on_import)), bp.import_at_startup != bd.import_at_startup || bp.read_time != bd.read_time || bp.analyze_on_import != bd.analyze_on_import || bp.analyze_on_load != bd.analyze_on_load);
    put("File Management/Advanced", format!("Consistency check report at start {}", on(bp.consistency_on_startup)), bp.consistency_on_startup != bd.consistency_on_startup);
    put("File Management/File structure mode", format!("Structure: {}", crate::collection::FILE_STRUCTURES[bp.file_structure.min(3)]), bp.file_structure != bd.file_structure);
    put("File Management/Tag writing mode", "Tags are never written to music files".into(), false);
    put("File Management/Directories", format!("Sample folder: {}", p.sample_dir.as_ref().map(|x| x.display().to_string()).unwrap_or_else(|| "default".into())), p.sample_dir != d.sample_dir || bp.itunes_xml != bd.itunes_xml);
    put("File Management/Music Folders", folders(bp.music_folders.len()), false);

    // ---- Analyze Options
    put("Analyze Options/Analyze Options", format!("{}, analyse on load {}", ["No markers", "Only grid marker", "Grid marker and cue point"][(bp.auto_markers as usize).min(2)], on(bp.analyze_on_load)), bp.auto_markers != bd.auto_markers || bp.analyze_on_load != bd.analyze_on_load);
    put("Analyze Options/Musical Key", format!("Shown as {}, written to exports as {}", crate::track::KEY_MODES[(crate::track::key_mode() as usize).min(2)], crate::track::KEY_MODES[(crate::track::key_export_mode() as usize).min(3)]), false);
    put("Analyze Options/Advanced", format!("Stem model: {}", if p.stems_vocal { "vocal model (slower)" } else { "standard" }), p.stems_vocal != d.stems_vocal || p.stems_eco != d.stems_eco);
    put(
        "Analyze Options/Stem Separation",
        format!(
            "Backend {}, model {}, de-bleed {}, speed {}",
            p.stems_backend.label(),
            p.stems_algorithm.label(),
            p.stems_debleed.label(),
            p.stems_speed.label()
        ),
        p.stems_load != d.stems_load
            || p.stems_library != d.stems_library
            || p.stems_compact != d.stems_compact
            || p.stems_speed != d.stems_speed
            || p.stems_vocal != d.stems_vocal
            || p.stems_backend != d.stems_backend
            || p.stems_algorithm != d.stems_algorithm
            || p.stems_debleed != d.stems_debleed,
    );
    m
}
