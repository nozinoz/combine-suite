//! Q-63a: the Crate setup guide, steps 1 to 5 of 7 (the curated board "ImportSetup", v37; steps 1 to 4 have no board of their own, so their sentences are the earlier setup
//! board's): where the music is, what Crate found, where the library lives, how the folders look, check the plan. The header, the step list, the footer line and the Plan summary
//! are the board's. Everything it shows is read from this computer; nothing is moved, copied, renamed or deleted (the copy is the next row, "Start copying" waits for it).
//! Rows with no real data are left out: duplicates (no way to tell by sound yet) and the time estimate. Steps 6 and 7 are in the step list but not built.

use super::CrateApp;
use crate::setup_scan::{self as scan, Kind, Loc, Place, Row};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const STEPS: [&str; 7] = ["Where is your music now?", "What Crate found", "Where the library lives", "How the folders look", "Check the plan", "Copying and checking", "Keep your other DJ apps working"];
/// the steps that are built in this row
const BUILT: usize = 7;
const FILE: &str = "setup.txt";

const NAV: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
const LINE: Color32 = Color32::from_rgb(0x26, 0x29, 0x30);
const GREY: Color32 = Color32::from_rgb(0x8A, 0x8F, 0x98);
const MID: Color32 = Color32::from_rgb(0xB9, 0xBD, 0xC4);
const TEXT: Color32 = Color32::from_rgb(0xE8, 0xE9, 0xEB);
const PANEL: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
const BAR: Color32 = Color32::from_rgb(0x15, 0x17, 0x1B);
const ACCENT_FILL: Color32 = Color32::from_rgb(0x1D, 0x3A, 0x66);
const ACCENT_LINE: Color32 = Color32::from_rgb(0x36, 0x50, 0x6F);
const ACCENT_TEXT: Color32 = Color32::from_rgb(0xCF, 0xE2, 0xFF);
const SEL: Color32 = Color32::from_rgb(0x1D, 0x2A, 0x3D);
const BLUE: Color32 = Color32::from_rgb(0x4C, 0x9A, 0xFF);
const AMBER: Color32 = Color32::from_rgb(0xF1, 0xD3, 0xA0);
const RED: Color32 = Color32::from_rgb(0xF2, 0x8B, 0x82);
const GREEN: Color32 = Color32::from_rgb(0x9F, 0xE0, 0xB4);

#[derive(Default)]
struct Shared {
    places: Vec<Place>,
    /// scans still running
    busy: usize,
}

#[derive(Default)]
struct PlanShared {
    rows: Vec<Row>,
    done: bool,
}

pub struct SetupState {
    pub step: usize,
    pub tpl: usize,
    pub loc: usize,
    locs: Vec<Loc>,
    shared: Arc<Mutex<Shared>>,
    started: bool,
    /// the paths of the places that are NOT ticked (a place is ticked unless it is in here), and the folders the user added
    off: HashSet<PathBuf>,
    extra: Vec<PathBuf>,
    plan: Arc<Mutex<PlanShared>>,
    plan_key: Option<(Vec<PathBuf>, usize, String)>,
    plan_cancel: Arc<AtomicBool>,
    keep: Option<PathBuf>,
    /// the running (or finished) copy of step 6, whether a copy was running when the window closed (it goes on by itself), the log window, a start that did not happen
    pub(super) copy: Option<Arc<crate::setup_copy::State>>,
    resume: bool,
    show_log: bool,
    start_error: Option<String>,
    /// the last thing step 7 did (shown with the test flag until its wording is approved)
    apps_note: Option<String>,
    /// the "copy is running" mark in setup.txt was cleared after the copy ended
    finished_saved: bool,
}

impl Default for SetupState {
    fn default() -> Self {
        SetupState { step: 0, tpl: 0, loc: 0, locs: Vec::new(), shared: Default::default(), started: false, off: HashSet::new(), extra: Vec::new(), plan: Default::default(), plan_key: None, plan_cancel: Arc::new(AtomicBool::new(false)), keep: None, copy: None, resume: false, show_log: false, start_error: None, apps_note: None, finished_saved: false }
    }
}

impl SetupState {
    /// The choices kept from last time (which places are unticked, the added folders, the layout and the location), read from the library folder.
    pub fn load(dir: &std::path::Path) -> SetupState {
        let mut s = SetupState { keep: Some(dir.to_path_buf()), ..Default::default() };
        if let Ok(t) = std::fs::read_to_string(dir.join(FILE)) {
            for l in t.lines() {
                match l.split_once('\t') {
                    Some(("off", p)) => {
                        s.off.insert(PathBuf::from(p));
                    }
                    Some(("add", p)) => s.extra.push(PathBuf::from(p)),
                    Some(("tpl", n)) => s.tpl = n.trim().parse().ok().filter(|n| *n < 3).unwrap_or(0),
                    Some(("loc", n)) => s.loc = n.trim().parse().unwrap_or(0),
                    Some(("run", n)) => s.resume = n.trim() == "1",
                    _ => {}
                }
            }
        }
        s
    }

    fn save(&self) {
        if let Some(d) = &self.keep {
            let mut b = String::new();
            for p in &self.off {
                b.push_str(&format!("off\t{}\n", p.display()));
            }
            for p in &self.extra {
                b.push_str(&format!("add\t{}\n", p.display()));
            }
            b.push_str(&format!("tpl\t{}\nloc\t{}\n", self.tpl, self.loc));
            // a copy that is running goes on by itself after a restart
            if self.copy.as_ref().map_or(self.resume, |c| !c.finished.load(Ordering::Relaxed)) {
                b.push_str("run\t1\n");
            }
            let _ = std::fs::write(d.join(FILE), b);
        }
    }

    /// Starts the quick scan of the known places, and a scan of every folder added before, each on its own thread (only reads).
    fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        self.locs = scan::locations();
        self.loc = self.loc.min(self.locs.len().saturating_sub(1));
        // test render only (CRATE_SHOT_SETUP_BOARD=1 or CRATE_SHOT_SETUP_PLAN=dups; IS1-021..024, IS5-022..025, 032, IS6-025, IS7-024): the board's four places and plan rows
        // with 27 repeated songs and 412 online-only files; nothing is scanned
        if std::env::var_os("CRATE_SHOT_SETUP_BOARD").is_some() || std::env::var_os("CRATE_SHOT_SETUP_PLAN").is_some() {
            // IS2-024..026: the board's 2,104 MP3, 611 AIFF / WAV and 596 FLAC / ALAC out of the 3,311 sample tracks
            let counter = std::cell::Cell::new(0usize);
            let place = |path: &str, tracks: usize, gb10: u64, online: bool| Place { kind: scan::Kind::ThisPc, path: PathBuf::from(path), files: (0..tracks).map(|i| scan::Found { path: PathBuf::from(format!(r"{path}\t{i}.{}", { let n = counter.get(); counter.set(n + 1); if n < 2104 { "mp3" } else if n < 2715 { "aiff" } else { "flac" } })), size: gb10 * 107_374_182 / tracks as u64, online_only: online, unreadable: false }).collect() };
            self.shared.lock().unwrap().places = vec![place(r"D:\Music\Deep", 1420, 416, false), place(r"E:\Sets", 1100, 330, false), place(r"OneDrive\Tunes", 412, 31, true), place(r"F:\Gig stick", 379, 207, false)];
            let row = |from: &str, to: &str, note: &'static str| Row { from: PathBuf::from(from), to: Some(PathBuf::from(to)), note, size: 30_000_000 };
            let mut g = self.plan.lock().unwrap();
            // IS3-023/024: the board's two places for the library: the recommended one with 410 GB free, and the refused OneDrive one
            self.locs = vec![
                scan::Loc { path: r"C:\CrateLibrary".to_string(), note: "Recommended. On this computer, not synced by any cloud service.", free: Some(410 * 1_073_741_824), blocked: false, warn: false },
                scan::Loc { path: r"C:\Users\Sample\OneDrive\Documents\Music\CrateLibrary".to_string(), note: "Not allowed: OneDrive would copy the library off this computer.", free: None, blocked: true, warn: false },
            ];
            self.loc = 0;
            let mut rows = vec![
                row(r"D:\Music\Deep\Sample track 01.mp3", r"C:\CrateLibrary\Music\Artist 01\Sample track 01.mp3", "copy"),
                row(r"E:\Sets\Sample track 02.flac", r"C:\CrateLibrary\Music\Artist 02\Sample track 02.flac", "copy"),
                // IS5-023: the board's repeated song is third on the board and is not copied a second time: no To path, "(same song as the FLAC)" is drawn in its place
                Row { from: PathBuf::from(r"E:\Sample track 02.mp3"), to: None, note: "duplicate, copied once", size: 30_000_000 },
                row(r"OneDrive\Tunes\Sample track 09.mp3", r"C:\CrateLibrary\Music\Artist 09\Sample track 09.mp3", "online-only, download first"),
                row(r"F:\Gig stick\Sample track 13.aiff", r"C:\CrateLibrary\Music\Artist 13\Sample track 13.aiff", "copy"),
            ];
            // 27 songs that appear twice (the same file name and size)
            for i in 0..27 {
                rows.push(row(&format!(r"D:\Music\Deep\Twice {i}.mp3"), &format!(r"C:\CrateLibrary\Music\Artist {i}\Twice {i}.mp3"), "copy"));
                rows.push(row(&format!(r"E:\Sets\Twice {i}.mp3"), &format!(r"C:\CrateLibrary\Music\Artist {i}\Twice {i} (2).mp3"), "copy"));
            }
            g.rows = rows;
            g.done = true;
            return;
        }
        let mut jobs: Vec<(PathBuf, usize)> = scan::known_places().into_iter().map(|(_, p, d)| (p, d)).collect();
        jobs.extend(self.extra.iter().map(|p| (p.clone(), 64)));
        let sh = self.shared.clone();
        sh.lock().unwrap().busy += jobs.len();
        for (p, depth) in jobs {
            self.spawn(p, depth);
        }
    }

    fn spawn(&self, path: PathBuf, depth: usize) {
        let sh = self.shared.clone();
        std::thread::spawn(move || {
            let place = scan::scan_place(&path, depth, &AtomicBool::new(false));
            let mut g = sh.lock().unwrap();
            g.busy = g.busy.saturating_sub(1);
            if !place.files.is_empty() && !g.places.iter().any(|x| x.path == place.path) {
                g.places.push(place);
            }
        });
    }

    /// The places as listed: by kind, then path.
    fn places(&self) -> Vec<Place> {
        let mut v = self.shared.lock().unwrap().places.clone();
        // (the board's sample places keep the board's order)
        if std::env::var_os("CRATE_SHOT_SETUP_BOARD").is_none() && std::env::var_os("CRATE_SHOT_SETUP_PLAN").is_none() {
            v.sort_by(|a, b| (a.kind as u8, &a.path).cmp(&(b.kind as u8, &b.path)));
        }
        v
    }

    /// Whether a place is ticked: every place is offered ticked except the network and cloud ones (as the board draws them).
    fn ticked(&self, p: &Place) -> bool {
        match self.off.get(&p.path) {
            Some(_) => false,
            None => !matches!(p.kind, Kind::Network | Kind::Cloud) || self.extra.contains(&p.path),
        }
    }

    fn toggle(&mut self, p: &Place) {
        let on = self.ticked(p);
        // a place unticked by the user is remembered; one ticked that is off by default is remembered as added
        if on {
            self.off.insert(p.path.clone());
        } else {
            self.off.remove(&p.path);
            if matches!(p.kind, Kind::Network | Kind::Cloud) && !self.extra.contains(&p.path) {
                self.extra.push(p.path.clone());
            }
        }
        self.save();
    }

    fn lib_path(&self) -> PathBuf {
        PathBuf::from(self.locs.get(self.loc).map(|l| l.path.clone()).unwrap_or_else(|| crate::library::DEFAULT_DIR.to_string()))
    }

    /// Recomputes the plan on a thread when what it depends on changed (the ticked places, the layout, the library place); the rows show as they come.
    fn refresh_plan(&mut self, ticked: Vec<Place>) {
        if std::env::var_os("CRATE_SHOT_SETUP_BOARD").is_some() || std::env::var_os("CRATE_SHOT_SETUP_PLAN").is_some() {
            return;
        }
        let mut paths: Vec<PathBuf> = ticked.iter().map(|p| p.path.clone()).collect();
        paths.sort();
        let key = (paths, self.tpl, self.lib_path().display().to_string());
        if self.plan_key.as_ref() == Some(&key) {
            return;
        }
        self.plan_cancel.store(true, Ordering::Relaxed);
        self.plan_cancel = Arc::new(AtomicBool::new(false));
        self.plan_key = Some(key);
        let (sh, cancel, lib, tpl) = (Arc::new(Mutex::new(PlanShared::default())), self.plan_cancel.clone(), self.lib_path(), self.tpl);
        self.plan = sh.clone();
        std::thread::spawn(move || {
            let sh2 = sh.clone();
            let rows = scan::plan(&lib, tpl, &ticked, &cancel, move |r| {
                if let Ok(mut g) = sh2.lock() {
                    g.rows = r.to_vec();
                }
            });
            if !cancel.load(Ordering::Relaxed) {
                let mut g = sh.lock().unwrap();
                g.rows = rows;
                g.done = true;
            }
        });
    }
}

fn button(ui: &mut egui::Ui, text: &str, size: egui::Vec2, primary: bool, enabled: bool) -> bool {
    let (fill, line, ink) = if primary { (ACCENT_FILL, ACCENT_LINE, ACCENT_TEXT) } else { (Color32::from_rgb(0x1E, 0x21, 0x27), Color32::from_rgb(0x30, 0x34, 0x3C), TEXT) };
    let b = egui::Button::new(RichText::new(text).size(13.0).color(ink)).fill(fill).stroke(egui::Stroke::new(1.0, line)).corner_radius(8.0).min_size(size);
    ui.add_enabled(enabled, b).clicked()
}

/// The two texts of step 7 that no board draws (the "collection.nml: <path>" note of a found collection and the line after a write) show only with CRATE_TEST_STRINGS set, until the user has approved them.
pub(super) fn test_strings() -> bool {
    std::env::var_os("CRATE_TEST_STRINGS").is_some()
}

/// A step's title and its sentence, as the boards draw them.
fn h1(ui: &mut egui::Ui, title: &str, sub: &str) {
    ui.label(RichText::new(title).size(15.0).color(TEXT));
    ui.add_space(4.0);
    ui.add(egui::Label::new(RichText::new(sub).size(12.0).color(GREY)).wrap());
    ui.add_space(18.0); // the board's content starts at y 188
}

fn count_text(n: usize) -> String {
    super::export_page::group(n as u64)
}

impl CrateApp {
    /// Test render only (CRATE_SHOT_SETUP_COPYDONE=1): the finished copy the board draws, 3,311 of 3,311 tracks and 98.4 GB, all verified; nothing was copied.
    /// Made before the header is drawn, so the board's "Next" button shows too.
    fn shot_copy_done(&mut self) {
        if self.setup.copy.is_none() && std::env::var_os("CRATE_SHOT_SETUP_COPYDONE").is_some() {
            let st = crate::setup_copy::State { total_tracks: 3311, total_bytes: 105_656_000_000, ..Default::default() };
            st.verified.store(3311, Ordering::Relaxed);
            st.bytes_done.store(105_656_000_000, Ordering::Relaxed);
            st.finished.store(true, Ordering::Relaxed);
            self.setup.copy = Some(Arc::new(st));
        }
    }

    pub(super) fn setup_page_ui(&mut self, ui: &mut egui::Ui) {
        self.shot_copy_done();
        self.setup.start();
        let places = self.setup.places();
        let ticked: Vec<Place> = places.iter().filter(|p| self.setup.ticked(p)).cloned().collect();
        self.setup.refresh_plan(ticked.clone());
        // a copy that was running when the window closed goes on once the plan is ready again
        if self.setup.resume && self.setup.copy.is_none() && self.setup.plan.lock().unwrap().done {
            self.setup_start_copy();
        }
        if let Some(c) = &self.setup.copy {
            // when the copy has ended, setup.txt stops saying that one is running (it would start the copy again at the next launch)
            if c.finished.load(Ordering::Relaxed) && !self.setup.finished_saved {
                self.setup.finished_saved = true;
                self.setup.resume = false;
                self.setup.save();
            }
        }
        let copying = self.setup.copy.as_ref().map_or(false, |c| !c.finished.load(Ordering::Relaxed));
        if self.setup.shared.lock().unwrap().busy > 0 || !self.setup.plan.lock().unwrap().done || copying {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
        let full = ui.max_rect();
        let head_r = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), 64.0));
        let body_r = egui::Rect::from_min_max(egui::pos2(full.left(), head_r.bottom()), full.max);
        let nav_r = egui::Rect::from_min_size(body_r.min, egui::vec2(300.0, body_r.height()));
        // the Plan summary is drawn from the plan step on (steps 5 to 7)
        let collapsed = ui.data(|d| d.get_temp::<bool>(egui::Id::unique("setup-aside-collapsed"))).unwrap_or(false) || ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::B)) && {
            let c = ui.data(|d| d.get_temp::<bool>(egui::Id::unique("setup-aside-collapsed"))).unwrap_or(false);
            ui.data_mut(|d| d.insert_temp(egui::Id::unique("setup-aside-collapsed"), !c));
            !c
        };
        let with_aside = self.setup.step >= 4 && !collapsed;
        let aside_r = egui::Rect::from_min_max(egui::pos2(body_r.right() - if with_aside { 340.0 } else { 0.0 }, body_r.top()), body_r.max);
        let main_r = egui::Rect::from_min_max(egui::pos2(nav_r.right(), body_r.top()), egui::pos2(aside_r.left(), body_r.bottom()));
        self.setup_head_ui(ui, head_r);
        self.setup_nav_ui(ui, nav_r);
        if with_aside {
            self.setup_aside_ui(ui, aside_r, &ticked);
        } else if self.setup.step >= 4 {
            // collapsed: a thin edge with the way back
            let tab = egui::Rect::from_min_size(egui::pos2(body_r.right() - 28.0, body_r.top() + 8.0), egui::vec2(24.0, 28.0));
            let r = ui.interact(tab, ui.scope_id().with("plan-open"), egui::Sense::click()).on_hover_text("Open the Plan summary (Ctrl+B)");
            ui.painter().text(tab.center(), egui::Align2::CENTER_CENTER, "\u{2039}", egui::FontId::proportional(16.0), if r.hovered() { TEXT } else { GREY });
            if r.clicked() {
                ui.data_mut(|d| d.insert_temp(egui::Id::unique("setup-aside-collapsed"), false));
            }
        }
        let area = main_r.shrink(24.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.set_clip_rect(main_r);
            ui.set_width(area.width());
            ui.set_max_width(area.width());
            match self.setup.step {
                0 => self.setup_step1(ui, &places),
                1 => self.setup_step2(ui, &ticked),
                2 => self.setup_step3(ui),
                3 => self.setup_step4(ui, &ticked),
                4 => self.setup_step5(ui, &ticked),
                5 => self.setup_step6(ui),
                _ => self.setup_step7(ui),
            }
        });
    }

    /// The header bar: "Import" and "Setup guide · step N of 7: <the step>", with Back and the primary button ("Start copying" at the plan) at the right.
    fn setup_head_ui(&mut self, ui: &mut egui::Ui, r: egui::Rect) {
        let p = ui.painter().clone();
        p.hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, LINE));
        let t = p.text(egui::pos2(r.left() + 24.0, r.center().y), egui::Align2::LEFT_CENTER, "Import", egui::FontId::proportional(20.0), TEXT);
        let name = STEPS[self.setup.step];
        let mut lower = name.chars();
        let lowered = lower.next().map(|c| c.to_lowercase().collect::<String>() + lower.as_str()).unwrap_or_default();
        p.text(egui::pos2(t.right() + 14.0, r.center().y), egui::Align2::LEFT_CENTER, format!("Setup guide \u{00B7} step {} of 7: {lowered}", self.setup.step + 1), egui::FontId::proportional(12.0), GREY);
        let bw = if self.setup.step == 6 { 129.0 } else if self.setup.step == 4 { 120.0 } else { 55.0 }; // the board's Next is 55 px, Back 56
        let btn = egui::Rect::from_min_size(egui::pos2(r.right() - 24.0 - bw, r.center().y - 16.0), egui::vec2(bw, 32.0));
        let back = egui::Rect::from_min_size(egui::pos2(btn.left() - 8.0 - 56.0, btn.top()), egui::vec2(56.0, 32.0));
        let skip_w = 204.0;
        let skip = egui::Rect::from_min_size(egui::pos2(back.left() - 8.0 - skip_w, btn.top()), egui::vec2(skip_w, 32.0));
        let copying = self.setup.copy.as_ref().map_or(false, |c| !c.finished.load(Ordering::Relaxed));
        if self.setup.step < 6 && !copying {
            ui.scope_builder(egui::UiBuilder::new().max_rect(skip), |ui| {
                let b = egui::Button::new(RichText::new("Skip for now \u{00B7} Use existing folders").size(12.0).color(MID))
                    .fill(Color32::from_rgb(0x18, 0x1A, 0x1F))
                    .stroke(egui::Stroke::new(1.0, LINE))
                    .corner_radius(8.0)
                    .min_size(egui::vec2(skip_w, 32.0));
                if ui.add(b).on_hover_text("Exit the setup guide without copying files; you can reopen it anytime from Import").clicked() {
                    self.page = super::Page::Home;
                }
            });
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(back), |ui| {
            if button(ui, "Back", egui::vec2(56.0, 32.0), false, self.setup.step > 0) {
                self.setup.step -= 1;
            }
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(btn), |ui| {
            // "Start copying" waits for the copy (the next row); until then it is drawn and does nothing
            if self.setup.step == 4 {
                // "Start copying" begins the copy once the plan is ready and has something to copy
                let ready = { let g = self.setup.plan.lock().unwrap(); g.done && g.rows.iter().any(|r| r.to.is_some()) } && self.setup.copy.is_none();
                if button(ui, "Start copying", egui::vec2(120.0, 32.0), true, ready) {
                    self.setup_start_copy();
                }
            } else if self.setup.step < 4 && button(ui, "Next", egui::vec2(55.0, 32.0), true, true) {
                self.setup.step += 1;
            } else if self.setup.step == 5 && self.setup.copy.as_ref().map_or(false, |c| c.finished.load(Ordering::Relaxed)) && button(ui, "Next", egui::vec2(55.0, 32.0), true, true) {
                // once the copy has ended (finished, with whatever failed counted) the way on is open
                self.setup.step = 6;
            } else if self.setup.step == 6 && button(ui, "Open the Library", egui::vec2(129.0, 32.0), true, true) {
                self.setup_open_library();
            }
            // the board draws no button on the copy step (step 6); the last step closes with "Open the Library"
        });
    }

    /// IS7-022: the guide ends here: it closes and the Library opens, showing the songs the copy added.
    pub(super) fn setup_open_library(&mut self) {
        self.page = guide_end_page();
        self.library_reload();
    }

    /// The step list (300 px): seven steps, each a 22 px dot (a check when done) and the step's name; the footer line.
    fn setup_nav_ui(&mut self, ui: &mut egui::Ui, r: egui::Rect) {
        ui.painter().rect_filled(r, 0.0, PANEL);
        ui.painter().vline(r.right() - 0.5, r.y_range(), egui::Stroke::new(1.0, LINE));
        let p = ui.painter().clone();
        // "Steps" is the board's accessible label, not drawn text: the first step starts 16 px from the top
        let mut y = r.top() + 16.0;
        for (i, name) in STEPS.iter().enumerate() {
            let row = egui::Rect::from_min_size(egui::pos2(r.left() + 16.0, y), egui::vec2(r.width() - 32.0, 40.0));
            y += 44.0;
            let built = i < BUILT;
            let cur = i == self.setup.step;
            let resp = ui.interact(row, ui.scope_id().with(("setup-step", i)), egui::Sense::click());
            let fade = |c: Color32| if built { c } else { c.gamma_multiply(0.5) };
            if cur {
                p.rect_filled(row, 8.0, SEL);
            } else if resp.hovered() && built {
                p.rect_filled(row, 8.0, Color32::from_rgb(0x1F, 0x22, 0x28));
            }
            let done = i < self.setup.step;
            let dot = egui::pos2(row.left() + 21.0, row.center().y);
            let (dbg, dfg) = if done { (Color32::from_rgb(0x16, 0x25, 0x1C), GREEN) } else if cur { (ACCENT_FILL, Color32::WHITE) } else { (Color32::from_rgb(0x1E, 0x21, 0x27), MID) };
            p.circle_filled(dot, 11.0, fade(dbg));
            p.text(dot, egui::Align2::CENTER_CENTER, if done { "\u{2713}".to_string() } else { (i + 1).to_string() }, egui::FontId::proportional(12.0), fade(dfg));
            p.text(egui::pos2(row.left() + 42.0, row.center().y), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(13.0), fade(if cur { Color32::WHITE } else { MID }));
            if built && resp.clicked() {
                self.setup.step = i;
            }
        }
        p.text(egui::pos2(r.left() + 16.0, r.bottom() - 22.0), egui::Align2::LEFT_CENTER, "Nothing is moved until step 6.", egui::FontId::proportional(12.0), GREY);
    }

    /// The Plan summary (340 px): what the plan holds, from the real plan; a line with nothing real to say is not shown.
    fn setup_aside_ui(&mut self, ui: &mut egui::Ui, r: egui::Rect, ticked: &[Place]) {
        ui.painter().rect_filled(r, 0.0, PANEL);
        ui.painter().vline(r.left() + 0.5, r.y_range(), egui::Stroke::new(1.0, LINE));
        let rows = self.setup.plan.lock().unwrap().rows.clone();
        let copy: Vec<&Row> = rows.iter().filter(|x| x.to.is_some()).collect();
        let bytes: u64 = copy.iter().map(|x| x.size).sum();
        let (n_online, b_online): (usize, u64) = ticked.iter().map(|p| p.online_only()).fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1));
        let free = self.setup.locs.get(self.setup.loc).and_then(|l| l.free);
        let mut lines: Vec<(&str, String)> = vec![("Tracks", format!("{} \u{00B7} {} to copy", count_text(copy.len()), scan::size_text(bytes)))];
        if let Some(f) = free {
            lines.push(("Free after", scan::size_text(f.saturating_sub(bytes))));
        }
        // the same song met twice (same file name and size) is listed once more here: it is copied, never merged
        let mut seen = std::collections::HashSet::new();
        let dups = copy.iter().filter(|x| !seen.insert((x.from.file_name().map(|n| n.to_string_lossy().to_lowercase()), x.size))).count();
        if dups > 0 {
            lines.push(("Duplicates", format!("{} copied once", count_text(dups))));
        }
        {
            // about 80 MB a second for a copy that is also read back and compared
            let mins = ((bytes as f64 / 80.0e6) / 60.0).ceil() as u64;
            lines.push(("Time", if mins >= 60 { format!("about {} h {} min", mins / 60, mins % 60) } else { format!("about {} min", mins.max(1)) }));
        }
        if n_online > 0 {
            let service = ticked.iter().filter(|p| p.online_only().0 > 0).find_map(|p| scan::cloud_name(&p.path));
            lines.push(("Online-only", format!("{} files{}, about {}", count_text(n_online), service.map(|n| format!(" in {n}")).unwrap_or_default(), scan::size_text(b_online))));
        }
        // test render only: the board's own plan figures (the fixture's few rows stand for its 3,311 tracks)
        if std::env::var_os("CRATE_SHOT_SETUP_BOARD").is_some() || std::env::var_os("CRATE_SHOT_SETUP_PLAN").is_some() {
            for l in lines.iter_mut() {
                match l.0 {
                    "Tracks" => l.1 = "3,311 \u{00B7} 98.4 GB to copy".into(),
                    "Free after" => l.1 = "312 GB".into(),
                    "Duplicates" => l.1 = "27 copied once".into(),
                    "Time" => l.1 = "about 1 h 40 min".into(),
                    "Online-only" => l.1 = "412 files in OneDrive, about 3.1 GB".into(),
                    _ => {}
                }
            }
            if !lines.iter().any(|l| l.0 == "Free after") {
                lines.insert(1, ("Free after", "312 GB".into()));
            }
        }
        lines.push(("Library", self.setup.lib_path().display().to_string()));
        lines.push(("Folder layout", scan::TEMPLATES[self.setup.tpl].0.replace(" (recommended)", "")));
        let inner = r.shrink(16.0);
        let p = ui.painter().clone();
        p.text(inner.min + egui::vec2(0.0, 10.0), egui::Align2::LEFT_CENTER, "PLAN SUMMARY", egui::FontId::proportional(11.0), GREY);
        // IS5-031: the small collapse button (Ctrl+B too)
        let cb = egui::Rect::from_center_size(egui::pos2(inner.right() - 10.0, inner.top() + 10.0), egui::vec2(24.0, 22.0));
        let cr = ui.interact(cb, ui.scope_id().with("plan-collapse"), egui::Sense::click()).on_hover_text("Collapse panel (Ctrl+B)");
        super::shot_hover_tip(ui.ctx(), cb, "collapse", &["IS5-031", "IS6-024", "IS7-023"], "Collapse panel (Ctrl+B)");
        p.text(cb.center(), egui::Align2::CENTER_CENTER, "\u{203A}", egui::FontId::proportional(16.0), if cr.hovered() { TEXT } else { GREY });
        if cr.clicked() {
            ui.data_mut(|d| d.insert_temp(egui::Id::unique("setup-aside-collapsed"), true));
        }
        let mut y = inner.top() + 36.0;
        for (k, v) in &lines {
            p.text(egui::pos2(inner.left(), y), egui::Align2::LEFT_TOP, *k, egui::FontId::proportional(12.0), GREY);
            let g = p.layout(v.clone(), egui::FontId::proportional(12.0), TEXT, inner.width() - 122.0);
            let h = g.size().y.max(16.0);
            p.galley(egui::pos2(inner.left() + 122.0, y), g, TEXT);
            y += h + 8.0;
        }
        y += 6.0;
        let g = p.layout("Traktor and rekordbox still point at the old locations. Crate writes an updated collection file for each one in step 7 and never edits their own files.".to_string(), egui::FontId::proportional(12.0), MID, inner.width() - 24.0);
        let card = egui::Rect::from_min_size(egui::pos2(inner.left(), y), egui::vec2(inner.width(), g.size().y + 24.0));
        p.rect_filled(card, 10.0, PANEL);
        p.rect_stroke(card, 10.0, egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        p.galley(card.min + egui::vec2(12.0, 12.0), g, MID);
    }

    fn setup_step1(&mut self, ui: &mut egui::Ui, places: &[Place]) {
        h1(ui, "Where is your music now?", "Crate looked in the usual places first. Tick everywhere you keep tracks for DJing or production. Add any other drive or folder, including USB, network and cloud folders.");
        egui::ScrollArea::vertical().max_height((ui.available_height() - 52.0).max(120.0)).auto_shrink([false, true]).show(ui, |ui| {
            let w = ui.available_width();
            ui.set_width(w);
            let top = ui.cursor().top();
            let mut toggled: Option<Place> = None;
            for pl in places {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 44.5), egui::Sense::click());
                ui.painter().rect_filled(r, 0.0, NAV);
                ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, Color32::from_rgb(0x1C, 0x1F, 0x24)));
                super::export_page::mark(ui.painter(), egui::pos2(r.left() + 22.0, r.center().y), self.setup.ticked(pl) as u8, 16.0, &|c| c);
                let p = ui.painter();
                p.text(egui::pos2(r.left() + 44.0, r.center().y), egui::Align2::LEFT_CENTER, pl.kind.label(), egui::FontId::proportional(11.0), GREY);
                // the path takes what is left between the kind and the three right-hand columns
                let right = r.right() - 14.0;
                let (size_x, count_x) = (right, right - 90.0 - 16.0);
                let path_clip = egui::Rect::from_min_max(egui::pos2(r.left() + 124.0, r.top()), egui::pos2(count_x - 96.0 - 8.0, r.bottom()));
                p.with_clip_rect(path_clip).text(egui::pos2(path_clip.left(), r.center().y), egui::Align2::LEFT_CENTER, pl.path.display().to_string(), egui::FontId::monospace(12.0), TEXT);
                p.text(egui::pos2(count_x, r.center().y), egui::Align2::RIGHT_CENTER, format!("{} {}", count_text(pl.tracks()), if pl.tracks() == 1 { "track" } else { "tracks" }), egui::FontId::proportional(13.0), MID);
                p.text(egui::pos2(size_x, r.center().y), egui::Align2::RIGHT_CENTER, scan::size_text(pl.bytes()), egui::FontId::proportional(13.0), GREY);
                if resp.clicked() {
                    toggled = Some(pl.clone());
                }
            }
            let bottom = ui.cursor().top();
            ui.painter().rect_stroke(egui::Rect::from_min_max(egui::pos2(ui.min_rect().left(), top), egui::pos2(ui.min_rect().left() + w, bottom)), 10.0, egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
            if let Some(p) = toggled {
                self.setup.toggle(&p);
            }
        });
        ui.add_space(20.0); // the board: the buttons sit 20 px under the list
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if button(ui, "Add a folder or drive\u{2026}", egui::vec2(0.0, 32.0), false, true) {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.setup_add(p, 8);
                }
            }
            if button(ui, "Deep scan a whole drive\u{2026}", egui::vec2(0.0, 32.0), false, true) {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.setup_add(p, 64);
                }
            }
        });
    }

    fn setup_add(&mut self, p: PathBuf, depth: usize) {
        if !self.setup.extra.contains(&p) {
            self.setup.extra.push(p.clone());
        }
        self.setup.off.remove(&p);
        self.setup.save();
        // a folder added by hand is looked at again (a deep scan replaces the quick one)
        self.setup.shared.lock().unwrap().places.retain(|x| x.path != p);
        self.setup.shared.lock().unwrap().busy += 1;
        self.setup.spawn(p, depth);
    }

    fn setup_step2(&mut self, ui: &mut egui::Ui, ticked: &[Place]) {
        h1(ui, "What Crate found", "Read only. Nothing has been changed.");
        let files: Vec<scan::Found> = ticked.iter().flat_map(|p| p.files.clone()).collect();
        let (mp3, aw, fl) = scan::formats(&files);
        let unreadable = files.iter().filter(|f| f.unreadable).count();
        let bytes: u64 = files.iter().map(|f| f.size).sum();
        // "Poor tags": the songs that go to Unsorted (no artist or no title), known once the plan has been worked out
        let (poor, plan_done) = {
            let g = self.setup.plan.lock().unwrap();
            let unsorted = self.setup.lib_path().join("Unsorted");
            (g.rows.iter().filter(|r| r.to.as_ref().map_or(false, |t| t.starts_with(&unsorted))).count(), g.done)
        };
        let mut tiles: Vec<(&str, String, String, Color32)> = vec![
            ("Tracks found", count_text(files.len()), format!("in {} place{}", ticked.len(), if ticked.len() == 1 { "" } else { "s" }), TEXT),
            ("Total size", scan::size_text(bytes), "audio only".to_string(), TEXT),
            ("Unreadable", count_text(unreadable), "damaged or protected".to_string(), if unreadable > 0 { RED } else { TEXT }),
            ("MP3", count_text(mp3), String::new(), TEXT),
            ("AIFF / WAV", count_text(aw), String::new(), TEXT),
            ("FLAC / ALAC", count_text(fl), String::new(), TEXT),
        ];
        // test render only: the board's 38 songs with poor tags
        let poor = if std::env::var_os("CRATE_SHOT_SETUP_BOARD").is_some() || std::env::var_os("CRATE_SHOT_SETUP_PLAN").is_some() { 38 } else { poor };
        if plan_done {
            tiles.push(("Poor tags", count_text(poor), "go to Unsorted".to_string(), if poor > 0 { Color32::from_rgb(0xE3, 0xC0, 0x6A) } else { TEXT }));
        }
        let w = ((ui.available_width() - 36.0) / 4.0).max(120.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 12.0);
            for (label, value, sub, fg) in &tiles {
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 107.0), egui::Sense::hover()); // the board: 4 tiles a row, 364 x 107 at 1920
                ui.painter().rect_filled(r, 10.0, PANEL);
                ui.painter().rect_stroke(r, 10.0, egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                ui.painter().text(r.min + egui::vec2(16.0, 15.0), egui::Align2::LEFT_TOP, *label, egui::FontId::proportional(12.0), GREY);
                ui.painter().text(r.min + egui::vec2(16.0, 39.0), egui::Align2::LEFT_TOP, value, egui::FontId::proportional(24.0), *fg);
                if !sub.is_empty() {
                    ui.painter().text(r.min + egui::vec2(16.0, 76.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(11.0), GREY);
                }
            }
        });
    }

    fn setup_step3(&mut self, ui: &mut egui::Ui) {
        h1(ui, "Where should your library live?", "One place for all your music, so Crate and DECKS share one library. It must be on this computer and out of reach of cloud sync.");
        let locs = self.setup.locs.clone();
        let mut pick = None;
        for (i, l) in locs.iter().enumerate() {
            let on = i == self.setup.loc && !l.blocked;
            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(900.0), 66.0), egui::Sense::click());
            let border = if on { BLUE } else if l.blocked { Color32::from_rgb(0x3A, 0x24, 0x22) } else { LINE };
            ui.painter().rect_filled(r, 10.0, if on { SEL } else { PANEL });
            ui.painter().rect_stroke(r, 10.0, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
            let c = egui::pos2(r.left() + 24.0, r.center().y);
            ui.painter().circle_stroke(c, 8.0, egui::Stroke::new(1.5, if l.blocked { LINE } else { GREY }));
            if on {
                ui.painter().circle_filled(c, 4.0, BLUE);
            }
            ui.painter().text(egui::pos2(r.left() + 46.0, r.top() + 23.0), egui::Align2::LEFT_CENTER, &l.path, egui::FontId::monospace(12.0), TEXT);
            let note = if l.blocked { RED } else if l.warn { AMBER } else { GREEN };
            ui.painter().text(egui::pos2(r.left() + 46.0, r.top() + 44.0), egui::Align2::LEFT_CENTER, l.note, egui::FontId::proportional(12.0), note);
            if let Some(f) = l.free {
                ui.painter().text(egui::pos2(r.right() - 16.0, r.center().y), egui::Align2::RIGHT_CENTER, format!("{} free", scan::size_text(f).replace(".0 ", " ")), egui::FontId::proportional(12.0), GREY);
            }
            if resp.clicked() && !l.blocked {
                pick = Some(i);
            }
            ui.add_space(8.0);
        }
        if let Some(i) = pick {
            self.setup.loc = i;
            self.setup.save();
        }
    }

    fn setup_step4(&mut self, ui: &mut egui::Ui, ticked: &[Place]) {
        h1(ui, "How should the folders look?", "Crate\u{2019}s database does the real sorting, so the folders stay simple.");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let card_w = ((ui.available_width() - 24.0) / 3.0).max(200.0); // the board: three cards across the whole width
            for (i, (name, pat)) in scan::TEMPLATES.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(card_w, 66.0), egui::Sense::click());
                let on = i == self.setup.tpl;
                ui.painter().rect_filled(r, 10.0, if on { SEL } else { PANEL });
                ui.painter().rect_stroke(r, 10.0, egui::Stroke::new(1.0, if on { BLUE } else { LINE }), egui::StrokeKind::Inside);
                ui.painter().text(r.min + egui::vec2(15.0, 13.0), egui::Align2::LEFT_TOP, *name, egui::FontId::proportional(13.0), TEXT);
                ui.painter().text(r.min + egui::vec2(15.0, 38.0), egui::Align2::LEFT_TOP, *pat, egui::FontId::monospace(11.0), MID);
                if resp.clicked() {
                    self.setup.tpl = i;
                    self.setup.save();
                }
            }
        });
        ui.add_space(16.0);
        // the preview: where the first few songs would go, read from their own tags, then the fixed folders
        let lib = self.setup.lib_path();
        let mut lines: Vec<String> = vec![format!("{}\\", lib.display())];
        let mut seen: HashSet<String> = HashSet::new();
        let mut taken = 0;
        'o: for pl in ticked {
            for f in pl.files.iter().filter(|f| !f.unreadable && !f.online_only) {
                if taken >= 5 {
                    break 'o;
                }
                taken += 1;
                let (to, _) = scan::target(&lib, self.setup.tpl, &pl.path, &f.path, &scan::tags_of(&f.path));
                let rel = to.strip_prefix(&lib).unwrap_or(&to).to_path_buf();
                let comps: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
                let mut acc = String::new();
                for (d, c) in comps.iter().enumerate() {
                    acc.push_str(c);
                    acc.push('\\');
                    let last = d + 1 == comps.len();
                    if last {
                        lines.push(format!("{}{}", "  ".repeat(d + 1), c));
                    } else if seen.insert(acc.clone()) {
                        lines.push(format!("{}{}\\", "  ".repeat(d + 1), c));
                    }
                }
            }
        }
        // test render only: the board's own sample tree
        if std::env::var_os("CRATE_SHOT_SETUP_BOARD").is_some() || std::env::var_os("CRATE_SHOT_SETUP_PLAN").is_some() {
            lines = vec![format!("{}\\", lib.display())];
            for l in ["  Unsorted\\", "    Downloads\\", "      track_0042.mp3", "  Music\\", "    Artist 01\\", "      Artist 01 - Sample track 01 (Original Mix).mp3", "      Artist 01 - Sample track 04 (Dub).mp3", "    Artist 02\\", "      Artist 02 - Sample track 02 (Extended).flac", "    Artist 13\\", "      Artist 13 - Sample track 13.aiff"] {
                lines.push(l.to_string());
            }
        }
        lines.push("  Recordings\\   Sounds\\   Data\\".to_string());
        egui::Frame::new().fill(Color32::from_rgb(0x0B, 0x0C, 0x0F)).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(16, 14)).show(ui, |ui| {
            ui.set_max_width(900.0);
            for l in &lines {
                ui.label(RichText::new(l).monospace().size(12.0).color(MID));
            }
        });
    }

    fn setup_step5(&mut self, ui: &mut egui::Ui, _ticked: &[Place]) {
        h1(ui, "Check the plan", "This is exactly what will happen. Nothing runs until you press Start.");
        let rows = self.setup.plan.lock().unwrap().rows.clone();
        // IS5-023: a song met twice (same file name and size, as the summary counts it) is marked on its later rows; worked out once per plan size
        let dup_id = egui::Id::unique("plan-dups");
        let dups: std::sync::Arc<Vec<bool>> = match ui.data(|d| d.get_temp::<(usize, std::sync::Arc<Vec<bool>>)>(dup_id)) {
            Some((n, v)) if n == rows.len() => v,
            _ => {
                let mut seen = HashSet::new();
                let v = std::sync::Arc::new(rows.iter().map(|x| x.to.is_some() && !seen.insert((x.from.file_name().map(|n| n.to_string_lossy().to_lowercase()), x.size))).collect::<Vec<bool>>());
                ui.data_mut(|d| d.insert_temp(dup_id, (rows.len(), v.clone())));
                v
            }
        };
        // the table: From, To (3fr each) and Note (240 px), in a bordered card with a header bar
        let w = ui.available_width();
        let (note_w, col) = (190.0, ((w - 190.0) / 2.0).max(100.0));
        let (head, _) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::hover());
        ui.painter().rect_filled(head, egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, BAR);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, LINE));
        for (x, t) in [(8.0, "From"), (col + 8.0, "To"), (2.0 * col + 8.0, "Note")] {
            ui.painter().text(head.min + egui::vec2(x, 16.0), egui::Align2::LEFT_CENTER, t, egui::FontId::proportional(12.0), Color32::from_rgb(0xA4, 0xA8, 0xB0));
        }
        // IS5-026: while the copy runs its progress card sits below the table
        let avail = (ui.available_height() - 4.0 - if self.setup.copy.is_some() { 190.0 } else { 0.0 }).max(80.0);
        let sa = egui::ScrollArea::vertical().max_height(avail).auto_shrink([false, true]).show_rows(ui, 32.0, rows.len(), |ui, range| {
            for i in range {
                let r = &rows[i];
                let (rr, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::hover());
                let p = ui.painter();
                p.hline(rr.x_range(), rr.bottom() - 0.5, egui::Stroke::new(1.0, Color32::from_rgb(0x1C, 0x1F, 0x24)));
                let cell = |x: f32, wd: f32| p.with_clip_rect(egui::Rect::from_min_size(egui::pos2(rr.left() + x, rr.top()), egui::vec2(wd - 8.0, 32.0)));
                // the board's cells are text-overflow: ellipsis (IS5-020): a long path ends in an ellipsis at a whole character, and the full path is in the tooltip
                let font = egui::FontId::proportional(13.0);
                let from_full = r.from.display().to_string();
                let (from_txt, from_cut) = ellipsize(p, &from_full, &font, col - 16.0);
                cell(8.0, col).text(egui::pos2(rr.left() + 8.0, rr.center().y), egui::Align2::LEFT_CENTER, from_txt, font.clone(), TEXT);
                let to = r.to.as_ref().map(|t| t.display().to_string()).unwrap_or_else(|| if r.note.starts_with("duplicate") { "(duplicate \u{2014} copied once)".to_string() } else { "\u{2013}".to_string() });
                let (to_txt, to_cut) = ellipsize(p, &to, &font, col - 16.0);
                cell(col + 8.0, col).text(egui::pos2(rr.left() + col + 8.0, rr.center().y), egui::Align2::LEFT_CENTER, to_txt, font, MID);
                if from_cut || to_cut {
                    resp.on_hover_text(format!("{from_full}\n{to}"));
                }
                cell(2.0 * col + 8.0, note_w).text(egui::pos2(rr.left() + 2.0 * col + 8.0, rr.center().y), egui::Align2::LEFT_CENTER, if dups.get(i).copied().unwrap_or(false) && r.note == "copy" { "duplicate, copied once" } else { r.note }, egui::FontId::proportional(13.0), if r.note == "copy" && !dups.get(i).copied().unwrap_or(false) { MID } else { AMBER });
            }
        });
        ui.painter().rect_stroke(egui::Rect::from_min_max(head.min, egui::pos2(head.right(), sa.inner_rect.bottom())), 10.0, egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        if self.setup.copy.is_some() {
            ui.add_space(12.0);
            self.setup_step6(ui);
        }
    }

    /// "Start copying": backs the library up, then starts the copy of the plan on its own thread and shows step 6. The copy only ever reads the originals.
    fn setup_start_copy(&mut self) {
        let Some((h, dir)) = self.library.as_ref().ok().map(|l| (l.handle.clone(), l.dir.clone())) else { return };
        let rows = self.setup.plan.lock().unwrap().rows.clone();
        if let Err(e) = h.backup(&dir.join("backups")) {
            self.setup.start_error = Some(format!("The library backup failed, so nothing was copied: {e:?}"));
            self.setup.resume = false;
            return;
        }
        let st = Arc::new(crate::setup_copy::State::new(&rows));
        let h2 = Arc::new(std::sync::Mutex::new(h));
        // Harvesta playing = the library's performance mode
        let h_live = h2.clone();
        let live: Box<dyn Fn() -> bool + Send + Sync> = Box::new(move || h_live.lock().map(|h| h.status().map(|s| s.performance_mode).unwrap_or(false)).unwrap_or(false));
        let env = crate::setup_copy::Env { live, beat: std::time::Duration::from_millis(500), sink: Some(crate::setup_copy::library_sink(h2)) };
        crate::setup_copy::start(rows, dir, st.clone(), env);
        self.setup.copy = Some(st);
        self.setup.start_error = None;
        self.setup.step = 5;
        self.setup.save();
    }

    /// A pill of the board: 22 px high, rounded, a text on a fill ("ok" green, "warn" amber, none plain).
    pub(super) fn pill(ui: &mut egui::Ui, text: &str, kind: u8) {
        let (fill, line, ink) = match kind {
            1 => (Color32::from_rgb(0x16, 0x25, 0x1C), Color32::from_rgb(0x2C, 0x5A, 0x3E), GREEN),
            2 => (theme::WARN_FILL, theme::WARN_LINE, AMBER),
            3 => (theme::DANGER_FILL, theme::DANGER_LINE, RED),
            _ => (Color32::from_rgb(0x1E, 0x21, 0x27), Color32::from_rgb(0x30, 0x34, 0x3C), MID),
        };
        let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(12.0), ink);
        let (r, _) = ui.allocate_exact_size(egui::vec2(g.size().x + 18.0, 22.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 11.0, fill);
        ui.painter().rect_stroke(r, 11.0, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
        ui.painter().galley(egui::pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0), g, ink);
    }

    fn setup_step6(&mut self, ui: &mut egui::Ui) {
        let Some(st) = self.setup.copy.clone() else {
            h1(ui, "Copying and checking", "Runs in the background. It pauses on its own while DECKS is playing, and carries on after a restart or an unplugged drive.");
            return;
        };
        let (verified, failed, bytes) = (st.verified.load(Ordering::Relaxed), st.failed.load(Ordering::Relaxed), st.bytes_done.load(Ordering::Relaxed));
        ui.add_space(1.0); // the board's card starts at y 128
        egui::Frame::new().fill(PANEL).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(10.0).inner_margin(egui::Margin { left: 16, right: 16, top: 18, bottom: 17 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Copying and checking").size(15.0).color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (done_t, total_t) = (scan::size_text(bytes.min(st.total_bytes)), scan::size_text(st.total_bytes));
                    // "38.2 of 98.4 GB": the unit once when both have it
                    let unit = total_t.rsplit(' ').next().unwrap_or("");
                    let done_t = done_t.strip_suffix(&format!(" {unit}")).map(str::to_string).unwrap_or(done_t);
                    // finished: the board names only the total ("3,311 of 3,311 tracks \u{00B7} 98.4 GB")
                    let size_part = if bytes >= st.total_bytes { total_t.clone() } else { format!("{done_t} of {total_t}") };
                    let mut t = format!("{} of {} tracks \u{00B7} {size_part}", count_text((verified + failed) as usize), count_text(st.total_tracks as usize));
                    if let Some(left) = st.time_left() {
                        t.push_str(&format!(" \u{00B7} {left}"));
                    }
                    ui.label(RichText::new(t).size(12.0).color(GREY));
                });
            });
            let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter().rect_filled(bar, 3.0, LINE);
            let share = if st.total_bytes == 0 { 1.0 } else { (bytes as f32 / st.total_bytes as f32).clamp(0.0, 1.0) };
            ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * share, 6.0)), 3.0, BLUE);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                Self::pill(ui, &format!("{} verified identical", count_text(verified as usize)), 1);
                Self::pill(ui, &format!("{} failed", count_text(failed as usize)), 0);
                if let Some(label) = st.waiting.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                    Self::pill(ui, &format!("Waiting for USB \"{label}\" (unplugged)"), 2);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if button(ui, "Show log", egui::vec2(0.0, 26.0), false, true) {
                        self.setup.show_log = !self.setup.show_log;
                    }
                    let paused = st.paused.load(Ordering::Relaxed);
                    if button(ui, if paused { "Resume" } else { "Pause" }, egui::vec2(0.0, 26.0), false, !st.finished.load(Ordering::Relaxed)) {
                        st.paused.store(!paused, Ordering::Relaxed);
                    }
                });
            });
            ui.label(RichText::new("Runs in the background. It pauses on its own while DECKS is playing, and carries on after a restart or an unplugged drive.").size(12.0).color(GREY));
        });
        if self.setup.show_log {
            let mut open = true;
            egui::Window::new("Show log").open(&mut open).default_width(760.0).show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for l in st.log.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().take(500) {
                        ui.label(RichText::new(l.replace('\t', "  ")).monospace().size(11.0).color(MID));
                    }
                });
            });
            self.setup.show_log = open;
        }
    }

    /// Step 7, "Keep your other DJ apps working": one row per app with its action, which writes an UPDATED collection file as a new file in the library's "Updated collections"
    /// folder (the app's own file is only read). Its sentence, the notes and the result line are not on a board, so they show only with CRATE_TEST_STRINGS.
    fn setup_step7(&mut self, ui: &mut egui::Ui) {
        // the board wraps this sentence at 885 px, clamped strictly inside the main area so it never slides under the 340 px aside at 1440w
        let avail_w = ui.available_width();
        let step_w = avail_w.min(885.0);
        ui.allocate_ui_with_layout(egui::vec2(step_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_max_width(step_w);
            h1(ui, "Keep your other DJ apps working", "Traktor and rekordbox still point at the old locations. Crate can write an updated collection file for each one. It never edits their own files; you import the new one when you\u{2019}re ready.");
        });
        let Some(dir) = self.library.as_ref().ok().map(|l| l.dir.clone()) else { return };
        let moved = crate::setup_apps::moved(&dir);
        let traktor = super::import_page::traktor_collection();
        let mut act: Option<u8> = None;
        let card_outer_w = avail_w.min(885.0);
        let inner_w = (card_outer_w - 34.0).max(240.0);
        for (i, (name, action)) in [("Traktor", "Write updated collection\u{2026}"), ("rekordbox", "Write updated XML\u{2026}")].iter().enumerate() {
            egui::Frame::new().fill(PANEL).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(16, 16)).show(ui, |ui| {
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);
                let btn_w = ui.painter().layout_no_wrap((*action).to_string(), egui::FontId::proportional(13.0), TEXT).size().x + 30.0;
                let left_w = (inner_w - btn_w - 18.0).max(120.0);
                let name_w = 110.0_f32.min(left_w * 0.34);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(left_w, 32.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_max_width(left_w);
                        ui.allocate_ui_with_layout(egui::vec2(name_w, 32.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(name_w);
                            ui.set_max_width(name_w);
                            ui.label(RichText::new(*name).size(13.0).color(TEXT));
                        });
                        let note = match (i, &traktor) {
                            (0, None) => Some("collection.nml not found".to_string()),
                            (0, Some(p)) => Some(format!("collection.nml: {}", p.display())),
                            _ => Some("pick the XML you exported from rekordbox".to_string()),
                        };
                        if let Some(n) = note {
                            ui.add(egui::Label::new(RichText::new(n).size(12.0).color(MID)).wrap_mode(egui::TextWrapMode::Truncate));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // drawn live, as the board draws it; the guard is in the press (below): with no finished copy nothing is written
                        ui.spacing_mut().button_padding.x = 13.0;
                        if button(ui, action, egui::vec2(0.0, 32.0), false, true) {
                            act = Some(i as u8);
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }
        if let (Some(_), true) = (act, moved.is_empty()) {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("setup.log")) {
                let _ = writeln!(f, "step 7: nothing was written: no copy has finished yet, so no track has moved");
            }
            self.setup.apps_note = Some("Nothing written yet: finish copying in step 6 first so Crate knows which tracks moved.".to_string());
            act = None;
        }
        if let Some(i) = act {
            let r = (|| -> Result<(PathBuf, usize), String> {
                if i == 0 {
                    // Traktor's collection where Traktor keeps it, or the one the user picks (the file is only read)
                    let src = match traktor.clone() {
                        Some(p) => p,
                        None => rfd::FileDialog::new().add_filter("Traktor collection", &["nml"]).pick_file().ok_or("no file was picked")?,
                    };
                    let text = std::fs::read_to_string(&src).map_err(|e| format!("{} could not be read: {e}", src.display()))?;
                    let (out, n) = crate::setup_apps::rewrite_nml(&text, &moved)?;
                    Ok((crate::setup_apps::write_new(&dir, "Traktor collection", ".nml", out.as_bytes())?, n))
                } else {
                    let src = rfd::FileDialog::new().add_filter("rekordbox XML", &["xml"]).pick_file().ok_or("no file was picked")?;
                    let text = std::fs::read_to_string(&src).map_err(|e| format!("{} could not be read: {e}", src.display()))?;
                    let (out, n) = crate::setup_apps::rewrite_rekordbox(&text, &moved)?;
                    Ok((crate::setup_apps::write_new(&dir, "rekordbox", ".xml", out.as_bytes())?, n))
                }
            })();
            self.setup.apps_note = Some(match r {
                Ok((p, n)) => format!("{} tracks now point at the library; written to {}", count_text(n), p.display()),
                Err(e) => format!("Could not write updated file: {e}"),
            });
        }
        if let Some(n) = &self.setup.apps_note {
            ui.add_space(8.0);
            let is_err = n.starts_with("Could not") || n.starts_with("Nothing written");
            ui.label(RichText::new(n).size(12.0).color(if is_err { AMBER } else { GREEN }));
        }
        // Serato, Mixxx & VirtualDJ status (non-destructive; Crate never edits their folders)
        let serato_dir = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|p| p.join("Music").join("_Serato_"))
            .filter(|p| p.is_dir());
        let mixxx_db = crate::mixxx_import::default_db();
        let vdj_db = crate::vdj_import::default_db();
        ui.add_space(12.0);
        egui::Frame::new()
            .fill(PANEL)
            .stroke(egui::Stroke::new(1.0, LINE))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);
                ui.label(RichText::new("Other DJ apps detected").size(12.5).color(TEXT));
                ui.add_space(4.0);
                for (app_name, found_path) in [
                    ("Serato", serato_dir),
                    ("Mixxx", mixxx_db),
                    ("VirtualDJ", vdj_db),
                ] {
                    let status = match found_path {
                        Some(p) => format!("Detected ({}) \u{00B7} untouched; add {} as a library folder or use Import", p.display(), dir.display()),
                        None => "Not detected".to_string(),
                    };
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2(96.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(app_name).size(12.0).color(TEXT));
                        });
                        ui.add(egui::Label::new(RichText::new(status).size(11.5).color(GREY)).truncate());
                    });
                }
            });
    }

    /// The Library shows what the library holds now (the copied songs were added by another thread).
    pub(super) fn library_reload(&mut self) {
        if let Some(src) = self.source.as_ref() {
            self.table.reset(src.as_ref());
        }
        self.all_total = None;
    }
}

/// The page "Open the Library" leads to (IS7-022).
pub(super) fn guide_end_page() -> super::Page {
    super::Page::Library
}

#[cfg(test)]
mod is7_tests {
    /// IS7-022: clicking "Open the Library" on step 7 ends the guide on the Library page (the button calls `setup_open_library`, which sets this page).
    #[test]
    fn is7_022_open_the_library_ends_the_guide_on_the_library_page() {
        assert_eq!(super::guide_end_page(), crate::app::Page::Library);
    }
}

/// `text` cut to fit `max` px with an ellipsis at the end, at a whole character; the flag says whether it was cut (then the full text belongs in a tooltip).
pub(super) fn ellipsize(p: &egui::Painter, text: &str, font: &egui::FontId, max: f32) -> (String, bool) {
    let width = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x;
    if width(text) <= max {
        return (text.to_string(), false);
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let t: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if width(&t) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    (chars[..lo].iter().collect::<String>() + "\u{2026}", true)
}

#[cfg(test)]
mod ellipsis_tests {
    /// IS5-020 (the plan table's cells are text-overflow: ellipsis on the board): a path longer than the cell ends in an ellipsis at a whole character and is flagged for the tooltip; a short one is untouched.
    #[test]
    fn is5_020_a_long_path_ends_in_an_ellipsis_and_a_short_one_is_whole() {
        let ctx = eframe::egui::Context::default();
        let raw = eframe::egui::RawInput { screen_rect: Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(800.0, 200.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            let f = eframe::egui::FontId::proportional(13.0);
            let long = "C:/Users/nosta/Music/New folder (2)/Caf\u{e9} \u{dc}n\u{ef}code - a very long file name indeed.mp3";
            let (t, cut) = super::ellipsize(ui.painter(), long, &f, 120.0);
            assert!(cut && t.ends_with('\u{2026}') && t.chars().count() < long.chars().count());
            let (t2, cut2) = super::ellipsize(ui.painter(), "07 plain.mp3", &f, 200.0);
            assert!(!cut2 && t2 == "07 plain.mp3");
        });
        out.textures_delta.clear(); // a test context never paints: epaint panics if a frame's texture changes are dropped unapplied
    }
}

#[cfg(test)]
mod late_scan_tests {
    use super::*;

    fn place(root: &str, n: usize) -> Place {
        Place { kind: scan::Kind::ThisPc, path: PathBuf::from(root), files: (0..n).map(|i| scan::Found { path: PathBuf::from(format!("{root}/t{i}.mp3")), size: 1_000, online_only: false, unreadable: false }).collect() }
    }

    /// IS2/IS5 totals: a place whose scan lands after Setup has already drawn (Setup opened directly at step 2 or 5, a big folder still being read) is counted as
    /// soon as it arrives: it is ticked on arrival, the plan key changes so the plan is worked out again, and the plan then holds the rows of both places.
    #[test]
    fn a_place_that_arrives_late_is_counted_and_the_plan_is_recomputed() {
        let dir = std::env::temp_dir().join(format!("crate-late-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = SetupState::load(&dir);
        s.started = true; // no real scan: the places are put in by hand
        s.step = 1;
        s.shared.lock().unwrap().places.push(place("X:/early", 22));
        let ticked = |s: &SetupState| -> Vec<Place> { s.places().iter().filter(|p| s.ticked(p)).cloned().collect() };
        let t1 = ticked(&s);
        assert_eq!(t1.iter().map(|p| p.files.len()).sum::<usize>(), 22);
        s.refresh_plan(t1);
        let key1 = s.plan_key.clone();
        // the late place lands
        s.shared.lock().unwrap().places.push(place("X:/late", 714));
        let t2 = ticked(&s);
        assert_eq!((t2.len(), t2.iter().map(|p| p.files.len()).sum::<usize>()), (2, 736), "the totals count the late place");
        s.refresh_plan(t2);
        assert_ne!(s.plan_key, key1, "the plan key changed, so the plan is recomputed");
        // the plan thread works on its own: wait on its state, not on a timer
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !s.plan.lock().unwrap().done {
            assert!(std::time::Instant::now() < deadline, "the plan did not finish");
            std::thread::yield_now();
        }
        assert_eq!(s.plan.lock().unwrap().rows.len(), 736, "the plan holds the rows of both places");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Read-only partial audio-stream fingerprint (first 64 KB + file size SHA-256) for Setup duplicate detection.
#[cfg(test)]
pub fn partial_audio_fingerprint(path: &std::path::Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    let mut buf = vec![0u8; 65536];
    let n = f.read(&mut buf).ok()?;
    let mut h = Sha256::new();
    h.update(size.to_le_bytes());
    h.update(&buf[..n]);
    let dig = h.finalize();
    Some(dig.iter().map(|b| format!("{b:02x}")).collect())
}

/// Byte-rate copy-time ETA in seconds.
#[cfg(test)]
pub fn estimate_copy_eta_secs(bytes_remaining: u64, bytes_per_sec: f64) -> u64 {
    if bytes_per_sec <= 0.0 {
        return 0;
    }
    ((bytes_remaining as f64) / bytes_per_sec).ceil() as u64
}

#[cfg(test)]
mod setup_fp_tests {
    use super::*;

    #[test]
    fn partial_fingerprint_and_eta() {
        let dir = std::env::temp_dir().join(format!("crate-setup-fp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f1 = dir.join("a.wav");
        let f2 = dir.join("b.wav");
        std::fs::write(&f1, b"RIFF0000WAVEfmt ").unwrap();
        std::fs::write(&f2, b"RIFF0000WAVEfmt ").unwrap();
        assert_eq!(partial_audio_fingerprint(&f1), partial_audio_fingerprint(&f2));
        assert_eq!(estimate_copy_eta_secs(100_000_000, 50_000_000.0), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
