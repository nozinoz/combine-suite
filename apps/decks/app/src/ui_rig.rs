//! HV-085 "Any rig" and HV-149: the guided first-run setup (it opens by itself for a new user and from Help > Set Up Harvesta...)
//! and the rig profiles. Twelve steps in the user's order (firstrun.rs: Welcome, music folders, file locations, other DJ software,
//! your gear, sound card, mixer, settings, connect, controllers, library jobs, summary), every one skippable and re-runnable, each
//! with a state on the step strip. The pages of the old seven-step guide (devices, sound card, buffer, mixer, controllers, check,
//! rig profile) are steps here; the new pages are in ui_firstrun.rs. Logic is in rig.rs.

use eframe::egui::{self, Color32, RichText};

use crate::app::App;
use crate::engine::Engine;
use crate::midi::MidiSrc;
use crate::outputs::MixingMode;
use crate::rig::{self, Ask, BufferTest, Card, Driver, Found, Profile};
use crate::ui_guide::Icon;
use crate::ui_prefs2::{self as prefs2, Cat};

pub const STEPS: [&str; 12] = ["Welcome", "Music", "Files", "Other DJ software", "Your gear", "Sound card", "Mixer", "Settings", "Connect", "Controllers", "Library jobs", "Summary"];

const WARN: Color32 = Color32::from_rgb(0xf0, 0xa0, 0x30);
const GOOD: Color32 = Color32::from_rgb(0x8c, 0xd0, 0x6c);
const DIM: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);

/// The guide's state.
#[derive(Default)]
pub struct RigUi {
    pub open: bool,
    pub step: usize,
    /// HV-149: where each step stands, the marker and the answers (kept in first-run.txt).
    pub progress: crate::firstrun::Progress,
    progress_loaded: bool,
    pub(crate) found: Vec<Found>,
    pub(crate) unknown: Vec<String>,
    scanned: bool,
    pub(crate) card: Option<usize>,
    buffer: Option<BufferTest>,
    buffer_note: Option<String>,
    profiles: Vec<Profile>,
    listed: bool,
    pub new_name: String,
    /// A rig profile that fits what is plugged in (offered, never switched to by itself).
    offer: Option<String>,
    declined: Vec<String>,
    next_match: f64,
    /// Work that needs a file dialog or the engine unlocked: done after the frame.
    pub(crate) pending: Vec<Pending>,
    /// HV-149: the controls that moved while the test-your-controls page was open: (mapping, row).
    pub(crate) moved: std::collections::BTreeSet<(usize, usize)>,
    /// HV-149: the other DJ programs found, and the ones the user ticked.
    pub(crate) prev_found: Option<Vec<crate::ui_firstrun::Previous>>,
    pub(crate) prev_used: std::collections::BTreeSet<String>,
    /// HV-149: the controller light test goes off again at this time.
    pub(crate) led_off_at: Option<f64>,
    /// The buffer before the test (put back when the test stops or nothing runs clean).
    buffer_before: u32,
    /// The profile match running off this thread (it reads the rig files and asks Windows for
    /// the USB devices: about 20 ms, too long for a frame).
    matching: Option<std::sync::mpsc::Receiver<Option<String>>>,
    /// HV-085: a search for moved music running (entries by their old key, files found).
    relink: Option<std::sync::mpsc::Receiver<(Vec<(String, std::path::PathBuf)>, usize, usize, usize)>>,
}

impl RigUi {
    /// For the screenshots: what the scan "found".
    #[cfg(test)]
    pub fn set_found(&mut self, found: Vec<Found>, unknown: Vec<String>) {
        self.found = found;
        self.unknown = unknown;
        self.scanned = true;
    }
}

/// What the guide does after the frame (file dialogs; switching rigs, which reloads the settings
/// and so must not run while the frame holds the engine).
#[derive(Clone, Debug)]
pub enum Pending {
    /// HV-149: pick a music folder (a file dialog, after the frame).
    AddMusicFolder,
    Installer,
    FindMoved,
    /// HV-149 (1a): choose another folder for Harvesta's own files (a dialog after the frame; it moves at the next start).
    ChangeDataFolder,
    ExportProfile(Profile),
    ImportProfile,
    ApplyProfile(Profile),
}

/// The guided set-up of an unknown MIDI controller (GUIDE's steps, one MIDI message each).
#[derive(Clone, Debug)]
pub struct Guided {
    pub port: String,
    pub step: usize,
    pub learned: Vec<Option<MidiSrc>>,
    pub warn: Option<String>,
}

impl Guided {
    pub fn new(port: &str) -> Guided {
        Guided { port: port.to_string(), step: 0, learned: vec![None; rig::GUIDE.len()], warn: None }
    }
    pub fn done(&self) -> bool {
        self.step >= rig::GUIDE.len()
    }
    /// A MIDI message during the set-up: true when it was this device's (it is not played then).
    /// A note's release, and a knob still turning (the message just learned), are not new steps;
    /// a control already learned for another step is refused with a warning.
    pub fn feed(&mut self, port: &str, src: MidiSrc, value: u8) -> bool {
        if port != self.port {
            return false;
        }
        if self.done() || (src.kind == crate::midi::SrcKind::Note && value == 0) {
            return true;
        }
        if self.step > 0 && self.learned[..self.step].iter().rev().flatten().next() == Some(&src) {
            return true;
        }
        // the shifted steps: SHIFT itself (held down) is not a step, and a control learned before
        // SHIFT may come again (a controller that leaves SHIFT to the software)
        let shift = rig::shift_at();
        if self.step > shift {
            if self.learned[shift] == Some(src) {
                return true;
            }
            if let Some(k) = rig::clash(&self.learned[shift + 1..], &src) {
                self.warn = Some(format!("That control is already \"{}\". Use another one, or Skip.", rig::GUIDE[shift + 1 + k].0));
                return true;
            }
            self.learned[self.step] = Some(src);
            self.warn = None;
            self.step += 1;
            return true;
        }
        if let Some(k) = rig::clash(&self.learned, &src) {
            self.warn = Some(format!("That control is already \"{}\". Use another one, or Skip.", rig::GUIDE[k].0.trim_start_matches("Press ").trim_start_matches("Move ").trim_start_matches("Turn ")));
            return true;
        }
        self.learned[self.step] = Some(src);
        self.warn = None;
        self.step += 1;
        true
    }
    pub fn skip(&mut self) {
        if !self.done() {
            // no SHIFT on the controller: the shifted steps go too
            self.step = if self.step == rig::shift_at() { rig::GUIDE.len() } else { self.step + 1 };
            self.warn = None;
        }
    }
    pub fn back(&mut self) {
        if self.step > 0 {
            let shift = rig::shift_at();
            // SHIFT was skipped: the shifted steps were never asked, back to SHIFT itself
            self.step = if self.step > shift && self.learned[shift].is_none() { shift } else { self.step - 1 };
            for l in &mut self.learned[self.step..] {
                *l = None;
            }
            self.warn = None;
        }
    }
}

/// The settings a rig profile holds: the sound card, routing and mixing, and every mapping.
pub fn profile_cats() -> prefs2::CatSet {
    let mut c = [false; 10];
    for k in [Cat::Audio, Cat::Controller, Cat::Keyboard] {
        c[k.idx()] = true;
    }
    c
}

/// The current rig's name (in the data folder).
const CURRENT_FILE: &str = "rig-current.txt";

fn current_rig() -> Option<String> {
    std::fs::read_to_string(crate::library::data_file(CURRENT_FILE)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

impl App {
    /// `--script` "guide ...": what the guide's buttons do (open at a step, Next, Skip, Finish), logged, with a
    /// screenshot of the window a frame later in `<log folder>\guide-shots`.
    pub fn guide_script(&mut self, op: &crate::testrun::GuideOp, ctx: &egui::Context) {
        use crate::firstrun::{Marker, State, Step};
        use crate::testrun::GuideOp;
        if !self.rig.open {
            self.open_rig_guide(match op {
                GuideOp::Step(i) => *i,
                _ => self.rig.step,
            });
        }
        let step = Step::from_index(self.rig.step);
        let last = self.rig.step + 1 >= STEPS.len();
        let said = match op {
            GuideOp::Step(i) => {
                self.rig.step = (*i).min(STEPS.len() - 1);
                crate::firstrun::save(&self.rig.progress);
                format!("step {} ({})", self.rig.step + 1, STEPS[self.rig.step])
            }
            GuideOp::Next => {
                if !last {
                    if !matches!(self.rig.progress.state(step), State::Skipped | State::Attention) && !matches!(step, Step::Welcome) {
                        self.rig.progress.set(step, State::Done);
                    }
                    self.rig.step += 1;
                    crate::firstrun::save(&self.rig.progress);
                }
                format!("next: now step {} ({}){}", self.rig.step + 1, STEPS[self.rig.step], if last { " (already the last)" } else { "" })
            }
            GuideOp::Skip => {
                if !last && !matches!(step, Step::Welcome) {
                    self.rig.progress.set(step, State::Skipped);
                    self.rig.step += 1;
                    crate::firstrun::save(&self.rig.progress);
                }
                format!("skip: now step {} ({})", self.rig.step + 1, STEPS[self.rig.step])
            }
            GuideOp::Finish => {
                self.rig.progress.marker = Some(Marker::Completed);
                self.rig.progress.set(Step::Summary, State::Done);
                self.rig.progress.version = crate::version().to_string();
                crate::firstrun::save(&self.rig.progress);
                self.rig.open = false;
                self.message = "Setup finished. Help > Set Up Harvesta opens it again.".into();
                "finish: setup finished, the guide closed".to_string()
            }
        };
        let file = crate::health::log_dir().join("guide-shots").join(format!("guide-{:02}-{}.png", self.rig.step + 1, STEPS[self.rig.step].to_ascii_lowercase().replace(' ', "-")));
        crate::health::event("test_run", &format!("guide {said}; screenshot {}", file.display()));
        // a frame later the window shows the step: ask for it then
        ctx.request_repaint();
        self.guide_shot = Some((file, 2));
    }

    /// Every frame: a screenshot asked for by `guide_script` is taken after two frames and saved as a PNG.
    pub fn guide_shot_tick(&mut self, ctx: &egui::Context) {
        let Some((file, wait)) = self.guide_shot.take() else { return };
        if wait > 0 {
            self.guide_shot = Some((file, wait - 1));
            ctx.request_repaint();
            return;
        }
        crate::health::event("test_run", &format!("guide: screenshot requested ({})", file.display()));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            let [w, h] = img.size;
            let mut raw = Vec::with_capacity(w * h * 4);
            for p in &img.pixels {
                raw.extend_from_slice(&p.to_array());
            }
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let r = image::save_buffer(&file, &raw, w as u32, h as u32, image::ColorType::Rgba8);
            crate::health::event("test_run", &format!("guide: screenshot {} {}", file.display(), if r.is_ok() { "saved" } else { "NOT saved" }));
        })));
    }

    /// Opens the guide (Help > Set Up This Rig..., and the first start).
    pub fn open_rig_guide(&mut self, step: usize) {
        crate::health::event("rig", &format!("the setup guide opens at step {} ({})", step + 1, STEPS[step.min(STEPS.len() - 1)]));
        if !self.rig.progress_loaded {
            self.rig.progress = crate::firstrun::load().unwrap_or_else(|| crate::firstrun::Progress { decks: 2, cue: true, ..Default::default() });
            self.rig.progress_loaded = true;
        }
        if self.rig.progress.marker.is_none() {
            self.rig.progress.marker = Some(crate::firstrun::Marker::Started);
            self.rig.progress.version = crate::version().to_string();
            crate::firstrun::save(&self.rig.progress);
        }
        self.rig.open = true;
        self.rig.step = step.min(STEPS.len() - 1);
        self.rig.scanned = false;
        self.rig.listed = false;
    }

    fn rig_cards(&self) -> Vec<(Card, Option<(u32, u32)>)> {
        self.cards_known().iter().map(|d| (Card { host: d.host.clone(), name: d.name.clone(), outputs: d.outputs }, d.buffer)).collect()
    }

    /// What is plugged in, for the guide and the profile match.
    fn rig_scan(&mut self) {
        self.rig.found = rig::scan();
        let mut ports = self.kb.midi_ins.clone();
        if ports.is_empty() {
            ports = crate::sys::midi_in_names();
        }
        self.rig.unknown = rig::unknown_midi(&ports);
        self.rig.scanned = true;
    }

    /// The guide's file dialogs and rig switches, after the frame (the engine unlocked; the music
    /// plays on while a dialog is open).
    pub fn rig_after_frame(&mut self) {
        for p in std::mem::take(&mut self.rig.pending) {
            match p {
                Pending::AddMusicFolder => {
                    if let Some(d) = rfd::FileDialog::new().set_title("A folder that holds your music").pick_folder() {
                        if !self.lib.prefs.music_folders.contains(&d) {
                            self.lib.prefs.music_folders.push(d);
                        }
                    }
                }
                Pending::Installer => {
                    if let Some(p) = rfd::FileDialog::new().set_title("The maker's driver installer").add_filter("Installer", &["exe", "msi"]).pick_file() {
                        self.message = match rig::run_installer(&p) {
                            Ok(()) => "The installer started. When it has finished, unplug the device, plug it in again and press Scan again.".into(),
                            Err(e) => format!("Could not start the installer: {e}"),
                        };
                    }
                }
                Pending::FindMoved => self.find_moved_music_in(),
                Pending::ChangeDataFolder => {
                    if let Some(d) = rfd::FileDialog::new().set_title("A folder for Harvesta's own files").pick_folder() {
                        self.set_data_root(d);
                    }
                }
                Pending::ExportProfile(p) => {
                    if let Some(dest) = rfd::FileDialog::new().set_title("Export the rig profile").set_file_name(rig::file_name(&p.name)).save_file() {
                        self.message = match crate::safe_write::write_atomic(&dest, p.to_text().as_bytes(), false) {
                            Ok(()) => format!("Rig \"{}\" exported to {}", p.name, dest.display()),
                            Err(e) => format!("Could not export: {e}"),
                        };
                    }
                }
                Pending::ImportProfile => {
                    if let Some(f) = rfd::FileDialog::new().set_title("Import a rig profile").add_filter("Rig profile", &["rig"]).pick_file() {
                        self.message = match rig::import(&rig::dir(), &f) {
                            Ok(p) => format!("Rig \"{}\" imported. Press Use to switch to it.", p.name),
                            Err(e) => format!("Could not import: {e}"),
                        };
                        self.rig.listed = false;
                    }
                }
                Pending::ApplyProfile(p) => self.rig_apply_profile(&p),
            }
        }
    }

    /// HV-085: what the pre-gig check expects of the rig in use (None: no rig profile chosen,
    /// the gig rig's checks).
    pub fn rig_expect(&self) -> Option<crate::pregig::RigExpect> {
        let name = current_rig()?;
        let p = rig::list(&rig::dir()).into_iter().find(|p| p.name == name)?;
        // the rig file says one card, but another plays now (the DB2 auto set-up, a change in
        // Audio Setup): the rig is not in use; on the DB2 the gig checks apply anyway
        if self.main_device.as_deref() != Some(p.card.as_str()) || self.main_device.as_deref().is_some_and(crate::db2::is_db2) {
            return None;
        }
        let midi = self
            .kb
            .maps
            .iter()
            .filter_map(|m| match &m.device {
                crate::keyboard::Device::Midi { input: crate::midi::Port::Name(n), .. } => Some(n.clone()),
                _ => None,
            })
            .collect();
        Some(crate::pregig::RigExpect { name: p.name, card: p.card, buffer: crate::audio::preferred_buffer(), devices: p.devices, midi })
    }

    /// Tracks the collection cannot find where they were.
    pub fn missing_tracks(&self) -> Vec<usize> {
        (0..self.entries.len()).filter(|&i| self.entries[i].missing && self.entries[i].path.is_some()).collect()
    }

    /// HV-085, music on a new drive or path: search a folder or drive the user picks for the
    /// missing tracks (by name, checked by length), off this thread. Only reads the music.
    pub fn find_moved_music(&mut self) {
        let idxs = self.missing_tracks();
        if idxs.is_empty() {
            self.message = "Every track is where the collection has it.".into();
            return;
        }
        if self.rig.relink.is_some() {
            self.message = "A search for moved music is running already.".into();
            return;
        }
        self.rig.pending.push(Pending::FindMoved);
    }

    fn find_moved_music_in(&mut self) {
        let idxs = self.missing_tracks();
        let Some(dir) = rfd::FileDialog::new().set_title(format!("Find {} moved tracks: pick the folder or drive they are on now", idxs.len())).pick_folder() else { return };
        let entries: Vec<crate::library::Entry> = idxs.iter().map(|&i| self.entries[i].clone()).collect();
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("find moved music".into()).spawn(move || {
            let all: Vec<usize> = (0..entries.len()).collect();
            let r = crate::collection::relink(&entries, &all, &dir, &crate::track::probe_seconds);
            let found = r.found.into_iter().map(|(i, p)| (crate::library::entry_ref(&entries[i]), p)).collect::<Vec<_>>();
            let _ = tx.send((found, r.differs.len(), r.ambiguous.len(), entries.len()));
        });
        if spawned.is_ok() {
            self.rig.relink = Some(rx);
            self.message = format!("Looking for {} moved tracks…", idxs.len());
        }
    }

    fn relink_poll(&mut self) {
        let Some(r) = self.rig.relink.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.rig.relink = None;
        let (found, differs, ambiguous, total) = r;
        // by the entry's old key: the collection may have changed meanwhile
        let found: Vec<(usize, std::path::PathBuf)> = found.into_iter().filter_map(|(k, p)| self.lib.index.get(&k).map(|&i| (i, p))).collect();
        let n = self.apply_relocations(found);
        let mut msg = format!("Found {n} of {total} moved tracks.");
        if differs > 0 {
            msg += &format!(" {differs} have a file of the same name but another length (another version?): left as they are.");
        }
        if ambiguous > 0 {
            msg += &format!(" {ambiguous} have several files that fit: use Relocate on them.");
        }
        crate::health::event("rig", &msg);
        self.message = msg;
    }

    /// The guide window, and the rig-profile offer (once a frame).
    pub fn rig_frame(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        self.relink_poll();
        self.fr_led_tick(ctx.input(|i| i.time));
        self.rig_buffer_step(ctx, eng);
        self.rig_offer(ctx, eng);
        if !self.rig.open {
            return;
        }
        if !self.rig.scanned {
            self.rig_scan();
        }
        if !self.rig.listed {
            self.rig.profiles = rig::list(&rig::dir());
            self.rig.listed = true;
        }
        crate::ui_guide::dim_behind(ctx);
        let size = crate::ui_guide::window_size(ctx.content_rect().size());
        let frame = egui::Frame::new().fill(crate::ui_guide::PANEL).stroke(egui::Stroke::new(1.0, crate::ui_guide::EDGE)).corner_radius(egui::CornerRadius::same(10));
        egui::Window::new("Set Up Harvesta").title_bar(false).collapsible(false).resizable(false).fixed_size(size).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).frame(frame).show(ctx, |ui| {
            use crate::firstrun::{Marker, State, Step};
            use crate::ui_guide as g;
            ui.set_width(size.x);
            ui.set_height(size.y);
            let left_w = 214.0;
            let step = Step::from_index(self.rig.step);
            let mut go: Option<usize> = None;
            let mut finish = false;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                // the step list: the logo, then an icon, a name and a status dot per step
                ui.allocate_ui_with_layout(egui::vec2(left_w, size.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.painter().rect_filled(ui.max_rect(), egui::CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, crate::widgets::grey(20));
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.add(egui::Image::new(&crate::ui_master::logo_texture(ui.ctx())).fit_to_exact_size(egui::vec2(26.0, 26.0)));
                        ui.add_space(8.0);
                        ui.label(RichText::new("Harvesta").size(16.0).strong().color(Color32::WHITE));
                    });
                    ui.add_space(10.0);
                    let progress = &self.rig.progress;
                    if let Some(i) = g::step_list(ui, left_w - 12.0, self.rig.step, &|s| progress.state(s)) {
                        go = Some(i);
                    }
                });
                let rw = size.x - left_w;
                ui.allocate_ui_with_layout(egui::vec2(rw, size.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::Frame::new().inner_margin(egui::Margin { left: 28, right: 28, top: 22, bottom: 14 }).show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                        ui.set_width(rw - 56.0);
                        ui.set_height(size.y - 36.0);
                        if matches!(step, Step::Welcome) {
                            self.fr_welcome(ui);
                            return;
                        }
                        g::title(ui, g::page_title(step), g::page_line(step));
                        let body_h = (ui.available_height() - 50.0).max(80.0);
                        egui::ScrollArea::vertical().id_salt(("guide-page", self.rig.step)).max_height(body_h).min_scrolled_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            match step {
                                Step::Welcome => {}
                                Step::Music => self.fr_music(ui),
                                Step::Locations => self.fr_locations(ui),
                                Step::Previous => self.fr_previous(ui),
                                Step::Hardware => self.fr_hardware(ui),
                                Step::Sound => {
                                    self.rig_sound(ui, eng);
                                    self.fr_card_tones(ui, eng);
                                }
                                Step::Mixer => {
                                    self.rig_mixer(ui, eng);
                                    self.fr_role_tones(ui, eng);
                                }
                                Step::Fundamentals => self.fr_fundamentals(ui, eng),
                                Step::Connect => {
                                    self.rig_devices(ui);
                                    self.rig_check(ui);
                                    self.fr_connect_extras(ui);
                                }
                                Step::Controllers => self.rig_controllers(ui),
                                Step::HeavyJobs => self.fr_heavy(ui),
                                Step::Summary => self.fr_summary(ui, eng),
                            }
                        });
                        ui.add_space(4.0);
                        let a = g::bar(ui, self.rig.step == 0, self.rig.step + 1 >= STEPS.len());
                        if a.back {
                            go = Some(self.rig.step - 1);
                        }
                        if a.skip {
                            self.rig.progress.set(step, State::Skipped);
                            go = Some(self.rig.step + 1);
                        }
                        if a.next {
                            if !matches!(self.rig.progress.state(step), State::Skipped | State::Attention) {
                                self.rig.progress.set(step, State::Done);
                            }
                            go = Some(self.rig.step + 1);
                        }
                        finish = a.finish;
                        if a.close {
                            self.rig.open = false;
                        }
                    });
                });
            });
            if let Some(i) = go {
                self.rig.step = i;
                crate::firstrun::save(&self.rig.progress);
            }
            if finish {
                self.rig.progress.marker = Some(Marker::Completed);
                self.rig.progress.set(Step::Summary, State::Done);
                self.rig.progress.version = crate::version().to_string();
                crate::firstrun::save(&self.rig.progress);
                self.rig.open = false;
                self.message = "Setup finished. Help > Set Up Harvesta opens it again.".into();
            }
        });
        if !self.rig.open && self.rig.progress_loaded {
            crate::firstrun::save(&self.rig.progress);
        }
        if !self.rig.open && self.kb.guided.is_some() {
            // a guided set-up left unfinished would keep taking the device's messages
            self.kb.guided = None;
            self.message = "The guided set-up was cancelled (the guide closed).".into();
        }
    }

    fn rig_devices(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        if self.rig.found.is_empty() && self.rig.unknown.is_empty() {
            g::dim(ui, "No DJ mixer or controller Harvesta knows is plugged in. That is fine: pick your sound card next, and set up a MIDI controller in Controllers.");
        }
        let w = g::tile_width(ui, 250.0);
        ui.horizontal_wrapped(|ui| {
            for f in self.rig.found.clone() {
                let (word, col) = match &f.driver {
                    Driver::Ok(_) => ("Connected, driver installed", GOOD),
                    Driver::NotNeeded => ("Connected, no driver needed", GOOD),
                    Driver::Missing => ("Connected, driver missing", WARN),
                    Driver::Unknown => ("Connected, driver not checked", DIM),
                };
                let n = if f.count > 1 { format!(" \u{d7}{}", f.count) } else { String::new() };
                let title = format!("{} {}{n}", f.known.maker, f.known.name);
                g::tile(ui, egui::vec2(w, 132.0), false, &g::TileInfo { icon: Icon::Pad, title: &title, sub: f.known.setup, badge: None, status: Some((col, word)), tick: false });
            }
            for port in self.rig.unknown.clone() {
                g::tile(ui, egui::vec2(w, 132.0), false, &g::TileInfo { icon: Icon::Pad, title: &port, sub: "A MIDI controller. The Controllers step sets it up by asking you to press each control.", badge: None, status: Some((GOOD, "Connected")), tick: false });
            }
        });
        // a missing driver is said in one line, with the way to fix it, never hidden
        for f in self.rig.found.clone() {
            if let Some(notice) = rig::driver_notice(&f) {
                g::warn(ui, &format!("{} {}: the driver is missing.", f.known.maker, f.known.name));
                g::more(ui, &notice);
                if g::small(ui, "Run an installer\u{2026}").on_hover_text("Pick the maker's installer you downloaded; Windows then asks for permission and runs it").clicked() {
                    self.rig.pending.push(Pending::Installer);
                }
            }
        }
        if g::small(ui, "Scan again").clicked() {
            self.rig_scan();
            self.refresh_devices();
        }
        // HV-085: the music on a new drive or path
        let missing = self.missing_tracks().len();
        if missing > 0 {
            g::warn(ui, &format!("{missing} tracks of the collection are not where they were (another drive or folder?)."));
            if ui.add_enabled(self.rig.relink.is_none(), egui::Button::new("Find moved music\u{2026}").min_size(egui::vec2(64.0, 30.0))).on_hover_text("Pick the folder or drive they are on now; Harvesta finds them by name and length. Your music files are only read.").clicked() {
                self.find_moved_music();
            }
        }
    }

    fn rig_sound(&mut self, ui: &mut egui::Ui, eng: &mut Engine) {
        use crate::ui_guide as g;
        let cards = self.rig_cards();
        let list: Vec<Card> = cards.iter().map(|(c, _)| c.clone()).collect();
        if list.is_empty() {
            g::warn(ui, "No sound card found yet. Plug it straight into the laptop (a hub or dock may not pass it through), then press Scan again in Connect.");
            return;
        }
        let best = rig::best_card(&list);
        let current = list.iter().position(|c| Some(&c.name) == self.main_device.as_ref() && c.host == crate::audio::driver());
        let sel = self.rig.card.or(current).or(best).unwrap_or(0).min(list.len() - 1);
        let w = g::tile_width(ui, 250.0);
        ui.horizontal_wrapped(|ui| {
            for (i, c) in list.iter().enumerate() {
                let sub = format!("{}  \u{b7}  {} outputs", c.host, c.outputs);
                let status = if Some(i) == current { Some((GOOD, "In use")) } else { None };
                let badge = if Some(i) == best { Some("Recommended") } else { None };
                if g::tile(ui, egui::vec2(w, 112.0), sel == i, &g::TileInfo { icon: Icon::Card, title: &c.name, sub: &sub, badge, status, tick: false }).clicked() {
                    self.rig.card = Some(i);
                }
            }
        });
        let plan = rig::plan_for(&list[sel]);
        g::dim(ui, &plan.note);
        let routing = if plan.mixing == MixingMode::External { format!("Mixing: External (the mixer). Decks: {}", plan.outputs.deck_summary()) } else { format!("Mixing: Internal (Harvesta's mixer). Master {}, cue {}", pair_text(plan.outputs.master), pair_text(plan.outputs.monitor)) };
        g::dim(ui, &routing);
        if g::primary(ui, "Use this sound card", true).clicked() {
            let c = list[sel].clone();
            self.rig_use_card(eng, &c, &plan);
            self.rig.card = None;
            self.rig.progress.set(crate::firstrun::Step::Sound, crate::firstrun::State::Done);
            self.rig.step = crate::firstrun::Step::Mixer.index();
        }
    }

    /// The card on its driver with the planned routing and mixing (the user's own choice: the
    /// DB2 auto set-up leaves it alone from now on).
    fn rig_use_card(&mut self, eng: &mut Engine, c: &Card, plan: &rig::Plan) {
        let driver_changed = crate::audio::driver() != c.host;
        crate::audio::set_driver(&c.host);
        self.main_device = Some(c.name.clone());
        eng.mixing = plan.mixing;
        eng.outputs = plan.outputs;
        self.dev_mem.remember_map(&c.name, plan.outputs);
        self.dev_mem.remember_answer(&c.name, plan.mixing == MixingMode::External);
        self.routed_for = Some(c.name.clone());
        self.audio_by_user = true;
        if crate::outputs::is_xone_db2(&c.name) {
            crate::audio::set_preferred_rate(crate::outputs::DB2_RATE);
            crate::audio::set_preferred_buffer(crate::outputs::DB2_BUFFER);
        }
        if driver_changed {
            self.default_device = crate::audio::default_output_label();
            self.refresh_devices();
        }
        self.restart_audio = true;
        crate::health::event("rig", &format!("sound card chosen in the guide: {} on {}, {} outputs, {}", c.name, c.host, c.outputs, plan.outputs.deck_summary()));
        self.message = format!("Sound card: {}.", c.name);
        self.save_settings(eng);
    }

    pub(crate) fn rig_buffer(&mut self, ui: &mut egui::Ui, eng: &mut Engine) {
        use crate::ui_guide as g;
        let now = ui.input(|i| i.time);
        let playing = eng.decks.iter().any(|d| d.playing);
        let b = crate::audio::preferred_buffer();
        let sub = format!("The smallest that plays without gaps. Now: {}.", if b == 0 { "the driver's default".to_string() } else { format!("{b} frames") });
        let range = {
            let drv = crate::audio::driver();
            self.dev_infos.iter().find(|d| d.host == drv && Some(&d.name) == self.main_device.as_ref()).and_then(|d| d.buffer)
        };
        let running = self.rig.buffer.is_some();
        let mut start = false;
        g::card(ui, Icon::Clock, "Sound buffer", &sub, 170.0, |ui| {
            if !running && range.is_some() && ui.add_enabled(!playing, egui::Button::new("Run the buffer test").min_size(egui::vec2(150.0, 30.0))).clicked() {
                start = true;
            }
        });
        if let Some(t) = &self.rig.buffer {
            if let Some((b, p)) = t.progress(now) {
                ui.add(egui::ProgressBar::new(p).fill(g::ACCENT).text(format!("Trying {b} frames\u{2026}")));
            }
            for (b, ok) in &t.results {
                ui.label(RichText::new(format!("{b} frames: {}", if *ok { "clean" } else { "gaps" })).color(if *ok { GOOD } else { WARN }));
            }
        } else if playing {
            g::warn(ui, "Stop the decks first: the test reopens the sound card.");
        } else if range.is_none() {
            g::dim(ui, "This driver does not say which buffer sizes it takes. Set the buffer in the driver's own control panel (Preferences > Audio Setup).");
        }
        if start {
            if let Some(r) = range {
                self.rig.buffer_before = crate::audio::preferred_buffer();
                self.rig.buffer = Some(BufferTest::new(Some(r)));
                self.rig.buffer_note = None;
            }
        }
        if let Some(n) = &self.rig.buffer_note {
            g::dim(ui, n);
        }
        g::more(ui, "A smaller buffer reacts faster; too small and the sound breaks up. The test tries each size the driver allows for 8 seconds, smallest first, and keeps the first one with no gap. It only runs when you press the button, never while a deck plays, and nothing plays during the test.");
    }

    /// The buffer test, once a frame while it runs.
    fn rig_buffer_step(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(t) = self.rig.buffer.as_mut() else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        if buffer_test_must_stop(eng.decks.iter().any(|d| d.playing)) {
            self.rig.buffer = None;
            // the size under test may be the one that drops out: the buffer from before is back
            crate::audio::set_preferred_buffer(self.rig.buffer_before);
            self.restart_audio = true;
            self.rig.buffer_note = Some("The test stopped: a deck started playing. The buffer from before is back.".into());
            return;
        }
        let now = ctx.input(|i| i.time);
        match t.step(now, rig::Counters::read(&self.audio_sys.stats)) {
            Ask::Open(b) => {
                crate::audio::set_preferred_buffer(b);
                self.restart_audio = true;
            }
            Ask::Wait => {}
            Ask::Done(best) => {
                let results = t.results.clone();
                let tried: Vec<String> = results.iter().map(|(b, ok)| format!("{b} {}", if *ok { "clean" } else { "gaps" })).collect();
                self.rig.buffer_note = Some(match best {
                    Some(b) => format!("{b} frames runs clean: it is kept."),
                    None => {
                        crate::audio::set_preferred_buffer(self.rig.buffer_before);
                        self.restart_audio = true;
                        "No size ran clean: the buffer from before is kept. Close other programs, check the USB cable and the power plan, then test again.".into()
                    }
                });
                crate::health::event("rig", &format!("buffer test: {} -> {}", tried.join(", "), best.map_or("none".into(), |b| format!("{b} frames"))));
                self.rig.buffer = None;
                self.save_settings(eng);
            }
        }
    }

    /// A small picture of where the sound goes, drawn in the lower part of a mixer tile.
    fn mixer_diagram(ui: &egui::Ui, area: egui::Rect, internal: bool) {
        let p = ui.painter();
        let labels: [&str; 3] = if internal { ["Decks", "Harvesta mixer", "Speakers"] } else { ["Decks", "Outputs", "DJ mixer"] };
        let gap = 18.0;
        let w = (area.width() - 2.0 * gap) / 3.0;
        for (k, l) in labels.iter().enumerate() {
            let r = egui::Rect::from_min_size(area.left_top() + egui::vec2(k as f32 * (w + gap), 0.0), egui::vec2(w, area.height()));
            let hot = (internal && k == 1) || (!internal && k == 2);
            p.rect_filled(r, egui::CornerRadius::same(5), if hot { crate::ui_guide::ACCENT.gamma_multiply(0.45) } else { crate::widgets::grey(44) });
            p.rect_stroke(r, egui::CornerRadius::same(5), egui::Stroke::new(1.0, if hot { crate::ui_guide::ACCENT } else { crate::widgets::grey(80) }), egui::StrokeKind::Inside);
            p.text(r.center(), egui::Align2::CENTER_CENTER, l, egui::FontId::proportional(11.0), Color32::WHITE);
            if k < 2 {
                let y = r.center().y;
                let (x0, x1) = (r.right() + 3.0, r.right() + gap - 3.0);
                p.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], egui::Stroke::new(1.5, crate::widgets::grey(150)));
                p.line(vec![egui::pos2(x1 - 4.0, y - 3.5), egui::pos2(x1, y), egui::pos2(x1 - 4.0, y + 3.5)], egui::Stroke::new(1.5, crate::widgets::grey(150)));
            }
        }
    }

    fn rig_mixer(&mut self, ui: &mut egui::Ui, eng: &mut Engine) {
        use crate::ui_guide as g;
        let card = self.rig_cards().into_iter().map(|(c, _)| c).find(|c| Some(&c.name) == self.main_device.as_ref());
        let suggested = card.as_ref().map(|c| rig::plan_for(c).mixing);
        let mut m = eng.mixing;
        let w = g::tile_width(ui, 300.0);
        ui.horizontal_wrapped(|ui| {
            for (mode, title, sub) in [
                (MixingMode::Internal, "Harvesta's mixer", "EQ, faders, crossfader and cue in Harvesta. For a controller or a laptop alone."),
                (MixingMode::External, "An outside DJ mixer", "Each deck goes to its own output pair, and the mixer does the mixing."),
            ] {
                let badge = if suggested == Some(mode) { Some("Suggested") } else { None };
                let r = g::tile(ui, egui::vec2(w, 196.0), eng.mixing == mode, &g::TileInfo { icon: if mode == MixingMode::Internal { Icon::Mixer } else { Icon::Card }, title, sub, badge, status: None, tick: false });
                let area = egui::Rect::from_min_max(egui::pos2(r.rect.left() + 12.0, r.rect.bottom() - 58.0), egui::pos2(r.rect.right() - 12.0, r.rect.bottom() - 14.0));
                Self::mixer_diagram(ui, area, mode == MixingMode::Internal);
                if r.clicked() {
                    m = mode;
                }
            }
        });
        if m != eng.mixing {
            eng.mixing = m;
            if let Some(c) = card {
                let map = crate::outputs::OutputMap::for_device(&c.name, c.outputs);
                eng.outputs = map;
                self.dev_mem.remember_map(&c.name, map);
                self.dev_mem.remember_answer(&c.name, m == MixingMode::External);
            }
            self.audio_by_user = true;
            self.restart_audio = true;
            self.save_settings(eng);
        }
        // HV-149 (gap 18): a laptop card with two outputs has no pair for the cue: a split cable is offered
        if self.guide_card_outputs().is_none() || self.main_device.is_none() {
            if self.main_device.is_none() && self.guide_card_outputs().is_some() {
                g::warn(ui, "Pick a sound card first: the cue options and the test tones depend on it.");
                if g::small(ui, "Go to Sound card").clicked() {
                    self.rig.step = crate::firstrun::Step::Sound.index();
                }
            } else {
                self.fr_pick_card_first(ui);
            }
        } else if eng.mixing == MixingMode::Internal {
            let outs = self.guide_card_outputs().unwrap_or(2);
            if outs < 4 {
                g::section(ui, "Headphones (cue)");
                let card_name = self.main_device.clone().unwrap_or_default();
                g::dim(ui, &format!("{card_name} has one stereo output, so there is no separate pair for headphones. Pick what you will use:"));
                let before = eng.routing;
                for (r, text) in crate::ui_firstrun::cue_choices(outs) {
                    if g::choice(ui, eng.routing == r, text, "").clicked() {
                        eng.routing = r;
                    }
                }
                if eng.routing != before {
                    self.restart_audio = true;
                    self.audio_by_user = true;
                    self.save_settings(eng);
                }
            } else {
                g::section(ui, "Headphones (cue)");
                g::dim(ui, "This sound card has a second pair of outputs: the cue is on outputs 3/4. Check it with the tone buttons below.");
            }
        } else {
            // HV-155: External mixing: where the Loop Recorder plays, when the card has a pair no deck uses
            use crate::outputs::LoopOutput;
            let outs = self.guide_card_outputs().unwrap_or(2);
            g::section(ui, "Loop Recorder");
            let free = crate::outputs::free_pair(&eng.outputs, outs);
            let before = eng.ext.loop_output;
            let mut sel = before;
            if g::choice(ui, matches!(sel, LoopOutput::AsNow), "On the main output (as now)", "It shares deck A's mixer channel, so deck A's fader also acts on the loop.").clicked() {
                sel = LoopOutput::AsNow;
            }
            match free {
                Some(p) => {
                    let own = if matches!(before, LoopOutput::Own(_)) { before } else { LoopOutput::Own(p) };
                    if g::choice(ui, matches!(sel, LoopOutput::Own(_)), "On its own mixer channel", "A free output pair of this card, so no deck's fader acts on the loop.").clicked() {
                        sel = own;
                    }
                }
                None => g::dim(ui, "This card has no free output pair for a channel of its own. Preferences > Output Routing > Loop Recorder output has the other choices."),
            }
            if sel != before {
                eng.ext.loop_output = sel;
                self.audio_by_user = true;
                self.save_settings(eng);
            }
        }
    }

    fn rig_controllers(&mut self, ui: &mut egui::Ui) {
        use crate::ui_guide as g;
        let known: Vec<Found> = self.rig.found.iter().filter(|f| f.known.kind == rig::Kind::Controller).cloned().collect();
        if let Some(gd) = self.kb.guided.clone() {
            self.rig_guided(ui, gd);
            return;
        }
        for f in &known {
            let ready = f.known.mapping.and_then(|b| self.ready_made_port(f).map(|(port, has)| (b, port, has)));
            let mut apply = false;
            let title = format!("{} {}", f.known.maker, f.known.name);
            let sub = match &ready {
                Some((_, _, true)) => format!("{} A mapping is set up.", f.known.setup),
                _ => f.known.setup.to_string(),
            };
            g::card(ui, Icon::Pad, &title, &sub, if ready.is_some() { 210.0 } else { 10.0 }, |ui| {
                if let Some((_, _, has)) = &ready {
                    if g::small(ui, if *has { "Use the mapping again" } else { "Use the ready-made mapping" }).on_hover_text("Built from the maker's published MIDI list, not yet tried on the hardware: check each control in Controller Manager").clicked() {
                        apply = true;
                    }
                }
            });
            if apply {
                if let Some((build, port, _)) = ready {
                    self.rig_apply_ready_made(f, build, &port);
                }
            }
        }
        if self.rig.unknown.is_empty() && known.is_empty() {
            g::dim(ui, "No controller found. Plug one in and press Scan again in Connect.");
        }
        for port in self.rig.unknown.clone() {
            let has = self.kb.maps.iter().any(|m| matches!(&m.device, crate::keyboard::Device::Midi { input: crate::midi::Port::Name(p), .. } if *p == port));
            g::card(ui, Icon::Pad, &port, if has { "A mapping is set up." } else { "No mapping yet." }, 170.0, |ui| {
                if g::small(ui, if has { "Set it up again" } else { "Guided set-up" }).on_hover_text("Harvesta asks you to press each control in turn (about 10 minutes for both decks)").clicked() {
                    self.kb.guided = Some(Guided::new(&port));
                }
            });
        }
        // HV-149: other ways to get a mapping, and "none"
        g::card(ui, Icon::Plus, "Another way to get a mapping", "Bring one in, or use the mapping editor.", 330.0, |ui| {
            if g::small(ui, "Open the mapping editor").on_hover_text("Controller Manager: Learn, the Assignment Table, ready-made mappings").clicked() {
                self.show_settings = true;
            }
            if g::small(ui, "Import a Traktor mapping (.tsi)\u{2026}").on_hover_text("Brings in the Generic MIDI mappings of a Traktor controller file; nothing in Traktor is changed").clicked() {
                self.kb.want_tsi = true;
            }
        });
        g::more(ui, "No controller? Use the mouse and the keyboard: nothing more to set up here. Any mapping can be changed later in Preferences > Controller Manager.");
        self.fr_test_controls(ui);
    }

    /// HV-083 / HV-091: the MIDI input port a known controller shows up on, and whether it already has a mapping.
    fn ready_made_port(&self, f: &Found) -> Option<(String, bool)> {
        let key = f.known.midi_name?;
        let port = crate::sys::midi_in_names().into_iter().find(|p| p.to_ascii_lowercase().contains(key))?;
        let has = self.kb.maps.iter().any(|m| matches!(&m.device, crate::keyboard::Device::Midi { input: crate::midi::Port::Name(p), .. } if *p == port));
        Some((port, has))
    }

    /// A known controller's ready-made mapping, on its own ports (replacing the device's other mappings, which would make each
    /// control act twice).
    fn rig_apply_ready_made(&mut self, f: &Found, build: fn(Option<&str>, Option<&str>) -> crate::keyboard::Mapping, port: &str) {
        let on_port = |m: &crate::keyboard::Mapping| matches!(&m.device, crate::keyboard::Device::Midi { input: crate::midi::Port::Name(p), .. } if p == port);
        let out = rig::out_port_for(port, &self.kb.midi_outs).or_else(|| Some(port.to_string()));
        let map = build(Some(port), out.as_deref());
        let rows = map.rows.len();
        self.kb.maps.retain(|m| !on_port(m));
        self.kb.maps.push(map);
        self.kb.sel = self.kb.maps.len() - 1;
        self.kb.save();
        crate::health::event("rig", &format!("ready-made mapping for {} {} on {port} ({rows} rows, LEDs to {})", f.known.maker, f.known.name, out.as_deref().unwrap_or("none")));
        self.message = format!("{} {}: ready-made mapping loaded. Check each control in Preferences > Controller Manager.", f.known.maker, f.known.name);
    }

    fn rig_guided(&mut self, ui: &mut egui::Ui, g: Guided) {
        ui.label(RichText::new(format!("Guided set-up: {}", g.port)).strong());
        if g.done() {
            ui.label(RichText::new("Done. Save the mapping, then try the decks.").color(GOOD));
        } else {
            ui.label(RichText::new(rig::GUIDE[g.step].0).size(18.0));
            ui.add(egui::ProgressBar::new(g.step as f32 / rig::GUIDE.len() as f32).text(format!("step {} of {}", g.step + 1, rig::GUIDE.len())));
        }
        if let Some(w) = &g.warn {
            ui.label(RichText::new(w).color(WARN));
        }
        let learned = g.learned.iter().flatten().count();
        ui.label(RichText::new(format!("{learned} controls learned")).color(DIM));
        ui.horizontal(|ui| {
            if !g.done() && ui.button("Skip").on_hover_text("This control is not on the device").clicked() {
                if let Some(x) = self.kb.guided.as_mut() {
                    x.skip();
                }
            }
            if g.step > 0 && ui.button("Undo last").clicked() {
                if let Some(x) = self.kb.guided.as_mut() {
                    x.back();
                }
            }
            let on_port = |m: &crate::keyboard::Mapping| matches!(&m.device, crate::keyboard::Device::Midi { input: crate::midi::Port::Name(p), .. } if *p == g.port);
            let others: Vec<String> = self.kb.maps.iter().filter(|m| on_port(m) && m.name != format!("{} (guided set-up)", g.port)).map(|m| m.name.clone()).collect();
            let label = if others.is_empty() { "Save the mapping".to_string() } else { format!("Save, replacing {}", others.join(", ")) };
            if learned > 0 && ui.button(label).on_hover_text("Two mappings on one device would make each control act twice").clicked() {
                let out = rig::out_port_for(&g.port, &self.kb.midi_outs);
                let map = rig::guided_mapping(&g.port, out.as_deref(), &g.learned);
                // the device's other mappings are replaced (the button said so)
                self.kb.maps.retain(|m| !on_port(m));
                self.kb.maps.push(map);
                self.kb.sel = self.kb.maps.len() - 1;
                self.kb.save();
                self.kb.guided = None;
                crate::health::event("rig", &format!("guided set-up of {}: {learned} controls, LEDs to {}", g.port, out.as_deref().unwrap_or("none")));
                self.message = format!("{}: {learned} controls mapped.", g.port);
            }
            if ui.button("Cancel").clicked() {
                self.kb.guided = None;
            }
        });
    }

    fn rig_check(&mut self, ui: &mut egui::Ui) {
        crate::ui_guide::card(ui, Icon::Check, "Pre-gig check", "Reads the sound card, power settings, controllers and tracks, and says what to fix.", 140.0, |ui| {
            if crate::ui_guide::small(ui, "Run the check").clicked() {
                crate::ui_devices::open(true);
            }
        });
    }

    pub(crate) fn rig_profiles(&mut self, ui: &mut egui::Ui, eng: &mut Engine) {
        ui.label(RichText::new("Rig profiles").strong());
        ui.label("A rig profile keeps this rig's sound card, routing, mixing and controller mappings under a name. Harvesta offers it again when the same gear is plugged in, and it can go on a USB stick to another computer.");
        let current = current_rig();
        ui.horizontal(|ui| {
            ui.label("Name:");
            ui.text_edit_singleline(&mut self.rig.new_name);
            let ok = !self.rig.new_name.trim().is_empty();
            if ui.add_enabled(ok, egui::Button::new("Save this rig")).clicked() {
                let name = self.rig.new_name.trim().to_string();
                self.message = match self.rig_save_profile(&name, eng) {
                    Ok(()) => format!("Rig \"{name}\" saved."),
                    Err(e) => format!("Could not save the rig: {e}"),
                };
                self.rig.listed = false;
            }
        });
        let mut apply = None;
        let mut remove = None;
        for p in &self.rig.profiles {
            ui.horizontal(|ui| {
                let now = current.as_deref() == Some(p.name.as_str());
                ui.label(RichText::new(&p.name).strong().color(if now { GOOD } else { Color32::WHITE }));
                ui.label(RichText::new(format!("{}{}", p.card, if p.devices.is_empty() { String::new() } else { format!(" + {}", p.devices.join(", ")) })).color(DIM));
                if ui.button("Use").clicked() {
                    apply = Some(p.clone());
                }
                if ui.button("Export…").clicked() {
                    self.rig.pending.push(Pending::ExportProfile(p.clone()));
                }
                if ui.button("Delete").clicked() {
                    remove = Some(p.name.clone());
                }
            });
        }
        if ui.button("Import a rig profile…").clicked() {
            self.rig.pending.push(Pending::ImportProfile);
        }
        if let Some(p) = apply {
            if eng.decks.iter().any(|d| d.playing) {
                self.message = "Stop the decks first: switching rigs reopens the sound card.".into();
            } else {
                self.rig.pending.push(Pending::ApplyProfile(p));
            }
        }
        if let Some(n) = remove {
            let _ = rig::delete(&rig::dir(), &n);
            self.rig.listed = false;
        }
    }

    /// Saves the current set-up as a rig profile: the sound card, the known devices plugged in,
    /// and the Audio, Controller and Keyboard settings.
    pub fn rig_save_profile(&mut self, name: &str, eng: &Engine) -> Result<(), String> {
        self.save_settings(eng);
        self.kb.save();
        let bundle = prefs2::export_bundle(&self.io_files(), &profile_cats());
        let devices: Vec<String> = rig::scan().iter().map(|f| f.known.name.to_string()).collect();
        let p = Profile { name: name.to_string(), card: self.main_device.clone().unwrap_or_default(), devices, bundle };
        rig::save(&rig::dir(), &p)?;
        let _ = crate::library::write_data(CURRENT_FILE, name);
        crate::health::event("rig", &format!("rig profile saved: {name} ({}, {} devices)", p.card, p.devices.len()));
        Ok(())
    }

    /// Switches to a rig profile (after the frame: it reloads the settings): its Audio, Controller
    /// and Keyboard parts come in as an import, and its driver, rate, buffer, mixing and routing
    /// with them. Not while a deck plays.
    pub fn rig_apply_profile(&mut self, p: &Profile) {
        if self.engine.lock().map(|e| e.decks.iter().any(|d| d.playing)).unwrap_or(true) {
            self.message = "Stop the decks first: switching rigs reopens the sound card.".into();
            return;
        }
        let files = prefs2::parse_bundle(&p.bundle);
        // after the frame (rig_after_frame): the engine is free to lock here (rc.37)
        let engine = self.engine.clone();
        let mut eng = engine.lock().unwrap();
        self.settings_import_apply(&files, &profile_cats(), &mut eng);
        // the sound settings kept with the mixer's (not part of the Audio import)
        if let Some((_, incoming)) = files.iter().find(|(n, _)| n == prefs2::SETTINGS_FILE) {
            let path = crate::library::data_file(prefs2::SETTINGS_FILE);
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            let merged = rig::merge_keys(&current, incoming, &rig::PROFILE_SOUND_KEYS);
            if merged != current && crate::safe_write::write_atomic(&path, merged.as_bytes(), true).is_ok() {
                let s = crate::app::Settings::load();
                for (k, v) in &s.mx {
                    crate::ui_master::apply_audio_kv(k, v);
                }
                self.apply_settings(s, &mut eng);
            }
        }
        let _ = crate::library::write_data(CURRENT_FILE, &p.name);
        self.audio_by_user = true;
        self.restart_audio = true;
        self.rig.offer = None;
        crate::health::event("rig", &format!("switched to rig profile {}", p.name));
        self.message = format!("Rig \"{}\" in use.", p.name);
    }

    /// When the gear plugged in fits a saved rig other than the current one, it is offered (a
    /// small window; never switched by itself, and not while a deck plays). Checked every 5 s.
    fn rig_offer(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let now = ctx.input(|i| i.time);
        if let Some(found) = self.rig.matching.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rig.matching = None;
            // offered only while no deck plays, and not one the user said "Not now" to
            if let Some(name) = found.filter(|n| !self.rig.declined.contains(n)) {
                if !eng.decks.iter().any(|d| d.playing) {
                    self.rig.offer = Some(name);
                }
            }
        }
        if self.rig.offer.is_none() && self.rig.matching.is_none() && now >= self.rig.next_match && !eng.decks.iter().any(|d| d.playing) {
            self.rig.next_match = now + 5.0;
            let cards: Vec<String> = self.dev_infos.iter().map(|d| d.name.clone()).collect();
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new().name("rig match".into()).spawn(move || {
                let profiles = rig::list(&rig::dir());
                let best = if profiles.is_empty() {
                    None
                } else {
                    let devices: Vec<String> = rig::scan().iter().map(|f| f.known.name.to_string()).collect();
                    rig::best_match(&profiles, &cards, &devices).map(|p| p.name.clone()).filter(|n| current_rig().as_deref() != Some(n.as_str()))
                };
                let _ = tx.send(best);
            });
            if spawned.is_ok() {
                self.rig.matching = Some(rx);
            }
        }
        let Some(name) = self.rig.offer.clone() else { return };
        let mut answer = None;
        egui::Window::new("Rig profile").collapsible(false).resizable(false).anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -48.0]).show(ctx, |ui| {
            ui.label(format!("The gear plugged in fits your rig \"{name}\". Switch to it?"));
            ui.horizontal(|ui| {
                if ui.button("Switch").clicked() {
                    answer = Some(true);
                }
                if ui.button("Not now").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                if let Some(p) = rig::list(&rig::dir()).into_iter().find(|p| p.name == name) {
                    self.rig.pending.push(Pending::ApplyProfile(p));
                }
                self.rig.offer = None;
            }
            Some(false) => {
                self.rig.declined.push(name);
                self.rig.offer = None;
            }
            None => {}
        }
    }
}

/// The buffer test stops when a deck plays (it reopens the sound card).
pub fn buffer_test_must_stop(any_deck_playing: bool) -> bool {
    any_deck_playing
}

fn pair_text(p: crate::outputs::Pair) -> String {
    match p {
        [Some(a), Some(b)] => format!("{}/{}", a + 1, b + 1),
        [Some(a), None] => format!("{}", a + 1),
        _ => "none".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guided_set_up_takes_one_control_per_step() {
        let mut g = Guided::new("Pads");
        // another device's message is not taken
        assert!(!g.feed("Other", MidiSrc::note(0, 1), 127));
        assert!(g.feed("Pads", MidiSrc::note(0, 1), 127));
        assert_eq!(g.step, 1);
        // its release, and the same control again, are not a new step
        assert!(g.feed("Pads", MidiSrc::note(0, 1), 0));
        assert!(g.feed("Pads", MidiSrc::note(0, 1), 127));
        assert_eq!(g.step, 1);
        g.feed("Pads", MidiSrc::note(0, 2), 127);
        // a knob turned sends many messages: one step
        for v in [10, 20, 30] {
            g.feed("Pads", MidiSrc::cc(0, 7), v);
        }
        assert_eq!(g.step, 3);
        // PLAY again for a later step: refused with a warning
        g.feed("Pads", MidiSrc::note(0, 1), 127);
        assert_eq!(g.step, 3);
        assert!(g.warn.as_deref().is_some_and(|w| w.contains("PLAY on the left deck")), "{:?}", g.warn);
        g.skip();
        assert_eq!((g.step, g.warn.is_none()), (4, true));
        g.back();
        assert_eq!(g.step, 3);
        assert_eq!(g.learned.iter().flatten().count(), 3);
        while !g.done() {
            g.skip();
        }
        assert!(g.feed("Pads", MidiSrc::note(0, 99), 127));
        assert_eq!(g.learned.iter().flatten().count(), 3);
    }

    #[test]
    fn shifted_steps_may_reuse_a_control_and_skipping_shift_ends_the_set_up() {
        let at = rig::shift_at();
        let mut g = Guided::new("Pads");
        g.feed("Pads", MidiSrc::note(0, 11), 127); // left PLAY
        g.step = at;
        g.feed("Pads", MidiSrc::note(0, 63), 127); // SHIFT
        assert_eq!(g.step, at + 1);
        // SHIFT held again is not a step; PLAY's own note under SHIFT is taken
        g.feed("Pads", MidiSrc::note(0, 63), 127);
        assert_eq!(g.step, at + 1);
        g.feed("Pads", MidiSrc::note(0, 11), 127);
        assert_eq!(g.step, at + 2);
        // the same shifted control twice is refused
        g.feed("Pads", MidiSrc::note(0, 20), 127);
        g.feed("Pads", MidiSrc::note(0, 11), 127);
        assert_eq!(g.step, at + 3);
        assert!(g.warn.is_some());
        let mut h = Guided::new("Pads");
        h.step = at;
        h.skip();
        assert!(h.done());
    }

    #[test]
    fn a_profile_holds_the_sound_card_and_the_mappings() {
        let c = profile_cats();
        assert!(c[Cat::Audio.idx()] && c[Cat::Controller.idx()] && c[Cat::Keyboard.idx()]);
        assert!(!c[Cat::Layout.idx()] && !c[Cat::Paths.idx()]);
        assert_eq!(pair_text([Some(2), Some(3)]), "3/4");
        assert_eq!(pair_text([None, None]), "none");
    }
}
