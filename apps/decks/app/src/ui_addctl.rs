//! HV-197: Preferences > Controller Manager, the top of the page: "Your controllers" and the
//! three-step "Add a controller" flow (HV-194 mockup, section 4). Traktor-style Device Setup stays
//! whole under "Advanced" (ui_controller.rs). Nothing here sends MIDI: the "try it" step only reads.

use eframe::egui::{self, Color32, RichText, Ui};

use crate::keyboard::{Device, Mapping};
use crate::midi::{self, Port};
use crate::ui_controller::{KbState, with_x1};
use crate::widgets::*;

/// What the user picked in step 1.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Choice {
    #[default]
    Nothing,
    /// A MIDI input found on this computer (its name).
    Found(String),
    /// The built-in Kontrol X1 MK1 (set up by itself when plugged in).
    KnownX1,
    /// The Traktor Kontrol S4: no ready-made mapping, so it is learned step by step.
    KnownS4,
    /// Learn an unknown MIDI controller step by step (the guided set-up).
    Learn,
    EmptyMidi,
    Keyboard,
    Import,
    ImportTsi,
}

#[derive(Default)]
pub struct AddCtl {
    pub open: bool,
    /// 1, 2 or 3.
    pub step: u8,
    pub choice: Choice,
    ins: Vec<String>,
    outs: Vec<String>,
    /// The ports chosen in step 2 ("" = None).
    sel_in: String,
    sel_out: String,
    /// The mapping added when step 3 was reached (taken back on Back or Cancel).
    created: Option<usize>,
    /// Open the Advanced block on the next frame (Edit mapping).
    pub show_advanced: bool,
}

/// The first input that is a controller (not Windows' built-in synth), else none: never "All Ports".
pub fn default_port(names: &[String]) -> String {
    names.iter().find(|n| !midi::is_synth(n)).cloned().unwrap_or_default()
}

/// The output that belongs to an input of the same name, if there is one.
pub fn matching_output(input: &str, outs: &[String]) -> String {
    if input.is_empty() {
        return String::new();
    }
    outs.iter().find(|o| o.as_str() == input).cloned().unwrap_or_default()
}

/// The inputs worth listing as "found": not the built-in synth, and not one a MIDI mapping already uses.
pub fn found_inputs(ins: &[String], maps: &[Mapping]) -> Vec<String> {
    let used = |n: &str| maps.iter().any(|m| matches!(&m.device, Device::Midi { input: Port::Name(p), .. } if p == n));
    ins.iter().filter(|n| !midi::is_synth(n) && !used(n)).cloned().collect()
}

fn to_port(s: &str) -> Port {
    if s.is_empty() { Port::None } else { Port::Name(s.to_string()) }
}

/// The mapping a finished flow adds: a Generic MIDI device on its own ports only (never All Ports).
pub fn build_mapping(name: &str, input: &str, output: &str) -> Mapping {
    let mut m = Mapping::generic_midi();
    m.name = if name.is_empty() { "Generic MIDI".into() } else { name.to_string() };
    m.device = Device::Midi { input: to_port(input), output: to_port(output) };
    m
}

fn refresh(add: &mut AddCtl) {
    let (ins, outs) = midi::detected_ports();
    add.ins = ins;
    add.outs = outs;
}

/// HV-197 (4): a MIDI input that appears after Harvesta started offers "set it up?" once.
#[derive(Default)]
pub struct NewDevice {
    /// The inputs seen at the last look (None before the first: those were there at start-up).
    pub(crate) seen: Option<Vec<String>>,
    pub(crate) last_look: f64,
    offer: Option<String>,
    dismissed: Vec<String>,
}

/// The inputs in `now` that were not in `seen`, are not the built-in synth or the built-in controller,
/// are not used by a mapping and were not turned down.
pub fn new_inputs(seen: &[String], now: &[String], maps: &[Mapping], dismissed: &[String]) -> Vec<String> {
    found_inputs(now, maps).into_iter().filter(|n| !seen.contains(n) && !dismissed.contains(n) && !n.contains("Kontrol X1")).collect()
}

impl crate::app::App {
    /// Looks at the MIDI inputs at most every 3 s, and only on a frame that is drawn anyway (it never wakes the
    /// window by itself); names only: nothing is opened or sent. Cost: one name listing (about 0.1 ms) per 3 s.
    pub fn new_device_prompt(&mut self, ctx: &egui::Context) {
        if self.shot_path.is_some() {
            return;
        }
        let t = ctx.input(|i| i.time);
        if t - self.kb.newdev.last_look >= 3.0 {
            self.kb.newdev.last_look = t;
            let (now, _) = midi::detected_ports();
            if let Some(seen) = self.kb.newdev.seen.clone() {
                if self.kb.newdev.offer.is_none() {
                    let new = new_inputs(&seen, &now, &self.kb.maps, &self.kb.newdev.dismissed);
                    self.kb.newdev.offer = new.into_iter().next();
                }
            }
            self.kb.newdev.seen = Some(now);
        }
        let Some(name) = self.kb.newdev.offer.clone() else { return };
        let mut act = 0;
        egui::Window::new("New MIDI device").anchor(egui::Align2::RIGHT_BOTTOM, [-12.0, -12.0]).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(format!("\"{name}\" was plugged in. Set it up?"));
            ui.horizontal(|ui| {
                if ui.button("Set it up").clicked() {
                    act = 1;
                }
                if ui.button("Not now").clicked() {
                    act = 2;
                }
            });
        });
        if act != 0 {
            self.kb.newdev.offer = None;
            self.kb.newdev.dismissed.push(name.clone());
        }
        if act == 1 {
            self.show_settings = true;
            self.settings_page = crate::ui_settings::PAGES.iter().position(|p| *p == "Controller Manager").unwrap_or(0);
            self.kb.add = AddCtl { open: true, step: 1, choice: Choice::Found(name), ..Default::default() };
            refresh(&mut self.kb.add);
        }
    }
}

/// One built-in Kontrol X1 MK1 in "Your controllers" (read-only: the data the X1 page already holds).
pub struct X1Row {
    pub serial: String,
    /// "1st controller", "2nd controller" or "Controller" (a unit that is neither).
    pub which: String,
    pub decks: String,
    /// HV-286: the pair of decks its two halves drive (what `decks` names).
    pub pair: [usize; 2],
    pub state: String,
}

/// The X1 units to list: those seen now, then the 1st and 2nd of Default Setups (as the mapping editor offers them), each with its
/// serial, which one it is and what it is doing. Nothing here talks to a device. Empty where there is no X1 driver.
pub fn x1_rows() -> Vec<X1Row> {
    // --shot-state x1=... (screenshots only)
    let shot = crate::shotstate::SHOT_X1.load(std::sync::atomic::Ordering::Relaxed);
    if shot != 0 {
        let row = |w: &str, s: &str, pair: [usize; 2], state: &str| X1Row { serial: s.into(), which: w.into(), decks: crate::x1::pair_name(pair), pair, state: state.into() };
        let first = if crate::shotstate::SHOT_PICK_CHANGED.load(std::sync::atomic::Ordering::Relaxed) { [1, 3] } else { [0, 2] };
        return vec![row("1st controller", "K0QMMTS7", first, "connected, driving its decks"), row("2nd controller", "MX0P8R02", [1, 3], if shot == 2 { "not connected (looking for it every second)" } else { "connected, driving its decks" })];
    }
    with_x1(|st| {
        let Some(sh) = st.shared.clone() else { return Vec::new() };
        let seen = sh.snapshot();
        st.serials()
            .into_iter()
            .map(|serial| {
                let idx = st.settings.units.iter().position(|u| u.as_deref().is_some_and(|u| u.eq_ignore_ascii_case(&serial)));
                let which = match idx {
                    Some(0) => "1st controller",
                    Some(1) => "2nd controller",
                    _ => "Controller",
                };
                let pair = st.settings.decks_for(&serial, &[]);
                let decks = crate::x1::pair_name(pair);
                let state = seen.iter().find(|u| u.0.eq_ignore_ascii_case(&serial)).map(|u| u.2.text()).unwrap_or_else(|| "not connected now".into());
                X1Row { serial, which: which.to_string(), decks, pair, state }
            })
            .collect()
    })
    .unwrap_or_default()
}

/// HV-281 (user chose option B on the Design board, 30 Nov): the real model name, which the wording rule (HV-148) allows in this table only
/// (its ALLOW list names this file).
const X1_MODEL: &str = "Traktor Kontrol X1 MK1";

/// HV-289 (Rig board): the words of a rig's device list, as the board draws them. `which` is an X1 row's "1st controller" / "2nd controller".
pub fn rig_x1_label(which: &str) -> String {
    // the board's "X1 MK1": the last two words of the model name above
    let w: Vec<&str> = X1_MODEL.split(' ').collect();
    let short = w[w.len().saturating_sub(2)..].join(" ");
    match which {
        "1st controller" => format!("{short} left"),
        "2nd controller" => format!("{short} right"),
        _ => short,
    }
}

/// The note under a rig's views, as the Rig board words it (its model and gear names are the board's).
pub fn rig_views_note() -> String {
    let m = rig_x1_label("");
    format!("One entry for all five: two {m} (left and right), the Xone:DB2 as MIDI, the Samsung tablet and the keyboard. It remembers its own views.")
}

/// A MIDI mapping''s line in a rig ("Xone:DB2 as MIDI") and the keyboard's.
pub fn rig_map_label(m: &Mapping) -> String {
    if matches!(m.device, Device::Keyboard) { "Computer keyboard keys".to_string() } else { format!("{} as MIDI", m.name) }
}

/// What a table row opens: a keyboard / MIDI mapping (by index) or an X1 unit (by serial).
#[derive(Clone, Debug, PartialEq)]
pub enum RowEdit {
    Map(usize),
    X1(String),
}

/// One line of the "Your controllers" table (option B: Controller / Unit and serial / Status / Driver version / edit).
#[derive(Clone, Debug, PartialEq)]
pub struct TableRow {
    pub model: String,
    pub unit: String,
    pub status: String,
    pub driver: String,
    pub edit: RowEdit,
    /// HV-282: the curated driver entry (index into `driver_links::LINKS`) shown in the Driver cell where the version is not read.
    pub link: Option<usize>,
    /// HV-283 (user: S2): how well Harvesta knows this controller (None for the keyboard).
    pub compat: Option<crate::controller_check::Compat>,
    /// HV-286 (user: W2): the Decks column's picker (None: the keyboard, a mapping with no deck rows, an X1 that is neither the 1st nor the 2nd).
    pub pick: Option<crate::deck_pick::Pick>,
}

/// The table: every keyboard mapping first, then each X1 unit (model, "Unit 1 · SN serial", status as the page showed it, the installed
/// driver version or "—"), then the other MIDI controllers ("USB MIDI · no serial", "connected" when their input was seen at the last
/// look in `seen`, "—" for the driver). Pure: the caller passes what it read.
pub fn table_rows(maps: &[Mapping], x1: &[X1Row], driver: Option<&str>, seen: &[String]) -> Vec<TableRow> {
    let mut out = Vec::new();
    let is_kb = |m: &Mapping| matches!(m.device, Device::Keyboard);
    for (i, m) in maps.iter().enumerate().filter(|(_, m)| is_kb(m)) {
        out.push(TableRow { model: if m.name == "Generic Keyboard" { "Computer keyboard".into() } else { m.name.clone() }, unit: "·".into(), status: "active".into(), driver: "not needed".into(), edit: RowEdit::Map(i), link: None, compat: None, pick: None });
    }
    for r in x1 {
        let n = match r.which.as_str() {
            "1st controller" => "Unit 1 · SN ",
            "2nd controller" => "Unit 2 · SN ",
            _ => "SN ",
        };
        let status = if r.state.starts_with("connected") {
            "connected".to_string()
        } else if r.state.starts_with("error") {
            r.state.clone()
        } else {
            "not connected now".into()
        };
        out.push(TableRow { model: X1_MODEL.into(), unit: format!("{n}{}", r.serial), status, driver: driver.unwrap_or("—").into(), edit: RowEdit::X1(r.serial.clone()), link: link_of(X1_MODEL), compat: Some(crate::controller_check::Compat::Ready), pick: match r.which.as_str() { "1st controller" => Some(0), "2nd controller" => Some(1), _ => None }.and_then(|n| crate::deck_pick::for_x1(&r.serial, n, r.pair)) });
    }
    for (i, m) in maps.iter().enumerate().filter(|(_, m)| !is_kb(m)) {
        let status = match &m.device {
            Device::Midi { input: Port::Name(p), .. } if seen.contains(p) => "connected",
            Device::Midi { input: Port::Name(_), .. } => "not connected now",
            _ => "set up",
        };
        out.push(TableRow { model: m.name.clone(), unit: "USB MIDI · no serial".into(), status: status.into(), driver: "—".into(), edit: RowEdit::Map(i), link: link_of(&m.name).or_else(|| if let Device::Midi { input: Port::Name(p), .. } = &m.device { link_of(p) } else { None }), compat: midi_compat(m), pick: crate::deck_pick::for_mapping(i, m) });
    }
    out
}

/// HV-283: how well Harvesta knows a MIDI mapping's controller (by its input port, then by the mapping's name).
fn midi_compat(m: &Mapping) -> Option<crate::controller_check::Compat> {
    use crate::controller_check::{check, Compat};
    let by_name = check(&m.name).compat;
    match &m.device {
        Device::Midi { input: Port::Name(p), .. } => Some(match check(p).compat { Compat::Unrecognised => by_name, c => c }),
        _ => Some(by_name).filter(|c| *c != Compat::Unrecognised),
    }
}

/// HV-283 (user: U3): the row whose "set up by learning" note is open (`row_key`).
static NOTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn note_get() -> Option<String> {
    NOTE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn note_set(v: Option<String>) {
    *NOTE.lock().unwrap_or_else(|e| e.into_inner()) = v;
}
pub fn row_key(r: &TableRow) -> String {
    format!("{}|{}", r.model, r.unit)
}

/// HV-286 (user: W2, C1): the row whose deck picker is open (`row_key`).
static PICK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn pick_get() -> Option<String> {
    PICK.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn pick_set(v: Option<String>) {
    *PICK.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// The Decks cell (W2): a small drop-down showing the decks the controller drives ("A+C" and a drawn caret); when a deck is not its default
/// the default stays visible under it, marked "(not B+D)" (N2). Returns true when it was clicked.
fn decks_cell(ui: &mut Ui, cr: egui::Rect, p: &crate::deck_pick::Pick, open: bool, i: usize) -> bool {
    let (now, def) = (p.now_text(), p.default_text());
    let changed = p.changed();
    let warn = Color32::from_rgb(0xe3, 0xc0, 0x6a);
    let box_h = 22.0;
    let note_h = if changed { 13.0 } else { 0.0 };
    let top = cr.center().y - (box_h + note_h) / 2.0;
    let w = cr.width().min(72.0);
    let b = egui::Rect::from_min_size(egui::pos2(cr.center().x - w / 2.0, top), egui::vec2(w, box_h));
    let r = ui.interact(b, ui.scope_id().with(("decks", i)), egui::Sense::click()).on_hover_text("Which Harvesta deck each of this controller's decks drives");
    if open {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("deck_pick_anchor"), b));
    }
    let line = if open { Color32::from_rgb(0x4c, 0x9a, 0xff) } else if r.hovered() { Color32::from_rgb(0x7a, 0x7a, 0x7a) } else { Color32::from_rgb(0x4a, 0x4a, 0x4a) };
    let p_ = ui.painter();
    p_.rect(b, 5.0, Color32::from_rgb(0x1c, 0x1c, 0x1c), egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
    let g = p_.layout_no_wrap(now, egui::FontId::proportional(12.0), Color32::from_rgb(0xe6, 0xe6, 0xe6));
    p_.galley(egui::pos2(b.left() + 8.0, b.center().y - g.size().y / 2.0), g, Color32::WHITE);
    let c = egui::pos2(b.right() - 9.0, b.center().y);
    p_.add(egui::Shape::convex_polygon(vec![c + egui::vec2(-3.5, -2.0), c + egui::vec2(3.5, -2.0), c + egui::vec2(0.0, 2.5)], Color32::from_rgb(0xb4, 0xb4, 0xb4), egui::Stroke::NONE));
    if changed {
        let g = p_.layout_no_wrap(format!("(not {def})"), egui::FontId::proportional(10.5), warn);
        p_.galley(egui::pos2(cr.center().x - g.size().x / 2.0, b.bottom() + 1.5), g, warn);
    }
    r.clicked()
}

/// A small drawn arrow (the UI font has no arrow glyph).
fn arrow(ui: &mut Ui, col: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    let (a, b) = (r.center() + egui::vec2(-5.5, 0.0), r.center() + egui::vec2(5.5, 0.0));
    let st = egui::Stroke::new(1.4, col);
    ui.painter().line_segment([a, b], st);
    ui.painter().line_segment([b, b + egui::vec2(-3.5, -3.5)], st);
    ui.painter().line_segment([b, b + egui::vec2(-3.5, 3.5)], st);
}

/// The deck picker (C1), a popover that floats under the Decks cell of the open row (not content pushed down): four drop-downs, one per
/// controller deck, each defaulting to the deck of its own letter; the decks the controller does not use are dimmed. Every change is
/// applied and saved at once.
fn pick_panel(ui: &mut Ui, rows: &[TableRow], kb: &mut KbState) {
    use crate::deck_pick::Who;
    let Some(key) = pick_get() else { return };
    let Some(row) = rows.iter().find(|r| row_key(r) == key && r.pick.is_some()) else {
        pick_set(None);
        return;
    };
    let Some(anchor) = ui.ctx().data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("deck_pick_anchor"))) else { return };
    let mut p = row.pick.clone().unwrap();
    let before = p.now;
    // the board's colours: grey for the arrow and the notes, near-white labels, the primary blue for Done
    let (grey, label) = (Color32::from_rgb(0x9a, 0x9a, 0x9a), Color32::from_rgb(0xe6, 0xe6, 0xe6));
    let letters = ["A", "B", "C", "D"];
    let mut done = false;
    egui::Area::new(egui::Id::unique(("deck_pick_popover", &key))).order(egui::Order::Foreground).pivot(egui::Align2::RIGHT_TOP).fixed_pos(anchor.right_bottom() + egui::vec2(0.0, if p.changed() { 20.0 } else { 4.0 })).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).fill(Color32::from_rgb(0x26, 0x26, 0x26)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4a, 0x4a))).inner_margin(10.0).corner_radius(6.0).show(ui, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(format!("{} · {}: which Harvesta deck each controller deck drives", row.model, row.unit)).strong().color(Color32::WHITE));
            ui.add_space(6.0);
            for s in 0..4usize {
                let used = p.used[s];
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(used, |ui| {
                        ui.add_sized([90.0, 20.0], egui::Label::new(RichText::new(format!("Controller {}", letters[s])).color(label)).halign(egui::Align::Min));
                        arrow(ui, grey);
                        egui::ComboBox::from_id_salt(("deck_pick", &key, s)).width(80.0).selected_text(format!("Deck {}", letters[p.now[s] as usize])).show_ui(ui, |ui| {
                            for d in 0..4u8 {
                                if ui.selectable_label(p.now[s] == d, format!("Deck {}", letters[d as usize])).clicked() {
                                    p.set(s, d);
                                }
                            }
                        });
                    });
                    if !used {
                        ui.label(RichText::new("not used by this unit").color(grey));
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(p.changed(), egui::Button::new("Reset to default")).clicked() {
                    p.reset();
                }
                if ui.add(egui::Button::new(RichText::new("Done").color(Color32::WHITE)).fill(Color32::from_rgb(0x3f, 0x85, 0xf5))).clicked() {
                    done = true;
                }
            });
        });
    });
    if done {
        pick_set(None);
    }
    if p.now != before {
        match &row.pick.as_ref().unwrap().who {
            Who::Map(i) => {
                if let Some(m) = kb.maps.get_mut(*i) {
                    m.deck_map = p.now;
                    kb.save();
                }
            }
            Who::X1(_, idx) => {
                if let Some(pair) = p.x1_pair() {
                    with_x1(|st| {
                        if *idx == 0 {
                            st.settings.first = pair;
                        } else {
                            st.settings.second = pair;
                        }
                        st.save_settings();
                    });
                }
            }
        }
    }
}

/// The note under the table (U3): says the controller is not known, offers the learn flow it already has, or "Not now".
/// Returns true when "Set up by learning…" was clicked.
fn note_line(ui: &mut Ui, rows: &[TableRow]) -> bool {
    let Some(key) = note_get() else { return false };
    if !rows.iter().any(|r| row_key(r) == key && matches!(r.compat, Some(crate::controller_check::Compat::Supported | crate::controller_check::Compat::Unrecognised))) {
        note_set(None);
        return false;
    }
    let mut learn = false;
    egui::Frame::new().fill(Color32::from_rgb(0x26, 0x26, 0x26)).inner_margin(8.0).corner_radius(4.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Harvesta does not know this controller yet. You can still use it: set it up by learning.").color(Color32::WHITE));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Set up by learning…").clicked() {
                learn = true;
                note_set(None);
            }
            if ui.button("Not now").clicked() {
                note_set(None);
            }
        });
    });
    ui.add_space(4.0);
    learn
}

/// The badge's icon (drawn: the UI font has no check or half-circle glyph) and its words.
fn badge(p: &egui::Painter, cr: egui::Rect, c: crate::controller_check::Compat, line2: &str, dim: Color32) {
    use crate::controller_check::Compat;
    let (word, col) = match c {
        Compat::Ready => ("Ready", Color32::from_rgb(0x6f, 0xcf, 0x8f)),
        Compat::Supported => ("Set up by learning", Color32::from_rgb(0xe6, 0xb4, 0x50)),
        Compat::Unrecognised => ("Not recognised", Color32::from_rgb(0xb4, 0xb4, 0xb4)),
    };
    let g1 = p.layout_no_wrap(word.to_string(), egui::FontId::proportional(11.5), col);
    let mut job = egui::text::LayoutJob::single_section(line2.to_string(), egui::TextFormat::simple(egui::FontId::proportional(10.5), dim));
    job.wrap.max_width = cr.width();
    job.halign = egui::Align::Center;
    let g2 = p.layout_job(job);
    let total = g1.size().y + 2.0 + g2.size().y;
    let top = cr.center().y - total / 2.0;
    let w = 12.0 + 4.0 + g1.size().x;
    let x0 = (cr.center().x - w / 2.0).max(cr.left());
    let ic = egui::pos2(x0 + 6.0, top + g1.size().y / 2.0);
    let st = egui::Stroke::new(1.4, col);
    match c {
        Compat::Ready => {
            p.line_segment([ic + egui::vec2(-4.5, 0.5), ic + egui::vec2(-1.5, 3.5)], egui::Stroke::new(1.8, col));
            p.line_segment([ic + egui::vec2(-1.5, 3.5), ic + egui::vec2(4.5, -3.5)], egui::Stroke::new(1.8, col));
        }
        Compat::Supported => {
            p.circle_stroke(ic, 5.0, st);
            // the left half filled
            let pts: Vec<egui::Pos2> = (0..=12).map(|k| {
                let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 12.0;
                ic + egui::vec2(a.cos(), -a.sin()) * 5.0
            }).collect();
            p.add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
        }
        Compat::Unrecognised => {
            p.circle_stroke(ic, 5.0, st);
            p.line_segment([ic + egui::vec2(-2.5, 0.0), ic + egui::vec2(2.5, 0.0)], st);
        }
    }
    p.galley(egui::pos2(x0 + 16.0, top), g1, col);
    p.galley(egui::pos2(cr.center().x, top + 13.5), g2, dim);
}

/// The curated driver entry for a controller's name (index into `driver_links::LINKS`).
fn link_of(name: &str) -> Option<usize> {
    let l = crate::driver_links::find(name)?;
    crate::driver_links::LINKS.iter().position(|x| std::ptr::eq(x, l))
}

/// HV-282 (user: A2, B1, C1 on the Design board): what the driver line under the table shows.
#[derive(Clone, Debug, PartialEq)]
pub enum DrvUi {
    Idle,
    /// "Download <file> (<size>) from <host>?": nothing is fetched until the user says so.
    Confirm { link: usize, file: String, size: u64, host: String, page: String },
    Busy { file: String, done: u64, total: u64 },
    Saved { file: String, size: u64, path: std::path::PathBuf },
    Failed(String),
}

static DRV: std::sync::Mutex<DrvUi> = std::sync::Mutex::new(DrvUi::Idle);

fn drv_get() -> DrvUi {
    DRV.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn drv_set(v: DrvUi) {
    *DRV.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// The link in a Driver cell: "Download driver…" where the entry has one exact file, else "Get driver ↗" (the maker's page).
/// (the words, whether a drawn "↗" follows: the UI font has no arrow glyph)
fn link_text(l: &crate::driver_links::DriverLink) -> (&'static str, bool) {
    if crate::driver_links::ask(l).is_some() || crate::shotstate::SHOT_EXACT_FILE.load(std::sync::atomic::Ordering::Relaxed) { ("Download driver…", false) } else { ("Get driver", true) }
}

/// The user clicked a driver link: a page opens in the browser, a file asks first.
fn link_clicked(ctx: &egui::Context, i: usize) {
    let l = &crate::driver_links::LINKS[i];
    match crate::driver_links::ask(l) {
        Some(a) => drv_set(DrvUi::Confirm { link: i, file: a.file, size: a.size, host: a.from, page: l.page.to_string() }),
        None => ctx.open_url(egui::OpenUrl::new_tab(l.page)),
    }
}

/// The confirmed download, off the UI thread; the result lands in `DRV`.
fn start_download(ctx: &egui::Context, i: usize, file: String, size: u64) {
    let l = &crate::driver_links::LINKS[i];
    drv_set(DrvUi::Busy { file: file.clone(), done: 0, total: size });
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let f2 = file.clone();
        let c2 = ctx.clone();
        let r = crate::driver_links::fetch(l, &crate::driver_links::drivers_dir(), true, &mut |done| {
            drv_set(DrvUi::Busy { file: f2.clone(), done, total: size });
            c2.request_repaint();
        });
        drv_set(match r {
            Ok(path) => DrvUi::Saved { file, size, path },
            Err(e) => DrvUi::Failed(e),
        });
        ctx.request_repaint();
    });
}

/// The inline line under the table (B1 the confirm line, C1 the result).
fn drv_line(ui: &mut Ui) {
    let st = drv_get();
    if st == DrvUi::Idle {
        return;
    }
    // DRV-006: one decimal in MB ("38.2 MB"), as the board writes it
    let size = |b: u64| if b >= 1 << 30 { crate::ui_firstrun::size_text(b) } else { format!("{:.1} MB", b as f64 / (1u64 << 20) as f64) };
    egui::Frame::new().fill(Color32::from_rgb(0x26, 0x26, 0x26)).inner_margin(8.0).corner_radius(4.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        match st {
            DrvUi::Idle => {}
            DrvUi::Confirm { link, file, size: sz, host, page } => {
                ui.label(RichText::new(format!("Download {file} ({}) from {host}?", size(sz))).strong().color(Color32::WHITE));
                ui.label(RichText::new("It is saved to the drivers folder. Harvesta does not run it.").small().color(TEXT_DIM));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Download").clicked() {
                        start_download(ui.ctx(), link, file.clone(), sz);
                    }
                    if ui.button("Open maker's page instead").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(page.clone()));
                        drv_set(DrvUi::Idle);
                    }
                    if ui.button("Cancel").clicked() {
                        drv_set(DrvUi::Idle);
                    }
                });
            }
            DrvUi::Busy { file, done, total } => {
                ui.label(RichText::new(format!("Downloading {file}… {} of {}", size(done), size(total))).color(Color32::WHITE));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            }
            DrvUi::Saved { file, size: sz, path } => {
                ui.label(RichText::new(format!("Saved {file} ({}) to …\\Harvesta\\drivers\\", size(sz))).strong().color(Color32::WHITE));
                ui.label(RichText::new("Harvesta has not run it and never will. Open the folder and run it yourself if you want it.").small().color(TEXT_DIM));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open folder").clicked() {
                        let _ = std::process::Command::new("explorer").arg(path.parent().unwrap_or(&path)).spawn();
                    }
                    if ui.button("Copy path").clicked() {
                        ui.ctx().copy_text(path.to_string_lossy().into_owned());
                    }
                    if ui.button("Done").clicked() {
                        drv_set(DrvUi::Idle);
                    }
                });
            }
            DrvUi::Failed(e) => {
                ui.add(egui::Label::new(RichText::new(format!("The driver was not downloaded: {e}")).color(Color32::from_rgb(0xf2, 0x8b, 0x82))).wrap());
                if ui.button("Done").clicked() {
                    drv_set(DrvUi::Idle);
                }
            }
        }
    });
    ui.add_space(4.0);
}

/// The X1 driver's version for the table: read when the table first draws (and again no sooner than every 10 s while it
/// was not found), never per frame.
fn driver_version_cached() -> Option<String> {
    match crate::shotstate::SHOT_X1.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {}
        3 => return None,
        _ => return Some("3.4.1".into()),
    }
    static CACHE: std::sync::Mutex<Option<(Option<String>, std::time::Instant)>> = std::sync::Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let stale = c.as_ref().is_none_or(|(v, t)| v.is_none() && t.elapsed().as_secs() >= 10);
    if stale {
        *c = Some((crate::x1::driver_version(), std::time::Instant::now()));
    }
    c.as_ref().and_then(|(v, _)| v.clone())
}

/// The table's columns: Unit, Status, Driver and the edit icon keep their width; the Controller column takes what is left and is the
/// one that shrinks first (down to its minimum; below that the table scrolls sideways inside its box).
/// HV-286 (user: W2) added the Decks column after Status.
const COL_MIN: [f32; 6] = [96.0, 150.0, 88.0, 66.0, 106.0, 34.0];
const COL_SHARE: [f32; 6] = [0.24, 0.22, 0.20, 0.12, 0.14, 0.08];
const ROW_H: f32 = 44.0;

/// The widths of Controller / Unit and serial / Status / Driver version / edit for a table `avail` px wide: shares of the
/// width, so all five show at the default Preferences size (text wraps); below the minimums the table scrolls sideways.
pub fn col_widths(avail: f32) -> [f32; 6] {
    let min: f32 = COL_MIN.iter().sum();
    if avail <= min {
        return COL_MIN;
    }
    // the minimums plus the spare width in proportion to the shares
    std::array::from_fn(|i| COL_MIN[i] + (avail - min) * COL_SHARE[i])
}

/// A small pencil, drawn (no font glyph needed).
fn pencil(p: &egui::Painter, r: egui::Rect, c: Color32) {
    let m = r.center();
    p.line_segment([m + egui::vec2(-5.0, 5.0), m + egui::vec2(5.0, -5.0)], egui::Stroke::new(2.5, c));
    p.line_segment([m + egui::vec2(-6.0, 6.0), m + egui::vec2(-3.0, 5.0)], egui::Stroke::new(1.5, c));
}

/// Draws the table; returns (the row whose edit icon was clicked or that was double-clicked, the row right-click "Remove" was picked on).
fn draw_table(ui: &mut Ui, rows: &[TableRow], can_remove: bool) -> (Option<RowEdit>, Option<usize>) {
    let (mut open, mut remove, mut link_hit) = (None, None, None);
    let note = note_get();
    let bg_head = Color32::from_rgb(0x2f, 0x2f, 0x2f);
    let bg_row = Color32::from_rgb(0x22, 0x22, 0x22);
    let line = Color32::from_rgb(0x33, 0x33, 0x33);
    let (txt, dim) = (Color32::from_rgb(0xe6, 0xe6, 0xe6), Color32::from_rgb(0x9a, 0x9a, 0x9a));
    let w = col_widths(ui.available_width()).iter().sum::<f32>();
    let pick_open = pick_get();
    let draw_cells = |ui: &mut Ui, rect: egui::Rect, cells: [&str; 5], color: Color32| {
        let ws = col_widths(rect.width());
        let mut x = rect.left();
        for (i, t) in cells.iter().enumerate() {
            let cr = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(ws[i], rect.height())).shrink2(egui::vec2(10.0, 0.0));
            // painted, not a Label in `put`: that layout is "justified" and spreads wrapped words letter by letter
            let mut job = egui::text::LayoutJob::single_section(t.to_string(), egui::TextFormat::simple(egui::FontId::proportional(12.0), color));
            job.wrap.max_width = cr.width();
            if i == 0 {
                // TBL-015: the Controller name is cut with "…" instead of wrapping
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                job.wrap.overflow_character = Some('\u{2026}');
            }
            job.halign = egui::Align::Center;
            let g = ui.painter().layout_job(job);
            ui.painter().galley(egui::pos2(cr.center().x, cr.center().y - g.size().y / 2.0), g, color);
            x += ws[i];
        }
    };
    egui::ScrollArea::horizontal().id_salt("your_controllers_scroll").auto_shrink([false, true]).show(ui, |ui| {
        let (head, _) = ui.allocate_exact_size(egui::vec2(w, ROW_H), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, bg_head);
        ui.painter().hline(head.x_range(), head.bottom(), egui::Stroke::new(1.0, line));
        draw_cells(ui, head, ["Controller", "Unit and serial", "Status", "Decks", "Driver version"], dim);
        for (i, r) in rows.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), egui::Sense::click());
            let hot = resp.hovered();
            let picked = note.as_deref() == Some(row_key(r).as_str());
            ui.painter().rect_filled(rect, 0.0, if hot || picked { Color32::from_rgb(0x2a, 0x2a, 0x2a) } else { bg_row });
            ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, line));
            draw_cells(ui, rect, [&r.model, &r.unit, if r.compat.is_some() { "" } else { &r.status }, if r.pick.is_some() { "" } else { "—" }, if r.driver == "—" && r.link.is_some() { "" } else { &r.driver }], txt);
            let ws = col_widths(rect.width());
            let mut decks_hit = false;
            if let Some(p) = &r.pick {
                let cr = egui::Rect::from_min_size(egui::pos2(rect.left() + ws[0] + ws[1] + ws[2], rect.top()), egui::vec2(ws[3], ROW_H)).shrink2(egui::vec2(6.0, 0.0));
                let open_here = pick_open.as_deref() == Some(row_key(r).as_str());
                decks_hit = decks_cell(ui, cr, p, open_here, i);
            }
            if let Some(c) = r.compat {
                let sr = egui::Rect::from_min_size(egui::pos2(rect.left() + ws[0] + ws[1], rect.top()), egui::vec2(ws[2], ROW_H)).shrink2(egui::vec2(10.0, 0.0));
                badge(ui.painter(), sr, c, &r.status, txt);
            }
            let ic = egui::Rect::from_min_size(egui::pos2(rect.right() - ws[5], rect.top()), egui::vec2(ws[5], ROW_H));
            let iresp = ui.interact(ic, ui.scope_id().with(("edit", i)), egui::Sense::click()).on_hover_text("Edit this controller (opens its Advanced device setup)");
            pencil(ui.painter(), ic, if iresp.hovered() { Color32::WHITE } else { txt });
            if r.driver == "—" {
                let dr = egui::Rect::from_min_size(egui::pos2(rect.left() + ws[0] + ws[1] + ws[2] + ws[3], rect.top()), egui::vec2(ws[4], ROW_H));
                if let Some(li) = r.link {
                    // A2: the link takes the place of the dash
                    let l = &crate::driver_links::LINKS[li];
                    let lr = ui.interact(dr.shrink2(egui::vec2(4.0, 8.0)), ui.scope_id().with(("drvlink", i)), egui::Sense::click());
                    let c = if lr.hovered() { Color32::WHITE } else { Color32::from_rgb(0x7a, 0xb7, 0xff) };
                    let (words, arrow) = link_text(l);
                    let g = ui.painter().layout(words.to_string(), egui::FontId::proportional(12.0), c, ws[4] - 18.0);
                    let extra = if arrow { 10.0 } else { 0.0 };
                    let at = egui::pos2(dr.center().x - (g.size().x + extra) / 2.0, dr.center().y - g.size().y / 2.0);
                    if lr.hovered() {
                        ui.painter().hline(at.x..=at.x + g.size().x, at.y + g.size().y, egui::Stroke::new(1.0, c));
                    }
                    if arrow {
                        // a small drawn up-right arrow after the words
                        let o = egui::pos2(at.x + g.size().x + 3.0, at.y + g.size().y / 2.0 + 3.0);
                        let st = egui::Stroke::new(1.3, c);
                        ui.painter().line_segment([o, o + egui::vec2(6.0, -6.0)], st);
                        ui.painter().line_segment([o + egui::vec2(1.5, -6.0), o + egui::vec2(6.0, -6.0)], st);
                        ui.painter().line_segment([o + egui::vec2(6.0, -6.0), o + egui::vec2(6.0, -1.5)], st);
                    }
                    ui.painter().galley(at, g, c);
                    let host = l.hosts.first().copied().unwrap_or("the maker");
                    let tip = if crate::driver_links::ask(l).is_some() { format!("Download driver from {host}") } else { format!("Maker's driver page: {host}") };
                    let lr = lr.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if lr.clicked() {
                        link_hit = Some(li);
                    }
                } else {
                    let nr = ui.interact(dr, ui.scope_id().with(("drv", i)), egui::Sense::hover());
                    if crate::shotstate::hdr(8) {
                        // screenshots only (`--shot-state tbl=hover-notread`): the tooltip as it shows with the mouse over the cell
                        egui::Tooltip::for_widget(&nr).show(|ui| ui.label("not read"));
                    } else {
                        nr.on_hover_text("not read");
                    }
                }
            }
            if decks_hit {
                // W2: the Decks drop-down opens (or closes) the picker under the table
                pick_set(if pick_open.as_deref() == Some(row_key(r).as_str()) { None } else { Some(row_key(r)) });
            } else if iresp.clicked() || resp.double_clicked() {
                open = Some(r.edit.clone());
            } else if resp.clicked() && matches!(r.compat, Some(crate::controller_check::Compat::Supported | crate::controller_check::Compat::Unrecognised)) {
                // U3: one click on a controller Harvesta does not know opens the note (a second closes it)
                note_set(if picked { None } else { Some(row_key(r)) });
            }
            if can_remove && matches!(r.edit, RowEdit::Map(_)) {
                resp.context_menu(|ui| {
                    if ui.button("Remove this mapping").clicked() {
                        if let RowEdit::Map(m) = r.edit {
                            remove = Some(m);
                        }
                        ui.close();
                    }
                });
            }
        }
    });
    if let Some(li) = link_hit {
        link_clicked(ui.ctx(), li);
    }
    (open, remove)
}

pub fn top(ui: &mut Ui, kb: &mut KbState) {
    let mut remove: Option<usize> = None;
    let mut edit: Option<usize> = None;
    let mut edit_x1: Option<String> = None;
    if crate::prefs_tidy::panel(ui, "Your controllers", true) {
        let rows = table_rows(&kb.maps, &x1_rows(), driver_version_cached().as_deref(), kb.newdev.seen.as_deref().unwrap_or(&[]));
        let (open, rm) = draw_table(ui, &rows, kb.maps.len() > 1);
        remove = rm;
        drv_line(ui);
        // the note's row, read before the click clears it: a MIDI controller that has a mapping is set up by learning in the controller editor
        // (HV-285); one without keeps the guided set-up
        let noted = note_get().and_then(|k| rows.iter().find(|r| row_key(r) == k).map(|r| r.edit.clone()));
        if note_line(ui, &rows) {
            match noted {
                Some(RowEdit::Map(i)) if kb.maps.get(i).is_some_and(|m| m.is_midi()) => kb.edit_request = Some((i, true)),
                _ => kb.want_guided = true,
            }
        }
        pick_panel(ui, &rows, kb);
        match open {
            // a MIDI controller opens the controller editor (HV-285); the keyboard keeps the Advanced device setup
            Some(RowEdit::Map(i)) if kb.maps.get(i).is_some_and(|m| m.is_midi()) => kb.edit_request = Some((i, false)),
            Some(RowEdit::Map(i)) => edit = Some(i),
            Some(RowEdit::X1(s)) => edit_x1 = Some(s),
            None => {}
        }
    }
    if let Some(serial) = edit_x1 {
        kb.show_keyboard = false;
        kb.add.show_advanced = true;
        // the mapping editor opens on that unit
        with_x1(|st| {
            st.ed.unit = Some(serial);
            st.ed.control = None;
        });
    }
    if let Some(i) = edit {
        kb.sel = i;
        kb.row = None;
        kb.show_keyboard = true;
        kb.add.show_advanced = true;
    }
    if let Some(i) = remove {
        kb.maps.remove(i);
        kb.sel = kb.sel.min(kb.maps.len() - 1);
        kb.row = None;
        kb.save();
    }
    ui.add_space(4.0);
    if !kb.add.open {
        if ui.button("+ Add controller").clicked() {
            kb.add = AddCtl { open: true, step: 1, show_advanced: kb.add.show_advanced, ..Default::default() };
            refresh(&mut kb.add);
        }
        return;
    }
    flow(ui, kb);
}

fn cancel(kb: &mut KbState) {
    take_back(kb);
    kb.add.open = false;
    kb.add.step = 0;
}

/// Remove the mapping step 3 had added.
fn take_back(kb: &mut KbState) {
    if let Some(i) = kb.add.created.take() {
        if i < kb.maps.len() && kb.maps.len() > 1 {
            kb.maps.remove(i);
            kb.sel = kb.sel.min(kb.maps.len() - 1);
            kb.save();
        }
    }
}

fn flow(ui: &mut Ui, kb: &mut KbState) {
    ui.separator();
    ui.label(RichText::new(format!("Add a controller - step {} of 3", kb.add.step)).strong().color(Color32::WHITE));
    match kb.add.step {
        1 => step_pick(ui, kb),
        2 => step_ports(ui, kb),
        _ => step_try(ui, kb),
    }
}

fn step_pick(ui: &mut Ui, kb: &mut KbState) {
    let found = found_inputs(&kb.add.ins, &kb.maps);
    ui.label(RichText::new("Found on this computer").color(grey(186)));
    if found.is_empty() {
        ui.label(RichText::new("No new MIDI controller found. Plug it in, then Look again.").small().color(TEXT_DIM));
    }
    for n in &found {
        ui.radio_value(&mut kb.add.choice, Choice::Found(n.clone()), format!("{n}  (USB MIDI, will learn)"));
    }
    if ui.small_button("Look again").clicked() {
        refresh(&mut kb.add);
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Known controllers").color(grey(186)));
    ui.radio_value(&mut kb.add.choice, Choice::KnownX1, "The built-in controller (it sets itself up when plugged in)");
    ui.radio_value(&mut kb.add.choice, Choice::KnownS4, "Native Instruments Traktor S4 (not tried on hardware: no ready-made mapping yet, it is learned step by step)");
    ui.add_space(4.0);
    ui.label(RichText::new("Something else").color(grey(186)));
    ui.radio_value(&mut kb.add.choice, Choice::Learn, "Learn a MIDI controller step by step");
    ui.radio_value(&mut kb.add.choice, Choice::EmptyMidi, "Empty MIDI mapping");
    ui.radio_value(&mut kb.add.choice, Choice::Keyboard, "Keyboard mapping");
    ui.radio_value(&mut kb.add.choice, Choice::Import, "Import a mapping file (.txt)");
    ui.radio_value(&mut kb.add.choice, Choice::ImportTsi, "Import from a Traktor .tsi");
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            cancel(kb);
            return;
        }
        let ready = kb.add.choice != Choice::Nothing;
        if ui.add_enabled(ready, egui::Button::new("Next")).clicked() {
            next_from_pick(kb);
        }
    });
}

/// Step 1 -> the next step, or the action itself for the choices that need no ports.
fn next_from_pick(kb: &mut KbState) {
    match kb.add.choice.clone() {
        Choice::Found(n) => {
            kb.add.sel_out = matching_output(&n, &kb.add.outs);
            kb.add.sel_in = n;
            kb.add.step = 2;
        }
        Choice::EmptyMidi => {
            kb.add.sel_in = default_port(&kb.add.ins);
            kb.add.sel_out = matching_output(&kb.add.sel_in, &kb.add.outs);
            kb.add.step = 2;
        }
        Choice::KnownX1 => {
            kb.show_keyboard = false;
            kb.add.show_advanced = true;
            kb.add.open = false;
        }
        Choice::Learn | Choice::KnownS4 => {
            kb.want_guided = true;
            kb.add.open = false;
        }
        Choice::Keyboard => {
            kb.maps.push(Mapping::empty("Generic Keyboard"));
            kb.sel = kb.maps.len() - 1;
            kb.row = None;
            kb.save();
            kb.add.open = false;
        }
        Choice::Import => {
            kb.want_import = true;
            kb.add.open = false;
        }
        Choice::ImportTsi => {
            kb.want_tsi = true;
            kb.add.open = false;
        }
        Choice::Nothing => {}
    }
}

fn port_combo(ui: &mut Ui, id: &str, cur: &mut String, names: &[String]) {
    let label = if cur.is_empty() { "None".to_string() } else { cur.clone() };
    egui::ComboBox::from_id_salt(id).width(260.0).selected_text(label).show_ui(ui, |ui| {
        ui.selectable_value(cur, String::new(), "None");
        for n in names {
            ui.selectable_value(cur, n.clone(), n);
        }
    });
}

fn step_ports(ui: &mut Ui, kb: &mut KbState) {
    let (ins, outs) = (kb.add.ins.clone(), kb.add.outs.clone());
    ui.horizontal(|ui| {
        ui.label("Input ");
        port_combo(ui, "add_in", &mut kb.add.sel_in, &ins);
        if !kb.add.sel_in.is_empty() && ins.contains(&kb.add.sel_in) {
            ui.label(RichText::new("(found)").small().color(grey(186)));
        }
    });
    ui.horizontal(|ui| {
        ui.label("Output");
        port_combo(ui, "add_out", &mut kb.add.sel_out, &outs);
        ui.label(RichText::new("(for its lights)").small().color(grey(186)));
    });
    ui.label(RichText::new("Only this device's own ports are used, so other controllers are not disturbed.").small().color(TEXT_DIM));
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            cancel(kb);
            return;
        }
        if ui.button("Back").clicked() {
            kb.add.step = 1;
            return;
        }
        if ui.button("Next").clicked() {
            let name = if matches!(kb.add.choice, Choice::Found(_)) { kb.add.sel_in.clone() } else { String::new() };
            let m = build_mapping(&name, &kb.add.sel_in, &kb.add.sel_out);
            kb.maps.push(m);
            kb.sel = kb.maps.len() - 1;
            kb.row = None;
            kb.add.created = Some(kb.sel);
            kb.save();
            kb.add.step = 3;
        }
    });
}

fn step_try(ui: &mut Ui, kb: &mut KbState) {
    ui.label("Move or press something on the controller.");
    match kb.last_message() {
        Some(t) => ui.label(RichText::new(format!("Heard: {t}")).color(DECK_LIME)),
        None => ui.label(RichText::new("Nothing heard yet.").color(TEXT_DIM)),
    };
    ui.label(RichText::new("This only listens: nothing is sent to the controller or to a mixer. Its controls are assigned in Edit mapping, or by Learn.").small().color(TEXT_DIM));
    ui.horizontal(|ui| {
        if ui.button("Back").clicked() {
            take_back(kb);
            kb.add.step = 2;
            return;
        }
        if ui.button("Done").clicked() {
            kb.add.created = None;
            kb.add.open = false;
            kb.add.step = 0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_port_skips_the_synth_and_is_never_all() {
        assert_eq!(default_port(&names(&["Microsoft GS Wavetable Synth", "Mixtrack Pro FX"])), "Mixtrack Pro FX");
        assert_eq!(default_port(&names(&[])), "");
        assert_eq!(default_port(&names(&["Microsoft GS Wavetable Synth"])), "");
    }

    #[test]
    fn built_mapping_uses_only_its_own_ports() {
        let m = build_mapping("Mixtrack Pro FX", "Mixtrack Pro FX", "");
        assert_eq!(m.name, "Mixtrack Pro FX");
        match m.device {
            Device::Midi { input, output } => {
                assert_eq!(input, Port::Name("Mixtrack Pro FX".into()));
                assert_eq!(output, Port::None);
            }
            _ => panic!("not MIDI"),
        }
        let e = build_mapping("", "", "");
        assert!(matches!(e.device, Device::Midi { input: Port::None, output: Port::None }));
        assert_eq!(e.name, "Generic MIDI");
    }

    #[test]
    fn only_a_device_that_appears_later_is_offered_once() {
        let none: Vec<Mapping> = vec![];
        let seen = names(&["Old"]);
        let now = names(&["Old", "New", "Microsoft GS Wavetable Synth", "Traktor.Kontrol X1 MK1 - 1"]);
        assert_eq!(new_inputs(&seen, &now, &none, &[]), names(&["New"]));
        assert!(new_inputs(&seen, &now, &none, &names(&["New"])).is_empty(), "turned down");
        let used = [build_mapping("New", "New", "")];
        assert!(new_inputs(&seen, &now, &used, &[]).is_empty(), "already set up");
        assert!(new_inputs(&now, &now, &none, &[]).is_empty(), "nothing new");
    }

    fn x1row(w: &str, s: &str, state: &str) -> X1Row {
        X1Row { serial: s.into(), which: w.into(), decks: "A+C".into(), pair: [0, 2], state: state.into() }
    }

    /// HV-281 option B: keyboard first, then each X1 (model, unit and serial, status, driver), then other MIDI; cells as on the board.
    #[test]
    fn the_table_lists_the_keyboard_first_then_each_x1_then_other_midi_with_the_boards_cells() {
        let kbm = Mapping::default_keyboard();
        let midi = build_mapping("Numark Mixtrack Pro FX", "Mixtrack", "");
        let x1 = [x1row("1st controller", "KOQMMTS7", "connected, driving its decks"), x1row("2nd controller", "MX0P8RO2", "not connected (looking for it every second)")];
        let rows = table_rows(&[midi.clone(), kbm.clone()], &x1, Some("3.4.1"), &["Mixtrack".to_string()]);
        let got: Vec<[&str; 4]> = rows.iter().map(|r| [r.model.as_str(), r.unit.as_str(), r.status.as_str(), r.driver.as_str()]).collect();
        assert_eq!(
            got,
            vec![
                ["Computer keyboard", "·", "active", "not needed"],
                ["Traktor Kontrol X1 MK1", "Unit 1 · SN KOQMMTS7", "connected", "3.4.1"],
                ["Traktor Kontrol X1 MK1", "Unit 2 · SN MX0P8RO2", "not connected now", "3.4.1"],
                ["Numark Mixtrack Pro FX", "USB MIDI · no serial", "connected", "—"],
            ]
        );
        // HV-282, DRV-003: the keyboard and the X1 MK1 have no driver link; a listed MIDI controller does (the link shows where the version is not read)
        assert_eq!((rows[0].link, rows[1].link, rows[2].link), (None, None, None));
        assert!(rows[3].link.is_some());
        // HV-283: the keyboard has no badge; the X1 is ready; a listed controller is ready or set up by learning, an unlisted one is not recognised
        use crate::controller_check::Compat;
        assert_eq!((rows[0].compat, rows[1].compat, rows[2].compat), (None, Some(Compat::Ready), Some(Compat::Ready)));
        assert!(matches!(rows[3].compat, Some(Compat::Ready | Compat::Supported)));
        let odd = table_rows(&[build_mapping("Mystery Pad", "Mystery Pad", ""), build_mapping("Reloop Mixon 4", "MIDIIN2 (Reloop Mixon 4)", "")], &[], None, &[]);
        assert_eq!((odd[0].compat, odd[1].compat), (Some(Compat::Unrecognised), Some(Compat::Supported)));
        assert_ne!(row_key(&odd[0]), row_key(&odd[1]));
        // each row opens its own: the keyboard is mapping 1 (the MIDI one comes first in `maps`), the X1 by serial
        assert_eq!(rows[0].edit, RowEdit::Map(1));
        assert_eq!(rows[1].edit, RowEdit::X1("KOQMMTS7".into()));
        assert_eq!(rows[3].edit, RowEdit::Map(0));
        // a driver that could not be read shows the board's dash; a MIDI input not seen is "not connected now"
        let rows = table_rows(&[midi], &x1, None, &[]);
        assert_eq!((rows[1].driver.as_str(), rows[2].status.as_str()), ("—", "not connected now"));
    }


    /// HV-286: the Decks column's picker: an X1 that is the 1st or 2nd controller and a mapping with deck rows have one, the keyboard does not.
    #[test]
    fn the_decks_column_has_a_picker_for_x1_units_and_mappings_with_deck_rows() {
        let mut midi = crate::controllers::mixtrack_pro_fx(Some("Mixtrack Pro FX"), None);
        midi.deck_map = [1, 0, 2, 3];
        let kbm = Mapping::empty("Keyboard");
        let mut x1 = vec![x1row("1st controller", "KOQMMTS7", "connected"), x1row("2nd controller", "MX0P8RO2", "connected"), x1row("Controller", "OTHER", "connected")];
        x1[1].pair = [0, 2];
        let rows = table_rows(&[midi, kbm], &x1, None, &[]);
        let by = |m: &str, u: &str| rows.iter().find(|r| r.model == m && r.unit.contains(u)).unwrap();
        assert!(by("Keyboard", "").pick.is_none());
        assert_eq!(by(X1_MODEL, "KOQMMTS7").pick.as_ref().map(|p| p.now_text()), Some("A+C".to_string()));
        let two = by(X1_MODEL, "MX0P8RO2").pick.as_ref().unwrap();
        assert_eq!((two.now_text(), two.default_text(), two.changed()), ("A+C".to_string(), "B+D".to_string(), true), "N2: the default stays visible");
        assert!(by(X1_MODEL, "OTHER").pick.is_none(), "neither the 1st nor the 2nd: no default pair to show");
        let mx = by("Numark Mixtrack Pro FX", "").pick.as_ref().unwrap();
        assert_eq!((mx.now_text(), mx.changed()), ("B+A".to_string(), true));
    }
    /// HV-281: at the default Preferences panel width (the minimums now sum to 540 px after the HV-289 column widening) all columns fit (no sideways scroll); below the minimums the table scrolls.
    #[test]
    fn the_five_columns_fit_the_default_panel_width() {
        for avail in [545.0_f32, 600.0, 900.0] {
            let w = col_widths(avail);
            assert!((w.iter().sum::<f32>() - avail).abs() < 0.01, "fills {avail}: {w:?}");
            assert!(w.iter().zip(COL_MIN).all(|(a, m)| *a >= m), "{w:?}");
        }
        assert_eq!(col_widths(100.0), COL_MIN, "below the minimums the table scrolls sideways");
    }

    #[test]
    fn output_matches_by_name_only() {
        assert_eq!(matching_output("A", &names(&["B", "A"])), "A");
        assert_eq!(matching_output("A", &names(&["B"])), "");
        assert_eq!(matching_output("", &names(&["B"])), "");
    }

    #[test]
    fn found_list_leaves_out_the_synth_and_ports_already_set_up() {
        let used = build_mapping("Pad", "Pad", "");
        let f = found_inputs(&names(&["Microsoft GS Wavetable Synth", "Pad", "Other"]), &[used, Mapping::default_keyboard()]);
        assert_eq!(f, names(&["Other"]));
    }
}
