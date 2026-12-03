//! HV-164: the look of the setup guide (reference/design/setup-visual-brief.md): a dimmed app behind a larger, centred window, a step
//! list on the left with an icon and a status dot per step, one big title and one grey line per page, then cards and tiles, and a
//! bottom bar in the same place on every page. This file holds the pieces (cards, tiles, buttons, the page lines) and the window;
//! the pages themselves are in ui_firstrun.rs and ui_rig.rs. Colours are Harvesta's own (design-system-note.md).

use eframe::egui::{self, vec2, Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui};

use crate::firstrun::{State, Step};
use crate::widgets::grey;

pub const ACCENT: Color32 = Color32::from_rgb(0x44, 0x8b, 0xf6);
pub const SELECT: Color32 = Color32::from_rgb(0x25, 0x3b, 0x5b);
pub const PANEL: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
pub const CARD: Color32 = Color32::from_rgb(0x22, 0x22, 0x24);
pub const CARD_HOT: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2e);
pub const EDGE: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3e);
pub const GOOD: Color32 = Color32::from_rgb(0x8c, 0xd0, 0x6c);
pub const WARN: Color32 = Color32::from_rgb(0xf0, 0xa0, 0x30);
pub const DIM: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
/// The height of a button or a row a finger can hit.
pub const TOUCH: f32 = 36.0;
/// The most words a page's line says before the controls (the brief: about 25).
#[cfg(test)]
pub const LINE_WORDS: usize = 25;

/// The one grey line under each page's title. Longer explanations go behind "More about this".
pub fn page_line(step: Step) -> &'static str {
    match step {
        Step::Welcome => "Set up your music, sound and controllers in about ten minutes. Skip anything and change it later.",
        Step::Music => "Pick the folders that hold your music. Harvesta only reads them.",
        Step::Locations => "Harvesta keeps its settings, library data and recordings in one folder.",
        Step::Previous => "Tick the DJ software you used before. Harvesta only reads what it left behind.",
        Step::Hardware => "Tick everything you will play on. This only decides what the next steps show first.",
        Step::Sound => "Pick the sound card you play through. Harvesta suggests one.",
        Step::Mixer => "Choose where the mixing happens: in Harvesta, or on an outside DJ mixer.",
        Step::Fundamentals => "A few basic settings. Each one can be changed later in Preferences.",
        Step::Connect => "Plug your gear in and check it is seen. Then run the pre-gig check.",
        Step::Controllers => "Set up your controller, then move its controls to test them.",
        Step::HeavyJobs => "Big jobs on your whole library. All are off, and each one shows its cost first.",
        Step::Summary => "What was set. Change anything, then finish.",
    }
}

/// The big title of each page.
pub fn page_title(step: Step) -> &'static str {
    match step {
        Step::Welcome => "Welcome to Harvesta",
        Step::Music => "Where is your music?",
        Step::Locations => "Where Harvesta keeps its files",
        Step::Previous => "Other DJ software",
        Step::Hardware => "Your gear",
        Step::Sound => "Your sound card",
        Step::Mixer => "Your mixer",
        Step::Fundamentals => "A few basic settings",
        Step::Connect => "Connect your gear",
        Step::Controllers => "Your controllers",
        Step::HeavyJobs => "Big jobs on your library",
        Step::Summary => "All set",
    }
}

/// A small icon per step.
pub fn step_icon(step: Step) -> Icon {
    match step {
        Step::Welcome => Icon::Star,
        Step::Music => Icon::Note,
        Step::Locations => Icon::Folder,
        Step::Previous => Icon::Swap,
        Step::Hardware => Icon::Pad,
        Step::Sound => Icon::Card,
        Step::Mixer => Icon::Mixer,
        Step::Fundamentals => Icon::Gear,
        Step::Connect => Icon::Plug,
        Step::Controllers => Icon::Dial,
        Step::HeavyJobs => Icon::Jobs,
        Step::Summary => Icon::Check,
    }
}

/// The guide's icons, drawn with the painter (a font may not have the symbols; these always draw).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Icon {
    Star,
    Note,
    Folder,
    Swap,
    Pad,
    Keys,
    Mixer,
    AllInOne,
    Card,
    Gear,
    Plug,
    Dial,
    Jobs,
    Bars,
    Check,
    Plus,
    Refresh,
    Clock,
    Bolt,
    Phones,
    Disc,
    Ask,
    Dash,
    Ring,
    Alert,
}

/// Draws `icon` in a square of side `s` centred at `c`.
pub fn paint_icon(p: &egui::Painter, c: egui::Pos2, s: f32, icon: Icon, col: Color32) {
    use egui::{pos2, Shape};
    let h = s / 2.0;
    let w = (s / 12.0).max(1.4);
    let st = Stroke::new(w, col);
    // a point from unit coordinates (-1..1 on both axes)
    let u = |x: f32, y: f32| pos2(c.x + x * h, c.y + y * h);
    let line = |a: (f32, f32), b: (f32, f32)| Shape::line_segment([u(a.0, a.1), u(b.0, b.1)], st);
    let poly = |v: &[(f32, f32)]| Shape::line(v.iter().map(|q| u(q.0, q.1)).collect(), st);
    let closed = |v: &[(f32, f32)]| Shape::closed_line(v.iter().map(|q| u(q.0, q.1)).collect(), st);
    let ring = |x: f32, y: f32, r: f32| Shape::circle_stroke(u(x, y), r * h, st);
    let dot = |x: f32, y: f32, r: f32| Shape::circle_filled(u(x, y), r * h, col);
    let boxr = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| Shape::rect_stroke(Rect::from_min_max(u(x0, y0), u(x1, y1)), CornerRadius::same((r * h) as u8), st, StrokeKind::Middle);
    let shapes: Vec<Shape> = match icon {
        Icon::Star => vec![closed(&[(0.0, -0.95), (0.28, -0.3), (0.95, -0.25), (0.42, 0.18), (0.6, 0.9), (0.0, 0.5), (-0.6, 0.9), (-0.42, 0.18), (-0.95, -0.25), (-0.28, -0.3)])],
        Icon::Note => vec![dot(-0.35, 0.55, 0.32), line((-0.05, 0.5), (-0.05, -0.8)), poly(&[(-0.05, -0.8), (0.7, -0.5), (0.7, -0.15)])],
        Icon::Folder => vec![poly(&[(-0.85, -0.55), (-0.85, 0.7), (0.85, 0.7), (0.85, -0.4), (0.1, -0.4), (-0.1, -0.7), (-0.85, -0.7), (-0.85, -0.55)])],
        Icon::Swap => vec![line((-0.8, -0.3), (0.8, -0.3)), poly(&[(0.4, -0.7), (0.8, -0.3), (0.4, 0.1)]), line((0.8, 0.45), (-0.8, 0.45)), poly(&[(-0.4, 0.05), (-0.8, 0.45), (-0.4, 0.85)])],
        Icon::Pad => vec![boxr(-0.9, -0.6, 0.9, 0.6, 0.2), ring(-0.4, 0.0, 0.28), dot(0.35, -0.2, 0.14), dot(0.35, 0.22, 0.14), dot(0.65, 0.0, 0.14)],
        Icon::Keys => vec![boxr(-0.9, -0.5, 0.9, 0.5, 0.12), line((-0.55, -0.1), (-0.45, -0.1)), line((-0.15, -0.1), (-0.05, -0.1)), line((0.25, -0.1), (0.35, -0.1)), line((-0.5, 0.25), (0.5, 0.25))],
        Icon::Mixer => vec![line((-0.6, -0.8), (-0.6, 0.8)), line((0.0, -0.8), (0.0, 0.8)), line((0.6, -0.8), (0.6, 0.8)), dot(-0.6, 0.25, 0.22), dot(0.0, -0.3, 0.22), dot(0.6, 0.3, 0.22)],
        Icon::AllInOne => vec![boxr(-0.9, -0.7, 0.9, 0.7, 0.15), ring(-0.4, -0.15, 0.25), line((0.1, -0.5), (0.1, 0.3)), line((0.45, -0.5), (0.45, 0.3)), dot(0.1, 0.0, 0.14), dot(0.45, -0.2, 0.14), line((-0.6, 0.5), (0.7, 0.5))],
        Icon::Card => vec![boxr(-0.9, -0.5, 0.9, 0.5, 0.12), ring(-0.4, 0.0, 0.28), dot(0.35, 0.0, 0.12), dot(0.65, 0.0, 0.12)],
        Icon::Gear => {
            let mut v = vec![ring(0.0, 0.0, 0.42)];
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                v.push(line((a.cos() * 0.62, a.sin() * 0.62), (a.cos() * 0.92, a.sin() * 0.92)));
            }
            v
        }
        Icon::Plug => vec![line((-0.3, -0.9), (-0.3, -0.35)), line((0.3, -0.9), (0.3, -0.35)), poly(&[(-0.6, -0.35), (0.6, -0.35), (0.6, 0.1), (0.0, 0.6), (-0.6, 0.1), (-0.6, -0.35)]), line((0.0, 0.6), (0.0, 0.95))],
        Icon::Dial => vec![ring(0.0, 0.0, 0.8), line((0.0, 0.0), (0.4, -0.45))],
        Icon::Jobs => vec![line((-0.8, -0.55), (0.8, -0.55)), line((-0.8, 0.0), (0.8, 0.0)), line((-0.8, 0.55), (0.3, 0.55))],
        Icon::Bars => vec![
            Shape::rect_filled(Rect::from_min_max(u(-0.8, 0.0), u(-0.45, 0.85)), CornerRadius::ZERO, col),
            Shape::rect_filled(Rect::from_min_max(u(-0.25, -0.6), u(0.1, 0.85)), CornerRadius::ZERO, col),
            Shape::rect_filled(Rect::from_min_max(u(0.3, -0.2), u(0.65, 0.85)), CornerRadius::ZERO, col),
        ],
        Icon::Check => vec![poly(&[(-0.75, 0.05), (-0.25, 0.6), (0.8, -0.6)])],
        Icon::Plus => vec![line((0.0, -0.75), (0.0, 0.75)), line((-0.75, 0.0), (0.75, 0.0))],
        Icon::Refresh => {
            let pts: Vec<egui::Pos2> = (0..=18).map(|k| {
                let a = -0.4 + k as f32 * (std::f32::consts::TAU * 0.78) / 18.0;
                u(a.cos() * 0.7, a.sin() * 0.7)
            }).collect();
            vec![Shape::line(pts, st), poly(&[(0.45, -0.85), (0.72, -0.4), (0.25, -0.3)])]
        }
        Icon::Clock => vec![ring(0.0, 0.0, 0.8), line((0.0, 0.0), (0.0, -0.5)), line((0.0, 0.0), (0.35, 0.2))],
        Icon::Bolt => vec![poly(&[(0.2, -0.95), (-0.5, 0.15), (0.0, 0.15), (-0.2, 0.95), (0.5, -0.2), (0.0, -0.2), (0.2, -0.95)])],
        Icon::Phones => vec![poly(&[(-0.75, 0.15), (-0.75, -0.2), (-0.45, -0.7), (0.45, -0.7), (0.75, -0.2), (0.75, 0.15)]), boxr(-0.95, 0.1, -0.5, 0.8, 0.12), boxr(0.5, 0.1, 0.95, 0.8, 0.12)],
        Icon::Disc => vec![ring(0.0, 0.0, 0.85), ring(0.0, 0.0, 0.3)],
        Icon::Ask => {
            p.text(c, egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(s), col);
            Vec::new()
        }
        Icon::Dash => vec![line((-0.7, 0.0), (0.7, 0.0))],
        Icon::Ring => vec![ring(0.0, 0.0, 0.6)],
        Icon::Alert => vec![closed(&[(0.0, -0.85), (0.9, 0.75), (-0.9, 0.75)]), line((0.0, -0.3), (0.0, 0.25)), dot(0.0, 0.52, 0.07)],
    };
    for sh in shapes {
        p.add(sh);
    }
}

/// An icon as a widget: a square of `s` points.
pub fn icon_label(ui: &mut Ui, icon: Icon, s: f32, col: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(s + 8.0, s + 8.0), Sense::hover());
    paint_icon(ui.painter(), r.center(), s, icon, col);
}

impl Default for Icon {
    fn default() -> Icon {
        Icon::Star
    }
}

pub fn state_colour(s: State) -> Color32 {
    match s {
        State::Done => GOOD,
        State::Attention => WARN,
        State::Skipped => grey(112),
        State::NotDone => grey(70),
    }
}

/// The words of a page line, counted the way a reader would.
#[cfg(test)]
pub fn words(s: &str) -> usize {
    s.split_whitespace().count()
}

fn dot(ui: &Ui, c: egui::Pos2, col: Color32) {
    ui.painter().circle_filled(c, 4.5, col);
}

/// One big title and one short grey line.
pub fn title(ui: &mut Ui, text: &str, line: &str) {
    ui.label(RichText::new(text).size(26.0).strong().color(Color32::WHITE));
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(line).color(grey(150))).wrap());
    ui.add_space(12.0);
}

/// A small heading over a group of cards.
pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text.to_ascii_uppercase()).small().strong().color(grey(130)));
    ui.add_space(2.0);
}

/// A warning: one short line with an icon. It is always shown (never behind a click); the action button, if any, is the caller's.
pub fn warn(ui: &mut Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        icon_label(ui, Icon::Alert, 14.0, WARN);
        ui.label(RichText::new(text).color(WARN));
    });
}

pub fn dim(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(DIM)).wrap());
}

/// Longer explanations: closed unless the user opens them.
pub fn more(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    egui::CollapsingHeader::new(RichText::new("More about this").small().color(grey(150))).show(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(text).color(DIM)).wrap());
    });
}

/// The most output pairs the picture draws (a card with more is drawn with the first eight).
const PICTURE_PAIRS: usize = 8;

/// For each output pair of a card (1/2, 3/4, ...), the role that plays there, if any: a role names the pair by either of its
/// channels (a split cable's cue names only the right one).
pub fn pair_roles(outs: u16, roles: &[(crate::outputs::Pair, &'static str)]) -> Vec<Option<&'static str>> {
    let n = ((outs / 2).max(1) as usize).min(PICTURE_PAIRS);
    (0..n).map(|k| roles.iter().find(|(p, _)| p.iter().flatten().any(|c| (*c as usize) / 2 == k)).map(|(_, r)| *r)).collect()
}

/// A picture of the card's outputs, one box per stereo pair, with the role that plays on it written under it ("Main", "Cue", "Deck 1"):
/// the tone buttons below are read against it (the brief: a button per output, on a picture of the outputs).
pub fn outputs_picture(ui: &mut Ui, outs: u16, roles: &[(crate::outputs::Pair, &'static str)]) {
    let named = pair_roles(outs, roles);
    ui.horizontal_wrapped(|ui| {
        for (k, role) in named.iter().enumerate() {
            ui.vertical(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(74.0, 40.0), Sense::hover());
                let (fill, edge) = if role.is_some() { (SELECT, ACCENT) } else { (CARD, EDGE) };
                ui.painter().rect(r, CornerRadius::same(6), fill, Stroke::new(1.0, edge), StrokeKind::Inside);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("{} / {}", 2 * k + 1, 2 * k + 2), egui::FontId::proportional(14.0), Color32::WHITE);
                ui.label(RichText::new(role.unwrap_or(" ")).small().color(if role.is_some() { Color32::WHITE } else { DIM }));
            });
        }
    });
}

/// The primary button: filled with the accent.
pub fn primary(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    ui.add_enabled(on, egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(if on { ACCENT } else { grey(40) }).min_size(vec2(110.0, TOUCH)))
}

/// A plain button of the same height.
pub fn plain(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(text).min_size(vec2(72.0, TOUCH)))
}

/// A small button inside a card, still a comfortable target.
pub fn small(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(text).min_size(vec2(64.0, 30.0)))
}

/// A row card: an icon on the left, a title and one grey line, and the control on the right (`right_w` wide).
pub fn card(ui: &mut Ui, icon: Icon, title: &str, sub: &str, right_w: f32, right: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, EDGE)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            icon_label(ui, icon, 20.0, ACCENT);
            let left_w = (ui.available_width() - right_w - 12.0).max(80.0);
            ui.allocate_ui_with_layout(vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.label(RichText::new(title).strong().color(Color32::WHITE));
                if !sub.is_empty() {
                    ui.add(egui::Label::new(RichText::new(sub).size(12.5).color(grey(150))).wrap());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| right(ui));
        });
    });
    ui.add_space(6.0);
}

/// A choice among several, as a full-width row with a round mark: the radio button of the guide.
pub fn choice(ui: &mut Ui, on: bool, text: &str, sub: &str) -> egui::Response {
    let h = if sub.is_empty() { TOUCH + 6.0 } else { 56.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let hot = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), if on { SELECT } else if hot { CARD_HOT } else { CARD });
    p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(if on || resp.has_focus() { 2.0 } else { 1.0 }, if on || resp.has_focus() { ACCENT } else { EDGE }), StrokeKind::Inside);
    let c = rect.left_center() + vec2(22.0, 0.0);
    p.circle_stroke(c, 8.0, Stroke::new(1.5, if on { ACCENT } else { grey(130) }));
    if on {
        p.circle_filled(c, 4.5, ACCENT);
    }
    if sub.is_empty() {
        p.text(rect.left_center() + vec2(44.0, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(14.0), Color32::WHITE);
    } else {
        p.text(rect.left_top() + vec2(44.0, 10.0), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(14.0), Color32::WHITE);
        p.text(rect.left_top() + vec2(44.0, 31.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(12.0), grey(150));
    }
    ui.add_space(2.0);
    resp
}

/// What a tile shows besides its title.
#[derive(Default)]
pub struct TileInfo<'a> {
    pub icon: Icon,
    pub title: &'a str,
    pub sub: &'a str,
    /// A pill at the top right ("Recommended").
    pub badge: Option<&'a str>,
    /// A status dot and its word at the bottom ("Connected", "In use").
    pub status: Option<(Color32, &'a str)>,
    /// A tick box at the top right (the tile is one of several that can be picked).
    pub tick: bool,
}

/// A big clickable tile with an icon: picking it is a click, not a reading. Returns the response (`clicked()` toggles).
pub fn tile(ui: &mut Ui, size: egui::Vec2, selected: bool, info: &TileInfo) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hot = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), if selected { SELECT } else if hot { CARD_HOT } else { CARD });
    p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(if selected || resp.has_focus() { 2.0 } else { 1.0 }, if selected || resp.has_focus() { ACCENT } else { EDGE }), StrokeKind::Inside);
    let pad = 12.0;
    paint_icon(p, rect.left_top() + vec2(pad + 13.0, pad + 15.0), 26.0, info.icon, if selected { Color32::WHITE } else { ACCENT });
    if info.tick {
        let b = Rect::from_min_size(rect.right_top() + vec2(-pad - 20.0, pad), vec2(20.0, 20.0));
        p.rect_filled(b, CornerRadius::same(4), if selected { ACCENT } else { Color32::TRANSPARENT });
        p.rect_stroke(b, CornerRadius::same(4), Stroke::new(1.5, if selected { ACCENT } else { grey(120) }), StrokeKind::Inside);
        if selected {
            p.line(vec![b.min + vec2(4.5, 10.5), b.min + vec2(8.5, 14.5), b.min + vec2(15.5, 6.0)], Stroke::new(2.2, Color32::WHITE));
        }
    }
    let text_w = size.x - 2.0 * pad;
    let mut y = rect.top() + pad + 36.0;
    let g = p.layout(info.title.to_string(), egui::FontId::proportional(15.0), Color32::WHITE, text_w);
    let h = g.size().y;
    p.galley(egui::pos2(rect.left() + pad, y), g, Color32::WHITE);
    y += h + 2.0;
    if !info.sub.is_empty() {
        let g = p.layout(info.sub.to_string(), egui::FontId::proportional(12.0), grey(150), text_w);
        p.galley(egui::pos2(rect.left() + pad, y), g, grey(150));
    }
    if let Some(b) = info.badge {
        let g = p.layout(b.to_string(), egui::FontId::proportional(11.0), Color32::WHITE, 200.0);
        let r = Rect::from_min_size(rect.right_top() + vec2(-pad - g.size().x - 14.0, pad), g.size() + vec2(14.0, 6.0));
        if !info.tick {
            p.rect_filled(r, CornerRadius::same(9), ACCENT);
            p.galley(r.min + vec2(7.0, 3.0), g, Color32::WHITE);
        }
    }
    if let Some((col, word)) = info.status {
        dot(ui, rect.left_bottom() + vec2(pad + 4.5, -pad - 5.0), col);
        ui.painter().text(rect.left_bottom() + vec2(pad + 14.0, -pad), egui::Align2::LEFT_BOTTOM, word, egui::FontId::proportional(12.0), grey(170));
    }
    resp
}

/// The tiles of one row: as many as fit, each `min_w` wide at least, filling the width.
pub fn tile_width(ui: &Ui, min_w: f32) -> f32 {
    let avail = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let n = ((avail + gap) / (min_w + gap)).floor().max(1.0);
    ((avail - gap * (n - 1.0)) / n).floor()
}

/// Two or three choices side by side, one picked (Off / Mild / Aggressive; 2 / 4 decks).
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    // in a right-to-left row (a card's control) the first option is drawn last, so it ends up first on the screen
    let order: Vec<&(T, &str)> = if ui.layout().prefer_right_to_left() { options.iter().rev().collect() } else { options.iter().collect() };
    for (v, text) in order {
        let on = *value == *v;
        let b = egui::Button::new(RichText::new(*text).color(if on { Color32::WHITE } else { grey(200) })).fill(if on { ACCENT } else { grey(44) }).min_size(vec2(72.0, 30.0));
        if ui.add(b).clicked() && !on {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// The step list's row: a status dot, an icon and the name.
fn step_row(ui: &mut Ui, w: f32, step: Step, here: bool, st: State) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    let p = ui.painter();
    if here {
        p.rect_filled(rect, CornerRadius::same(6), SELECT);
    } else if resp.hovered() || resp.has_focus() {
        p.rect_filled(rect, CornerRadius::same(6), grey(36));
    }
    if resp.has_focus() {
        p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.5, ACCENT), StrokeKind::Inside);
    }
    dot(ui, rect.left_center() + vec2(14.0, 0.0), state_colour(st));
    let p = ui.painter();
    paint_icon(p, rect.left_center() + vec2(40.0, 0.0), 15.0, step_icon(step), if here { Color32::WHITE } else { grey(150) });
    p.text(rect.left_center() + vec2(54.0, 0.0), egui::Align2::LEFT_CENTER, step.title(), egui::FontId::proportional(14.0), if here { Color32::WHITE } else { grey(200) });
    resp.on_hover_text(st.word_long())
}

/// What the bottom bar asked for.
#[derive(Default, Debug, PartialEq)]
pub struct BarAction {
    pub back: bool,
    pub skip: bool,
    pub next: bool,
    pub finish: bool,
    pub close: bool,
}

/// The bottom bar, the same on every page: Back and Skip on the left, Close, then the primary Next (or Finish) on the right.
pub fn bar(ui: &mut Ui, first: bool, last: bool) -> BarAction {
    let mut a = BarAction::default();
    ui.horizontal(|ui| {
        if !first && plain(ui, "Back").clicked() {
            a.back = true;
        }
        if !last && plain(ui, "Skip").on_hover_text("Leave this step as it is; it stays on the list and can be done later from Help > Set Up Harvesta").clicked() {
            a.skip = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if last {
                a.finish = primary(ui, "Finish", true).clicked();
            } else {
                a.next = primary(ui, "Next", true).clicked();
            }
            a.close = plain(ui, "Close").on_hover_text("Close the guide; it remembers where you were and Help > Set Up Harvesta opens it again").clicked();
        });
    });
    a
}

/// The window's size on a screen of this size (points): large and centred, never bigger than the screen.
pub fn window_size(screen: egui::Vec2) -> egui::Vec2 {
    vec2((screen.x - 48.0).clamp(560.0, 980.0), (screen.y - 48.0).clamp(420.0, 680.0))
}

/// The step list on the left; returns the step the user clicked.
pub fn step_list(ui: &mut Ui, w: f32, now: usize, states: &dyn Fn(Step) -> State) -> Option<usize> {
    let mut go = None;
    ui.allocate_ui_with_layout(vec2(w, ui.available_height()), Layout::top_down(Align::Min), |ui| {
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, s) in crate::firstrun::STEPS.iter().enumerate() {
            if step_row(ui, w, *s, now == i, states(*s)).clicked() {
                go = Some(i);
            }
        }
    });
    go
}

/// The dim behind the guide: the app stays visible but quiet, and takes no clicks. Below every window (a Preferences window the
/// guide opens is above it), above the app's own panels.
pub fn dim_behind(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("guide-dim")).order(egui::Order::Background).fixed_pos(screen.min).interactable(true).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
        ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(190));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text a piece of UI paints in one frame, with nothing clicked.
    fn shown_text(add: impl FnOnce(&mut Ui)) -> String {
        fn walk(s: &egui::epaint::Shape, out: &mut String) {
            match s {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                egui::epaint::Shape::Text(t) => {
                    out.push_str(t.galley.text());
                    out.push('\n');
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(700.0, 500.0));
        let mut add = Some(add);
        let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            if let Some(f) = add.take() {
                f(ui);
            }
        });
        let mut text = String::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut text));
        text
    }

    #[test]
    fn a_warning_is_on_the_page_without_a_click_and_more_about_this_is_closed() {
        let text = shown_text(|ui| {
            warn(ui, "No sound card found yet.");
            more(ui, "A long explanation that stays closed.");
        });
        assert!(text.contains("No sound card found yet."), "{text}");
        assert!(text.contains("More about this"), "{text}");
        assert!(!text.contains("A long explanation"), "the long text is behind the link: {text}");
    }

    /// Every warning the pages show goes through `warn` (always drawn); none is put behind "More about this", a tooltip or a collapsing header.
    #[test]
    fn no_warning_of_any_page_is_behind_a_click() {
        for (file, src) in [("ui_rig.rs", include_str!("ui_rig.rs")), ("ui_firstrun.rs", include_str!("ui_firstrun.rs"))] {
            assert!(!src.contains("CollapsingHeader"), "{file}: only ui_guide::more may collapse");
            let lines: Vec<&str> = src.lines().collect();
            for (i, l) in lines.iter().enumerate() {
                if l.contains("g::warn(") || l.contains("ui_guide::warn(") {
                    assert!(!l.contains("more(") && !l.contains("on_hover_text") && !l.contains("on_disabled_hover_text"), "{file}:{}: a warning behind a click: {l}", i + 1);
                    let before = lines[..i].iter().rev().find(|p| !p.trim().is_empty()).copied().unwrap_or("");
                    assert!(!before.contains("more(") && !before.contains("on_hover_text"), "{file}:{}: a warning inside a hidden block", i + 1);
                }
            }
        }
        // the hidden texts are explanations, not warnings: the colour of a warning is never given to them
        for (file, src) in [("ui_rig.rs", include_str!("ui_rig.rs")), ("ui_firstrun.rs", include_str!("ui_firstrun.rs"))] {
            for (i, l) in src.lines().enumerate() {
                if l.contains("g::more(") {
                    assert!(!l.contains("WARN"), "{file}:{}", i + 1);
                }
            }
        }
    }

    #[test]
    fn the_outputs_picture_names_what_plays_on_each_pair() {
        use crate::outputs::NONE;
        // a four-output card: main on 1/2, the cue on 3/4
        let r = pair_roles(4, &[([Some(0), Some(1)], "Main"), ([Some(2), Some(3)], "Cue")]);
        assert_eq!(r, vec![Some("Main"), Some("Cue")]);
        // a split cable: the cue is the right channel of the main pair
        let r = pair_roles(2, &[([Some(0), Some(1)], "Main"), ([None, Some(1)], "Cue")]);
        assert_eq!(r, vec![Some("Main")], "the first role found for a pair is the one named");
        // an unused role names nothing; an 8-output card has four pairs
        assert_eq!(pair_roles(8, &[(NONE, "Cue")]), vec![None, None, None, None]);
        // a card with no outputs listed is still drawn as one pair; a huge one is cut at eight
        assert_eq!(pair_roles(0, &[]).len(), 1);
        assert_eq!(pair_roles(64, &[]).len(), PICTURE_PAIRS);
        // the picture draws the pair numbers and the role under each
        let text = shown_text(|ui| outputs_picture(ui, 4, &[([Some(0), Some(1)], "Main"), ([Some(2), Some(3)], "Cue")]));
        for t in ["1 / 2", "3 / 4", "Main", "Cue"] {
            assert!(text.contains(t), "{t} in {text}");
        }
    }

    #[test]
    fn every_page_says_at_most_about_25_words_before_the_controls() {
        for s in crate::firstrun::STEPS {
            let n = words(page_line(s));
            assert!(n > 0 && n <= LINE_WORDS, "{}: {n} words: {}", s.title(), page_line(s));
        }
    }

    #[test]
    fn the_page_lines_name_no_hardware_make() {
        for s in crate::firstrun::STEPS {
            let l = page_line(s).to_ascii_lowercase();
            for brand in ["traktor", "native instruments", "pioneer", "allen", "xone", "kontrol", "denon", "numark", "behringer"] {
                assert!(!l.contains(brand), "{}: {l}", s.title());
            }
        }
    }

    #[test]
    fn the_window_fits_the_screen_and_keeps_a_readable_size() {
        let big = window_size(vec2(1920.0, 1080.0));
        assert!(big.x <= 980.0 && big.y <= 680.0 && big.x >= 900.0);
        let small = window_size(vec2(910.0, 512.0));
        assert!(small.x <= 910.0 && small.y <= 512.0, "{small:?}");
    }

    #[test]
    fn each_step_has_its_own_icon() {
        let mut seen = std::collections::BTreeSet::new();
        for s in crate::firstrun::STEPS {
            assert!(seen.insert(step_icon(s)), "{}", s.title());
        }
    }
}
