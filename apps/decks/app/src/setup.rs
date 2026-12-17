//! The setup wizard (Welcome, System check, Options, Installing, Done) and the uninstall window.
//! Both are this exe: setup when its name contains "setup", uninstall with `--uninstall`
//! (Settings > Apps). The work itself is in install.rs, the checks in syscheck.rs.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText, Ui, vec2};

use crate::install;
use crate::syscheck::{self, Check, Level};
use crate::widgets::{SELECT_BLUE, grey};

const ACCENT: Color32 = Color32::from_rgb(0x44, 0x8b, 0xf6);

fn pick_env_with_legacy(primary: Option<String>, legacy: Option<String>) -> Option<String> {
    primary.filter(|s| !s.is_empty()).or_else(|| legacy.filter(|s| !s.is_empty()))
}

fn env_with_legacy(primary: &str, legacy: &str) -> Option<String> {
    pick_env_with_legacy(std::env::var(primary).ok(), std::env::var(legacy).ok())
}

fn style(ctx: &egui::Context) {
    // DECKS' own face, as in the app; DECKS_SETUP_SCALE=1.5 (or HARVESTA_SETUP_SCALE) shows the window at 150 % text size (for the screenshots)
    crate::widgets::install_ui_font(ctx);
    if let Some(k) = env_with_legacy("DECKS_SETUP_SCALE", "HARVESTA_SETUP_SCALE").and_then(|v| v.parse::<f32>().ok()) {
        ctx.set_pixels_per_point(k);
    }
    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = grey(26);
    style.visuals.extreme_bg_color = grey(14);
    style.visuals.selection.bg_fill = SELECT_BLUE;
    style.visuals.window_fill = grey(30);
    style.spacing.button_padding = vec2(14.0, 6.0);
    style.spacing.item_spacing = vec2(8.0, 8.0);
    for (t, size) in [(egui::TextStyle::Body, 14.5), (egui::TextStyle::Button, 14.5), (egui::TextStyle::Heading, 24.0), (egui::TextStyle::Small, 12.0)] {
        if let Some(f) = style.text_styles.get_mut(&t) {
            f.size = size;
        }
    }
    ctx.set_global_style(style);
}

fn options(title: &str, size: [f32; 2]) -> eframe::NativeOptions {
    let mut o = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size({
                // DECKS_SETUP_SCALE / HARVESTA_SETUP_SCALE (screenshots): a window that is that much bigger on screen, as Windows' text-size scaling makes it
                let k = env_with_legacy("DECKS_SETUP_SCALE", "HARVESTA_SETUP_SCALE").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
                [size[0] * k, size[1] * k]
            })
            .with_resizable(false)
            .with_maximize_button(false)
            .with_title(title)
            .with_icon(crate::brand::initial_icon()),
        ..Default::default()
    };
    // rc.35: one graphics backend, as the app (gpu.rs); wgpu's default loaded the Vulkan driver
    crate::gpu::for_setup(&crate::gpu::data_dir(), &mut o);
    o
}

#[cfg(test)]
pub fn options_for_test() -> eframe::NativeOptions {
    options("test", [100.0, 100.0])
}

pub fn run_setup() -> eframe::Result<()> {
    eframe::run_native(
        "DECKS Setup",
        options(&format!("DECKS v{} Setup", crate::version()), WINDOW),
        Box::new(|cc| {
            style(&cc.egui_ctx);
            let graphics = cc.wgpu_render_state.as_ref().map(|r| {
                let i = r.adapter.get_info();
                format!("{} ({:?})", i.name, i.backend)
            });
            let mut s = Setup::new(graphics);
            if let Some((page, path)) = env_with_legacy("DECKS_SETUP_SHOT", "HARVESTA_SETUP_SHOT").and_then(|v| v.split_once(':').map(|(p, f)| (p.parse::<usize>().unwrap_or(0), PathBuf::from(f)))) {
                s.page = [Page::Welcome, Page::Check, Page::Options, Page::Installing, Page::Done][page.min(4)];
                if s.page == Page::Check {
                    s.run_checks(&cc.egui_ctx);
                }
                if s.page == Page::Installing {
                    s.progress.lock().unwrap().step = 1;
                }
                s.shot = Some((path, 0, Default::default()));
            }
            Ok(Box::new(s))
        }),
    )
}

pub fn run_uninstall() -> eframe::Result<()> {
    eframe::run_native(
        "DECKS Uninstall",
        options("Uninstall DECKS", WINDOW),
        Box::new(|cc| {
            style(&cc.egui_ctx);
            let mut u = Uninstall::new();
            if let Some((state, path)) = env_with_legacy("DECKS_UNINSTALL_SHOT", "HARVESTA_UNINSTALL_SHOT").and_then(|v| v.split_once(':').map(|(p, f)| (p.parse::<usize>().unwrap_or(0), PathBuf::from(f)))) {
                u.open = state == 2;
                if state == 1 {
                    u.result = Some(Ok(()));
                }
                u.shot = Some((path, 0, Default::default()));
            }
            Ok(Box::new(u))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Page {
    Welcome,
    Check,
    Options,
    Installing,
    Done,
}

/// The install thread's progress: the step it is on and, at the end, how it went.
#[derive(Default)]
struct Progress {
    step: usize,
    result: Option<Result<(), String>>,
    /// Older copies of Harvesta that the install removed (HV-022), and any it could not.
    cleaned: install::old_copies::Report,
    /// HV-175: what to tell on the Done page when the old copy in Program Files was kept or the DB2 reset could not be set up.
    notes: Vec<String>,
}

const STEPS: [&str; 4] = ["Getting ready", "Copying DECKS", "Adding shortcuts and the Settings > Apps entry", "Removing older copies of DECKS"];

struct Setup {
    page: Page,
    installed: Option<(PathBuf, String)>,
    graphics: Option<String>,
    checks: Option<Vec<Check>>,
    checks_rx: Option<Receiver<Vec<Check>>>,
    dir: String,
    start_menu: bool,
    desktop: bool,
    /// HV-175: install for all Windows users in Program Files (asks Windows for permission); off: for the current user only.
    machine: bool,
    /// HV-175: set up the Xone:DB2 reset task (one Windows permission prompt); only offered when a DB2 is present and has none yet.
    db2: bool,
    db2_offer: bool,
    /// HV-175: an older copy in Program Files that only an administrator can remove, and the user's answer to the question about it
    /// (a tick box, off: No is the default).
    old_found: Vec<PathBuf>,
    remove_old: bool,
    /// HV-257: settings from an earlier install were found in the data folder (settings.txt or first-run.txt), and the user's answer:
    /// false = "Keep my settings" (the default), true = "Start fresh (ignore my old settings)".
    data_found: bool,
    fresh: bool,
    agreed: bool,
    progress: Arc<Mutex<Progress>>,
    /// `HARVESTA_SETUP_SHOT=<page>:<file.png>`: show that page, save a picture of it and close
    /// (checking the wizard's look without clicking through it).
    shot: Shot,
}

impl Setup {
    fn new(graphics: Option<String>) -> Setup {
        let installed = install::installed();
        // HV-175: new installs, and installs in Program Files (moved once), go to the current user's own folder; an install
        // somewhere else is updated where it is
        let machine = false;
        let dir = match &installed {
            Some((d, _)) if !install::needs_admin(d) => d.to_string_lossy().into_owned(),
            _ => install::user_dir().to_string_lossy().into_owned(),
        };
        let db2_offer = syscheck::db2_present() && !install::db2_reset_installed();
        let old_found = install::old_copies_needing_admin(Path::new(&dir), installed.as_ref().map(|(d, _)| d.as_path()));
        Setup {
            page: Page::Welcome,
            installed,
            graphics,
            checks: None,
            checks_rx: None,
            dir,
            start_menu: true,
            desktop: false,
            machine,
            db2: false,
            db2_offer,
            old_found,
            remove_old: false,
            data_found: install::settings_found(&crate::datafolder::current()),
            fresh: false,
            agreed: false,
            progress: Arc::new(Mutex::new(Progress::default())),
            shot: None,
        }
    }

    fn run_checks(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (dir, graphics, ctx) = (PathBuf::from(&self.dir), self.graphics.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(syscheck::run_all(&dir, graphics));
            ctx.request_repaint();
        });
        self.checks = None;
        self.checks_rx = Some(rx);
    }

    fn blocked(&self) -> bool {
        self.checks.as_ref().is_none_or(|c| c.iter().any(|c| c.level == Level::Block))
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        *self.progress.lock().unwrap() = Progress::default();
        let (p, ctx) = (self.progress.clone(), ctx.clone());
        let dir = PathBuf::from(self.dir.trim().trim_end_matches('\\'));
        // only a Yes leads to a step that needs administrator rights (Harvesta's own question first; No is the default)
        let steps = install::consent::steps(!self.old_found.is_empty(), Some(self.remove_old), self.db2_offer, Some(self.db2));
        let (start_menu, desktop, want_db2, want_remove_old) = (self.start_menu, self.desktop, steps.reset_task, steps.remove_old_copy);
        // HV-257: Start fresh runs only for a clear Yes on the Welcome page, and only when settings were found
        let want_fresh = install::consent::fresh(self.data_found, Some(self.fresh));
        // HV-149: what the System check saw goes to the app's first-run guide
        let seen = self.checks.as_ref().map(|c| crate::handover::seen_rows(c)).unwrap_or_default();
        std::thread::spawn(move || {
            let set = |step: usize, result: Option<Result<(), String>>| {
                if let Ok(mut g) = p.lock() {
                    g.step = step;
                    g.result = result;
                }
                ctx.request_repaint();
            };
            let registered = install::installed().map(|(d, _)| d);
            let r = (|| {
                let mut notes = Vec::new();
                let mut cleaned = if install::needs_admin(&dir) {
                    // for all users: Windows asks for permission once (the user's choice in Options)
                    let sid = install::user_sid().ok_or("could not find out which Windows user you are")?;
                    set(1, None);
                    install::install_as_admin(&dir, &sid, want_remove_old, want_db2)?
                } else {
                    // HV-175: for the current user: no permission prompt
                    set(1, None);
                    install::install_per_user(&dir)?;
                    install::old_copies::Report::default()
                };
                set(2, None);
                install::register(&dir, start_menu, desktop)?;
                // a move out of Program Files: the old copy needs administrator rights to go: ONE plain prompt; declined, the old
                // copy stays, the new one works
                if !install::needs_admin(&dir) && !install::old_copies_needing_admin(&dir, registered.as_deref()).is_empty() {
                    if want_remove_old {
                        match install::remove_old_as_admin(&dir, registered.as_deref()) {
                            Ok(rep) => cleaned.merge(rep),
                            Err(e) => notes.push(format!("{} ({e})", install::consent::TWO_COPIES_NOTE)),
                        }
                    } else {
                        notes.push(install::consent::TWO_COPIES_NOTE.to_string());
                    }
                }
                if want_db2 && !install::needs_admin(&dir) {
                    if let Err(e) = install::setup_db2_reset() {
                        notes.push(format!("The sound card reset was not set up ({e}). Harvesta works without it; Devices can set it up later."));
                    }
                }
                // the new version is in place: now the older ones go, without asking (the user's
                // standing permission); what Setup could not delete is listed on the Done page
                set(3, None);
                cleaned.merge(install::old_copies::clean_up(&dir, registered.as_deref(), false));
                // the machine-wide half may have found the same file busy that is gone now
                cleaned.kept.retain(|k| !cleaned.removed.iter().any(|r| k.starts_with(r.as_str())));
                // HV-257: Start fresh: the app is closed first (it saves), then the settings are MOVED (never deleted) into a dated backup
                // folder inside the data folder, before the new handover file is written (so that stays); a failure changes nothing
                if want_fresh {
                    match install::close_app(std::time::Duration::from_secs(10)) {
                        Err(_) => notes.push(install::consent::fresh_skipped_note("Harvesta is still open and did not close.")),
                        Ok(()) => match install::backup_settings(&crate::datafolder::current(), &install::backup_stamp(crate::library::local_now())) {
                            Ok(m) if !m.files.is_empty() => notes.push(install::consent::fresh_done_note(&m.folder)),
                            Ok(_) => {}
                            Err(e) => notes.push(install::consent::fresh_skipped_note(&e)),
                        },
                    }
                }
                if let Ok(mut g) = p.lock() {
                    g.cleaned = cleaned;
                    g.notes = notes;
                }
                crate::handover::write_to(&crate::library::data_dir(), &crate::handover::Handover { install_dir: dir.display().to_string(), seen: seen.clone() });
                Ok(())
            })();
            let step = if r.is_ok() { STEPS.len() } else { p.lock().map(|g| g.step).unwrap_or(0) };
            set(step, Some(r));
        });
        self.page = Page::Installing;
    }
}

/// Harvesta's colours (design-system-note: ACCENT #448bf6, SELECT #253b5b, PANEL #181818, BG #0f0f0f).
const PANEL: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
const BANNER_FROM: Color32 = Color32::from_rgb(0x0f, 0x14, 0x1d);
const BANNER_TO: Color32 = Color32::from_rgb(0x25, 0x3b, 0x5b);
/// The left margin of everything below the banner, and the banner's height (a quarter of the window).
const MARGIN: i8 = 28;
const BANNER_H: f32 = 100.0;
/// The window, in points (Windows' text-size scaling makes it bigger on screen).
const WINDOW: [f32; 2] = [560.0, 400.0];
/// The licence the user agrees to on the Welcome page. None until there is licence text to show: no tick is shown then.
const LICENCE: Option<&str> = None;

/// The banner across the top: the lockup's mark, the name in large type and one tagline, on a Harvesta-coloured gradient.
fn banner(ui: &mut Ui, ctx: &egui::Context) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), BANNER_H), egui::Sense::hover());
    let mut m = egui::Mesh::default();
    for (p, c) in [(r.left_top(), BANNER_FROM), (r.right_top(), BANNER_TO), (r.right_bottom(), BANNER_TO), (r.left_bottom(), BANNER_FROM)] {
        m.colored_vertex(p, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(m));
    // HV-244d: as in the app's title bar: the user's square mark (white, his file, scaled only) whose drawn box is exactly the cap height of
    // "Harvesta" (capital H, the bundled Helvetica Light), on one line, left-aligned with the page content (MARGIN), vertically
    // centred in the band (no tagline). Install and uninstall share this banner.
    let l = banner_layout(r.left_top(), r.height());
    let tex = crate::brand::texture(ctx, "hv244_mark_white", crate::brand::MARK_WHITE_2X);
    ui.painter().image(tex.id(), l.mark, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    ui.painter().text(l.word, egui::Align2::LEFT_TOP, crate::logo::LOGO_WORD, crate::logo::logo_font(WORD_PT), Color32::WHITE);
}

/// The word's font size in points: cap height 24 pt (24 px at 100 %, 36 px at 150 %, 48 px at 200 %), a quarter smaller than e31b2238's 31.7.
const WORD_PT: f32 = 24.0 / crate::logo::CAP_EM;

struct BannerLayout {
    mark: egui::Rect,
    word: egui::Pos2,
}

/// The mark's drawn box and the word side by side: the box starts at the page content's left edge (MARGIN, the same constant the
/// frames below use, so it lines up with the heading at every scale) and the two are centred vertically in the band.
fn banner_layout(top_left: egui::Pos2, height: f32) -> BannerLayout {
    let cap = crate::logo::CAP_EM * WORD_PT;
    let l = crate::logo::lockup(top_left.x + MARGIN as f32, top_left.y + (height + cap) * 0.5, WORD_PT);
    BannerLayout { mark: l.mark, word: l.word }
}

#[cfg(test)]
mod banner_tests {
    use super::*;

    /// HV-244e: the drawn box starts exactly at the content's left edge (MARGIN, at least 24), sits on the word's baseline with the height
    /// of its cap, and the two are centred vertically in the band.
    #[test]
    fn the_banner_is_left_aligned_with_the_content_a_mark_as_high_as_the_cap_and_centred_vertically() {
        let l = banner_layout(egui::pos2(0.0, 0.0), BANNER_H);
        let art_left = l.mark.left() + crate::logo::MARK_ART_LEFT * l.mark.width();
        let art_right = l.mark.left() + crate::logo::MARK_ART_RIGHT * l.mark.width();
        let art_top = l.mark.top() + crate::logo::MARK_ART_TOP * l.mark.height();
        let art_bottom = l.mark.top() + crate::logo::MARK_ART_BOTTOM * l.mark.height();
        let cap = crate::logo::CAP_EM * WORD_PT;
        assert!(MARGIN >= 24);
        assert!((art_left - MARGIN as f32).abs() < 1e-3, "left edge = the page content's left edge");
        assert!(((art_bottom - art_top) - cap).abs() < 1e-3, "mark box height == cap height");
        assert!((art_top - (BANNER_H - art_bottom)).abs() < 1e-3, "centred vertically in the band");
        assert!(l.word.x > art_right, "the word follows the mark on one line");
        assert!((cap - 24.0).abs() < 1e-3);
    }
}

/// One big heading and one short grey line: what every page starts with.
fn head(ui: &mut Ui, title: &str, line: &str) {
    ui.label(RichText::new(title).size(26.0).strong().color(Color32::WHITE));
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(line).color(grey(150))).wrap());
    ui.add_space(14.0);
}

/// The bottom bar's primary button: filled with Harvesta's accent.
fn primary(ui: &mut Ui, text: &str, on: bool) -> bool {
    ui.add_enabled(on, egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(if on { ACCENT } else { grey(40) }).min_size(vec2(110.0, 32.0))).clicked()
}

fn plain(ui: &mut Ui, text: &str) -> bool {
    ui.add(egui::Button::new(text).min_size(vec2(84.0, 32.0))).clicked()
}

/// A picture of a page (`HARVESTA_SETUP_SHOT`, `HARVESTA_UNINSTALL_SHOT`): taken after 30 frames, saved, window closed.
type Shot = Option<(PathBuf, u32, Arc<std::sync::atomic::AtomicBool>)>;

fn shot_tick(shot: &mut Shot, ctx: &egui::Context, waiting: bool) {
    use std::sync::atomic::Ordering;
    let Some((path, frames, done)) = shot else { return };
    ctx.request_repaint();
    if waiting {
        return;
    }
    *frames += 1;
    if *frames == 30 {
        let (path, done) = (path.clone(), done.clone());
        ctx.request_screenshot(move |img| {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                let _ = im.save(&path);
            }
            done.store(true, Ordering::SeqCst);
        });
    }
    if done.load(Ordering::SeqCst) || *frames > 600 {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn bar_frame() -> egui::Frame {
    egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(MARGIN, 12))
}

fn page_frame() -> egui::Frame {
    egui::Frame::new().fill(grey(24)).inner_margin(egui::Margin { left: MARGIN, right: MARGIN, top: 18, bottom: 6 })
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(rx) = &self.checks_rx {
            if let Ok(c) = rx.try_recv() {
                self.checks = Some(c);
                self.checks_rx = None;
                // nothing to tell: straight on to the install (warnings and blocks are shown first)
                if self.page == Page::Check && self.shot.is_none() && self.checks.as_ref().is_some_and(|c| c.iter().all(|c| c.level < Level::Warn)) {
                    self.start_install(&ctx);
                }
            }
        }
        // the install is over: on to the Done page
        if self.page == Page::Installing && self.shot.is_none() && matches!(self.progress.lock().ok().and_then(|g| g.result.clone()), Some(Ok(()))) {
            self.page = Page::Done;
        }
        egui::Panel::top("banner").exact_size(BANNER_H).frame(egui::Frame::new()).show(ui, |ui| banner(ui, &ctx));
        let mut next = None;
        egui::Panel::bottom("buttons").frame(bar_frame()).show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                next = self.buttons(ui, &ctx);
            });
        });
        egui::CentralPanel::default().frame(page_frame()).show(ui, |ui| match self.page {
            // HV-257: the Welcome page can carry up to three questions in a fixed-size window: it scrolls instead of cutting one off
            Page::Welcome => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.welcome(ui));
            }
            Page::Check => self.check_page(ui, &ctx),
            Page::Options => self.options_page(ui),
            Page::Installing => self.installing_page(ui),
            Page::Done => self.done_page(ui),
        });
        let waiting = self.checks_rx.is_some();
        shot_tick(&mut self.shot, &ctx, waiting);
        if let Some(p) = next {
            self.page = p;
        }
    }
}

impl Setup {
    /// Install pressed: look at the computer first (the System check), then install.
    fn begin(&mut self, ctx: &egui::Context) -> Page {
        // the folder may have been changed in Options: which old copies need the question is looked at again
        let known = self.installed.as_ref().map(|(d, _)| d.clone());
        self.old_found = install::old_copies_needing_admin(Path::new(self.dir.trim()), known.as_deref());
        self.run_checks(ctx);
        Page::Check
    }

    /// The bottom row, right to left; returns the page to go to. The primary button is always at the far right.
    fn buttons(&mut self, ui: &mut Ui, ctx: &egui::Context) -> Option<Page> {
        let mut go = None;
        let verb = if self.installed.is_some() { "Update" } else { "Install" };
        match self.page {
            Page::Welcome => {
                if primary(ui, verb, LICENCE.is_none() || self.agreed) {
                    go = Some(self.begin(ctx));
                }
                if plain(ui, "Cancel") {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.add_space(8.0);
                if plain(ui, "Options...") {
                    go = Some(Page::Options);
                }
            }
            Page::Check => {
                if primary(ui, verb, !self.blocked()) {
                    self.start_install(ctx);
                }
                if plain(ui, "Back") {
                    go = Some(Page::Welcome);
                }
                ui.add_space(8.0);
                if ui.add_enabled(self.checks_rx.is_none(), egui::Button::new("Check Again").min_size(vec2(100.0, 32.0))).clicked() {
                    self.run_checks(ctx);
                }
            }
            Page::Options => {
                if primary(ui, verb, !self.dir.trim().is_empty()) {
                    go = Some(self.begin(ctx));
                }
                if plain(ui, "Back") {
                    go = Some(Page::Welcome);
                }
            }
            Page::Installing => {
                let failed = matches!(self.progress.lock().ok().and_then(|g| g.result.clone()), Some(Err(_)));
                if failed {
                    if primary(ui, "Try Again", true) {
                        self.start_install(ctx);
                    }
                    if plain(ui, "Back") {
                        go = Some(Page::Options);
                    }
                }
            }
            Page::Done => {
                if primary(ui, "Start DECKS", true) {
                    install::launch(&PathBuf::from(self.dir.trim().trim_end_matches('\\')));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if plain(ui, "Close") {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        go
    }

    fn welcome(&mut self, ui: &mut Ui) {
        match &self.installed {
            Some((_, v)) => head(ui, "Update DECKS", &format!("Version {v} is installed. Setup updates it to {}. Your settings, collection and recordings stay.", crate::version())),
            None if install::needs_admin(Path::new(self.dir.trim())) => head(ui, "Install DECKS", &format!("Installs version {} for all users in {}. Windows asks for permission once; updates then need no asking.", crate::version(), self.dir.trim())),
            None => head(ui, "Install DECKS", &format!("Installs version {} in {}, for your Windows user. Windows does not ask for permission.", crate::version(), self.dir.trim())),
        }
        if let Some((d, _)) = &self.installed {
            if install::needs_admin(d) && !install::needs_admin(Path::new(self.dir.trim())) {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(format!("It moves DECKS from {} to your own folder; your settings, collection and recordings stay. Windows asks once to remove the old copy; if you say No, the old copy stays and both work.", d.display())).color(grey(150))).wrap());
            }
        }
        // HV-175: Harvesta's own question before Windows' permission prompt; No is the default (the box is off)
        if !self.old_found.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(install::consent::OLD_COPY_TITLE).strong().color(Color32::WHITE));
            ui.add(egui::Label::new(RichText::new(install::consent::old_copy_body(&self.old_found)).color(grey(150))).wrap());
            ui.checkbox(&mut self.remove_old, install::consent::OLD_COPY_YES);
        }
        // HV-257: settings from an earlier install: Keep (the default) or Start fresh (moved to a backup folder, never deleted)
        if self.data_found {
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(RichText::new(install::consent::FRESH_TITLE).strong().color(Color32::WHITE));
            ui.radio_value(&mut self.fresh, false, install::consent::FRESH_KEEP).on_hover_text(install::consent::FRESH_BODY);
            ui.radio_value(&mut self.fresh, true, install::consent::FRESH_YES).on_hover_text(install::consent::FRESH_BODY);
            ui.label(RichText::new(install::consent::FRESH_LINE).small().color(grey(150))).on_hover_text(install::consent::FRESH_BODY);
        }
        if let Some(text) = LICENCE {
            ui.checkbox(&mut self.agreed, "I agree to the licence terms").on_hover_text(text);
        }
    }

    fn check_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(checks) = &self.checks else {
            head(ui, "Checking this computer", "Looking at the sound devices and USB hardware.");
            ui.spinner();
            return;
        };
        let worst = checks.iter().map(|c| c.level).max().unwrap_or(Level::Ok);
        let warns = checks.iter().filter(|c| c.level == Level::Warn).count();
        let (title, line) = match worst {
            Level::Block => ("Setup cannot go on yet", "The item marked in red has to be sorted out first.".to_string()),
            Level::Warn => ("Ready to install", format!("{warns} thing{} to look at: you can install now and sort {} out later.", if warns == 1 { "" } else { "s" }, if warns == 1 { "it" } else { "them" })),
            _ => ("Ready to install", "Everything DECKS needs is here.".to_string()),
        };
        head(ui, title, &line);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for c in checks.iter().filter(|c| c.level >= Level::Warn) {
                check_row(ui, ctx, c);
            }
        });
    }

    fn options_page(&mut self, ui: &mut Ui) {
        head(ui, "Options", "Where DECKS goes and which shortcuts it adds.");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.dir).desired_width(340.0));
            if ui.button("Browse...").clicked() {
                if let Some(mut d) = rfd::FileDialog::new().set_title("Install DECKS in").set_directory(&self.dir).pick_folder() {
                    if !d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Harvesta")) {
                        d.push("Harvesta");
                    }
                    self.dir = d.to_string_lossy().into_owned();
                }
            }
        });
        let dir = PathBuf::from(self.dir.trim());
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.start_menu, "Start menu");
            ui.checkbox(&mut self.desktop, "Desktop");
        });
        // HV-175: for you only (the default, no permission prompt) or for all users (Program Files, one permission prompt)
        let before = self.machine;
        ui.checkbox(&mut self.machine, "Install for all users on this computer (Windows asks for permission once)");
        if self.machine != before {
            let user = install::user_dir().to_string_lossy().into_owned();
            let all = install::machine_dir().to_string_lossy().into_owned();
            if self.dir.trim().eq_ignore_ascii_case(&user) || self.dir.trim().eq_ignore_ascii_case(&all) {
                self.dir = if self.machine { all } else { user };
            }
        }
        if self.db2_offer {
            ui.label(RichText::new(install::consent::DB2_SETUP_TITLE).strong().color(Color32::WHITE));
            ui.add(egui::Label::new(RichText::new(install::consent::DB2_SETUP_BODY).small().color(grey(150))).wrap());
            ui.checkbox(&mut self.db2, install::consent::DB2_SETUP_YES);
        }
        if install::running_in(&dir) {
            ui.label(RichText::new("DECKS is open: Setup replaces it now; restart it for the new version.").small().color(Color32::from_rgb(230, 170, 50)));
        }
        // the long explanations stay behind one link (HV-164 brief: "More about this")
        egui::CollapsingHeader::new(RichText::new("More about this").small().color(grey(150))).show(ui, |ui| {
            if let Some(free) = syscheck::free_space(&dir) {
                ui.label(RichText::new(format!("About 45 MB needed; {:.1} GB free there.", free as f64 / 1e9)).small().color(grey(140)));
            }
            ui.add(egui::Label::new(RichText::new("Older copies of DECKS that Setup finds (other folders, Downloads, the Desktop) are removed. Your own files are never touched.").small().color(grey(120))).wrap());
        });
    }

    fn installing_page(&mut self, ui: &mut Ui) {
        let (step, result) = self.progress.lock().map(|g| (g.step, g.result.clone())).unwrap_or((0, None));
        let line = match &result {
            Some(Err(_)) => "It stopped before the end.".to_string(),
            _ if step == 0 && install::needs_admin(Path::new(self.dir.trim())) => "Answer Yes in Windows' permission window (it may be behind this one).".to_string(),
            _ if step == 0 => "Getting ready.".to_string(),
            _ => STEPS[step.min(STEPS.len() - 1)].to_string(),
        };
        head(ui, if matches!(result, Some(Err(_))) { "Not installed" } else { "Installing..." }, &line);
        ui.add(egui::ProgressBar::new(step as f32 / STEPS.len() as f32).fill(ACCENT).desired_height(6.0));
        if let Some(Err(e)) = result {
            ui.add_space(10.0);
            note(ui, Color32::from_rgb(220, 70, 60), &format!("DECKS was not installed: {e}"));
        }
    }

    fn done_page(&mut self, ui: &mut Ui) {
        head(ui, &format!("DECKS {} is installed", crate::version()), &format!("It is in {}{}. To remove it later: Windows Settings > Apps.", self.dir.trim(), if self.start_menu { " and on the Start menu" } else { "" }));
        let cleaned = self.progress.lock().map(|g| g.cleaned.clone()).unwrap_or_default();
        if !cleaned.removed.is_empty() {
            ui.label(RichText::new(format!("Removed {} older cop{} of DECKS, so only this version is left.", cleaned.removed.len(), if cleaned.removed.len() == 1 { "y" } else { "ies" })).color(Color32::from_rgb(90, 190, 110)));
        }
        for n in self.progress.lock().map(|g| g.notes.clone()).unwrap_or_default() {
            ui.add(egui::Label::new(RichText::new(n).small().color(Color32::from_rgb(230, 170, 50))).wrap());
        }
        if !cleaned.kept.is_empty() {
            ui.add(egui::Label::new(RichText::new(format!("Could not remove {} older cop{}: {}", cleaned.kept.len(), if cleaned.kept.len() == 1 { "y" } else { "ies" }, cleaned.kept.join("; "))).small().color(Color32::from_rgb(230, 170, 50))).wrap());
        }
    }
}

/// A coloured bar with text (notes and results).
fn note(ui: &mut Ui, color: Color32, text: &str) {
    egui::Frame::new().fill(grey(32)).stroke(egui::Stroke::new(1.0, grey(48))).corner_radius(4.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(4.0, 18.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 1.0, color);
            ui.add(egui::Label::new(text).wrap());
        });
    });
}

/// Step and result marks, drawn as lines (the font's ✔ ▶ come out as coloured emoji).
#[derive(Clone, Copy)]
enum Mark {
    Tick,
    Cross,
}

fn paint_mark(p: &egui::Painter, r: egui::Rect, m: Mark, color: Color32) {
    let at = |x: f32, y: f32| r.lerp_inside(vec2(x, y));
    let line = egui::Stroke::new(2.0, color);
    match m {
        Mark::Tick => {
            p.line(vec![at(0.0, 0.55), at(0.38, 0.9), at(1.0, 0.12)], line);
        }
        Mark::Cross => {
            p.line_segment([at(0.0, 0.0), at(1.0, 1.0)], line);
            p.line_segment([at(1.0, 0.0), at(0.0, 1.0)], line);
        }
    }
}

fn check_row(ui: &mut Ui, ctx: &egui::Context, c: &Check) {
    let (color, sign) = match c.level {
        Level::Ok => (Color32::from_rgb(90, 190, 110), None),
        Level::Info => (Color32::from_rgb(110, 150, 200), Some("i")),
        Level::Warn => (Color32::from_rgb(230, 170, 50), Some("!")),
        Level::Block => (Color32::from_rgb(220, 70, 60), None),
    };
    egui::Frame::new().fill(grey(31)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 10.0, color);
            match (sign, c.level) {
                (Some(t), _) => {
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(13.0), grey(16));
                }
                (None, Level::Ok) => paint_mark(ui.painter(), r.shrink(5.0), Mark::Tick, grey(16)),
                (None, _) => paint_mark(ui.painter(), r.shrink(6.0), Mark::Cross, grey(16)),
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(c.title).strong().color(Color32::WHITE));
                ui.add(egui::Label::new(RichText::new(&c.detail).color(grey(185))).wrap());
                if let Some((text, url)) = c.link {
                    if ui.link(format!("{text} ↗")).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(url));
                    }
                }
            });
        });
    });
    ui.add_space(4.0);
}

/// The uninstall window. If Harvesta is open it says so and offers to close it first
/// (saving as on a normal quit) or to cancel (HV-027).
#[derive(Default)]
struct Uninstall {
    remove_data: bool,
    /// HV-175: the answer to "remove the sound card reset too?" (a tick box, off: No is the default).
    remove_task: bool,
    result: Option<Result<(), String>>,
    /// Another Harvesta is open (looked at twice a second).
    open: bool,
    checked: Option<std::time::Instant>,
    /// Closing Harvesta and uninstalling, on a thread.
    working: Option<Receiver<Result<(), String>>>,
    /// The thread has asked Harvesta to close and is waiting for it.
    closing: bool,
    /// `HARVESTA_UNINSTALL_SHOT=<state>:<file.png>`: 0 asks, 1 says it is done; saves a picture and closes.
    shot: Shot,
}

impl Uninstall {
    fn new() -> Uninstall {
        Uninstall { open: install::app_running(), checked: Some(std::time::Instant::now()), ..Default::default() }
    }

    fn start(&mut self, ctx: &egui::Context, close_first: bool) {
        let (tx, rx) = channel();
        let (remove_data, remove_task, ctx) = (self.remove_data, self.remove_task, ctx.clone());
        std::thread::spawn(move || {
            let r = (|| {
                if close_first {
                    install::close_app(std::time::Duration::from_secs(30))?;
                }
                install::uninstall(remove_data, remove_task)
            })();
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.closing = close_first;
        self.working = Some(rx);
    }
}

impl eframe::App for Uninstall {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(rx) = &self.working {
            if let Ok(r) = rx.try_recv() {
                self.result = Some(r);
                self.working = None;
                self.closing = false;
            }
        } else if self.result.is_none() && self.shot.is_none() && self.checked.is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(500)) {
            self.open = install::app_running();
            self.checked = Some(std::time::Instant::now());
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        egui::Panel::top("banner").exact_size(BANNER_H).frame(egui::Frame::new()).show(ui, |ui| banner(ui, &ctx));
        let mut do_uninstall = false;
        egui::Panel::bottom("buttons").frame(bar_frame()).show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &self.result {
                None if self.working.is_some() => {}
                None => {
                    if primary(ui, if self.open { "Close and uninstall" } else { "Uninstall" }, true) {
                        do_uninstall = true;
                    }
                    if plain(ui, "Cancel") {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Some(_) => {
                    if primary(ui, "Close", true) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
        });
        if do_uninstall {
            if self.open || install::app_running() {
                self.open = true;
                self.start(&ctx, true);
            } else {
                self.result = Some(install::uninstall(self.remove_data, self.remove_task));
            }
        }
        egui::CentralPanel::default().frame(page_frame()).show(ui, |ui| match &self.result {
            None if self.working.is_some() => {
                head(ui, "Uninstalling...", if self.closing { "Closing DECKS first (it saves). If it asks whether to save, answer in its window." } else { "Removing DECKS." });
                ui.spinner();
            }
            None => {
                let dir = install::installed().map(|(d, _)| d.display().to_string()).unwrap_or_default();
                let from = if dir.is_empty() { String::new() } else { format!(" from {dir}") };
                head(ui, "Uninstall DECKS", &format!("Removes version {}{from}, its shortcuts and its Settings > Apps entry.", crate::version()));
                if self.open {
                    ui.label(RichText::new("DECKS is open: it is closed first (it saves, as when you quit).").small().color(Color32::from_rgb(230, 170, 50)));
                }
                ui.checkbox(&mut self.remove_data, install::consent::DATA_REMOVE_YES);
                ui.label(RichText::new(install::consent::DATA_REMOVE_NOTE).small().color(grey(140)));
                if install::db2_reset_installed() {
                    ui.checkbox(&mut self.remove_task, install::consent::DB2_REMOVE_YES);
                    ui.label(RichText::new(install::consent::DB2_REMOVE_NOTE).small().color(grey(140)));
                }
            }
            Some(Ok(())) => head(ui, "DECKS has been removed", "Thank you for using it."),
            Some(Err(e)) => {
                head(ui, "Not uninstalled", "Something stopped the removal.");
                note(ui, Color32::from_rgb(220, 70, 60), &format!("Could not uninstall: {e}"));
            }
        });
        let waiting = false;
        shot_tick(&mut self.shot, &ctx, waiting);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HV-175 (V1+ REQ ruling): Windows' permission prompt is never the only consent; every question starts at No.
    #[test]
    fn every_question_about_an_administrator_step_starts_at_no() {
        let s = Setup::new(None);
        assert!(!s.remove_old && !s.db2, "Setup asks first and waits for a Yes");
        assert!(!Uninstall::default().remove_task);
        // the steps that follow from those answers: none
        let steps = install::consent::steps(!s.old_found.is_empty(), Some(s.remove_old), s.db2_offer, Some(s.db2));
        assert_eq!(steps, install::consent::Steps::default());
    }

    /// HV-257: "Keep my settings" is the default, nothing moves without an explicit Start fresh, and it only runs when settings were found.
    #[test]
    fn start_fresh_is_off_by_default_and_needs_found_settings_and_a_clear_yes() {
        let s = Setup::new(None);
        assert!(!s.fresh, "Keep my settings is the default");
        assert!(!install::consent::fresh(s.data_found, Some(s.fresh)), "no explicit answer: nothing is moved");
        assert!(!install::consent::fresh(true, None) && !install::consent::fresh(true, Some(false)));
        assert!(!install::consent::fresh(false, Some(true)), "nothing found: no Start fresh");
        assert!(install::consent::fresh(true, Some(true)));
    }

    /// The window is compact and fixed: at 150 % text size it still fits a 1366 x 768 screen (with the taskbar's 40 px), and the banner
    /// is about a quarter of its height.
    #[test]
    fn the_window_fits_a_small_screen_at_150_percent_text_size() {
        let (w, h) = (WINDOW[0] * 1.5, WINDOW[1] * 1.5);
        assert!(w <= 1366.0 && h <= 768.0 - 40.0, "{w} x {h}");
        assert!((BANNER_H / WINDOW[1] - 0.25).abs() < 0.01);
    }

    /// HV-187 (user, 18 Nov "drop"): no Setup or uninstall page, window title or message names the product with PRO. Only the code
    /// before the tests is scanned; comment lines are not text anyone sees.
    #[test]
    fn no_setup_or_uninstall_text_says_pro() {
        for (file, src) in [("setup.rs", include_str!("setup.rs")), ("ui_oldcopy.rs", include_str!("ui_oldcopy.rs"))] {
            let code = src.split("#[cfg(test)]").next().unwrap();
            for (n, line) in code.lines().enumerate() {
                let l = line.trim_start();
                if l.starts_with("//") {
                    continue;
                }
                let words: Vec<&str> = l.split(|c: char| !c.is_ascii_alphanumeric()).collect();
                assert!(!words.contains(&"PRO"), "{file}:{} still says PRO: {l}", n + 1);
            }
        }
        for t in [install::consent::OLD_COPY_TITLE, install::consent::OLD_COPY_YES, install::consent::DB2_SETUP_TITLE, install::consent::DB2_SETUP_BODY] {
            assert!(!t.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "PRO"), "{t}");
        }
    }

    #[test]
    fn decks_env_is_primary_with_harvesta_fallback() {
        assert_eq!(pick_env_with_legacy(Some("0:new.png".into()), Some("1:old.png".into())).as_deref(), Some("0:new.png"));
        assert_eq!(pick_env_with_legacy(None, Some("1:old.png".into())).as_deref(), Some("1:old.png"));
        assert_eq!(pick_env_with_legacy(Some(String::new()), Some("1:old.png".into())).as_deref(), Some("1:old.png"));
        assert_eq!(pick_env_with_legacy(None, None), None);
    }
}
