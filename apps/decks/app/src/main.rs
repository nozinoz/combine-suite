#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// The version shown to the user, from Cargo.toml: "0.2" (a patch release shows "0.2.1").
/// Every update that goes to the laptop raises it and is tagged in git (CHANGELOG.md).
pub fn version() -> &'static str {
    let v = env!("CARGO_PKG_VERSION");
    v.strip_suffix(".0").unwrap_or(v)
}

mod app;
#[allow(dead_code)]
mod echocancel;
mod session_end;
#[allow(dead_code)]
mod stripe;
mod frameprof;
mod screen_rate;
mod surface_guard;
#[cfg(test)]
mod budgets;
#[allow(dead_code)]
mod gpu;
mod audio;
mod browser_logic;
#[allow(dead_code)]
mod collection;
mod cruise;
#[allow(dead_code)]
mod datafolder;
mod db2;
mod devprobe;
mod djmode;
mod dropin;
mod engine;
#[allow(dead_code)]
mod fx;
#[allow(dead_code)]
mod pipe_door_server;
#[cfg(test)]
mod fx_fit;
mod grid;
mod crash;
mod health;
#[allow(dead_code)]
mod heatguard;
#[cfg(windows)]
mod install;
mod memguard;
#[allow(dead_code)]
mod keyboard;
#[allow(dead_code)]
mod controllers;
mod controllers_hercules;
mod controllers_pio2;
mod controllers_roland;
#[allow(dead_code)]
#[cfg(test)]
mod capture;
mod layouts;
mod library;
#[allow(dead_code)]
mod old_names;
#[allow(dead_code)]
mod looprec;
// HV-114: the Loop Recorder's earlier loops, kept in the data folder (used by the list next to the recorder)
#[allow(dead_code)]
mod loop_move;
#[allow(dead_code)]
mod loop_store;
// HV-121: the stems model as its own hash-checked download (1.0.1)
#[allow(dead_code)]
mod model_dl;
// HV-282: curated official driver links and a confirmed, checked download
#[allow(dead_code)]
mod driver_links;
// HV-283: recognise a connected controller and its compatibility
#[allow(dead_code)]
mod controller_check;
#[allow(dead_code)]
mod ctl_guess;
#[allow(dead_code)]
mod first_mapping;
mod community_maps;
mod deck_pick;
#[allow(dead_code)]
mod ui_loop_list;
mod ui_loops_view;
#[allow(dead_code)]
mod midi;
mod mixer;
#[allow(dead_code)]
mod keydetect;
#[allow(dead_code)]
mod darkbooth;
mod cheatsheet;
mod keymatch;
mod audioprobe;

/// HV-144(b) probe: counts what the audio thread allocates and frees (only when HARVESTA_STREAM_PROBE=1 in a test build; otherwise one relaxed load).
#[cfg(not(test))]
#[global_allocator]
static PROBE_ALLOC: audioprobe::ProbeAlloc = audioprobe::ProbeAlloc;

#[allow(dead_code)]
mod stream;
mod keyhybrid;
#[cfg(test)]
mod loadcost;
#[cfg(test)]
mod gridprobe;
pub use combine_engine::{autogrid, clean_dsp, dsp_pick, isolator, truepeak};
mod pattern;
#[allow(dead_code)]
mod remix;
mod outputs;
#[allow(dead_code)]
mod power;
#[allow(dead_code)]
mod pregig;
#[allow(dead_code)]
mod rectracklist;
#[allow(dead_code)]
mod pregigfix;
mod recorder;
#[allow(dead_code)]
mod rig;
#[allow(dead_code)]
mod firstrun;
mod handover;
pub use combine_io::testtone;
#[allow(dead_code)]
mod ui_firstrun;
mod ui_guide;
mod ui_oldcopy;
mod ui_rig;
mod tsi_export;
mod playdiag;
mod cbmarks;
#[cfg(test)]
mod hv230_tests;
#[cfg(test)]
mod hv231_tests;
#[cfg(test)]
mod hv230s2_tests;
#[allow(dead_code)]
mod rt;
mod safe_write;
mod single;
mod build_info;
// HV-142: the guard around OpenVINO's compiled-model cache
mod ov_cache;
#[allow(dead_code)]
mod stems;
mod stems_store;
mod nistem;
#[allow(dead_code)]
mod stemdeck;
#[allow(dead_code)]
mod stemjobs;
mod stemmask;
#[allow(dead_code)]
mod livestems;
#[allow(dead_code)]
mod stretch;
mod workpool;
#[cfg(test)]
mod grid_exp;
#[cfg(test)]
mod grid_verify;
#[cfg(test)]
mod sync_real;
#[cfg(test)]
mod sync_tests;
#[cfg(test)]
mod keylock_tests;
#[cfg(test)]
mod rig_tests;
#[cfg(test)]
mod rig_rehearsal;
#[cfg(test)]
mod visual_tests;
#[cfg(test)]
mod tooltip_tests;
#[cfg(test)]
mod prefs_tidy_tests;
#[cfg(test)]
mod prefs_save_tests;
#[cfg(windows)]
mod setup;
#[allow(dead_code)]
mod ctl_rigs;
mod ui_rigs;
mod shotstate;
#[allow(dead_code)]
mod setups;
mod soak;
mod testrun;
mod logo;
mod splash;
mod crate_sync;
#[allow(dead_code)]
mod crate_library_reader;
#[allow(dead_code)]
mod console_telemetry;
#[allow(dead_code)]
mod v2_engine_bridge;
mod sys;
mod stabtrace;
mod teststall;
mod tempo_hv183;
#[cfg(windows)]
mod syscheck;
mod tags;
mod traktor_commands;
#[allow(dead_code)]
mod track;
mod transport;
mod ui_browser;
mod ui_deck;
mod ui_ceditor;
mod ui_dialogs;
mod ui_vinyl;
#[allow(dead_code)]
mod ui_addctl;
mod ui_controller;
mod ui_devices;
mod ui_main;
mod ui_master;
mod prefs_search;
mod prefs_summary;
#[allow(dead_code)]
mod prefs_tidy;
mod ui_prefs2;
#[allow(dead_code)]
mod loopdeck;
#[allow(dead_code)]
mod kgroup;
mod ui_loopdeck;
#[allow(dead_code)]
mod ui_loopicons;
mod brand;
mod ui_remix;
#[allow(dead_code)]
mod ui_settings;
mod ui_x1map;
#[allow(dead_code)]
mod rollback;
mod update;
#[cfg(test)]
mod hv148_wording;
mod keylock_bench;
#[allow(dead_code)]
mod wave;
mod widgets;
#[cfg(windows)]
mod win_ffi;
mod winstate;
mod witness;
#[allow(dead_code)]
mod x1;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // HV-117: what this build was compiled with, for tools\release.ps1
    // HV-139: how long reading the heat, clock and battery takes (nothing is changed)
    if let Some(i) = args.iter().position(|a| a == "--heat-readings") {
        heatguard::print_readings(args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(30), args.iter().any(|a| a == "--load"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--build-info") {
        println!("{}", build_info::line());
        std::process::exit(0);
    }
    if args.iter().any(|a| a == "--plugin-worker") {
        if let Err(e) = combine_io::plugin_host::run_plugin_worker_stdio() {
            eprintln!("DECKS plugin worker failed: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    // 1.1.0 gate: the update check's HTTPS runs here, in a short-lived child (update.rs), so the TLS handles never stay in the app;
    // it takes no run right and starts nothing else
    if let Some(i) = args.iter().position(|a| a == "--update-check") {
        std::process::exit(update::child_entry(&args[i + 1..]));
    }
    // HV-153: the memory peak and time of reading a song's stems into a deck, old decode against chunked
    #[cfg(feature = "stems")]
    if let Some(i) = args.iter().position(|a| a == "--stem-load-bench" || a == "--stem-load-bench-run") {
        std::process::exit(stems::load_bench(&args[i..]));
    }
    // HV-144(b): how fast songs decode here, per format (reads a folder, changes nothing)
    if let Some(i) = args.iter().position(|a| a == "--decode-bench") {
        std::process::exit(stream::decode_bench(&args[i..]));
    }
    // HV-081: the same exe is also the stems separation child (stemjobs.rs starts it)
    if let Some(i) = args.iter().position(|a| a == "--separate") {
        std::process::exit(stems::child_entry(&args[i + 1..]));
    }
    // Item #4: Photon backend stem separation child
    if let Some(i) = args.iter().position(|a| a == "--separate-photon") {
        std::process::exit(stems::photon_child_entry(&args[i + 1..]));
    }
    // HV-084 phase D: and the live stems child (livestems.rs starts it while the song plays)
    // HV-103: the key lock engines' cost, without a sound card
    if let Some(i) = args.iter().position(|a| a == "--keylock-bench") {
        std::process::exit(keylock_bench::run(&args[i + 1..]));
    }
    if let Some(i) = args.iter().position(|a| a == "--separate-live") {
        std::process::exit(stems::live_child_entry(&args[i + 1..]));
    }
    // the same exe is also the setup wizard, the uninstaller and setup's administrator half
    #[cfg(windows)]
    {
        if args.iter().any(|a| a == "--version-info") {
            install::print_version_info();
            return Ok(());
        }
        if args.iter().any(|a| a == "--uninstall-plan") {
            install::print_uninstall_plan();
            return Ok(());
        }
        if args.iter().any(|a| a == "--setup-plan") {
            install::print_setup_plan();
            return Ok(());
        }
        if let Some(arm) = install::elevated_arm(&args) {
            std::process::exit(install::run_elevated_arm(arm, &args));
        }
        if args.iter().any(|a| a == "--uninstall") {
            return setup::run_uninstall();
        }
        if install::is_setup(&args) {
            return setup::run_setup();
        }
    }
    let mut attach_door: Option<String> = None;
    match v2_engine_bridge::service_door::parse_cli_door_args(&args) {
        Ok(Some(v2_engine_bridge::service_door::CliDoorMode::HeadlessService {
            bind_addr,
            max_ticks,
        })) => {
            if let Err(e) = v2_engine_bridge::service_door::run_headless_service(&bind_addr, max_ticks) {
                eprintln!("DECKS headless service failed: {e}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Ok(Some(v2_engine_bridge::service_door::CliDoorMode::ServiceDaemon {
            bind_addr,
            max_ticks,
        })) => {
            if let Err(e) = v2_engine_bridge::service_door::run_service_daemon(&bind_addr, max_ticks) {
                eprintln!("DECKS service daemon failed: {e}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Ok(Some(v2_engine_bridge::service_door::CliDoorMode::AttachDoor { addr })) => {
            attach_door = Some(addr);
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("DECKS: {e}");
            std::process::exit(2);
        }
    }
    let mut shot: Option<PathBuf> = None;
    let mut four = false;
    let mut skip_setup = false;
    let mut layout_arg: Option<String> = None;
    let mut rec_panel = false;
    let mut loop_panel = false;
    let mut prefs_page: Option<usize> = None;
    // HV-136, screenshot runs only: --booth red|amber|dim switches the dark-booth mode on (never saved), --cheat holds the cheat sheet
    let mut booth_arg: Option<u8> = None;
    let mut cheat_arg = false;
    let mut end_flash_arg = false;
    let mut clip_arg = false;
    let mut no_devices_arg = 0u8;
    let mut devices_arg = false;
    let mut soak_minutes: Option<f64> = None;
    // HV-086/088: DJ power mode for this soak run only (the user, 14 Nov 2026: "Keep the yoga as
    // the lowest spec laptop allowed. Noting aggressive DJ mode will be on.")
    let mut dj_test: Option<String> = None;
    let mut decks_arg: Option<u8> = None;
    let mut external = false;
    let mut size_arg: Option<[f32; 2]> = None;
    let mut deck_size_arg: Option<String> = None;
    let mut no_mixer = false;
    let mut shot_state: Option<String> = None;
    let mut wave_mode_arg: Option<widgets::WaveMode> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            shot = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if args[i] == "--booth" && i + 1 < args.len() {
            booth_arg = match args[i + 1].as_str() {
                "red" => Some(0),
                "amber" => Some(1),
                "dim" => Some(2),
                _ => None,
            };
            i += 1;
        } else if args[i] == "--no-devices" && i + 1 < args.len() {
            no_devices_arg = if args[i + 1] == "some" { 2 } else { 1 };
            i += 1;
        } else if args[i] == "--clip" {
            clip_arg = true;
        } else if args[i] == "--end-flash" {
            end_flash_arg = true;
        } else if args[i] == "--cheat" {
            cheat_arg = true;
        } else if args[i] == "--devices" {
            devices_arg = true;
        } else if args[i] == "--prefs" && i + 1 < args.len() {
            prefs_page = args[i + 1].parse().ok();
            i += 1;
        } else if args[i] == "--layout" && i + 1 < args.len() {
            layout_arg = Some(args[i + 1].clone());
            skip_setup = true;
            i += 1;
        } else if args[i] == "--size" && i + 1 < args.len() {
            // --size WxH: the window's inner size, e.g. 3840x2120 to match the reference/visual captures
            size_arg = args[i + 1].split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
            i += 1;
        } else if args[i] == "--external" {
            external = true;
        } else if args[i] == "--deck-size" && i + 1 < args.len() {
            // --deck-size AB[/CD] (after --layout): deck sizes by name, e.g. Small/Essential
            deck_size_arg = Some(args[i + 1].clone());
            i += 1;
        } else if args[i] == "--shot-state" && i + 1 < args.len() {
            // --shot-state ticks=110,rig,x1=both,expand,first-run: states a click would reach (shotstate.rs)
            shot_state = Some(args[i + 1].clone());
            i += 1;
        } else if args[i] == "--no-mixer" {
            // --no-mixer: Mixer Layout with EQ + Fader and Filter + Key + Gain + Cue + Balance off
            no_mixer = true;
        } else if args[i] == "--decks" && i + 1 < args.len() {
            decks_arg = args[i + 1].parse().ok();
            i += 1;
        } else if args[i] == "--wave-mode" && i + 1 < args.len() {
            wave_mode_arg = widgets::WaveMode::from_name(&args[i + 1]);
            i += 1;
        } else if args[i] == "--analyze-all" {
            // HV-021/049: fill the analysis cache for the whole collection, with no window and no
            // sound card; it reads the music files and writes only into the data folder
            std::process::exit(analyze_all());
        } else if args[i] == "--gain-report" && i + 3 < args.len() {
            // HV-016: the auto-gain model on real tracks against Traktor's stored gain. Reads the
            // music files only; writes one CSV (no window, no sound card, no data folder)
            std::process::exit(library::gain_report(std::path::Path::new(&args[i + 1]), std::path::Path::new(&args[i + 2]), std::path::Path::new(&args[i + 3])));
        } else if args[i] == "--soak" && i + 1 < args.len() {
            soak_minutes = args[i + 1].parse().ok();
            skip_setup = true;
            i += 1;
        } else if args[i] == "--recorder-panel" {
            rec_panel = true;
        } else if args[i] == "--loop-recorder-panel" {
            loop_panel = true;
        } else if args[i] == "--main" {
            skip_setup = true;
        } else if args[i] == "--four-decks" {
            four = true;
        } else if args[i] == "--dj-mode" && i + 1 < args.len() {
            dj_test = Some(args[i + 1].clone());
            i += 1;
        } else if args[i] == "--updated-from" || args[i] == "--attach-door" {
            i += 1;
        }
        i += 1;
    }
    let updated_from = update::updated_from(&args);
    // Only one copy runs at a time (single.rs): a second start shows the running window and ends
    // (exit code 0). The start after "Install and restart" (--updated-from) instead waits for the
    // old version to exit. The screenshot and soak runs are test entry points that must work next
    // to a running copy, so they neither take the right to run nor are stopped by it.
    let test_run = shot.is_some() || soak_minutes.is_some();
    // rc.40: the test-only commands (testrun.rs), only in the two test runs
    let test_cmds = match testrun::TestCmds::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("DECKS: {e}");
            std::process::exit(2);
        }
    };
    if let Some(m) = dj_test.as_deref() {
        if soak_minutes.is_none() {
            eprintln!("DECKS: --dj-mode works only with --soak <minutes>");
            std::process::exit(2);
        }
        if djmode::test_preset(m).is_none() {
            eprintln!("DECKS: --dj-mode takes mild or aggressive, not {m}");
            std::process::exit(2);
        }
    }
    if test_cmds.is_some() && !test_run {
        eprintln!("DECKS: --load, --stem, --track, --stemdeck, --fx and --script work only with --soak <minutes> or --screenshot <file>");
        std::process::exit(2);
    }
    if test_run {
        app::NO_SAVE.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let _single = if test_run || attach_door.is_some() {
        None
    } else {
        match single::acquire(updated_from.is_some()) {
            Some(g) => Some(g),
            None => return Ok(()),
        }
    };
    // HV-045: the data folder moves from its old name to %APPDATA%\Harvesta before anything reads
    // it (settings, window state, collection, logs); the test runs only use whichever is there
    let moved = if test_run { None } else { Some(datafolder::move_at_start()) };
    // HV-080: the offline crash reporter (the soak runs too: they are what finds crashes)
    let reporting = shot.is_none();
    if reporting {
        crash::install();
        if args.iter().any(|a| a == "--crash-test") {
            crash::crash_test();
        }
        // rc.37: a crash later in the run (after DJ power mode has set its Windows values), to
        // check that the next start puts them back (`--crash-after 20`)
        if let Some(s) = args.iter().position(|a| a == "--crash-after").and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<u64>().ok()) {
            crash::crash_after(s);
        }
    }
    let crash_report = if test_run { None } else { crash::take_new_report() };
    // a downloaded update with "Install automatically" on starts instead of this version
    if shot.is_none() {
        update::at_startup();
        // Settings > Apps shows the version now running (after an update)
        #[cfg(windows)]
        std::thread::spawn(install::refresh_registration);
    }
    // first thing on screen while the app loads (not for the screenshot runs)
    if shot.is_none() {
        splash::show();
    }

    // the window opens where and how big it was last time (winstate.rs), unless that is off every screen
    let saved = if test_run { None } else { winstate::load() };
    let plan = winstate::plan(saved.as_ref(), &winstate::monitors(), [1280.0, 990.0], [1100.0, 700.0]);
    let saved = saved.filter(|_| plan.pos.is_some());
    let plan = winstate::Plan { size: size_arg.unwrap_or(plan.size), ..plan };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(plan.size)
        .with_min_inner_size([1100.0, 700.0])
        .with_title("DECKS") // TA-01: DECKS rename (no version); single.rs finds this window by title AND program
        .with_icon(brand::initial_icon());
    if let Some(p) = plan.pos {
        viewport = viewport.with_position(p);
    }
    if plan.maximized {
        viewport = viewport.with_maximized(true);
    }
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    // HV-086: DirectX 12 first on Windows; a backend that never drew a first frame is skipped
    let gpu_choice = if test_run {
        // next rc: test runs (screenshots, soaks) also draw with one backend, read only (rc.35 gpu.rs)
        gpu::for_setup(&gpu::data_dir(), &mut options);
        None
    } else {
        gpu::apply(&gpu::data_dir(), &mut options)
    };
    if shot.is_none() {
        // the booth test hooks are for screenshot runs only: a normal start would save what they set
        booth_arg = None;
        cheat_arg = false;
        devices_arg = false;
        end_flash_arg = false;
        clip_arg = false;
        no_devices_arg = 0;
    }
    // gig safety: a lost or invalid display must not panic the app (surface_guard.rs): our surface policy here, our device error handler below
    surface_guard::install_policy(&mut options);
    // 1.1.2, once: the leftover Music\Harvesta Recordings folder gets its new name and the stored paths follow (library.rs)
    if !test_run {
        if let Some(music) = library::default_music_folder() {
            if let Some(what) = library::migrate_recordings_folder(&music, &library::data_dir()) {
                health::event("recordings_folder", &what);
            }
        }
    }
    let result = eframe::run_native(
        // the app name eframe is given (no eframe persistence is built, so nothing is saved under it); it was "Harvesta v0.1" up to 1.1.1
        "DECKS",
        options,
        Box::new(move |cc| Ok(Box::new({
            splash::step("Reading your settings");
            if let Some(rs) = cc.wgpu_render_state.as_ref() {
                surface_guard::install_handler(&rs.device);
                surface_guard::start_test_fault(rs.device.clone());
            }
            let is_shot = shot.is_some();
            let mut a = app::App::new(cc, shot, four);
            if let Some(addr) = attach_door.as_deref() {
                a.attach_to_door(addr);
            }
            if !test_run {
                brand::watch_theme(&cc.egui_ctx);
            }
            // layout, decks, deck sizes, mixer and mixing mode: app::ShotOpts (shared with the visual tests)
            app::ShotOpts { layout: layout_arg.clone(), decks: decks_arg, deck_size: deck_size_arg.clone(), external, no_mixer, wave_mode: wave_mode_arg }.apply(&mut a);
            if is_shot && decks_arg.is_some_and(|n| n >= 4) {
                let e = a.engine.clone();
                let mut eng = e.lock().unwrap();
                for d in 2..4 {
                    if eng.decks[d].track.is_none() {
                        let demo = &library::DEMOS[d % library::DEMOS.len()];
                        let t = track::demo_track(demo.title, demo.bpm, demo.bars, demo.root, demo.style);
                        a.entries[d].bpm = Some(t.bpm);
                        a.entries[d].seconds = Some(t.seconds());
                        a.entries[d].key = t.key;
                        let b = t.beat_frames();
                        let off = t.grid_offset;
                        eng.decks[d].load(std::sync::Arc::new(t), Some(d));
                        eng.decks[d].pos = off + b * (64.0 + 16.0 * d as f64);
                        eng.decks[d].cue = off;
                    }
                }
            }
            if rec_panel {
                a.global[1] = app::GlobalPanel::AudioRecorder;
            }
            if loop_panel {
                a.global[0] = app::GlobalPanel::LoopRecorder;
            }
            if skip_setup {
                a.show_settings = false;
                a.prefs_full = false;
            }
            if let Some(t) = booth_arg {
                a.prefs.booth_on = true;
                a.prefs.booth_tint = t;
            }
            a.cheat_open = cheat_arg;
            if no_devices_arg != 0 {
                crate::darkbooth::SHOT_DEVICES.store(no_devices_arg, std::sync::atomic::Ordering::Relaxed);
            }
            if clip_arg {
                crate::darkbooth::SHOT_FORCE_CLIP.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if end_flash_arg {
                crate::ui_deck::SHOT_FORCE_WARN.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if devices_arg {
                // the Devices page with the pre-gig check running
                ui_devices::open(true);
            }
            if let Some(p) = prefs_page {
                a.show_settings = true;
                a.settings_page = p.min(ui_settings::PAGES.len() - 1);
            }
            if let Some(s) = shot_state.as_deref() {
                shotstate::apply(&mut a, s);
            }
            if let Some(m) = soak_minutes {
                // the Extended layout with four decks, for the minutes when C and D play
                a.set_screen_layout(app::Layout::Extended);
                a.prefs.decks = 4;
                a.sync_decks();
                a.soak_deck_setup();
                a.soak = Some(soak::Soak::new(m));
                // DJ power mode for this run only: applied through its journal and put back as
                // for a user (close, the next start after a crash, Windows' session end); never
                // saved as a setting
                a.dj_test = dj_test.as_deref().and_then(djmode::test_preset);
                if test_cmds.is_some() {
                    // the test commands have the decks: the soak only logs and ends on time
                    soak::hands_off("the test commands");
                }
            }
            if let Some(c) = test_cmds.clone() {
                a.test = Some(testrun::TestRun::new(c));
            }
            if !test_run {
                a.win = winstate::Tracker::new(saved);
            }
            a.crash_notice = crash_report.clone();
            if let Some(c) = &gpu_choice {
                a.gpu_backend = Some(c.name);
                if let Some(n) = &c.note {
                    a.message = n.clone();
                }
                // HV-093: a backend given up on is never chosen again by itself
                if let Some(b) = c.gave_up {
                    health::event("gpu_backend_given_up", &format!("{} is turned off after failing to draw a first frame; it will not be chosen again (delete gpu_bad.txt in the data folder to try it again). This start uses {}", gpu::label(b), gpu::label(c.name)));
                }
                if c.count > 1 {
                    health::event("gpu_backend_retry", &format!("the last start with {} died before its first frame: tried once more (try {})", gpu::label(c.name), c.count));
                }
            }
            if let Some(v) = &updated_from {
                a.message = rollback::start_message(env!("CARGO_PKG_VERSION"), v);
            }
            if let Some(m) = &moved {
                // the health log runs now (App::new started it)
                if !m.log.is_empty() {
                    health::event("data_folder", &m.log);
                }
                if let Some(w) = &m.warn {
                    a.message = if a.message.is_empty() { w.clone() } else { format!("{} {w}", a.message) };
                }
            }
            a
        }))),
    );
    // HV-080: a clean close (the window closed and the app saved): no report at the next start
    if reporting {
        crash::clean_exit();
    }
    // Install and restart: the new version starts once this one has saved and closed its sound card
    brand::stop_theme_watch();
    update::restart_if_requested();
    result
}

/// `--analyze-all`: every collection track through the normal loader (which writes its analysis
/// cache), on 4 threads; progress and the total go to stdout. Returns the exit code.
fn analyze_all() -> i32 {
    let text = match std::fs::read_to_string(collection::collection_file()) {
        Ok(t) => t,
        Err(e) => {
            println!("no collection: {e}");
            return 1;
        }
    };
    let Some((entries, _)) = collection::parse_collection(&text) else {
        println!("the collection could not be read");
        return 1;
    };
    let jobs: Vec<(PathBuf, String, String)> = entries.iter().filter_map(|e| e.path.clone().map(|p| (p, e.title.clone(), e.artist.clone()))).collect();
    let total = jobs.len();
    let t0 = std::time::Instant::now();
    let queue = std::sync::Arc::new(std::sync::Mutex::new(jobs));
    let done = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let failed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let (queue, done, failed) = (queue.clone(), done.clone(), failed.clone());
            std::thread::spawn(move || loop {
                let Some((path, title, artist)) = queue.lock().ok().and_then(|mut q| q.pop()) else { break };
                if let Err(e) = track::load_file_quiet(&path, title, artist) {
                    failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    println!("FAILED {}: {e}", path.display());
                }
                let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if n % 50 == 0 {
                    println!("{n} of {total}");
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    println!("analysed {} tracks ({} failed) in {:.0} s", total, failed.load(std::sync::atomic::Ordering::Relaxed), t0.elapsed().as_secs_f64());
    0
}
