#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(deprecated, dead_code)]

mod analysis;
mod soulseek;
mod sync_bridge;
mod want_store;
mod lan_peers;
mod export_pioneer;
mod streaming;
mod traktor_rule;
mod app;
mod autogrid;
mod board_sample;
mod build_info;
mod inter;
mod drives;
mod ed_store;
mod export_presets;
mod export_speed;
mod export_convert;
mod export_mixxx;
mod export_nml;
mod export_vdj;
mod export_rekordbox;
mod export_serato;
mod export_tags;
mod export_write;
mod edits;
mod columns;
mod extras;
mod covers;
mod cue_edit;
mod duplicates;
mod grouped;
mod import;
mod gigcopy;
mod grid_edit;
mod gigs;
#[cfg(feature = "headless-test")]
mod headless;
mod import_run;
mod inbox;
mod lib_facts;
mod mashup;
mod mixxx_import;
mod mp3_lead;
mod traktor_read;
mod other_import;
mod keys;
mod last_import;
mod library;
mod live;
mod mytag;
mod nml;
mod online_lookup;
mod phrase_cues;
mod prelisten;
mod prelisten_ui;
mod quality;
mod rail;
mod recordings;
mod related;
#[allow(dead_code)] // the window does not call it yet (a button comes with the screen)
mod relink_plan;
#[allow(dead_code)] // the editing window is not built yet (its design is with Strategy)
mod smart;
mod setup_apps;
mod setup_copy;
mod setup_scan;
mod single_instance;
mod stems_store;
mod stage;
mod table;
mod tag_write;
mod prefs_store;
mod traktor_check;
mod theme;
mod audio_edit;
mod rb_db;
mod rb_usb;
mod vdj_import;
mod to_play;
mod views;
#[cfg(test)]
mod tone_test;

fn main() -> eframe::Result {
    // the only exe check allowed anywhere: prints and exits, opens no window
    if std::env::args().nth(1).as_deref() == Some("--build-info") {
        println!("{}", build_info::line());
        return Ok(());
    }
    // test builds only: the headless import / gig / export entry, no window
    #[cfg(feature = "headless-test")]
    if std::env::args().nth(1).as_deref() == Some("--headless") {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(headless::main(&rest));
    }
    // CRATE_LIBRARY_DIR lets a test run use its own folder; the default is C:\CrateLibrary
    let dir = std::env::var_os("CRATE_LIBRARY_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| library::DEFAULT_DIR.into());
    // --screenshot <png>: draw the window, save it, close (test runs on a copy of the data only)
    let shot = std::env::args().skip_while(|a| a != "--screenshot").nth(1).map(std::path::PathBuf::from);
    // one Crate per library: a second start brings the running window forward and exits (--screenshot renders are test runs and skip this)
    let _guard = if shot.is_none() {
        match single_instance::claim(&dir) {
            single_instance::Claim::First(g) => Some(g),
            single_instance::Claim::Running => {
                single_instance::bring_forward();
                return Ok(());
            }
        }
    } else {
        None
    };
    // CRATE_SHOT_SIZE=1920x1080 (test renders only): the window size of the screenshot; the boards are previewed at 1920x1080
    let size = if shot.is_some() { std::env::var("CRATE_SHOT_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))) } else { None }.unwrap_or([1440.0, 800.0]);
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("Crate").with_inner_size(size),
        ..Default::default()
    };
    eframe::run_native("Crate", opts, Box::new(move |cc| Ok(Box::new(app::CrateApp::new(cc, dir.clone(), shot.clone())))))
}
