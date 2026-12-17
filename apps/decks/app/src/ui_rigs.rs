//! HV-289 (1.2, Rig board GHSzThEjakcNLbQXewEs8g): the controller rigs on screen. The Controller Manager's "Rigs" panel (one entry for the
//! whole set, copy it, add a controller, its preferred views), the header's "Rig" menu with "Switch back to <original>", and what
//! switching does. The data is `ctl_rigs.rs`. Nothing here runs at play time.

use std::path::PathBuf;

use eframe::egui::{self, Color32, RichText, Ui};

use crate::ctl_rigs::{self, CtlRig, Dev, Kind, Views};
use crate::engine::Engine;
use crate::keyboard::{Device, Mapping};
use crate::setups::Skin;

const ACCENT: Color32 = Color32::from_rgb(0x4C, 0x9A, 0xFF);
const ACCENT_FILL: Color32 = Color32::from_rgb(0x1D, 0x3A, 0x66);

#[derive(Clone, Debug, PartialEq)]
pub enum Req {
    /// A new rig from the controllers and views in use now.
    New,
    /// Copy the rig shown on the page.
    Copy,
    /// Switch to this rig: its controllers and its preferred views.
    Use(String),
    /// Switch back to the original of the rig in use.
    Back,
}

#[derive(Default)]
pub struct RigsUi {
    pub list: Vec<CtlRig>,
    pub loaded: bool,
    /// The rig in use.
    pub active: Option<String>,
    /// The rig shown on the Controller Manager page.
    pub sel: usize,
    pub add_open: bool,
    /// "Plugged in and not in this rig:".
    pub found: Vec<Dev>,
    pub dirty: bool,
    pub request: Option<Req>,
    /// Another folder than the data folder's (the tests).
    pub dir: Option<PathBuf>,
}

/// The controllers in use now: the X1 units, the mappings (the keyboard among them).
fn current_devices(maps: &[Mapping]) -> Vec<Dev> {
    let mut v: Vec<Dev> = crate::ui_addctl::x1_rows()
        .into_iter()
        .map(|r| Dev { kind: Kind::X1, id: r.serial, label: crate::ui_addctl::rig_x1_label(&r.which), link: "USB".into() })
        .collect();
    for m in maps {
        let link = if matches!(m.device, Device::Keyboard) { "built in" } else { "USB" };
        v.push(Dev { kind: Kind::Mapping, id: m.name.clone(), label: crate::ui_addctl::rig_map_label(m), link: link.into() });
    }
    v
}

impl crate::app::App {
    fn rigs_dir(&self) -> PathBuf {
        self.kb.rigs.dir.clone().unwrap_or_else(ctl_rigs::dir)
    }

    fn rigs_load(&mut self) {
        if !self.kb.rigs.loaded {
            let d = self.rigs_dir();
            self.kb.rigs.list = ctl_rigs::list(&d);
            self.kb.rigs.active = ctl_rigs::active(&d);
            self.kb.rigs.loaded = true;
        }
    }

    /// The views in use now.
    fn current_views(&self) -> Views {
        let l = self.prefs.layouts.current().map(|l| l.name.clone()).unwrap_or_default();
        Views { layout: l, skin: (self.layout == crate::app::Layout::Vinyl).then(|| Skin::of(&self.vinyl)), decks: self.prefs.decks }
    }

    /// Makes `name` the rig in use and gives the X1 module its units (the first two X1 units of the rig are the 1st and 2nd controller).
    /// Used by both the header menu (with the views) and a layout that holds a rig (the layout brings its own views).
    pub fn rig_use_controllers(&mut self, name: &str) {
        self.rigs_load();
        let Some(rig) = self.kb.rigs.list.iter().find(|r| r.name == name).cloned() else { return };
        let serials: Vec<String> = rig.devices.iter().filter(|d| d.kind == Kind::X1).map(|d| d.id.clone()).collect();
        if !serials.is_empty() {
            crate::ui_controller::with_x1(|st| {
                for (i, s) in serials.iter().take(2).enumerate() {
                    st.settings.units[i] = Some(s.clone());
                }
                st.save_settings();
            });
        }
        self.kb.rigs.active = Some(rig.name.clone());
        let _ = ctl_rigs::set_active(&self.rigs_dir(), &rig.name);
    }

    /// Once per frame: reads the rigs the first time, saves an edited one, and carries out what the page or the header asked for.
    pub fn rigs_frame(&mut self, eng: &mut Engine) {
        self.rigs_load();
        let dir = self.rigs_dir();
        if std::mem::take(&mut self.kb.rigs.dirty) {
            if let Some(r) = self.kb.rigs.list.get(self.kb.rigs.sel) {
                let _ = ctl_rigs::save(&dir, r);
            }
        }
        let Some(req) = self.kb.rigs.request.take() else { return };
        let names: Vec<String> = self.kb.rigs.list.iter().map(|r| r.name.clone()).collect();
        match req {
            Req::New => {
                let mut n = "My rig".to_string();
                let mut i = 2;
                while names.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
                    n = format!("My rig {i}");
                    i += 1;
                }
                if let Some(mut r) = CtlRig::new(&n) {
                    r.devices = current_devices(&self.kb.maps);
                    r.views = self.current_views();
                    let _ = ctl_rigs::save(&dir, &r);
                    self.kb.rigs.list.push(r);
                    self.kb.rigs.sel = self.kb.rigs.list.len() - 1;
                    if self.kb.rigs.active.is_none() {
                        let n = self.kb.rigs.list[self.kb.rigs.sel].name.clone();
                        self.rig_use_controllers(&n);
                    }
                }
            }
            Req::Copy => {
                if let Some(c) = self.kb.rigs.list.get(self.kb.rigs.sel).map(|r| r.copy(&names)) {
                    let _ = ctl_rigs::save(&dir, &c);
                    let name = c.name.clone();
                    self.kb.rigs.list.push(c);
                    self.kb.rigs.sel = self.kb.rigs.list.len() - 1;
                    self.kb.rigs.add_open = false;
                    // RIG-014: the copy is the rig in use, the original keeps its "original" tag
                    self.kb.rigs.request = Some(Req::Use(name));
                }
            }
            Req::Back => {
                let back = self.kb.rigs.active.as_ref().and_then(|a| self.kb.rigs.list.iter().find(|r| &r.name == a)).and_then(|r| r.original.clone());
                if let Some(b) = back {
                    self.kb.rigs.request = Some(Req::Use(b));
                }
            }
            Req::Use(name) => {
                let Some(rig) = self.kb.rigs.list.iter().find(|r| r.name == name).cloned() else { return };
                // its layout (a layout that holds a rig would switch it, so the rig in use is set after), skin and decks
                if let Some(i) = self.prefs.layouts.list.iter().position(|l| l.name == rig.views.layout) {
                    self.activate_layout(i, eng);
                }
                if let (Some(s), true) = (rig.views.skin, self.layout == crate::app::Layout::Vinyl) {
                    s.apply(&mut self.vinyl);
                }
                self.prefs.decks = self.layout.clamp_decks(rig.views.decks);
                self.sync_decks();
                self.rig_use_controllers(&rig.name);
                self.save_settings(eng);
                if let Some(i) = self.kb.rigs.list.iter().position(|r| r.name == rig.name) {
                    self.kb.rigs.sel = i;
                }
            }
        }
    }

    /// Controller Manager > Rigs.
    pub fn rigs_panel(&mut self, ui: &mut Ui) {
        if !crate::prefs_tidy::panel(ui, "Rigs", true) {
            return;
        }
        let layouts: Vec<String> = self.prefs.layouts.list.iter().map(|l| l.name.clone()).collect();
        let rs = &mut self.kb.rigs;
        if rs.list.is_empty() {
            ui.label(RichText::new("A rig is the whole set of controllers you play together, with its own views.").color(Color32::from_gray(154)));
            if ui.button("+ New rig").clicked() {
                rs.request = Some(Req::New);
            }
            return;
        }
        rs.sel = rs.sel.min(rs.list.len() - 1);
        let sel = rs.sel;
        let (name, _original, active) = (rs.list[sel].name.clone(), rs.list[sel].original.clone(), rs.active.as_deref() == Some(&rs.list[sel].name));
        // the board: the rigs as buttons, then "+ New rig"
        ui.horizontal_wrapped(|ui| {
            // RIG-005/010/014: each rig carries its own tags: "original" on a rig that is not a copy, "new copy" on a copy not yet in use, "in use" on the rig in use
            let in_use = rs.active.clone();
            for (i, r) in rs.list.iter().enumerate() {
                if ui.selectable_label(i == sel, &r.name).clicked() {
                    rs.sel = i;
                    rs.add_open = false;
                }
                let used = in_use.as_deref() == Some(r.name.as_str());
                if r.original.is_none() {
                    pill(ui, "original");
                } else {
                    pill(ui, "new copy");
                }
                if used {
                    pill(ui, "in use");
                }
            }
            if ui.button("+ New rig").on_hover_text("A new rig from the controllers and views in use now").clicked() {
                rs.request = Some(Req::New);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy this rig").on_hover_text("Same controllers and views under a new name; the original stays as it is").clicked() {
                rs.request = Some(Req::Copy);
            }
            if ui.button("+ Add controller").clicked() {
                rs.add_open = !rs.add_open;
                if rs.add_open {
                    let (ins, _) = crate::midi::detected_ports();
                    let rig = &rs.list[sel];
                    // plugged in (names only) or already set up, and not in this rig
                    let mut found: Vec<Dev> = crate::ui_addctl::found_inputs(&ins, &[]).into_iter().map(|n| Dev { kind: Kind::Mapping, id: n.clone(), label: n, link: "USB found".into() }).collect();
                    found.extend(current_devices(&self.kb.maps).into_iter().filter(|d| d.kind == Kind::X1 || d.link != "built in"));
                    found.retain(|d| !rig.has(d.kind, &d.id));
                    found.dedup_by(|a, b| a.id.eq_ignore_ascii_case(&b.id));
                    rs.found = found;
                }
            }
            if !active && ui.button("Use this rig").on_hover_text("Switch to this rig's controllers and views").clicked() {
                rs.request = Some(Req::Use(name.clone()));
            }
        });
        if rs.add_open {
            ui.label(RichText::new("Add a controller").strong().color(Color32::WHITE));
            ui.label(RichText::new("Plugged in and not in this rig:").color(Color32::from_gray(154)));
            if rs.found.is_empty() {
                ui.label(RichText::new("Nothing else found.").color(Color32::from_gray(120)));
            }
            let mut add: Option<Dev> = None;
            for d in &rs.found {
                ui.horizontal(|ui| {
                    ui.label(format!("{}   {}", d.label, d.link));
                    if ui.button("Add").clicked() {
                        add = Some(d.clone());
                    }
                });
            }
            if let Some(mut d) = add {
                // a MIDI controller added to a rig is an extra deck (the board's "Mixtrack Pro FX  extra deck  USB")
                if d.kind == Kind::Mapping && d.link != "built in" {
                    d.label = format!("{} extra deck", d.id);
                    d.link = "USB".into();
                }
                rs.list[sel].add(d.clone());
                rs.found.retain(|x| x.id != d.id);
                rs.dirty = true;
            }
        }
        ui.add_space(4.0);
        // the board's card: a green dot, the name, its role and its connection
        egui::Grid::new("rig_devs").num_columns(4).spacing([14.0, 3.0]).show(ui, |ui| {
            for d in &rs.list[sel].devices {
                ui.label(RichText::new("\u{25cf}").color(Color32::from_rgb(0x4c, 0xc2, 0x6a)));
                // RIG-007: name, role ("left", "right", "as MIDI", "extra deck", "keys", "screen") and connection, as the board's three columns
                let role = [" left", " right", " as MIDI", " extra deck", " keys", " screen"].iter().find(|r| d.label.ends_with(**r));
                let (name, role) = match role {
                    Some(r) => (d.label[..d.label.len() - r.len()].to_string(), r.trim().to_string()),
                    None => (d.label.clone(), match d.kind { Kind::X1 => "deck controller", Kind::Mapping => "mapping", Kind::Screen => "screen" }.to_string()),
                };
                ui.label(name);
                ui.label(RichText::new(role).color(Color32::from_gray(154)));
                ui.label(RichText::new(&d.link).color(Color32::from_gray(154)));
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Preferred views").strong().color(Color32::WHITE));
        let v = &mut rs.list[sel].views;
        let before = v.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label("Layout");
            egui::ComboBox::from_id_salt("rig_layout").width(120.0).selected_text(if v.layout.is_empty() { "Keep current" } else { &v.layout }).show_ui(ui, |ui| {
                ui.selectable_value(&mut v.layout, String::new(), "Keep current");
                for l in &layouts {
                    ui.selectable_value(&mut v.layout, l.clone(), l);
                }
            });
            ui.label("Skin");
            egui::ComboBox::from_id_salt("rig_skin").width(130.0).selected_text(v.skin.map(|s| s.row_name()).unwrap_or_else(|| "Keep current".into())).show_ui(ui, |ui| {
                ui.selectable_value(&mut v.skin, None, "Keep current");
                for s in Skin::CHOICES {
                    ui.selectable_value(&mut v.skin, Some(s), s.name());
                }
            });
            ui.label("Decks");
            egui::ComboBox::from_id_salt("rig_decks").width(80.0).selected_text(format!("{} deck{}", v.decks, if v.decks == 1 { "" } else { "s" })).show_ui(ui, |ui| {
                for n in [1u8, 2, 4] {
                    ui.selectable_value(&mut v.decks, n, format!("{n} deck{}", if n == 1 { "" } else { "s" }));
                }
            });
        });
        if *v != before {
            rs.dirty = true;
        }
        // the board's own sentence (Strategy, 3 Dec: keep it fixed)
        ui.label(RichText::new(crate::ui_addctl::rig_views_note()).small().color(Color32::from_gray(120)));
    }

    /// The header's "Rig: <name>" menu (the board's Header frame): the rigs, the one in use marked, and Switch back to the original.
    pub fn rig_menu(&mut self, ui: &mut Ui) {
        let rs = &mut self.kb.rigs;
        let Some(cur) = rs.active.clone().or_else(|| rs.list.first().map(|r| r.name.clone())) else { return };
        let back = rs.list.iter().find(|r| r.name == cur).and_then(|r| r.original.clone());
        if crate::shotstate::combo_wanted("rig_menu") {
            // screenshots only (`--shot-state rig=menu`): the list drawn open under the box, as a real drop-down shows it (RIG-015/017)
            let list = rs.list.clone();
            let cur2 = cur.clone();
            let back2 = back.clone();
            egui::Area::new(egui::Id::unique("shot_rig_menu")).order(egui::Order::Foreground).fixed_pos(ui.min_rect().left_bottom() + egui::vec2(0.0, 26.0)).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(157.0);
                    for r in &list {
                        let tag = if r.name == cur2 { "  (in use)" } else if r.original.is_none() { "  (original)" } else { "" };
                        let _ = ui.selectable_label(r.name == cur2, format!("{}{tag}", r.name));
                    }
                    if let Some(b) = &back2 {
                        ui.separator();
                        let _ = ui.button(format!("\u{21A9} Switch back to {b}"));
                        ui.label(RichText::new("The original stays as it was; switching back does not delete the copy.").small().color(Color32::from_gray(120)));
                    }
                });
            });
        }
        ui.scope(|ui| {
            let w = &mut ui.style_mut().visuals.widgets;
            w.inactive.weak_bg_fill = Color32::from_rgb(0x28, 0x2A, 0x2E);
            w.hovered.weak_bg_fill = Color32::from_rgb(0x32, 0x35, 0x3A);
            w.active.weak_bg_fill = Color32::from_rgb(0x3A, 0x3D, 0x43);
            egui::ComboBox::from_id_salt("rig_menu").width(120.0).truncate().selected_text(RichText::new(format!("Rig: {cur}")).size(12.0).color(Color32::from_gray(225))).show_ui(ui, |ui| {
            for r in &rs.list {
                let tag = if r.name == cur { "  (in use)" } else if r.original.is_none() { "  (original)" } else { "" };
                if ui.selectable_label(r.name == cur, format!("{}{tag}", r.name)).clicked() && r.name != cur {
                    rs.request = Some(Req::Use(r.name.clone()));
                }
            }
            if let Some(b) = back {
                ui.separator();
                if ui.button(format!("\u{21A9} Switch back to {b}")).clicked() {
                    rs.request = Some(Req::Back);
                    ui.close();
                }
                // RIG-017
                ui.label(RichText::new("The original stays as it was; switching back does not delete the copy.").small().color(Color32::from_gray(120)));
            }
        });
        });
    }
}

fn pill(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(format!(" {t} ")).small().color(ACCENT).background_color(ACCENT_FILL));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> crate::app::App {
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false)
    }

    /// Whole thing on the app: a rig from what is in use, a copy that changes alone, using the copy and switching back.
    #[test]
    fn a_rig_is_copied_switched_to_and_switched_back_on_the_app() {
        let dir = std::env::temp_dir().join(format!("harvesta-ui-rigs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d2 = dir.clone();
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(move || {
                let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
                let mut app = app();
                let mut eng = Engine::new(44100.0);
                app.kb.rigs.dir = Some(d2.clone());
                app.set_screen_layout(crate::app::Layout::Vinyl);
                Skin { full: true, four: false, mixer: false }.apply(&mut app.vinyl);
                app.kb.rigs.request = Some(Req::New);
                app.rigs_frame(&mut eng);
                assert_eq!((app.kb.rigs.list.len(), app.kb.rigs.active.as_deref()), (1, Some("My rig")));
                assert_eq!(app.kb.rigs.list[0].views.skin, Some(Skin { full: true, four: false, mixer: false }));
                app.kb.rigs.request = Some(Req::Copy);
                app.rigs_frame(&mut eng);
                let c = app.kb.rigs.list[1].clone();
                assert_eq!((c.name.as_str(), c.original.as_deref(), c.devices.len()), ("My rig copy", Some("My rig"), app.kb.rigs.list[0].devices.len()));
                // the copy has its own skin; using it puts that on, and the rig in use changes
                app.kb.rigs.list[1].views.skin = Some(Skin { full: false, four: true, mixer: false });
                app.kb.rigs.request = Some(Req::Use("My rig copy".into()));
                app.rigs_frame(&mut eng);
                assert_eq!((app.kb.rigs.active.as_deref(), app.vinyl.four, app.vinyl.full), (Some("My rig copy"), true, false));
                assert_eq!(app.kb.rigs.list[0].views.skin, Some(Skin { full: true, four: false, mixer: false }), "the original was not touched");
                // switching back: the original's views come back, the copy is still there
                app.kb.rigs.request = Some(Req::Back);
                app.rigs_frame(&mut eng);
                app.rigs_frame(&mut eng);
                assert_eq!((app.kb.rigs.active.as_deref(), app.vinyl.full, app.vinyl.four, app.kb.rigs.list.len()), (Some("My rig"), true, false, 2));
                assert_eq!(ctl_rigs::active(&d2).as_deref(), Some("My rig"), "the choice is saved");
            })
            .unwrap()
            .join()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
