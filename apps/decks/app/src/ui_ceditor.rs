//! HV-285: the controller editor. A controller is drawn from a LAYOUT FILE (a picture with a hotspot for every control); clicking a
//! control selects it and the side panel tells its MIDI message, function, Shift function and light, from the controller's mapping.
//! Normal / Shift / Deck 3/4 layers, Change function / Learn / Clear (real: they change the mapping), the twin light of a control pressed
//! on the controller, and a plain control list when there is no picture. Design: the HV-285 board (user, 30 Nov). The picture is a grey
//! placeholder until a maker's or the user's own image is placed.

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, RichText, Sense, Shape, Stroke, Ui, pos2, vec2};

use crate::app::App;
use crate::keyboard::{Assign, Ctl, Io, Mapping, Target};
use crate::midi::{MidiSrc, SrcKind};

const MIXTRACK_LAYOUT: &str = include_str!("../layouts/numark-mixtrack-pro-fx.layout");
pub const MIXTRACK_NAME: &str = "Numark Mixtrack Pro FX";

/// A control pressed on the controller lights its twin for this long (seconds).
pub const TWIN_SECS: f64 = 0.4;

/// One control on the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Hot {
    pub id: String,
    pub round: bool,
    /// x, y, width and height in picture units.
    pub rect: [f32; 4],
    pub target: Target,
    pub ctl: Ctl,
    pub label: String,
    /// What the control does with Shift held.
    pub shift: Option<Ctl>,
    /// The message the control sends on the controller (from the controller's own mapping, see `Layout::bind`).
    pub src: Option<MidiSrc>,
    /// The message of its Shift function.
    pub shift_src: Option<MidiSrc>,
}

/// A controller's layout file.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub name: String,
    pub size: [f32; 2],
    pub picture: String,
    pub hots: Vec<Hot>,
}

/// The control ids of a layout file.
pub fn ctl_by_id(id: &str) -> Option<Ctl> {
    Some(match id {
        "play" => Ctl::PlayPause,
        "cue" => Ctl::Cue,
        "cup" => Ctl::Cup,
        "sync" => Ctl::Sync,
        "pfl" => Ctl::MonitorCue,
        "load" => Ctl::LoadSelected,
        "jogtouch" => Ctl::JogTouch,
        "jog" => Ctl::JogTurn,
        "scratch" => Ctl::JogScratch,
        "pitch" => Ctl::Tempo,
        "bendm" => Ctl::TempoBendDown,
        "bendp" => Ctl::TempoBendUp,
        "keylock" => Ctl::KeyLock,
        "gain" => Ctl::Gain,
        "eqhi" => Ctl::EqHigh,
        "eqmid" => Ctl::EqMid,
        "eqlow" => Ctl::EqLow,
        "filter" => Ctl::Filter,
        "vol" => Ctl::Volume,
        "loop" => Ctl::LoopSet,
        "loopact" => Ctl::LoopActive,
        "loopm" => Ctl::LoopHalve,
        "loopp" => Ctl::LoopDouble,
        "loopin" => Ctl::LoopIn,
        "loopout" => Ctl::LoopOut,
        "xfade" => Ctl::Crossfader,
        "master" => Ctl::MasterVolume,
        "phones" => Ctl::MonitorVolume,
        "mix" => Ctl::MonitorMix,
        "browse" => Ctl::ListSelect,
        "fxon" => Ctl::FxOn,
        "fxwet" => Ctl::FxDryWet,
        "fxknob" => Ctl::FxKnob(0),
        "tap" => Ctl::ClockTap,
        _ => {
            let n: u8 = id.strip_prefix("pad")?.parse().ok()?;
            return (1..=8).contains(&n).then_some(Ctl::Hotcue(n - 1));
        }
    })
}

pub fn target_by_id(id: &str) -> Option<Target> {
    Some(match id {
        "g" => Target::Global,
        "d0" => Target::Deck(0),
        "d1" => Target::Deck(1),
        "d2" => Target::Deck(2),
        "d3" => Target::Deck(3),
        "u0" => Target::FxUnit(0),
        "u1" => Target::FxUnit(1),
        "u2" => Target::FxUnit(2),
        "u3" => Target::FxUnit(3),
        _ => return None,
    })
}

/// Reads a layout file; None when it has no `layout=` / `size=` or a hotspot names a control or target this version does not know.
pub fn parse_layout(text: &str) -> Option<Layout> {
    let (mut name, mut size, mut picture, mut hots) = (None, None, String::new(), Vec::new());
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (k, v) = line.split_once('=')?;
        match k {
            "layout" => name = Some(v.to_string()),
            "size" => {
                let (w, h) = v.split_once(',')?;
                size = Some([w.trim().parse().ok()?, h.trim().parse().ok()?]);
            }
            "picture" => picture = v.to_string(),
            "hot" => {
                let f: Vec<&str> = v.split(',').collect();
                if f.len() != 9 && f.len() != 10 {
                    return None;
                }
                let num = |i: usize| f[i].trim().parse::<f32>().ok();
                hots.push(Hot {
                    id: f[0].to_string(),
                    round: match f[1] {
                        "round" => true,
                        "rect" => false,
                        _ => return None,
                    },
                    rect: [num(2)?, num(3)?, num(4)?, num(5)?],
                    target: target_by_id(f[6])?,
                    ctl: ctl_by_id(f[7])?,
                    label: f[8].to_string(),
                    shift: match f.get(9) {
                        Some(s) => Some(ctl_by_id(s)?),
                        None => None,
                    },
                    src: None,
                    shift_src: None,
                });
            }
            _ => {}
        }
    }
    Some(Layout { name: name?, size: size?, picture, hots })
}

/// The first input row of `map` that does `ctl` on `target` and has a message.
fn role_row(map: &Mapping, ctl: Ctl, target: Target) -> Option<usize> {
    map.rows.iter().position(|a| a.io == Io::In && a.ctl == ctl && a.target == target && a.midi.is_some())
}

impl Layout {
    /// Ties each control to the message it sends, read from the controller's own (factory) mapping: that is the hardware's truth, and what
    /// finds a control's row again after its function was changed.
    pub fn bind(&mut self, factory: &Mapping) {
        for h in &mut self.hots {
            h.src = role_row(factory, h.ctl, h.target).and_then(|i| factory.rows[i].midi);
            h.shift_src = h.shift.and_then(|c| role_row(factory, c, h.target)).and_then(|i| factory.rows[i].midi);
        }
    }

    /// The controls a layer shows: Normal and Shift the layout's; Deck 3/4 the same controls driving decks C and D (their messages are not
    /// known for every unit, so they are learned).
    pub fn shown(&self, layer: Layer) -> Vec<Hot> {
        self.hots
            .iter()
            .map(|h| {
                let mut h = h.clone();
                if layer == Layer::Deck34 {
                    h.target = match h.target {
                        Target::Deck(d) => Target::Deck(d + 2),
                        t => t,
                    };
                    h.src = None;
                    h.shift_src = None;
                }
                h
            })
            .collect()
    }

    /// A list-only layout (no picture) for a mapping that has no layout file: one entry per distinct message of its input rows.
    pub fn from_mapping(map: &Mapping) -> Layout {
        let mut hots: Vec<Hot> = Vec::new();
        for a in map.rows.iter().filter(|a| a.io == Io::In && a.midi.is_some()) {
            if hots.iter().any(|h| h.src == a.midi) {
                continue;
            }
            hots.push(Hot {
                id: format!("row{}", hots.len()),
                round: false,
                rect: [0.0; 4],
                target: a.target,
                ctl: a.ctl,
                label: if a.comment.is_empty() { format!("{} \u{b7} {}", target_text(a.target), a.ctl.name()) } else { a.comment.clone() },
                shift: None,
                src: a.midi,
                shift_src: None,
            });
        }
        Layout { name: map.name.clone(), size: [1.0, 1.0], picture: String::new(), hots }
    }
}

pub fn mixtrack_layout() -> Layout {
    let mut l = parse_layout(MIXTRACK_LAYOUT).expect("the shipped Mixtrack layout file reads");
    l.bind(&crate::controllers::mixtrack_pro_fx(None, None));
    l
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Normal,
    Shift,
    Deck34,
}

/// What the side panel tells about the selected control.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelInfo {
    pub mapped: bool,
    pub message: String,
    pub function: String,
    pub shift: String,
    pub light: String,
}

/// "Note On · channel 1 · note 11", "CC · channel 1 · 8".
pub fn message_text(m: MidiSrc) -> String {
    match m.kind {
        SrcKind::Note => format!("Note On \u{b7} channel {} \u{b7} note {}", m.ch + 1, m.num),
        SrcKind::Cc => format!("CC \u{b7} channel {} \u{b7} {}", m.ch + 1, m.num),
        _ => m.text(),
    }
}

fn target_text(t: Target) -> String {
    match t {
        Target::Deck(d) => format!("Deck {}", d + 1),
        Target::FxUnit(u) => format!("FX unit {}", u + 1),
        _ => "Global".into(),
    }
}

fn function_text(a: &Assign) -> String {
    format!("{} \u{b7} {}", target_text(a.target), a.ctl.name())
}

// ---- what the editor does to the mapping (pure, tested) -----------------------------------------------------------------------------

/// The input row a control stands for: the row on the message it sends, else the row that does its role (a control re-learned on another
/// message keeps its function).
pub fn find_row(map: &Mapping, h: &Hot) -> Option<usize> {
    h.src
        .and_then(|s| map.rows.iter().position(|a| a.io == Io::In && a.midi == Some(s)))
        .or_else(|| role_row(map, h.ctl, h.target))
}

/// The side panel for `h`; on the Shift layer the Shift function is shown as the control's function.
pub fn panel(map: &Mapping, h: &Hot, layer: Layer) -> PanelInfo {
    let shifted = layer == Layer::Shift;
    let row = if shifted {
        h.shift_src.and_then(|s| map.rows.iter().position(|a| a.io == Io::In && a.midi == Some(s)))
    } else {
        find_row(map, h)
    }
    .map(|i| &map.rows[i]);
    let shift = if shifted {
        "\u{2014}".into()
    } else {
        h.shift_src
            .and_then(|s| map.rows.iter().find(|a| a.io == Io::In && a.midi == Some(s)))
            .or_else(|| h.shift.and_then(|c| role_row(map, c, h.target)).map(|i| &map.rows[i]))
            .map(function_text)
            .unwrap_or_else(|| "\u{2014}".into())
    };
    let light = match row.and_then(|a| map.rows.iter().find(|o| o.io == Io::Out && o.ctl == a.ctl && o.target == a.target && o.midi.is_some())) {
        Some(o) => format!("follows {} state", o.ctl.name().to_lowercase()),
        None => "none".into(),
    };
    PanelInfo {
        mapped: row.is_some(),
        message: row.and_then(|a| a.midi).map(message_text).unwrap_or_else(|| "not mapped".into()),
        function: row.map(function_text).unwrap_or_else(|| "\u{2014}".into()),
        shift,
        light,
    }
}

/// Learn: the control sent `src`. Its row(s) move to that message (its function stays); a control with no row gets one that does its role.
pub fn learn(map: &mut Mapping, h: &Hot, src: MidiSrc) {
    match find_row(map, h) {
        Some(i) => {
            let old = map.rows[i].midi;
            for a in map.rows.iter_mut().filter(|a| a.io == Io::In && a.midi == old) {
                crate::ui_controller::learn_into(a, src);
            }
        }
        None => {
            let mut a = Assign::new(h.ctl);
            a.target = h.target;
            crate::ui_controller::learn_into(&mut a, src);
            map.rows.push(a);
        }
    }
}

/// Clear: the control's input row(s) go (its LEDs stay). Returns how many rows went.
pub fn clear(map: &mut Mapping, h: &Hot) -> usize {
    let Some(i) = find_row(map, h) else { return 0 };
    let old = map.rows[i].midi;
    let before = map.rows.len();
    map.rows.retain(|a| !(a.io == Io::In && a.midi == old));
    before - map.rows.len()
}

/// Change function: the control's row(s) do `ctl` instead (its message stays). False when it has no row.
pub fn change_function(map: &mut Mapping, h: &Hot, ctl: Ctl) -> bool {
    let Some(i) = find_row(map, h) else { return false };
    let (old, was) = (map.rows[i].midi, map.rows[i].ctl);
    for a in map.rows.iter_mut().filter(|a| a.io == Io::In && a.midi == old && a.ctl == was) {
        a.ctl = ctl;
        if a.ctl.is_fx() && !matches!(a.target, Target::FxUnit(_)) {
            a.target = Target::FxUnit(0);
        }
    }
    true
}

/// The functions Change function offers for a control on `target`.
pub fn functions_for(target: Target) -> Vec<Ctl> {
    crate::keyboard::all()
        .into_iter()
        .filter(|c| !c.out_only())
        .filter(|c| match target {
            Target::FxUnit(_) => c.is_fx(),
            Target::Deck(_) => c.is_deck() && !c.is_fx(),
            _ => !c.is_deck() && !c.is_fx(),
        })
        .collect()
}

/// The hotspots of `shown` a message `src` lights (the controls that send it).
pub fn twins(map: &Mapping, shown: &[Hot], src: MidiSrc) -> Vec<usize> {
    (0..shown.len()).filter(|&i| shown[i].src == Some(src) || find_row(map, &shown[i]).is_some_and(|r| map.rows[r].midi == Some(src))).collect()
}

/// The editor's state.
#[derive(Clone, Debug)]
pub struct CEditor {
    pub layout: Layout,
    /// The mapping it edits: an index into the Controller Manager's mappings.
    pub map_index: usize,
    pub layer: Layer,
    /// An index into `layout.shown(layer)`.
    pub selected: Option<usize>,
    pub learning: bool,
    /// The list of functions for Change function is open.
    pub picking: bool,
    /// The plain control list instead of the picture.
    pub list: bool,
    /// The last message the controller sent and when (egui time): its twin lights.
    pub last: Option<(MidiSrc, f64)>,
    /// Picture source: false = the maker's image (P1), true = the user's own image (P2) (CED-007/008).
    pub mine: bool,
    /// The user's own image file (read only; the picture is scaled, never changed).
    pub my_image: Option<std::path::PathBuf>,
    my_tex: Option<Tex>,
    /// "Test all controls": every control pressed on the controller is ticked off (CED-015).
    pub test: bool,
    pub seen: Vec<usize>,
    /// "Build my layout..." was pressed: the guided setup opens (CED-019).
    pub want_build: bool,
}

/// A loaded picture (kept alive here; not part of the editor's identity).
#[derive(Clone)]
struct Tex(egui::TextureHandle);
impl std::fmt::Debug for Tex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tex")
    }
}

/// Where the path of the user's own image for mapping `name` is remembered.
fn image_note(name: &str) -> std::path::PathBuf {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    crate::library::data_dir().join("controller-images").join(format!("{safe}.txt"))
}

impl CEditor {
    pub fn new(layout: Layout, map_index: usize) -> CEditor {
        let list = layout.picture.is_empty();
        CEditor { layout, map_index, layer: Layer::Normal, selected: None, learning: false, picking: false, list, last: None, mine: false, my_image: None, my_tex: None, test: false, seen: Vec::new(), want_build: false }
    }
    /// The editor of the Mixtrack Pro FX (the first case) on mapping `map_index`.
    pub fn mixtrack(map_index: usize) -> CEditor {
        CEditor::new(mixtrack_layout(), map_index)
    }
    /// The editor for `map`: its layout file when it has one, else the plain control list.
    pub fn for_mapping(map: &Mapping, map_index: usize) -> CEditor {
        let mut ed = if map.name == MIXTRACK_NAME { CEditor::mixtrack(map_index) } else { CEditor::new(Layout::from_mapping(map), map_index) };
        // the user's own image, if one was chosen before (the path only is kept)
        ed.my_image = std::fs::read_to_string(image_note(&map.name)).ok().map(|t| std::path::PathBuf::from(t.trim())).filter(|p| p.is_file());
        ed
    }
    /// Takes `path` as the user's own image and shows it.
    pub fn set_my_image(&mut self, map_name: &str, path: std::path::PathBuf) {
        let note = image_note(map_name);
        if let Some(d) = note.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(note, path.to_string_lossy().as_bytes());
        self.my_image = Some(path);
        self.my_tex = None;
        self.mine = true;
    }
    fn my_texture(&mut self, ctx: &egui::Context) -> Option<(egui::TextureId, [f32; 2])> {
        if self.my_tex.is_none() {
            let img = image::open(self.my_image.as_ref()?).ok()?.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let c = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            self.my_tex = Some(Tex(ctx.load_texture("hv285-my-image", c, egui::TextureOptions::LINEAR)));
        }
        self.my_tex.as_ref().map(|t| (t.0.id(), t.0.size_vec2().into()))
    }
    pub fn shown(&self) -> Vec<Hot> {
        self.layout.shown(self.layer)
    }
}

// ---- drawing ---------------------------------------------------------------------------------------------------------------------

const WIN: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
const TITLE: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
const EDGE: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
const MUTED: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
const BLUE: Color32 = Color32::from_rgb(0x3f, 0x85, 0xf5);
const DASH: Color32 = Color32::from_rgb(0x7f, 0xb0, 0xff);
const AMBER: Color32 = Color32::from_rgb(0xf0, 0xc8, 0x3c);
const TWIN: Color32 = Color32::from_rgb(0x9b, 0xe0, 0xb4);

fn button(ui: &mut Ui, text: &str, fill: Color32, ink: Color32) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).size(12.0).color(ink)).fill(fill).corner_radius(6.0).min_size(vec2(0.0, 26.0)))
}

fn outline(r: Rect, round: bool) -> Vec<egui::Pos2> {
    if round {
        (0..=48).map(|k| {
            let a = k as f32 / 48.0 * std::f32::consts::TAU;
            r.center() + vec2(a.cos() * r.width() / 2.0, a.sin() * r.height() / 2.0)
        }).collect()
    } else {
        vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()]
    }
}

impl App {
    /// Opens the controller editor on Controller Manager mapping `map_index` (from the table's edit pencil); `learn` starts in learn mode
    /// ("Set up by learning…"): the first control waits for a press.
    pub fn open_controller_editor(&mut self, map_index: usize, learn: bool) {
        let Some(map) = self.kb.maps.get(map_index) else { return };
        let mut ed = CEditor::for_mapping(map, map_index);
        if learn {
            // a controller with no picture or controls yet waits for its first press too (RCG-011)
            if !ed.layout.hots.is_empty() {
                ed.selected = Some(0);
            }
            ed.learning = true;
        }
        self.ceditor = Some(ed);
    }

    /// The editor window, when one is open (or asked for by the table).
    pub fn controller_editor_window(&mut self, ctx: &egui::Context) {
        if let Some((i, learn)) = self.kb.edit_request.take() {
            self.open_controller_editor(i, learn);
        }
        let Some(mut ed) = self.ceditor.take() else { return };
        if self.kb.maps.get(ed.map_index).is_none() {
            return;
        }
        let time = ctx.input(|i| i.time);
        if ed.learning && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ed.learning = false;
        }
        // a control pressed on the controller lights its twin for a moment
        if ed.last.is_some_and(|(_, t)| time - t < TWIN_SECS) {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        let mut open = true;
        let mut changed = false;
        let size = if ed.list { vec2(640.0, 560.0) } else { vec2(1180.0, 650.0) };
        let kb = &mut self.kb;
        egui::Window::new("hv285-controller-editor")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::new().fill(WIN).stroke(Stroke::new(1.0, EDGE)).corner_radius(10.0))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                // the title bar
                let (tr, _) = ui.allocate_exact_size(vec2(size.x, 34.0), Sense::hover());
                ui.painter().rect_filled(tr, CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, TITLE);
                ui.painter().text(tr.center(), Align2::CENTER_CENTER, format!("Controller editor \u{b7} {}", ed.layout.name), egui::FontId::proportional(14.0), MUTED);
                let x = Rect::from_center_size(pos2(tr.right() - 18.0, tr.center().y), vec2(24.0, 24.0));
                if ui.interact(x, ui.scope_id().with("close"), Sense::click()).clicked() {
                    open = false;
                }
                ui.painter().text(x.center(), Align2::CENTER_CENTER, "\u{d7}", egui::FontId::proportional(18.0), MUTED);
                ui.add_space(2.0);
                let map = &mut kb.maps[ed.map_index];
                if ed.list { list_view(ui, &mut ed, map, &mut open, &mut changed, time) } else { picture_view(ui, &mut ed, map, &mut open, &mut changed, time) }
            });
        if changed {
            self.kb.save();
        }
        if ed.want_build {
            // "Build my layout...": the guided setup for a controller Harvesta has no layout for
            self.kb.want_guided = true;
            ed.want_build = false;
        }
        if open {
            self.ceditor = Some(ed);
        }
    }

    /// A message from the controller while the editor is open: Learn takes it for the selected control; otherwise it lights its twin.
    /// Returns true when Learn took it. Called by the MIDI layer with the device's port.
    pub fn editor_midi(&mut self, port: &str, src: MidiSrc, time: f64) -> bool {
        let Some(ed) = self.ceditor.as_mut() else { return false };
        let Some(map) = self.kb.maps.get_mut(ed.map_index) else { return false };
        let from_this_device = matches!(&map.device, crate::keyboard::Device::Midi { input, .. } if input.matches(port));
        if !from_this_device {
            return false;
        }
        if ed.learning {
            let shown = ed.shown();
            if let Some(h) = ed.selected.and_then(|i| shown.get(i)) {
                learn(map, h, src);
                // a control re-learned in the Normal layer is found by its new message from now on
                if let Some(real) = ed.layout.hots.iter_mut().find(|r| r.id == h.id) {
                    if ed.layer != Layer::Deck34 {
                        real.src = Some(src);
                    }
                }
            }
            ed.learning = false;
            self.kb.save();
            return true;
        }
        ed.last = Some((src, time));
        // CED-016: the control pressed on the hardware is selected on the picture; CED-015: in test mode it is ticked off
        let shown = ed.shown();
        if let Some(&i) = twins(map, &shown, src).first() {
            ed.selected = Some(i);
            if ed.test && !ed.seen.contains(&i) {
                ed.seen.push(i);
            }
        }
        false
    }
}

fn panel_ui(ui: &mut Ui, ed: &mut CEditor, map: &mut Mapping, changed: &mut bool) {
    let shown = ed.shown();
    let Some(h) = ed.selected.and_then(|i| shown.get(i)).cloned() else {
        ui.label(RichText::new("Click a control on the picture, or press it on the controller: its twin lights here.").size(12.0).color(MUTED));
        return;
    };
    let info = panel(map, &h, ed.layer);
    ui.label(RichText::new(h.label.clone()).size(13.0).strong().color(Color32::WHITE));
    if ed.learning {
        egui::Frame::new().fill(Color32::from_rgb(0x3b, 0x32, 0x20)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            ui.label(RichText::new("Waiting\u{2026} press the control on the controller. Press Esc to stop.").size(12.0).color(Color32::from_rgb(0xf0, 0xd2, 0x8a)));
        });
        if button(ui, "Cancel", EDGE, TEXT).clicked() {
            ed.learning = false;
        }
        return;
    }
    if info.mapped {
        egui::Frame::new().fill(Color32::from_rgb(0x1d, 0x3b, 0x2a)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(9, 2)).show(ui, |ui| {
            let g = Color32::from_rgb(0x9b, 0xe0, 0xb4);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // the check mark is drawn (the font has no reliable one)
                let (cr, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
                ui.painter().add(Shape::line(vec![cr.left_center() + vec2(1.0, 1.0), cr.center_bottom() + vec2(-0.5, -1.5), cr.right_top() + vec2(-0.5, 1.5)], Stroke::new(1.6, g)));
                ui.label(RichText::new("mapped").size(11.0).color(g));
            });
        });
    }
    for (k, v) in [("Message", &info.message), ("Function", &info.function), ("With Shift", &info.shift), ("Light", &info.light)] {
        ui.horizontal(|ui| {
            ui.add_sized([92.0, 18.0], egui::Label::new(RichText::new(k).size(12.0).color(MUTED)));
            ui.label(RichText::new(v.as_str()).size(12.0).color(TEXT));
        });
    }
    ui.horizontal(|ui| {
        if button(ui, "Change function\u{2026}", EDGE, TEXT).clicked() {
            ed.picking = !ed.picking;
        }
        if button(ui, "Learn", EDGE, TEXT).clicked() {
            ed.learning = true;
            ed.picking = false;
        }
        if button(ui, "Clear", EDGE, TEXT).clicked() {
            *changed |= clear(map, &h) > 0;
            ed.picking = false;
        }
    });
    if ed.picking {
        egui::Frame::new().fill(Color32::from_rgb(0x1c, 0x1c, 0x1c)).corner_radius(6.0).inner_margin(6.0).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(240.0).id_salt("ceditor-functions").show(ui, |ui| {
                for c in functions_for(h.target) {
                    if ui.add(egui::Button::new(RichText::new(c.name()).size(12.0).color(TEXT)).fill(Color32::TRANSPARENT).frame(false)).clicked() {
                        *changed |= change_function(map, &h, c);
                        ed.picking = false;
                    }
                }
            });
        });
    }
}

fn picture_view(ui: &mut Ui, ed: &mut CEditor, map: &mut Mapping, open: &mut bool, changed: &mut bool, time: f64) {
    ui.horizontal_top(|ui| {
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_width(716.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Layer").size(12.0).color(MUTED));
                for (l, name) in [(Layer::Normal, "Normal"), (Layer::Shift, "Shift"), (Layer::Deck34, "Deck 3/4")] {
                    if button(ui, name, if ed.layer == l { BLUE } else { EDGE }, if ed.layer == l { Color32::WHITE } else { TEXT }).clicked() {
                        ed.layer = l;
                        ed.learning = false;
                    }
                }
                ui.add_space(10.0);
                // CED-007/008: the picture source, the maker's or the user's own (the same hotspots on either)
                for (mine, name) in [(false, "Maker image"), (true, "My image")] {
                    if button(ui, name, if ed.mine == mine { BLUE } else { EDGE }, if ed.mine == mine { Color32::WHITE } else { TEXT }).clicked() {
                        ed.mine = mine;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("Press a real control and its twin lights.").size(12.0).color(MUTED));
                });
            });
            // the picture: a striped placeholder with the hotspots on it
            let (pr, _) = ui.allocate_exact_size(vec2(700.0, 480.0), Sense::hover());
            let p = ui.painter_at(pr);
            p.rect_filled(pr, CornerRadius::same(6), Color32::from_rgb(0x1c, 0x1c, 0x1c));
            let mut x = pr.left() - 480.0;
            while x < pr.right() {
                p.line_segment([pos2(x, pr.bottom()), pos2(x + 480.0, pr.top())], Stroke::new(14.0, Color32::from_rgb(0x20, 0x20, 0x20)));
                x += 28.0;
            }
            p.rect_stroke(pr, CornerRadius::same(6), Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
            let own = if ed.mine { ed.my_texture(ui.ctx()) } else { None };
            if let Some((id, [iw, ih])) = own {
                // scaled only, to fit the picture area
                let k = (pr.width() / iw).min(pr.height() / ih);
                let ir = Rect::from_center_size(pr.center(), vec2(iw * k, ih * k));
                p.image(id, ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            } else {
                let text = if ed.mine { "his image \u{b7} his own photo or artwork, scaled only (placeholder)" } else { ed.layout.picture.as_str() };
                p.text(pos2(pr.center().x, pr.top() + pr.height() * 0.48), Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), Color32::from_rgb(0x6a, 0x6a, 0x6a));
            }
            let [sw, sh] = ed.layout.size;
            let shown = ed.shown();
            let lit: Vec<usize> = match ed.last {
                Some((src, t)) if time - t < TWIN_SECS => twins(map, &shown, src),
                _ => Vec::new(),
            };
            let mut clicked = None;
            for (i, h) in shown.iter().enumerate() {
                let r = Rect::from_min_size(pos2(pr.left() + h.rect[0] / sw * pr.width(), pr.top() + h.rect[1] / sh * pr.height()), vec2(h.rect[2] / sw * pr.width(), h.rect[3] / sh * pr.height()));
                let resp = ui.interact(r, ui.scope_id().with(("hot", i)), Sense::click());
                if resp.clicked() {
                    clicked = Some(i);
                }
                let (col, fill) = if ed.selected == Some(i) {
                    let c = if ed.learning { AMBER } else { BLUE };
                    (c, Some(c.gamma_multiply(0.35)))
                } else if lit.contains(&i) {
                    (TWIN, Some(TWIN.gamma_multiply(0.45)))
                } else if ed.test && ed.seen.contains(&i) {
                    (TWIN, None)
                } else if resp.hovered() {
                    (Color32::WHITE, None)
                } else {
                    (DASH, None)
                };
                if let Some(f) = fill {
                    if h.round {
                        p.add(Shape::convex_polygon(outline(r, true), f, Stroke::NONE));
                    } else {
                        p.rect_filled(r, CornerRadius::same(4), f);
                    }
                }
                if ed.selected == Some(i) || lit.contains(&i) || (ed.test && ed.seen.contains(&i)) {
                    p.add(Shape::line(outline(r, h.round), Stroke::new(1.5, col)));
                } else {
                    p.extend(Shape::dashed_line(&outline(r, h.round), Stroke::new(1.5, col), 4.0, 3.0));
                }
            }
            if clicked.is_some() {
                ed.selected = clicked;
                ed.learning = false;
                ed.picking = false;
            }
            if ed.layer == Layer::Deck34 {
                p.text(pr.center_top() + vec2(0.0, 14.0), Align2::CENTER_CENTER, "Deck 3/4: the same controls drive decks C and D; Learn each one.", egui::FontId::proportional(12.0), MUTED);
            }
        });
        ui.vertical(|ui| {
            ui.set_width(400.0);
            egui::Frame::new().fill(Color32::from_rgb(0x22, 0x22, 0x22)).corner_radius(6.0).inner_margin(12.0).show(ui, |ui| {
                ui.set_min_size(vec2(376.0, 470.0));
                ui.set_max_width(376.0);
                panel_ui(ui, ed, map, changed);
            });
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        if button(ui, "Show as list", EDGE, TEXT).clicked() {
            ed.list = true;
        }
        // CED-015: test mode ticks off every control pressed on the controller
        if button(ui, "Test all controls", if ed.test { BLUE } else { EDGE }, if ed.test { Color32::WHITE } else { TEXT }).clicked() {
            ed.test = !ed.test;
            ed.seen.clear();
        }
        if ed.test {
            ui.label(RichText::new(format!("Press each control on the controller: {} of {} seen.", ed.seen.len(), ed.shown().len())).size(12.0).color(MUTED));
        }
        if button(ui, "Add my image\u{2026}", EDGE, TEXT).clicked() {
            add_my_image(ed, map);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(14.0);
            if button(ui, "Close", EDGE, TEXT).clicked() {
                *open = false;
            }
        });
    });
    ui.add_space(8.0);
}

/// "Add my image...": the user picks their own photo or artwork; it is only read and scaled (CED-008/019).
fn add_my_image(ed: &mut CEditor, map: &Mapping) {
    if let Some(p) = rfd::FileDialog::new().set_title("Your own image of this controller").add_filter("Image", &["png", "jpg", "jpeg"]).pick_file() {
        ed.set_my_image(&map.name, p);
        ed.list = false;
    }
}

fn list_view(ui: &mut Ui, ed: &mut CEditor, map: &mut Mapping, open: &mut bool, changed: &mut bool, time: f64) {
    let _ = (changed, time);
    ui.add_space(6.0);
    egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 0)).show(ui, |ui| {
        egui::Frame::new().fill(Color32::from_rgb(0x24, 0x26, 0x2a)).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(588.0);
            ui.label(RichText::new("No picture for this controller. Here are its controls as a list; you can add your own image later.").size(12.0).color(Color32::from_rgb(0xcf, 0xcf, 0xcf)));
        });
        if ed.learning {
            ui.add_space(4.0);
            egui::Frame::new().fill(Color32::from_rgb(0x3b, 0x32, 0x20)).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.set_width(588.0);
                ui.label(RichText::new("Waiting\u{2026} press the control on the controller. Press Esc to stop.").size(12.0).color(Color32::from_rgb(0xf0, 0xd2, 0x8a)));
            });
        }
        // the table: control, message, function
        let shown = ed.shown();
        let wanted = ["d0.play", "d0.cue", "d0.jogtouch", "g.xfade", "g.browse", "d0.pad1"];
        let mut rows: Vec<usize> = wanted.iter().filter_map(|id| shown.iter().position(|h| h.id == *id)).collect();
        if rows.is_empty() {
            rows = (0..shown.len()).take(7).collect();
        }
        ui.add_space(2.0);
        let (hr, _) = ui.allocate_exact_size(vec2(612.0, 30.0), Sense::hover());
        ui.painter().rect_filled(hr, CornerRadius::ZERO, Color32::from_rgb(0x2b, 0x2b, 0x2b));
        for (x, t) in [(10.0, "Control"), (300.0, "Message"), (470.0, "Function")] {
            ui.painter().text(pos2(hr.left() + x, hr.center().y), Align2::LEFT_CENTER, t, egui::FontId::proportional(12.0), MUTED);
        }
        for (n, &i) in rows.iter().enumerate() {
            let (rr, resp) = ui.allocate_exact_size(vec2(612.0, 34.0), Sense::click());
            if resp.clicked() {
                ed.selected = Some(i);
            }
            let sel = ed.selected == Some(i) || (ed.selected.is_none() && n == 0);
            ui.painter().rect_filled(rr, CornerRadius::ZERO, if sel { Color32::from_rgb(0x1d, 0x2b, 0x44) } else { Color32::from_rgb(0x24, 0x24, 0x24) });
            let info = panel(map, &shown[i], Layer::Normal);
            let h = &shown[i];
            for (x, t, c) in [(10.0, h.label.as_str(), TEXT), (300.0, info.message.as_str(), MUTED), (470.0, info.function.as_str(), TEXT)] {
                ui.painter().with_clip_rect(Rect::from_min_size(pos2(rr.left() + x, rr.top()), vec2(if x < 400.0 { 160.0 } else { 140.0 }, 34.0)).expand2(vec2(10.0, 0.0)))
                    .text(pos2(rr.left() + x, rr.center().y), Align2::LEFT_CENTER, t, egui::FontId::proportional(12.0), c);
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if button(ui, "Learn", EDGE, TEXT).clicked() {
                ed.learning = true;
            }
            if button(ui, "Build my layout\u{2026}", EDGE, TEXT).clicked() {
                ed.want_build = true;
                *open = false;
            }
            if button(ui, "Add my image\u{2026}", EDGE, TEXT).clicked() {
                add_my_image(ed, map);
            }
            if !ed.layout.picture.is_empty() && button(ui, "Show picture", EDGE, TEXT).clicked() {
                ed.list = false;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, "Close", EDGE, TEXT).clicked() {
                    *open = false;
                }
            });
        });
    });
    ui.add_space(8.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::mixtrack_pro_fx;
    use crate::midi::MidiSrc;

    fn hot<'a>(l: &'a Layout, id: &str) -> &'a Hot {
        l.hots.iter().find(|h| h.id == id).unwrap()
    }

    #[test]
    fn the_shipped_mixtrack_layout_reads_and_every_control_is_on_the_picture() {
        let l = mixtrack_layout();
        assert_eq!((l.name.as_str(), l.size), ("Numark Mixtrack Pro FX", [1000.0, 686.0]));
        assert_eq!(l.hots.len(), 66);
        let mut ids: Vec<&str> = l.hots.iter().map(|h| h.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), l.hots.len(), "every hotspot has its own id");
        for h in &l.hots {
            let [x, y, w, hh] = h.rect;
            assert!(x >= 0.0 && y >= 0.0 && w > 0.0 && hh > 0.0 && x + w <= l.size[0] && y + hh <= l.size[1], "{} is on the picture", h.id);
        }
    }

    #[test]
    fn a_layout_file_with_an_unknown_control_or_a_missing_size_is_refused() {
        assert!(parse_layout("layout=X\nsize=10,10\nhot=a,rect,0,0,5,5,d0,nonsense,A").is_none());
        assert!(parse_layout("layout=X\nsize=10,10\nhot=a,rect,0,0,5,5,zz,play,A").is_none());
        assert!(parse_layout("layout=X\nhot=a,rect,0,0,5,5,d0,play,A").is_none());
        assert!(parse_layout("layout=X\nsize=10,10\nhot=a,blob,0,0,5,5,d0,play,A").is_none());
        let ok = parse_layout("layout=X\nsize=10,10\nhot=a,round,0,0,5,5,d0,play,Deck 1 play,cue").unwrap();
        assert_eq!((ok.hots[0].ctl, ok.hots[0].shift, ok.hots[0].round), (Ctl::PlayPause, Some(Ctl::Cue), true));
    }

    #[test]
    fn every_hotspot_of_the_mixtrack_layout_is_bound_to_the_message_it_sends_and_has_a_row() {
        let (l, map) = (mixtrack_layout(), mixtrack_pro_fx(None, None));
        let unbound: Vec<&str> = l.hots.iter().filter(|h| h.src.is_none()).map(|h| h.id.as_str()).collect();
        assert!(unbound.is_empty(), "hotspots without a message: {unbound:?}");
        let missing: Vec<&str> = l.hots.iter().filter(|h| !panel(&map, h, Layer::Normal).mapped).map(|h| h.id.as_str()).collect();
        assert!(missing.is_empty(), "hotspots without a mapping row: {missing:?}");
    }

    #[test]
    fn the_panel_tells_the_message_function_shift_and_light_from_the_mapping() {
        let (l, map) = (mixtrack_layout(), mixtrack_pro_fx(None, None));
        let p = panel(&map, hot(&l, "d0.cue"), Layer::Normal);
        // source: reference/mappings/numark-mixtrack-pro-fx-facts.md: Cue D1 = Note, channel 1, 0x01; Shift+Cue = 0x05 (Cue-Play)
        assert_eq!(p.message, "Note On \u{b7} channel 1 \u{b7} note 1");
        assert!(p.mapped);
        assert_eq!(p.function, format!("Deck 1 \u{b7} {}", Ctl::Cue.name()));
        assert_eq!(p.shift, format!("Deck 1 \u{b7} {}", Ctl::Cup.name()));
        assert_eq!(p.light, format!("follows {} state", Ctl::Cue.name().to_lowercase()));
        assert_eq!(panel(&map, hot(&l, "d1.cue"), Layer::Normal).message, "Note On \u{b7} channel 2 \u{b7} note 1");
        let x = panel(&map, hot(&l, "g.xfade"), Layer::Normal);
        assert_eq!(x.message, "CC \u{b7} channel 16 \u{b7} 8");
        assert_eq!(x.shift, "\u{2014}");
        // the Shift layer shows the Shift function (Shift+Cue = Cue-Play, note 5)
        let s = panel(&map, hot(&l, "d0.cue"), Layer::Shift);
        assert_eq!((s.message.as_str(), s.function.as_str()), ("Note On \u{b7} channel 1 \u{b7} note 5", format!("Deck 1 \u{b7} {}", Ctl::Cup.name()).as_str()));
    }

    #[test]
    fn clear_removes_the_control_s_input_rows_and_keeps_its_leds() {
        let (l, mut map) = (mixtrack_layout(), mixtrack_pro_fx(None, None));
        let h = hot(&l, "d0.cue");
        let outs = map.rows.iter().filter(|a| a.io == Io::Out).count();
        assert_eq!(clear(&mut map, h), 1);
        let p = panel(&map, h, Layer::Normal);
        assert!(!p.mapped);
        assert_eq!(p.message, "not mapped");
        assert_eq!(map.rows.iter().filter(|a| a.io == Io::Out).count(), outs, "the LEDs stay");
        assert_eq!(clear(&mut map, h), 0, "nothing left to clear");
        // the pads share a message across their modes: Clear takes all of the pad's rows
        let pad = hot(&l, "d0.pad1");
        let pad_rows = |m: &Mapping| m.rows.iter().filter(|a| a.io == Io::In && a.midi == pad.src).count();
        assert!(pad_rows(&map) > 1, "a pad does a job per pad mode");
        let n = pad_rows(&map);
        assert_eq!(clear(&mut map, pad), n);
        assert_eq!(pad_rows(&map), 0);
    }

    #[test]
    fn change_function_keeps_the_message_and_the_control_is_still_found() {
        let (l, mut map) = (mixtrack_layout(), mixtrack_pro_fx(None, None));
        let h = hot(&l, "d0.cue");
        assert!(change_function(&mut map, h, Ctl::Sync));
        let p = panel(&map, h, Layer::Normal);
        assert_eq!(p.message, "Note On \u{b7} channel 1 \u{b7} note 1", "the message stays");
        assert_eq!(p.function, format!("Deck 1 \u{b7} {}", Ctl::Sync.name()));
        // and the mapping now does it: a press of that note is a Sync
        assert!(map.rows.iter().any(|a| a.io == Io::In && a.midi == Some(MidiSrc::note(0, 1)) && a.ctl == Ctl::Sync));
        assert!(!map.rows.iter().any(|a| a.io == Io::In && a.midi == Some(MidiSrc::note(0, 1)) && a.ctl == Ctl::Cue));
        // a cleared control has no row to change
        let mut m2 = mixtrack_pro_fx(None, None);
        clear(&mut m2, h);
        assert!(!change_function(&mut m2, h, Ctl::Sync));
    }

    #[test]
    fn learn_moves_the_control_to_the_message_it_sent_and_a_cleared_control_gets_a_row_again() {
        let (l, mut map) = (mixtrack_layout(), mixtrack_pro_fx(None, None));
        let h = hot(&l, "d0.cue");
        let new = MidiSrc::note(2, 0x30);
        learn(&mut map, h, new);
        let p = panel(&map, h, Layer::Normal);
        assert_eq!(p.message, "Note On \u{b7} channel 3 \u{b7} note 48");
        assert_eq!(p.function, format!("Deck 1 \u{b7} {}", Ctl::Cue.name()), "the function stays");
        assert!(!map.rows.iter().any(|a| a.io == Io::In && a.midi == Some(MidiSrc::note(0, 1))), "nothing is left on the old message");
        // after Clear the control gets a fresh row that does its role
        clear(&mut map, h);
        learn(&mut map, h, MidiSrc::note(2, 0x31));
        assert_eq!(panel(&map, h, Layer::Normal).message, "Note On \u{b7} channel 3 \u{b7} note 49");
        assert_eq!(panel(&map, h, Layer::Normal).function, format!("Deck 1 \u{b7} {}", Ctl::Cue.name()));
        // a CC learned onto a fader is a fader row
        let v = hot(&l, "d0.vol");
        learn(&mut map, v, MidiSrc::cc(3, 9));
        assert_eq!(panel(&map, v, Layer::Normal).message, "CC \u{b7} channel 4 \u{b7} 9");
    }

    #[test]
    fn the_deck_3_4_layer_shows_the_same_controls_for_decks_c_and_d_and_they_are_learned() {
        let (l, mut map) = (mixtrack_layout(), mixtrack_pro_fx(None, None));
        let shown = l.shown(Layer::Deck34);
        assert_eq!(shown.len(), l.hots.len());
        let play3 = shown.iter().find(|h| h.id == "d0.play").unwrap();
        let play4 = shown.iter().find(|h| h.id == "d1.play").unwrap();
        assert_eq!((play3.target, play4.target), (Target::Deck(2), Target::Deck(3)));
        assert_eq!(shown.iter().find(|h| h.id == "g.xfade").unwrap().target, Target::Global, "global controls stay global");
        // not mapped until learned
        assert!(!panel(&map, play3, Layer::Deck34).mapped);
        learn(&mut map, play3, MidiSrc::note(2, 0x00));
        let p = panel(&map, play3, Layer::Deck34);
        assert_eq!((p.mapped, p.function.as_str()), (true, format!("Deck 3 \u{b7} {}", Ctl::PlayPause.name()).as_str()));
        // deck 1 is untouched
        assert_eq!(panel(&map, hot(&l, "d0.play"), Layer::Normal).message, "Note On \u{b7} channel 1 \u{b7} note 0");
    }

    #[test]
    fn a_control_pressed_on_the_controller_lights_its_twin() {
        let (l, map) = (mixtrack_layout(), mixtrack_pro_fx(None, None));
        let shown = l.shown(Layer::Normal);
        let lit = twins(&map, &shown, MidiSrc::note(1, 0x00));
        assert_eq!(lit.len(), 1);
        assert_eq!(shown[lit[0]].id, "d1.play");
        assert!(twins(&map, &shown, MidiSrc::note(9, 0x7f)).is_empty());
        // a pad's message lights that pad only
        let pad = twins(&map, &shown, MidiSrc::note(4, 0x14));
        assert_eq!(pad.iter().map(|&i| shown[i].id.as_str()).collect::<Vec<_>>(), vec!["d0.pad1"]);
    }

    #[test]
    fn change_function_offers_the_functions_that_fit_the_control() {
        let deck = functions_for(Target::Deck(0));
        assert!(deck.contains(&Ctl::PlayPause) && deck.contains(&Ctl::Sync) && !deck.contains(&Ctl::Crossfader) && !deck.contains(&Ctl::FxOn));
        let global = functions_for(Target::Global);
        assert!(global.contains(&Ctl::Crossfader) && !global.contains(&Ctl::PlayPause));
        let fx = functions_for(Target::FxUnit(0));
        assert!(fx.contains(&Ctl::FxOn) && !fx.contains(&Ctl::PlayPause));
        assert!(!deck.iter().any(|c| c.out_only()));
    }

    #[test]
    fn a_mapping_without_a_layout_file_gets_a_plain_control_list() {
        let map = mixtrack_pro_fx(None, None);
        let l = Layout::from_mapping(&map);
        assert!(l.picture.is_empty());
        let msgs: std::collections::HashSet<_> = map.rows.iter().filter(|a| a.io == Io::In && a.midi.is_some()).map(|a| a.midi).collect();
        assert_eq!(l.hots.len(), msgs.len(), "one entry per distinct message");
        let mut other = map.clone();
        other.name = "Some Pad".into();
        let ed = CEditor::for_mapping(&other, 3);
        assert!(ed.list && ed.map_index == 3 && ed.layout.picture.is_empty());
        let ed = CEditor::for_mapping(&map, 0);
        assert!(!ed.list && !ed.layout.picture.is_empty());
    }
}
