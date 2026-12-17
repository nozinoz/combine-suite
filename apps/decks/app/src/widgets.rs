//! Hand-drawn controls in the original's colour scheme (Screens/Defines/Colors.qml).

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};

pub fn grey(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}
pub const FX_ORANGE: Color32 = Color32::from_rgb(208, 104, 0);
pub const PLAY_RED: Color32 = Color32::from_rgb(255, 0, 0);
pub const GREEN: Color32 = Color32::from_rgb(20, 195, 13);
/// Active loop colour everywhere (cells, button, loop cue, stripe region): Traktor's lime.
pub const LOOP_GREEN: Color32 = Color32::from_rgb(0xbd, 0xf1, 0x64);
pub const PRELISTEN: Color32 = Color32::from_rgb(223, 178, 30);
/// Kept as a name for the one accent blue (#448bf6, review 7.V2): every lit state uses `DECK_BLUE`.
pub const HOTCUE_BLUE: Color32 = DECK_BLUE;
/// Browser row selection (#253b5b, review 4.V1); it replaces the old #263e68.
pub const SELECT_BLUE: Color32 = Color32::from_rgb(0x25, 0x3b, 0x5b);
/// Deck letter of the tempo master (orange in the reference picture).
pub const LETTER_ORANGE: Color32 = Color32::from_rgb(232, 110, 40);
pub const TEXT: Color32 = Color32::from_rgb(200, 200, 200);
pub const TEXT_DIM: Color32 = Color32::from_rgb(120, 120, 120);

// Deck colours measured from Traktor Pro 4.4.1 (reference/visual/review.md section 1.2).
/// Deck header text.
pub const DECK_TEXT: Color32 = Color32::from_rgb(0xaf, 0xaf, 0xaf);
/// Deck background.
pub const DECK_BG: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1E);
/// Behind the scrolling waveform: darker than the deck, for depth (HV-024, the user's pick over
/// review 1.V6's match of the original's #181818).
pub const WAVE_BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x14);
/// The 1 px line under the deck's track information (HV-024).
pub const DECK_DIVIDER: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
/// SYNC row background (behind the phase meter).
pub const DECK_ROW_BG: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
/// Buttons, and the block under the stripe that holds the transport and the Advanced Panel.
pub const DECK_BLOCK_BG: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const DECK_BTN_HOVER: Color32 = Color32::from_rgb(0x37, 0x37, 0x37);
pub const DECK_BTN_BORDER: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
pub const DECK_BTN_TEXT: Color32 = Color32::from_rgb(0xc0, 0xc0, 0xc0);
/// Loop size labels (1/32 .. 32): Traktor's text peak is #a7a7a7, dimmer than CUE / CUP (HV-076).
pub const DECK_LOOP_TEXT: Color32 = Color32::from_rgb(0xa7, 0xa7, 0xa7);
/// MOVE / CUE / GRID page labels of the Advanced Panel (Traktor #a0a0a0, HV-076).
pub const DECK_PAGE_TEXT: Color32 = Color32::from_rgb(0xa0, 0xa0, 0xa0);
/// Set cue, SYNC on, key lock.
pub const DECK_BLUE: Color32 = Color32::from_rgb(0x44, 0x8b, 0xf6);
/// A lit blue box under the mouse (review P2.8).
pub const DECK_BLUE_HOVER: Color32 = Color32::from_rgb(0x6b, 0xa6, 0xff);
/// FX assign lit for an FX unit in Pattern Player mode (review P2.2); Group and Single are `FX_ORANGE`.
pub const FX_PATTERN_GREEN: Color32 = Color32::from_rgb(0x00, 0xd6, 0x90);
/// Mixer knob ring (#474747) and its lighter value arc.
pub const KNOB_RING: Color32 = Color32::from_rgb(0x47, 0x47, 0x47);
/// Knob body and pointer (Traktor: #3c3c3c, #d9d9d9).
/// Knob labels in Traktor's mixer (GAIN, HI, KEY ...).
pub const MIXER_LABEL: Color32 = Color32::from_rgb(0xa0, 0xa0, 0xa0);
pub const KNOB_BODY: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c);
pub const KNOB_POINTER: Color32 = Color32::from_rgb(0xd9, 0xd9, 0xd9);
pub const KNOB_ARC: Color32 = Color32::from_rgb(0xd0, 0xd0, 0xd0);
/// Loop cue, loop active.
pub const DECK_LIME: Color32 = Color32::from_rgb(0xbd, 0xf1, 0x64);
/// Deck letter of the focused deck.
pub const DECK_FOCUS: Color32 = Color32::from_rgb(0xbf, 0x52, 0x2c);
/// Empty hotcue cell.
pub const DECK_EMPTY_CUE: Color32 = Color32::from_rgb(0x32, 0x32, 0x32);

/// Windows font closest to Traktor's interface face (a semibold grotesque): Segoe UI Semibold.
const UI_FACE_FILE: &str = "seguisb.ttf";
/// Scale that gives the face the cap height of egui's default font at the same size, so every
/// size in the drawing code (set by cap height, `CAP_RATIO` in ui_deck.rs) keeps its meaning.
const UI_FACE_SCALE: f32 = 0.93;

/// Puts the Traktor-like face first in the proportional family; egui's own fonts stay behind it
/// for the symbols the face lacks. Without the font file (not Windows) nothing changes.
pub fn install_ui_font(ctx: &eframe::egui::Context) {
    use eframe::egui::{FontData, FontDefinitions, FontFamily};
    let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let mut defs = FontDefinitions::default();
    // the tempo digits are a regular-weight grotesque (Traktor's Master Clock); Arial is closest
    let mut tempo: Vec<String> = Vec::new();
    if let Ok(bytes) = std::fs::read(dir.join("Fonts").join(TEMPO_FACE_FILE)) {
        defs.font_data.insert("tempo_face".into(), std::sync::Arc::new(FontData::from_owned(bytes)));
        tempo.push("tempo_face".into());
    }
    if let Some(fam) = defs.families.get(&FontFamily::Proportional) {
        tempo.extend(fam.iter().cloned());
    }
    defs.families.insert(FontFamily::Name(TEMPO_FAMILY.into()), tempo);
    if let Ok(bytes) = std::fs::read(dir.join("Fonts").join(UI_FACE_FILE)) {
        let tweak = eframe::egui::epaint::text::FontTweak { scale: UI_FACE_SCALE, ..Default::default() };
        defs.font_data.insert("ui_face".into(), std::sync::Arc::new(FontData::from_owned(bytes).tweak(tweak)));
        if let Some(fam) = defs.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "ui_face".into());
        }
    }
    // the name as a logo (HARVESTA, Helvetica Light): its own family, egui's fonts behind it
    defs.font_data.insert("logo_face".into(), std::sync::Arc::new(FontData::from_static(crate::logo::LOGO_FONT_BYTES)));
    let mut logo: Vec<String> = vec!["logo_face".into()];
    if let Some(fam) = defs.families.get(&FontFamily::Proportional) {
        logo.extend(fam.iter().cloned());
    }
    defs.families.insert(FontFamily::Name(crate::logo::LOGO_FAMILY.into()), logo);
    ctx.set_fonts(defs);
}

/// Family and file of the Master Clock tempo digits.
pub const TEMPO_FAMILY: &str = "tempo";
const TEMPO_FACE_FILE: &str = "arial.ttf";

/// The tempo digits' font at digit height `size` (Arial digits are 0.716 em tall). The family
/// exists once `install_ui_font` has run.
pub fn tempo_font(size: f32) -> FontId {
    FontId::new(size / 0.716, eframe::egui::FontFamily::Name(TEMPO_FAMILY.into()))
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// A flat button. `on` lights it in `color`. Returns the response.
#[allow(dead_code)]
pub fn button(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, color: Color32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let p = ui.painter();
    let fill = if on {
        color
    } else if resp.hovered() {
        grey(56)
    } else {
        grey(40)
    };
    p.rect_filled(rect, CornerRadius::from(2.0), fill);
    if !on {
        p.rect_stroke(rect, CornerRadius::from(2.0), Stroke::new(1.0, grey(52)), StrokeKind::Inside);
    }
    let tc = if on { Color32::BLACK } else { TEXT };
    let size = (rect.height() * 0.45).clamp(9.0, 15.0);
    if let Some(name) = label.strip_prefix('@') {
        draw_icon(ui, rect.center(), size * 0.55, name, tc);
    } else {
        p.text(rect.center(), Align2::CENTER_CENTER, label, font(size), tc);
    }
    resp
}

/// Simple drawn icons (the font's arrow glyphs show up as colour emoji on Windows).
/// Names: play, pause, left, right, rw, ff, jump (to start), bendl, bendr (tempo bend), loop,
/// chevup, chevdown. Header icons (`s` = half height): midi, controller, slash, speaker, gear,
/// tooltip, fullscreen, list and cruise (= loop).
pub fn draw_icon(ui: &Ui, c: Pos2, s: f32, name: &str, col: Color32) {
    let p = ui.painter();
    let tri = |cx: f32, dir: f32| {
        vec![pos2(cx - s * 0.6 * dir, c.y - s), pos2(cx + s * 0.8 * dir, c.y), pos2(cx - s * 0.6 * dir, c.y + s)]
    };
    match name {
        "play" => {
            p.add(Shape::convex_polygon(tri(c.x, 1.0), col, Stroke::NONE));
        }
        "pause" => {
            p.rect_filled(Rect::from_center_size(pos2(c.x - s * 0.45, c.y), vec2(s * 0.5, s * 2.0)), CornerRadius::ZERO, col);
            p.rect_filled(Rect::from_center_size(pos2(c.x + s * 0.45, c.y), vec2(s * 0.5, s * 2.0)), CornerRadius::ZERO, col);
        }
        "right" => {
            p.add(Shape::convex_polygon(tri(c.x, 1.0).iter().map(|q| pos2(q.x, c.y + (q.y - c.y) * 0.8)).collect(), col, Stroke::NONE));
        }
        "left" => {
            p.add(Shape::convex_polygon(tri(c.x, -1.0).iter().map(|q| pos2(q.x, c.y + (q.y - c.y) * 0.8)).collect(), col, Stroke::NONE));
        }
        "ff" => {
            p.add(Shape::convex_polygon(tri(c.x - s * 0.55, 1.0), col, Stroke::NONE));
            p.add(Shape::convex_polygon(tri(c.x + s * 0.55, 1.0), col, Stroke::NONE));
        }
        "rw" => {
            p.add(Shape::convex_polygon(tri(c.x - s * 0.55, -1.0), col, Stroke::NONE));
            p.add(Shape::convex_polygon(tri(c.x + s * 0.55, -1.0), col, Stroke::NONE));
        }
        "jump" => {
            p.rect_filled(Rect::from_center_size(pos2(c.x - s * 0.9, c.y), vec2(s * 0.3, s * 2.0)), CornerRadius::ZERO, col);
            p.add(Shape::convex_polygon(tri(c.x + s * 0.2, -1.0), col, Stroke::NONE));
        }
        "bendl" => {
            p.add(Shape::convex_polygon(tri(c.x - s * 0.3, -1.0).iter().map(|q| pos2(q.x, c.y + (q.y - c.y) * 0.7)).collect(), col, Stroke::NONE));
            p.rect_filled(Rect::from_center_size(pos2(c.x + s * 0.8, c.y), vec2(s * 0.3, s * 1.4)), CornerRadius::ZERO, col);
        }
        "bendr" => {
            p.rect_filled(Rect::from_center_size(pos2(c.x - s * 0.8, c.y), vec2(s * 0.3, s * 1.4)), CornerRadius::ZERO, col);
            p.add(Shape::convex_polygon(tri(c.x + s * 0.3, 1.0).iter().map(|q| pos2(q.x, c.y + (q.y - c.y) * 0.7)).collect(), col, Stroke::NONE));
        }
        "loop" | "cruise" => {
            let r = Rect::from_center_size(c, vec2(s * 3.4, s * 1.8));
            p.rect_stroke(r, CornerRadius::from(s * 0.9), Stroke::new(1.5, col), StrokeKind::Inside);
            let a = pos2(r.right() - s * 0.2, r.bottom());
            p.add(Shape::convex_polygon(vec![pos2(a.x - s * 0.5, a.y - s * 0.45), pos2(a.x - s * 0.5, a.y + s * 0.45), pos2(a.x + s * 0.3, a.y)], col, Stroke::NONE));
        }
        // Header icons: `s` is half the icon's height in px.
        // 5-pin DIN plug: ring and five pins on the upper arc
        "midi" => {
            p.circle_stroke(c, s * 0.9, Stroke::new(1.5, col));
            for k in 0..5 {
                let a = std::f32::consts::PI * k as f32 / 4.0;
                p.circle_filled(pos2(c.x + s * 0.55 * a.cos(), c.y + s * 0.1 - s * 0.55 * a.sin()), s * 0.13, col);
            }
            p.rect_filled(Rect::from_center_size(pos2(c.x, c.y + s * 0.62), vec2(s * 0.5, s * 0.16)), CornerRadius::ZERO, col);
        }
        // controller: a mixer block with three fader slots and caps
        "controller" => {
            let r = Rect::from_center_size(c, vec2(s * 2.2, s * 2.0));
            p.rect_stroke(r, CornerRadius::from(1.0), Stroke::new(1.4, col), StrokeKind::Inside);
            for (k, cap) in [0.35f32, -0.3, 0.1].into_iter().enumerate() {
                let x = r.left() + r.width() * (k as f32 + 0.5) / 3.0;
                p.line_segment([pos2(x, r.top() + s * 0.3), pos2(x, r.bottom() - s * 0.3)], Stroke::new(1.0, col));
                p.rect_filled(Rect::from_center_size(pos2(x, c.y + s * cap), vec2(s * 0.5, s * 0.3)), CornerRadius::ZERO, col);
            }
        }
        // red slash for "not connected"
        "slash" => {
            p.line_segment([pos2(c.x - s * 1.0, c.y + s * 0.9), pos2(c.x + s * 1.0, c.y - s * 0.9)], Stroke::new(1.8, col));
        }
        "speaker" => {
            p.rect_filled(Rect::from_min_max(pos2(c.x - s * 0.55, c.y - s * 0.3), pos2(c.x - s * 0.1, c.y + s * 0.3)), CornerRadius::ZERO, col);
            p.add(Shape::convex_polygon(
                vec![pos2(c.x - s * 0.15, c.y - s * 0.3), pos2(c.x + s * 0.6, c.y - s * 0.95), pos2(c.x + s * 0.6, c.y + s * 0.95), pos2(c.x - s * 0.15, c.y + s * 0.3)],
                col,
                Stroke::NONE,
            ));
        }
        // gear: ring with eight teeth
        "gear" => {
            // Traktor's cog: a 2 px ring with eight square teeth (18 px across at s = 9)
            p.circle_stroke(c, s * 0.6, Stroke::new(s * 0.25, col));
            for k in 0..8 {
                let a = std::f32::consts::TAU * k as f32 / 8.0;
                let (sn, cs) = a.sin_cos();
                p.line_segment([pos2(c.x + cs * s * 0.6, c.y + sn * s * 0.6), pos2(c.x + cs * s * 0.98, c.y + sn * s * 0.98)], Stroke::new(s * 0.3, col));
            }
        }
        // speech bubble with an "i"
        "tooltip" => {
            let r = Rect::from_center_size(pos2(c.x, c.y - s * 0.12), vec2(s * 1.9, s * 1.6));
            p.rect_stroke(r, CornerRadius::from(s * 0.25), Stroke::new(1.8, col), StrokeKind::Inside);
            p.add(Shape::convex_polygon(vec![pos2(c.x - s * 0.3, r.bottom() - 0.5), pos2(c.x + s * 0.3, r.bottom() - 0.5), pos2(c.x, c.y + s * 1.0)], col, Stroke::NONE));
            p.circle_filled(pos2(c.x, r.top() + s * 0.45), s * 0.12, col);
            p.rect_filled(Rect::from_center_size(pos2(c.x, r.center().y + s * 0.22), vec2(s * 0.22, s * 0.65)), CornerRadius::ZERO, col);
        }
        // four corner brackets
        "fullscreen" => {
            let l = s * 0.5;
            let st = Stroke::new(1.8, col);
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let k = pos2(c.x + sx * s * 0.95, c.y + sy * s * 0.95);
                p.line_segment([k, pos2(k.x - sx * l, k.y)], st);
                p.line_segment([k, pos2(k.x, k.y - sy * l)], st);
            }
        }
        // a list: a bar on the left, lines to the right (maximise browser)
        "list" => {
            // Traktor's 16x14 table: a 2 px bar on top, a 3 px column at the left, six 1 px lines
            let (x, y) = (c.x.round(), c.y.round());
            let f = |x0: f32, y0: f32, x1: f32, y1: f32| p.rect_filled(Rect::from_min_max(pos2(x + x0, y + y0), pos2(x + x1, y + y1)), CornerRadius::ZERO, col);
            f(-8.0, -7.0, 8.0, -5.0);
            f(-8.0, -4.0, -5.0, 7.0);
            for k in 0..6 {
                let ly = -4.0 + 2.0 * k as f32;
                f(-4.0, ly, 8.0, ly + 1.0);
            }
        }
        // headphones: a band over two ear cups
        "phones" => {
            let r = s * 1.1;
            let cy = c.y + s * 0.2;
            let pts: Vec<Pos2> = (0..=14)
                .map(|k| {
                    let a = std::f32::consts::PI * (1.0 + k as f32 / 14.0);
                    pos2(c.x + r * a.cos(), cy + r * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(1.6, col)));
            for sgn in [-1.0f32, 1.0] {
                p.rect_filled(Rect::from_center_size(pos2(c.x + sgn * r, cy + s * 0.35), vec2(s * 0.6, s * 1.0)), CornerRadius::from(1.0), col);
            }
        }
        // the mixer's cue icon at Traktor's size: 16 px, a 2 px band over two filled 5 x 7 ear cups
        "cue" => {
            let (x, y) = (c.x.round() - 1.0, c.y.round());
            let pts: Vec<Pos2> = (0..=16)
                .map(|k| {
                    let a = std::f32::consts::PI * (1.0 + k as f32 / 16.0);
                    pos2(x + 7.0 * a.cos(), y + 7.0 * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(2.0, col)));
            for sgn in [-1.0f32, 1.0] {
                let (x0, x1) = if sgn < 0.0 { (-8.0, -3.0) } else { (3.0, 8.0) };
                p.line_segment([pos2(x + sgn * 7.0, y), pos2(x + sgn * 7.0, y + 3.0)], Stroke::new(2.0, col));
                p.rect_filled(Rect::from_min_max(pos2(x + x0, y + 1.0), pos2(x + x1, y + 8.0)), CornerRadius::from(1.0), col);
            }
        }
        "chevup" | "chevdown" => {
            let k = if name == "chevup" { -1.0 } else { 1.0 };
            p.add(Shape::line(vec![pos2(c.x - s, c.y - s * 0.4 * k), pos2(c.x, c.y + s * 0.4 * k), pos2(c.x + s, c.y - s * 0.4 * k)], Stroke::new(1.5, col)));
        }
        // thin ‹ › chevrons (Traktor's arrow buttons beside the loop size and the key lock)
        "chevleft" | "chevright" => {
            let k = if name == "chevleft" { -1.0 } else { 1.0 };
            let (w, h) = (s * 0.35, s * 0.7);
            p.add(Shape::line(vec![pos2(c.x - w * k, c.y - h), pos2(c.x + w * k, c.y), pos2(c.x - w * k, c.y + h)], Stroke::new(1.2, col)));
        }
        // the compact loop size control's arrows: 6 px wide, 9 px tall, 2 px stroke (Traktor 4.4.1)
        "loopleft" | "loopright" => {
            let k = if name == "loopleft" { -1.0 } else { 1.0 };
            p.add(Shape::line(vec![pos2(c.x - 2.75 * k, c.y - 4.5), pos2(c.x + 2.75 * k, c.y), pos2(c.x - 2.75 * k, c.y + 4.5)], Stroke::new(2.0, col)));
        }
        _ => {}
    }
}

// ---- mouse controls (manual 4938-4976) -------------------------------------------------------

/// Global Settings > Show value when over control (UltraControl.ShowValue = 1).
static SHOW_VALUES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub fn set_show_values(on: bool) {
    SHOW_VALUES.store(on, std::sync::atomic::Ordering::Relaxed);
}
pub fn show_values() -> bool {
    SHOW_VALUES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Sensitivity of a control's + and - buttons, chosen per control with a right-click on them
/// (manual 4950-4961).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sens {
    Min,
    Fine,
    Default,
    Coarse,
    Switch,
}
pub const SENS: [Sens; 5] = [Sens::Min, Sens::Fine, Sens::Default, Sens::Coarse, Sens::Switch];
impl Sens {
    pub fn name(self) -> &'static str {
        match self {
            Sens::Min => "Min",
            Sens::Fine => "Fine",
            Sens::Default => "Default",
            Sens::Coarse => "Coarse",
            Sens::Switch => "Switch",
        }
    }
    /// Step as a part of the control's whole travel (**estimated**).
    pub fn step(self) -> f32 {
        match self {
            Sens::Min => 0.002,
            Sens::Fine => 0.01,
            Sens::Default => 0.025,
            Sens::Coarse => 0.1,
            Sens::Switch => 1.0,
        }
    }
}

/// One + (dir 1) or - (dir -1) step. Switch jumps between minimum, default and maximum.
pub fn step_value(v: f32, lo: f32, hi: f32, default: f32, sens: Sens, dir: f32) -> f32 {
    if sens == Sens::Switch {
        let stops = [lo, default, hi];
        let eps = (hi - lo) * 1e-4;
        return if dir > 0.0 {
            stops.iter().copied().find(|&s| s > v + eps).unwrap_or(hi)
        } else {
            stops.iter().rev().copied().find(|&s| s < v - eps).unwrap_or(lo)
        };
    }
    (v + dir * sens.step() * (hi - lo)).clamp(lo, hi)
}

/// Hover + / - buttons, mouse wheel steps and the right-click-hold "jump to value" gesture for a
/// knob or fader. `buttons` are the - and + places, `up_more` says dragging up raises the value.
/// Returns the grey pointer's value while the right button is held.
pub fn mouse_extras(ui: &mut Ui, id: eframe::egui::Id, ctl: Rect, buttons: [Rect; 2], value: &mut f32, lo: f32, hi: f32, default: f32, up_more: bool) -> Option<f32> {
    let sens_id = id.with("sens");
    let sens: Sens = ui.data(|d| d.get_temp(sens_id)).unwrap_or(Sens::Default);
    let zone = ctl.union(buttons[0]).union(buttons[1]);
    let over = ui.rect_contains_pointer(zone);
    let jump_id = id.with("jump");
    let mut grey: Option<f32> = ui.data(|d| d.get_temp(jump_id));
    let (sec_down, sec_pressed, prim_pressed, delta) = ui.input(|i| (i.pointer.secondary_down(), i.pointer.secondary_pressed(), i.pointer.primary_pressed(), i.pointer.delta()));
    // right-click and hold: a grey pointer to turn; a left click meanwhile sets the value there
    if grey.is_none() && sec_pressed && ui.rect_contains_pointer(ctl) {
        grey = Some(*value);
    }
    if let Some(g) = grey.as_mut() {
        if sec_down {
            let k = (hi - lo) / 150.0;
            *g = (*g + if up_more { -delta.y } else { delta.y } * k + delta.x * k * 0.4).clamp(lo, hi);
            if prim_pressed {
                *value = *g;
            }
        } else {
            grey = None;
        }
    }
    ui.data_mut(|d| match grey {
        Some(g) => {
            d.insert_temp(jump_id, g);
        }
        None => d.remove::<f32>(jump_id),
    });
    if over && grey.is_none() {
        // mouse wheel: one step per notch
        let wheel: f32 = ui.input(|i| {
            i.events.iter().map(|e| if let eframe::egui::Event::MouseWheel { delta, .. } = e { delta.y } else { 0.0 }).sum()
        });
        if wheel != 0.0 {
            *value = step_value(*value, lo, hi, default, sens, wheel.signum());
        }
        for (i, r) in buttons.iter().enumerate() {
            let resp = ui.interact(*r, id.with(("pm", i)), Sense::click());
            let p = ui.painter();
            p.rect_filled(*r, CornerRadius::from(1.0), if resp.hovered() { grey_c(90) } else { grey_c(52) });
            let c = r.center();
            let s = (r.width().min(r.height()) * 0.3).max(2.0);
            p.line_segment([c - vec2(s, 0.0), c + vec2(s, 0.0)], Stroke::new(1.2, TEXT));
            if i == 1 {
                p.line_segment([c - vec2(0.0, s), c + vec2(0.0, s)], Stroke::new(1.2, TEXT));
            }
            if resp.clicked() {
                *value = step_value(*value, lo, hi, default, sens, if i == 1 { 1.0 } else { -1.0 });
            }
            eframe::egui::Popup::context_menu(&resp).show(|ui| {
                ui.label("Sensitivity");
                for s in SENS {
                    if ui.selectable_label(sens == s, s.name()).clicked() {
                        ui.data_mut(|d| d.insert_temp(sens_id, s));
                    }
                }
            });
        }
    }
    grey
}
fn grey_c(v: u8) -> Color32 {
    grey(v)
}

/// A control's value shown over it while the mouse is on it (Show value when over control),
/// or as its tooltip when that is off. A knob with a label shows the value in the label's place
/// (Traktor, review 2.V8); a control without one gets a small box above it.
pub trait ValueTip {
    fn value_tip(self, text: impl Into<String>) -> Self;
}
/// A value tip's text splits into the value (its first line: it goes in the label's place or the small box) and an
/// explanation (the rest): the explanation is a wrapped tooltip, never one long line in a place made for a value.
pub fn split_value_tip(text: &str) -> (String, Option<String>) {
    match text.split_once('\n') {
        Some((v, rest)) if !rest.trim().is_empty() => (v.trim().to_string(), Some(rest.trim().to_string())),
        _ => (text.trim().to_string(), None),
    }
}

/// The widest an explanation tooltip gets, in points; it wraps at this width and egui keeps it inside the window.
pub const TIP_WIDE: f32 = 260.0;

impl ValueTip for Response {
    fn value_tip(self, text: impl Into<String>) -> Response {
        let text: String = text.into();
        let (value, more) = split_value_tip(&text);
        let explain = |r: Response, more: Option<String>| match more {
            Some(m) => r.on_hover_ui(|ui| {
                ui.set_max_width(TIP_WIDE);
                ui.add(eframe::egui::Label::new(eframe::egui::RichText::new(m).size(10.0).color(DECK_TEXT)).wrap());
            }),
            None => r,
        };
        if !show_values() {
            // the value and the explanation are one wrapped tooltip
            return self.on_hover_ui(|ui| {
                ui.set_max_width(TIP_WIDE);
                ui.add(eframe::egui::Label::new(eframe::egui::RichText::new(&value).size(10.0).strong().color(Color32::WHITE)).wrap());
                if let Some(m) = &more {
                    ui.add(eframe::egui::Label::new(eframe::egui::RichText::new(m).size(10.0).color(DECK_TEXT)).wrap());
                }
            });
        }
        if self.hovered() || self.dragged() {
            let has_label = self.ctx.data(|d| d.get_temp::<bool>(self.id.with("hasl"))).unwrap_or(false);
            self.ctx.data_mut(|d| d.insert_temp(self.id.with("vt"), value.clone()));
            if !has_label {
                let painter = self.ctx.layer_painter(eframe::egui::LayerId::new(eframe::egui::Order::Tooltip, self.id.with("val")));
                let g = painter.layout_no_wrap(value, font(10.0), Color32::WHITE);
                let r = Rect::from_center_size(pos2(self.rect.center().x, self.rect.top() - 8.0), g.size() + vec2(8.0, 3.0));
                painter.rect_filled(r, CornerRadius::from(2.0), Color32::from_rgba_unmultiplied(20, 20, 20, 235));
                painter.galley(r.min + vec2(4.0, 1.5), g, Color32::WHITE);
            }
        }
        explain(self, more)
    }
}

/// Traktor's tooltip: an uppercase title line, then a description (review 7.V1).
pub trait TitledTip {
    fn tip(self, title: &str, description: &str) -> Self;
    /// A knob's tooltip with its current value: the value replaces the label while the mouse is
    /// on the knob (Show value when over control), or is a line of the tooltip when that is off.
    fn knob_tip(self, title: &str, description: &str, value: impl Into<String>) -> Self;
}
impl TitledTip for Response {
    fn tip(self, title: &str, description: &str) -> Response {
        self.on_hover_ui(|ui| {
            ui.set_max_width(260.0);
            ui.label(eframe::egui::RichText::new(title.to_uppercase()).size(10.0).strong().color(Color32::WHITE));
            ui.label(eframe::egui::RichText::new(description).size(10.0).color(DECK_TEXT));
        })
    }
    fn knob_tip(self, title: &str, description: &str, value: impl Into<String>) -> Response {
        let value: String = value.into();
        if show_values() {
            return self.value_tip(value).tip(title, description);
        }
        self.on_hover_ui(|ui| {
            ui.set_max_width(260.0);
            ui.label(eframe::egui::RichText::new(title.to_uppercase()).size(10.0).strong().color(Color32::WHITE));
            ui.label(eframe::egui::RichText::new(value).size(10.0).color(Color32::WHITE));
            ui.label(eframe::egui::RichText::new(description).size(10.0).color(DECK_TEXT));
        })
    }
}

/// A round LED (kill, auto-gain, Mixer FX on, key lock). Click toggles whatever it stands for.
pub fn led(ui: &mut Ui, c: Pos2, id: &str, on: bool, color: Color32) -> Response {
    let rect = Rect::from_center_size(c, Vec2::splat(11.0));
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let p = ui.painter();
    // Traktor: 7 px across, #323232 when off
    let r = 3.5;
    if on {
        p.circle_filled(c, r, lit_fill(color, resp.hovered()));
    } else {
        p.circle_filled(c, r, grey(0x32));
        if resp.hovered() {
            p.circle_stroke(c, r, Stroke::new(1.0, grey(0x5a)));
        }
    }
    resp
}

/// A #262626 box that fills with `on_color` when on (FX assign, AUTO, MASTER).
pub fn lit_box(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, on_color: Color32, size: f32) -> Response {
    lit_box_ex(ui, rect, id, label, on, on_color, size, DECK_BLOCK_BG, Color32::WHITE, 0.0)
}

/// `lit_box` with its own off fill, off text colour and a vertical text shift (the mixer's FX
/// boxes: #323232, grey digits, 10 px tall inside the 18 px box).
pub fn lit_box_ex(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, on_color: Color32, size: f32, off_fill: Color32, off_text: Color32, dy: f32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let fill = if on {
        lit_fill(on_color, resp.hovered())
    } else if resp.hovered() {
        DECK_BTN_HOVER
    } else {
        off_fill
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::from(1.0), fill);
    let tc = if on { text_on(on_color) } else { off_text };
    p.text(rect.center() + vec2(0.0, dy), Align2::CENTER_CENTER, label, font(size), tc);
    resp
}

/// An icon button with no box: the icon in grey, in `on_color` when on, a #373737 box on hover
/// (the headphone cue).
pub fn icon_toggle(ui: &mut Ui, rect: Rect, id: &str, icon: &str, on: bool, on_color: Color32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::from(1.0), DECK_BTN_HOVER);
    }
    let col = if on { lit_fill(on_color, resp.hovered()) } else { grey(0xa0) };
    // the cue icon has Traktor's own size; the other icons scale with the button
    draw_icon(ui, rect.center(), rect.height().min(rect.width()) * 0.3, if icon == "phones" { "cue" } else { icon }, col);
    resp
}

thread_local! {
    /// Extra offset of the next knobs' label (the Extended slim channel's PAN label sits 4 px higher than the knob's usual one).
    pub static KNOB_LABEL_DY: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Rotary knob, 0..1, drawn as Traktor's mixer knob: a dark body, a #474747 ring with the value
/// arc in `color`, and a white pointer. Drag up/down to turn, double-click to reset; + / - marks
/// beside the label on hover, mouse wheel, right-click-hold to jump to a value. While the mouse is
/// on it the label turns into the value (see `ValueTip`).
pub fn knob(
    ui: &mut Ui,
    center: Pos2,
    radius: f32,
    id: &str,
    value: &mut f32,
    default: f32,
    label: &str,
    color: Color32,
    bipolar: bool,
) -> Response {
    let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0 + 4.0));
    let wid = ui.scope_id().with(id);
    let resp = ui.interact(rect, wid, Sense::click_and_drag());
    if resp.dragged_by(eframe::egui::PointerButton::Primary) {
        let d = resp.drag_delta();
        *value = (*value - d.y * 0.005 + d.x * 0.002).clamp(0.0, 1.0);
    }
    if resp.double_clicked() {
        *value = default;
    }
    let bs = (radius * 0.75).clamp(7.0, 10.0);
    // Traktor's mixer: the label's caps (7 px) centred 22 px under a 17.5 px knob's centre
    let big = radius >= 14.0;
    let lbl_y = center.y + radius + if big { 4.5 } else { 7.0 } + KNOB_LABEL_DY.with(|d| d.get());
    let lbl_fs = if big { 7.0 / 0.693 } else { 9.0 };
    let buttons = if label.is_empty() {
        [
            Rect::from_center_size(center + vec2(-radius - bs * 0.3, radius - 1.0), Vec2::splat(bs)),
            Rect::from_center_size(center + vec2(radius + bs * 0.3, radius - 1.0), Vec2::splat(bs)),
        ]
    } else {
        // the - and + marks flank the label (Traktor)
        let mx = radius.max(10.0) + bs * 0.3;
        [
            Rect::from_center_size(pos2(center.x - mx, lbl_y), Vec2::splat(bs)),
            Rect::from_center_size(pos2(center.x + mx, lbl_y), Vec2::splat(bs)),
        ]
    };
    let over = ui.rect_contains_pointer(rect.union(buttons[0]).union(buttons[1]));
    let grey_ptr = mouse_extras(ui, wid, rect, buttons, value, 0.0, 1.0, default, true);
    ui.data_mut(|d| d.insert_temp(wid.with("hasl"), !label.is_empty()));
    let p = ui.painter();
    // Traktor's knob (mixer and crossfader row, layouts/mixer.png): a 3 px ring ending at the
    // radius, a 3 px gap, then a #3c3c3c body with a short shadow under it and a #d9d9d9 pointer
    let ring_w = (radius * 0.17).clamp(2.0, 3.0);
    let body_r = (radius - 2.0 * ring_w).max(3.0);
    p.circle_filled(center + vec2(0.0, 2.0), body_r, grey(0x12));
    p.circle_filled(center, body_r, KNOB_BODY);
    let a0 = std::f32::consts::PI * 0.75;
    let span = std::f32::consts::PI * 1.5;
    let ang = |v: f32| a0 + span * v;
    let ring_r = radius - ring_w * 0.5;
    let arc = |lo: f32, hi: f32| -> Vec<Pos2> {
        let steps = ((hi - lo) * 32.0).ceil().max(2.0) as usize;
        (0..=steps)
            .map(|i| {
                let a = ang(lo + (hi - lo) * i as f32 / steps as f32);
                center + vec2(a.cos(), a.sin()) * ring_r
            })
            .collect()
    };
    p.add(Shape::line(arc(0.0, 1.0), Stroke::new(ring_w, KNOB_RING)));
    let from = if bipolar { 0.5 } else { 0.0 };
    let (lo, hi) = if *value < from { (*value, from) } else { (from, *value) };
    if hi - lo > 0.001 {
        p.add(Shape::line(arc(lo, hi), Stroke::new(ring_w, color)));
    }
    let a = ang(*value);
    // Traktor's pointer (Extended capture, 17.5 px knob): a 2 px bar from 10.3 px to 2.2 px out of the
    // centre, drawn as a polygon so it keeps its half-covered edge pixels (a line segment would be
    // snapped to whole pixels)
    let (p0, p1) = (body_r - 1.27, (body_r - 1.27 - body_r * 0.704).max(0.0));
    let (dir, nrm) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
    p.add(Shape::convex_polygon(
        vec![center + dir * p1 - nrm, center + dir * p1 + nrm, center + dir * p0 + nrm, center + dir * p0 - nrm],
        KNOB_POINTER,
        Stroke::NONE,
    ));
    if let Some(g) = grey_ptr {
        let a = ang(g);
        p.line_segment([center, center + vec2(a.cos(), a.sin()) * (radius - 1.0)], Stroke::new(2.0, grey(150)));
    }
    if !label.is_empty() {
        let shown: Option<String> = if over && show_values() { ui.data(|d| d.get_temp::<String>(wid.with("vt"))) } else { None };
        match shown {
            Some(v) => {
                p.text(pos2(center.x, lbl_y), Align2::CENTER_CENTER, v, font(lbl_fs), Color32::WHITE);
            }
            None => {
                p.text(pos2(center.x, lbl_y), Align2::CENTER_CENTER, label, font(lbl_fs), if big { MIXER_LABEL } else { TEXT_DIM });
            }
        }
    }
    resp
}

/// Traktor's channel fader in the Mixer layout (Mixer capture, layouts/mixer.png): the same 33x13
/// handle as the tempo fader, riding on a 4 px #101010 track with a 2 px blue line below the handle,
/// short ticks every 11 px (1 px high, 6 px long, hugging the track) and 10 px long 2 px end caps.
/// `rect` runs from the handle's top at 1 to the end of the track; `cx` is the track's centre (the
/// handle is half a pixel to the right of it). 0 (bottom) .. 1 (top); double-click resets.
pub fn vfader_traktor(ui: &mut Ui, rect: Rect, cx: f32, id: &str, value: &mut f32, default: f32, color: Color32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let travel = (rect.height() - TEMPO_HANDLE_H).max(1.0);
    if resp.dragged_by(eframe::egui::PointerButton::Primary) {
        *value = (*value - resp.drag_delta().y / travel).clamp(0.0, 1.0);
    }
    if resp.double_clicked() {
        *value = default;
    }
    let p = ui.painter();
    let (top, bottom) = (rect.top(), rect.bottom());
    let tick = Color32::from_rgb(0x3d, 0x3d, 0x3d);
    let mut y = top + 11.0;
    while y <= bottom - 14.0 {
        for (a, b) in [(cx - 8.0, cx - 2.0), (cx + 2.0, cx + 8.0)] {
            p.rect_filled(Rect::from_min_max(pos2(a, y), pos2(b, y + 1.0)), CornerRadius::ZERO, tick);
        }
        y += 11.0;
    }
    for y in [top, bottom - 2.0] {
        for (a, b) in [(cx - 12.0, cx - 2.0), (cx + 2.0, cx + 12.0)] {
            p.rect_filled(Rect::from_min_max(pos2(a, y), pos2(b, y + 2.0)), CornerRadius::ZERO, tick);
        }
    }
    let hy = top + (1.0 - *value) * travel;
    let h = Rect::from_min_size(pos2(cx + 0.5 - TEMPO_HANDLE_W * 0.5, hy), vec2(TEMPO_HANDLE_W, TEMPO_HANDLE_H));
    p.rect_filled(Rect::from_min_max(pos2(cx - 2.0, hy + TEMPO_HANDLE_H * 0.5), pos2(cx + 2.0, bottom)), CornerRadius::ZERO, grey(0x10));
    p.rect_filled(Rect::from_min_max(pos2(cx - 1.0, hy + TEMPO_HANDLE_H), pos2(cx + 1.0, bottom - 1.0)), CornerRadius::ZERO, color);
    // the shadow under the handle is longer and darker than the tempo fader's
    for (i, a) in [140u8, 117, 64, 32, 15].into_iter().enumerate() {
        p.rect_filled(Rect::from_min_size(pos2(h.left() + 1.0, h.bottom() + i as f32), vec2(h.width() - 2.0, 1.0)), CornerRadius::ZERO, Color32::from_black_alpha(a));
    }
    p.rect_filled(h, CornerRadius::from(3.0), KNOB_RING);
    let band = Rect::from_min_size(pos2(h.left() + 2.0, h.top() + 4.0), vec2(h.width() - 4.0, 5.0));
    p.rect_filled(band, CornerRadius::from(1.0), grey(0x26));
    p.rect_filled(Rect::from_min_size(pos2(band.left() + 1.0, band.top() + 1.0), vec2(band.width() - 2.0, 3.0)), CornerRadius::ZERO, grey(0x72));
    resp
}

/// A fader's scale and track without its handle: a channel fader that does nothing (External
/// mixing), drawn as Traktor Pro 4 draws it.
pub fn vfader_scale(ui: &Ui, rect: Rect) {
    let handle_h = 14.0;
    let p = ui.painter();
    let cx = rect.center().x;
    let (top, bot) = (rect.top() + handle_h * 0.5, rect.bottom() - handle_h * 0.5);
    // scale ticks on both sides of the track
    let tick = grey(0x3d);
    let n = ((bot - top) / 10.0).round().max(1.0) as usize;
    for i in 0..=n {
        let y = top + (bot - top) * i as f32 / n as f32;
        let len = if i == 0 || i == n || i * 2 == n { 7.0 } else { 4.0 };
        for sgn in [-1.0f32, 1.0] {
            let (a, b) = (cx + sgn * 3.0, cx + sgn * (3.0 + len));
            p.rect_filled(Rect::from_min_max(pos2(a.min(b), y - 0.5), pos2(a.max(b), y + 0.5)), CornerRadius::ZERO, tick);
        }
    }
    p.rect_filled(Rect::from_min_max(pos2(cx - 1.5, top), pos2(cx + 1.5, bot)), CornerRadius::ZERO, grey(8));
}

/// The crossfader's slot without its handle (External mixing, as Traktor Pro 4 draws it).
pub fn hfader_slot(ui: &Ui, rect: Rect) {
    let cy = rect.center().y;
    ui.painter().rect_filled(Rect::from_center_size(pos2(rect.center().x, cy), vec2(rect.width() - 4.0, 4.0)), CornerRadius::from(2.0), grey(4));
}

/// Vertical fader, 0 (bottom) .. 1 (top), with Traktor's handle `handle_w` px wide (34 in the
/// full mixer, narrower in the slim 4-deck channel). Double-click resets.
pub fn vfader_w(ui: &mut Ui, rect: Rect, id: &str, value: &mut f32, default: f32, color: Color32, handle_w: f32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let handle_h = 14.0;
    let travel = (rect.height() - handle_h).max(1.0);
    if resp.dragged_by(eframe::egui::PointerButton::Primary) {
        *value = (*value - resp.drag_delta().y / travel).clamp(0.0, 1.0);
    }
    if resp.double_clicked() {
        *value = default;
    }
    vfader_scale(ui, rect);
    let p = ui.painter();
    let cx = rect.center().x;
    let bot = rect.bottom() - handle_h * 0.5;
    let y = bot - *value * travel;
    // the blue line from the handle down the track
    p.rect_filled(Rect::from_min_max(pos2(cx - 1.0, y), pos2(cx + 1.0, bot)), CornerRadius::ZERO, color);
    let h = Rect::from_center_size(pos2(cx, y), vec2(handle_w, handle_h));
    p.rect_filled(h, CornerRadius::ZERO, KNOB_RING);
    // Traktor (layouts/mixer.png): a #262626 band 3 px in from the sides, #727272 inside it
    let band = Rect::from_min_size(pos2(h.left() + 3.0, h.top() + 4.0), vec2(h.width() - 6.0, 5.0));
    p.rect_filled(band, CornerRadius::ZERO, grey(0x26));
    p.rect_filled(Rect::from_min_size(pos2(band.left() + 1.0, band.top() + 1.0), vec2(band.width() - 2.0, 3.0)), CornerRadius::ZERO, grey(0x72));
    resp
}

// ---- deck controls in Traktor's geometry ------------------------------------------------------

/// How a deck button is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeckBtn {
    /// A #262626 box (#373737 on hover); "on" colours the label (SYNC, MASTER, bend).
    Text,
    /// No box until hovered or on; "on" fills it (CUE, CUP, FLX, REV).
    Lit,
    /// Like `Lit` with a 1 px border (play, loop sizes, IN, OUT).
    Outline,
}

pub fn text_on(fill: Color32) -> Color32 {
    // HV-136: a lit fill is white in booth mode, so its label must be dark
    if crate::darkbooth::active() {
        return Color32::from_rgb(0x10, 0x10, 0x10);
    }
    let l = 0.299 * fill.r() as f32 + 0.587 * fill.g() as f32 + 0.114 * fill.b() as f32;
    if l > 150.0 { Color32::from_rgb(0x10, 0x10, 0x10) } else { Color32::WHITE }
}

fn paint_deck_btn(ui: &Ui, rect: Rect, hovered: bool, label: &str, on: bool, style: DeckBtn, on_color: Color32, size: f32, ink: Color32, up: f32) {
    let p = ui.painter();
    let hov = if hovered { Some(DECK_BTN_HOVER) } else { None };
    let (fill, tc) = match style {
        DeckBtn::Text => (Some(hov.unwrap_or(DECK_BLOCK_BG)), if on { on_color } else { Color32::WHITE }),
        DeckBtn::Lit | DeckBtn::Outline => {
            if on {
                (Some(lit_fill(on_color, hovered)), text_on(on_color))
            } else {
                (hov, ink)
            }
        }
    };
    if let Some(f) = fill {
        p.rect_filled(rect, CornerRadius::from(1.0), f);
    }
    if style == DeckBtn::Outline && !on {
        p.rect_stroke(rect, CornerRadius::from(1.0), Stroke::new(1.0, DECK_BTN_BORDER), StrokeKind::Inside);
    }
    if let Some(name) = label.strip_prefix('@') {
        draw_icon(ui, rect.center(), size * 0.5, name, tc);
    } else {
        // Segoe UI Semibold sits low in its line box: `up` raises the label (Traktor: 2 px on the
        // deck buttons, 1 px on the boxed SYNC / MASTER, measured in HV-076)
        p.text(pos2(rect.center().x, rect.center().y - up), Align2::CENTER_CENTER, label, font(size), tc);
    }
}

/// A deck button (see `DeckBtn`) with an explicit font size in pixels.
pub fn deck_btn(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, style: DeckBtn, on_color: Color32, size: f32) -> Response {
    deck_btn_ink(ui, rect, id, label, on, style, on_color, size, DECK_BTN_TEXT)
}

/// `deck_btn` with its own label colour for the unlit state (loop sizes, page tabs).
pub fn deck_btn_ink(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, style: DeckBtn, on_color: Color32, size: f32, ink: Color32) -> Response {
    let up = if style == DeckBtn::Text { 1.0 } else { 2.0 };
    deck_btn_up(ui, rect, id, label, on, style, on_color, size, ink, up)
}

/// `deck_btn_ink` with the label raised by `up` px (0: the mixer's SNAP, which matches as drawn).
pub fn deck_btn_up(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, style: DeckBtn, on_color: Color32, size: f32, ink: Color32, up: f32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    paint_deck_btn(ui, rect, resp.hovered(), label, on, style, on_color, size, ink, up);
    resp
}

/// A deck button that reports when it is pressed and released.
pub fn deck_hold_btn(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, style: DeckBtn, on_color: Color32, size: f32) -> (Response, bool, bool) {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let held = resp.is_pointer_button_down_on();
    paint_deck_btn(ui, rect, resp.hovered(), label, on || held, style, on_color, size, DECK_BTN_TEXT, if style == DeckBtn::Text { 1.0 } else { 2.0 });
    let (a, b) = press_edges(ui, &resp);
    (resp, a, b)
}

/// Tempo fader handle (Traktor: 33 px wide, 13 px high, with a shadow below).
pub const TEMPO_HANDLE_W: f32 = 33.0;
pub const TEMPO_HANDLE_H: f32 = 13.0;
/// Space a tempo fader's handle keeps above and below its travel.
const TEMPO_HANDLE_PAD: f32 = 2.0;

/// y of the scale ticks of a tempo fader (`top` .. `bottom` is the rect, bottom exclusive of the
/// last pixel): a 2 px cap at each end and a tick every 8 px in between, counted from the top in
/// the upper half and from the bottom in the lower half (Traktor 4.4.1, 162 px fader: caps at
/// +0 and +160, ticks at +9, +17 .. and +160-8k, which sit one pixel apart across the middle).
pub fn tempo_ticks(top: f32, bottom: f32) -> Vec<f32> {
    // the 126 px fader of the Extended and Full decks has a 7 px pitch, first tick 7 px in from the
    // cap, the last 7 px before the bottom one (HV-076, measured on extended-empty.png)
    let (first, pitch, last) = if bottom - top < 140.0 { (7.0, 7.0, bottom - 7.0) } else { (9.0, 8.0, bottom - 1.0 - 8.0) };
    let mid = (top + bottom) * 0.5;
    let mut v = vec![top];
    let mut y = top + first;
    while y < mid {
        v.push(y);
        y += pitch;
    }
    let mut lower = Vec::new();
    let mut y = last;
    while y >= mid {
        lower.push(y);
        y -= pitch;
    }
    lower.reverse();
    v.extend(lower);
    v.push(bottom - 1.0);
    v
}

/// Tempo fader in Traktor's look: a 5 px black track with a tick scale on both sides and a flat
/// handle with a light centre line. `rect` is the fader column, flush right: the track is
/// 16.5 px from its right edge. 0 (bottom) .. 1 (top); double-click resets.
pub fn tempo_vfader(ui: &mut Ui, rect: Rect, id: &str, value: &mut f32, default: f32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let travel = (rect.height() - TEMPO_HANDLE_H - 2.0 * TEMPO_HANDLE_PAD).max(1.0);
    if resp.dragged_by(eframe::egui::PointerButton::Primary) {
        *value = (*value - resp.drag_delta().y / travel).clamp(0.0, 1.0);
    }
    if resp.double_clicked() {
        *value = default;
    }
    let p = ui.painter();
    // the 126 px fader (Extended, Full): track and handle 1 px further left, ticks touching the track
    // (HV-076, black track x 1827-1831); the 162 px Essential one keeps its measured geometry
    let short = rect.height() < 140.0;
    let cx = rect.right() - TEMPO_HANDLE_W * 0.5 - if short { 1.0 } else { 0.0 };
    let (gap, gap_r) = if short { (2.5, 2.5) } else { (6.5, 5.5) };
    let tick = Color32::from_rgb(0x3d, 0x3d, 0x3d);
    let n = tempo_ticks(rect.top(), rect.bottom() - 1.0);
    for (i, &y) in n.iter().enumerate() {
        let end = i == 0 || i + 1 == n.len();
        let (ext, h) = if end { (10.0, 2.0) } else { (6.0, 1.0) };
        // Essential: 4 px clear of the track on the left, 3 px on the right; short: touching both sides
        for (a, b) in [(cx - gap - ext, cx - gap), (cx + gap_r, cx + gap_r + ext)] {
            p.rect_filled(Rect::from_min_max(pos2(a, y), pos2(b, y + h)), CornerRadius::ZERO, tick);
        }
    }
    p.rect_filled(Rect::from_min_max(pos2(cx - 2.5, rect.top() + 1.0), pos2(cx + 2.5, rect.bottom() - 1.0)), CornerRadius::ZERO, Color32::BLACK);
    let top = rect.top() + TEMPO_HANDLE_PAD + (1.0 - *value) * travel;
    let h = Rect::from_min_size(pos2(cx - TEMPO_HANDLE_W * 0.5, top), vec2(TEMPO_HANDLE_W, TEMPO_HANDLE_H));
    for i in 0..4u8 {
        let a = 90 - i * 22;
        p.rect_filled(Rect::from_min_size(pos2(h.left() + 1.0, h.bottom() + i as f32), vec2(h.width() - 2.0, 1.0)), CornerRadius::ZERO, Color32::from_black_alpha(a));
    }
    p.rect_filled(h, CornerRadius::from(3.0), Color32::from_rgb(0x47, 0x47, 0x47));
    let band = Rect::from_min_size(pos2(h.left() + 2.0, h.top() + 4.0), vec2(h.width() - 4.0, 5.0));
    p.rect_filled(band, CornerRadius::from(1.0), Color32::from_rgb(0x26, 0x26, 0x26));
    p.rect_filled(Rect::from_min_size(pos2(band.left() + 1.0, band.top() + 1.0), vec2(band.width() - 2.0, 3.0)), CornerRadius::ZERO, Color32::from_rgb(0x72, 0x72, 0x72));
    resp
}

/// Horizontal fader, -1 .. +1.
pub fn hfader(ui: &mut Ui, rect: Rect, id: &str, value: &mut f32, default: f32) -> Response {
    // Traktor's crossfader (layouts/mixer.png): a 4 px black track across the rect and a 10x32
    // #474747 handle with a #262626 inset and a 2 px #727272 centre line, a shadow under it
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let handle_w = 10.0;
    let travel = rect.width() - handle_w;
    if resp.dragged_by(eframe::egui::PointerButton::Primary) {
        *value = (*value + resp.drag_delta().x * 2.0 / travel).clamp(-1.0, 1.0);
    }
    if resp.double_clicked() {
        *value = default;
    }
    let p = ui.painter();
    let cy = rect.center().y;
    p.rect_filled(Rect::from_min_max(pos2(rect.left(), cy - 2.0), pos2(rect.right(), cy + 2.0)), CornerRadius::ZERO, Color32::BLACK);
    let x = (rect.left() + handle_w * 0.5 + (*value + 1.0) * 0.5 * travel).round();
    let h = Rect::from_center_size(pos2(x, cy), vec2(handle_w, rect.height()));
    p.rect_filled(Rect::from_min_max(pos2(h.left(), h.bottom()), pos2(h.right(), h.bottom() + 2.0)), CornerRadius::ZERO, grey(12));
    p.rect_filled(h, CornerRadius::from(3.0), KNOB_RING);
    p.rect_filled(Rect::from_min_max(pos2(x - 2.0, h.top() + 2.0), pos2(x + 2.0, h.bottom() - 1.0)), CornerRadius::from(1.0), grey(0x26));
    p.rect_filled(Rect::from_min_max(pos2(x - 1.0, h.top() + 3.0), pos2(x + 1.0, h.bottom() - 2.0)), CornerRadius::ZERO, grey(0x72));
    resp
}

/// Dotted vertical level meter (Traktor, between the channel's columns): 4x4 px dots with rounded
/// corners every 5 px from the bottom (#2a2a2a when dark), lit up to the level (-36 .. +6 dB), the
/// top ones red.
pub fn meter(ui: &Ui, rect: Rect, level: f32) {
    let p = ui.painter();
    let n = (((rect.height() + 1.0) / 5.0).floor() as usize).max(4);
    let cols = ((rect.width() / 5.0).floor() as usize).max(1);
    let db = 20.0 * level.max(1e-5).log10();
    let lit = (((db + 36.0) / 42.0) * n as f32).clamp(0.0, n as f32) as usize;
    let cx = rect.center().x.round();
    for i in 0..n {
        let y1 = rect.bottom() - i as f32 * 5.0;
        let c = if i >= n - n / 7 { Color32::from_rgb(230, 40, 30) } else { grey(0xb4) };
        let c = if i < lit { c } else { grey(0x2a) };
        for k in 0..cols {
            let x = cx + (k as f32 - (cols as f32 - 1.0) * 0.5) * 5.0;
            p.rect_filled(Rect::from_min_max(pos2(x - 2.0, y1 - 4.0), pos2(x + 2.0, y1)), CornerRadius::from(1.0), c);
        }
    }
}

/// How many of `meter16`'s 16 segments a linear level lights (-36..+6 dB).
pub fn meter16_lit(level: f32) -> usize {
    let db = 20.0 * level.max(1e-5).log10();
    (((db + 36.0) / 42.0) * 16.0).clamp(0.0, 16.0) as usize
}

/// HV-290: the thin channel meter beside the fader: 16 segments over the same -36..+6 dB span as `meter`, the top
/// two red, `rect`'s width the bar's width.
pub fn meter16(ui: &Ui, rect: Rect, level: f32) {
    let p = ui.painter();
    let lit = meter16_lit(level);
    let seg = rect.height() / 16.0;
    for i in 0..16 {
        let y1 = rect.bottom() - i as f32 * seg;
        let c = if i >= 14 { Color32::from_rgb(230, 40, 30) } else { grey(0xb4) };
        let c = if i < lit { c } else { grey(0x2a) };
        p.rect_filled(Rect::from_min_max(pos2(rect.left(), y1 - seg + 1.0), pos2(rect.right(), y1)), CornerRadius::ZERO, c);
    }
}

/// Small helper: a sub-rectangle by offsets from `r`'s top-left.
pub fn sub(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(r.left() + x, r.top() + y), vec2(w, h))
}

pub fn label(ui: &Ui, pos: Pos2, align: Align2, text: impl ToString, size: f32, color: Color32) {
    ui.painter().text(pos, align, text.to_string(), font(size), color);
}

/// Colours of the 24 musical keys, in the original's order (Colors.qml musicalKeyColors).
pub fn key_color(k: u8) -> Color32 {
    const C: [(u8, u8, u8); 24] = [
        (255, 0, 120), (144, 255, 0), (0, 40, 255), (255, 120, 0), (0, 136, 184), (255, 0, 0),
        (0, 255, 0), (160, 0, 200), (255, 200, 0), (0, 100, 255), (255, 64, 0), (0, 255, 128),
        (255, 120, 0), (0, 136, 184), (255, 0, 0), (0, 255, 0), (160, 0, 200), (255, 200, 0),
        (0, 100, 255), (255, 64, 0), (0, 255, 128), (255, 0, 120), (144, 255, 0), (0, 40, 255),
    ];
    let (r, g, b) = C[(k as usize).min(23)];
    Color32::from_rgb(r, g, b)
}

/// The colours of the three waveform bands in the Spectrum mode: bass red, mids green, highs
/// azure blue (Traktor's blue sits near hue 215, not at pure blue).
const SPEC_LOW: [f32; 3] = [255.0, 34.0, 34.0];
const SPEC_MID: [f32; 3] = [50.0, 230.0, 70.0];
const SPEC_HIGH: [f32; 3] = [30.0, 110.0, 255.0];
/// A silent column: a dark blue-grey just above the waveform background.
pub const SPEC_SILENT: Color32 = Color32::from_rgb(26, 30, 44);

/// Waveform colour, Traktor's "Spectrum" colour mode (`Wavedisplay.ColorMode = 3`: the manual
/// lists the modes as Ultraviolet, Infrared, X-Ray, Spectrum, and Traktor 4.4.1 shows Spectrum for
/// a saved 3). Bass is red, treble blue, mids green, and they mix like light: kick + hat pink,
/// mids + hats cyan, everything at once pale. The user's Traktor 3.11.1 shows bass red and treble
/// blue (HV-040). Measured on reference/visual/traktor-4.4.1 (deck A and the compare picture):
/// the hues sit in red, pink, blue, cyan and green, and orange and yellow show only in passing,
/// so bass and mids compete harder than either does with the highs and the stronger takes the
/// colour (a kick or a bassline stays red, a pad green; the old additive mix made basslines
/// yellow). The loudest band reaches full brightness: the hue carries the sound, the column
/// height the level.
pub fn spectrum_color(lo: f32, mid: f32, hi: f32) -> Color32 {
    if wave_look() == WaveLook::Fitted {
        return spectrum_fitted(lo, mid, hi);
    }
    // The bands are RMS levels of music with a steep spectral tilt: lift the highs so a hi-hat
    // turns a column blue next to a kick. The mids stay as they are: lifted, a bassline's
    // harmonics would pull it toward yellow.
    let (a, b, c) = (lo, mid, hi * 3.4);
    let m = a.max(b).max(c);
    if !(m > 1e-4) {
        return SPEC_SILENT;
    }
    let (a, b, c) = (a / m, b / m, c / m);
    // bass against mids: the weaker of the two falls away steeply
    let w = a.max(b);
    let (a, b) = if w > 0.0 { (w * (a / w).powi(3), w * (b / w).powi(3)) } else { (0.0, 0.0) };
    // sharpen: the strongest band stays full, the others fall away, so mixes keep a clear hue
    let (a, b, c) = (a.powf(1.45), b.powf(1.45), c.powf(1.45));
    let mix = |i: usize| a * SPEC_LOW[i] + b * SPEC_MID[i] + c * SPEC_HIGH[i];
    let (r, g, bl) = (mix(0), mix(1), mix(2));
    // Traktor's colours are vivid but not neon: scale to a peak of about 245
    let k = 245.0 / r.max(g).max(bl).max(1.0);
    Color32::from_rgb((r * k) as u8, (g * k) as u8, (bl * k) as u8)
}

/// HV-077: the waveform look until the user picks one in the working session. `Classic` is the
/// look of rc.27/28; `Fitted` the colours fitted to Traktor 4.4.1's captures of the user's own
/// track (reference/visual/hv077). Kept in the data folder's `wave_look.txt` ("classic" or
/// "fitted"); Fitted when never chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WaveLook {
    Classic,
    Fitted,
}

static WAVE_LOOK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);

pub fn wave_look() -> WaveLook {
    use std::sync::atomic::Ordering::Relaxed;
    let v = match WAVE_LOOK.load(Relaxed) {
        u8::MAX => {
            // the tests draw the classic look unless one sets another (their references are of it)
            #[cfg(test)]
            let classic = true;
            #[cfg(not(test))]
            let classic = std::fs::read_to_string(crate::library::data_dir().join("wave_look.txt")).is_ok_and(|t| t.trim().eq_ignore_ascii_case("classic"));
            let v = u8::from(!classic);
            WAVE_LOOK.store(v, Relaxed);
            v
        }
        v => v,
    };
    if v == 0 { WaveLook::Classic } else { WaveLook::Fitted }
}

#[cfg(test)]
pub fn set_wave_look_unsaved(l: WaveLook) {
    WAVE_LOOK.store(u8::from(l == WaveLook::Fitted), std::sync::atomic::Ordering::Relaxed);
}

/// HV-077: Spectrum fitted to Traktor 4.4.1 (1570 columns of Demuja's "Call It A Night" against
/// Harvesta's bands of the same moments): mids weigh 0.62 and highs 2.97 against the bass, each
/// band's colour mixes in proportion (no sharpening), and the brightest channel sits near 72 %
/// whatever the level, so bass-led columns come out orange-brown, hat-led ones violet-blue and
/// full ones pink rather than flat red. Mean column colour error to Traktor: 52 to 30 (of 255).
fn spectrum_fitted(lo: f32, mid: f32, hi: f32) -> Color32 {
    const LOW: [f32; 3] = [245.0, 20.0, 33.0];
    const MID: [f32; 3] = [150.0, 245.0, 0.0];
    const HIGH: [f32; 3] = [31.0, 42.0, 245.0];
    #[cfg(not(test))]
    let (gm, gh, peak) = (0.62, 2.97, 200.0);
    // tests: HV077_SPEC="mids,highs,peak" for the fitting runs
    #[cfg(test)]
    let (gm, gh, peak) = {
        static O: std::sync::OnceLock<(f32, f32, f32)> = std::sync::OnceLock::new();
        *O.get_or_init(|| {
            let v: Vec<f32> = std::env::var("HV077_SPEC").unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
            if v.len() == 3 { (v[0], v[1], v[2]) } else { (0.62, 2.97, 200.0) }
        })
    };
    let (a, b, c) = (lo, mid * gm, hi * gh);
    let m = a.max(b).max(c);
    if !(m > 1e-4) {
        return SPEC_SILENT;
    }
    let (a, b, c) = (a / m, b / m, c / m);
    let mix = |i: usize| a * LOW[i] + b * MID[i] + c * HIGH[i];
    let (r, g, bl) = (mix(0), mix(1), mix(2));
    let k = peak / r.max(g).max(bl).max(1.0);
    Color32::from_rgb((r * k) as u8, (g * k) as u8, (bl * k) as u8)
}

/// The waveform and stripe colour modes of Preferences > Decks Layout > Color Mode (manual
/// 2462, 6923): Ultraviolet, Infrared, X-Ray, Spectrum, plus CDJ-style 3-Band (`V2-057`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WaveMode {
    Ultraviolet,
    Infrared,
    XRay,
    Spectrum,
    ThreeBand,
}
/// In the order of the settings list; indices 0..=3 match Traktor's `Wavedisplay.ColorMode`, 4 = 3-Band.
pub const WAVE_MODES: [WaveMode; 5] = [WaveMode::Ultraviolet, WaveMode::Infrared, WaveMode::XRay, WaveMode::Spectrum, WaveMode::ThreeBand];
impl WaveMode {
    pub fn name(self) -> &'static str {
        match self {
            WaveMode::Ultraviolet => "Ultraviolet",
            WaveMode::Infrared => "Infrared",
            WaveMode::XRay => "X-Ray",
            WaveMode::Spectrum => "Spectrum",
            WaveMode::ThreeBand => "3-Band",
        }
    }
    pub fn from_name(s: &str) -> Option<WaveMode> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("3band") || s.eq_ignore_ascii_case("3-band") {
            return Some(WaveMode::ThreeBand);
        }
        WAVE_MODES.iter().copied().find(|m| m.name().eq_ignore_ascii_case(s))
    }
    pub fn from_index(i: u8) -> WaveMode {
        WAVE_MODES.get(i as usize).copied().unwrap_or(WaveMode::Spectrum)
    }
    pub fn index(self) -> u8 {
        WAVE_MODES.iter().position(|&m| m == self).unwrap_or(3) as u8
    }
}

/// CDJ-style 3-Band waveform colour (`V2-057`): `#0054D8` lows, `#B46400` mids, `#F2E8D0` highs on black.
pub fn three_band_color(lo: f32, mid: f32, hi: f32) -> Color32 {
    const LOW: [f32; 3] = [0x00 as f32, 0x54 as f32, 0xD8 as f32];
    const MID: [f32; 3] = [0xB4 as f32, 0x64 as f32, 0x00 as f32];
    const HIGH: [f32; 3] = [0xF2 as f32, 0xE8 as f32, 0xD0 as f32];
    let (a, b, c) = (lo.max(0.0), mid.max(0.0), (hi * 3.4).max(0.0));
    let m = a.max(b).max(c);
    if !(m > 1e-4) {
        return Color32::BLACK;
    }
    let (wa, wb, wc) = (a / m, b / m, c / m);
    let wsum = (wa + wb + wc).max(1e-6);
    let ch = |i: usize| ((wa * LOW[i] + wb * MID[i] + wc * HIGH[i]) / wsum).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(ch(0), ch(1), ch(2))
}

static WAVE_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);
const WAVE_MODE_FILE: &str = "wave_color_mode.txt";

/// The mode in use: read once from the data folder, Spectrum (ColorMode 3) when never chosen.
pub fn wave_mode() -> WaveMode {
    use std::sync::atomic::Ordering::Relaxed;
    let v = WAVE_MODE.load(Relaxed);
    if v != u8::MAX {
        return WaveMode::from_index(v);
    }
    let m = std::fs::read_to_string(crate::library::data_dir().join(WAVE_MODE_FILE))
        .ok()
        .and_then(|t| t.trim().parse::<u8>().ok())
        .map(WaveMode::from_index)
        .unwrap_or(WaveMode::Spectrum);
    WAVE_MODE.store(m.index(), Relaxed);
    m
}

/// Choose the mode and keep it for the next start.
pub fn set_wave_mode(m: WaveMode) {
    set_wave_mode_unsaved(m);
    let dir = crate::library::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(WAVE_MODE_FILE), format!("{}\n", m.index()));
}

pub fn set_wave_mode_unsaved(m: WaveMode) {
    WAVE_MODE.store(m.index(), std::sync::atomic::Ordering::Relaxed);
}

/// Colour stops of the three single-hue modes, dark (bass) to light (treble): lighter colours
/// are high frequencies and darker ones low (manual 2459).
const ULTRAVIOLET: [[f32; 3]; 4] = [[40.0, 10.0, 130.0], [110.0, 40.0, 220.0], [170.0, 110.0, 255.0], [225.0, 205.0, 255.0]];
const INFRARED: [[f32; 3]; 4] = [[120.0, 10.0, 10.0], [225.0, 50.0, 15.0], [255.0, 150.0, 30.0], [255.0, 235.0, 150.0]];
const XRAY: [[f32; 3]; 4] = [[70.0, 85.0, 100.0], [130.0, 150.0, 165.0], [195.0, 210.0, 220.0], [250.0, 252.0, 255.0]];

/// HV-077: the stops fitted to Traktor 4.4.1's captures of the user's track, column by column
/// against the fitted tone (column colour error 19-22 of 255): Ultraviolet runs blue to a pale
/// cyan, Infrared brown-orange to cream, X-Ray neutral grey.
const ULTRAVIOLET_FIT: [[f32; 3]; 4] = [[46.0, 62.0, 123.0], [61.0, 100.0, 151.0], [73.0, 137.0, 187.0], [167.0, 227.0, 222.0]];
const INFRARED_FIT: [[f32; 3]; 4] = [[145.0, 74.0, 29.0], [170.0, 107.0, 56.0], [198.0, 148.0, 85.0], [219.0, 215.0, 192.0]];
const XRAY_FIT: [[f32; 3]; 4] = [[87.0, 87.0, 87.0], [120.0, 119.0, 119.0], [159.0, 159.0, 159.0], [229.0, 229.0, 229.0]];

/// Where the energy sits between bass (0) and treble (1).
fn tone(lo: f32, mid: f32, hi: f32) -> f32 {
    if wave_look() == WaveLook::Fitted {
        return tone_fitted(lo, mid, hi);
    }
    let (a, b, c) = (lo, mid, hi * 3.4);
    let t = a + b + c;
    if !(t > 1e-4) {
        return 0.0;
    }
    ((b * 0.5 + c) / t).clamp(0.0, 1.0)
}

/// HV-077: `tone` fitted to Traktor 4.4.1's X-Ray capture of the user's track (column brightness
/// error 39 to 29 of 255): the highs weigh far more and the tone is steep, so a hat-led column
/// goes near white and a bass-led one stays at the dark end.
fn tone_fitted(lo: f32, mid: f32, hi: f32) -> f32 {
    let (a, b, c) = (lo, mid * 0.5, hi * 16.0);
    let t = a + b + c;
    if !(t > 1e-4) {
        return 0.0;
    }
    ((b * 0.1 + c) / t).clamp(0.0, 1.0).powi(3)
}

fn ramp(stops: &[[f32; 3]; 4], t: f32) -> Color32 {
    let x = t.clamp(0.0, 1.0) * 3.0;
    let i = (x.floor() as usize).min(2);
    let f = x - i as f32;
    let m = |k: usize| (stops[i][k] + (stops[i + 1][k] - stops[i][k]) * f) as u8;
    Color32::from_rgb(m(0), m(1), m(2))
}

/// Waveform colour of a band mix in a given mode.
pub fn mode_color(mode: WaveMode, lo: f32, mid: f32, hi: f32) -> Color32 {
    let fitted = wave_look() == WaveLook::Fitted;
    let stops = match mode {
        WaveMode::Spectrum => return spectrum_color(lo, mid, hi),
        WaveMode::ThreeBand => return three_band_color(lo, mid, hi),
        WaveMode::Ultraviolet if fitted => &ULTRAVIOLET_FIT,
        WaveMode::Infrared if fitted => &INFRARED_FIT,
        WaveMode::XRay if fitted => &XRAY_FIT,
        WaveMode::Ultraviolet => &ULTRAVIOLET,
        WaveMode::Infrared => &INFRARED,
        WaveMode::XRay => &XRAY,
    };
    if !(lo.max(mid).max(hi) > 1e-4) {
        return SPEC_SILENT;
    }
    ramp(stops, tone(lo, mid, hi))
}

/// Waveform colour in the chosen mode (Preferences > Decks Layout > Color Mode).
pub fn wave_color(lo: f32, mid: f32, hi: f32) -> Color32 {
    mode_color(wave_mode(), lo, mid, hi)
}

/// HSV (hue in degrees) to an opaque colour.
#[allow(dead_code)]
pub fn hsv(h: f32, s: f32, v: f32) -> Color32 {
    let h = h.rem_euclid(360.0) / 60.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// A flat, borderless button like the original's browser and deck buttons.
pub fn flat(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, on_color: Color32) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let p = ui.painter();
    let fill = if on { lit_fill(on_color, resp.hovered()) } else if resp.hovered() { grey(48) } else { grey(34) };
    p.rect_filled(rect, CornerRadius::from(1.0), fill);
    let tc = if on { if crate::darkbooth::active() { text_on(on_color) } else { Color32::WHITE } } else { TEXT };
    let size = (rect.height() * 0.6).clamp(8.0, 14.0);
    if let Some(name) = label.strip_prefix('@') {
        draw_icon(ui, rect.center(), size * 0.45, name, tc);
    } else {
        p.text(rect.center(), Align2::CENTER_CENTER, label, font(size), tc);
    }
    resp
}

/// The fill of a lit control: the accent blue lightens to #6ba6ff under the mouse.
pub fn lit_fill(on_color: Color32, hovered: bool) -> Color32 {
    // HV-136: in booth mode a lit state is white (see `darkbooth::lit`)
    if crate::darkbooth::active() {
        return Color32::WHITE;
    }
    if hovered && on_color == DECK_BLUE { DECK_BLUE_HOVER } else { on_color }
}

/// A placeholder cover: a soft gradient tile made from a seed (no artwork is copied).
pub fn cover(ui: &Ui, rect: Rect, seed: u64) {
    let h = seed.wrapping_mul(0x9E3779B97F4A7C15);
    let c1 = Color32::from_rgb(60 + (h & 0x7f) as u8, 40 + ((h >> 8) & 0x7f) as u8, 60 + ((h >> 16) & 0x7f) as u8);
    let c2 = Color32::from_rgb(20 + ((h >> 24) & 0x3f) as u8, 30 + ((h >> 32) & 0x5f) as u8, 50 + ((h >> 40) & 0x7f) as u8);
    let mut mesh = eframe::egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), c1);
    mesh.colored_vertex(rect.right_top(), c2);
    mesh.colored_vertex(rect.right_bottom(), c1);
    mesh.colored_vertex(rect.left_bottom(), c2);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().circle_stroke(rect.center(), rect.width() * 0.28, Stroke::new(1.0, Color32::from_white_alpha(60)));
}

/// Press and release edges of a control held with the left mouse button (momentary controls:
/// CUE, CUP, hotcues, Reverse, beat jumps, the waveform).
pub fn press_edges(ui: &Ui, resp: &Response) -> (bool, bool) {
    let down = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    let id = resp.id.with("held");
    let was = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if down != was {
        ui.data_mut(|d| d.insert_temp(id, down));
    }
    (down && !was, !down && was)
}

/// A flat button that reports when it is pressed and released.
pub fn hold_btn(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, on_color: Color32) -> (Response, bool, bool) {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let held = resp.is_pointer_button_down_on();
    let p = ui.painter();
    let fill = if on || held { on_color } else if resp.hovered() { grey(48) } else { grey(34) };
    p.rect_filled(rect, CornerRadius::from(1.0), fill);
    let tc = if on || held { Color32::WHITE } else { TEXT };
    let size = (rect.height() * 0.6).clamp(8.0, 14.0);
    if let Some(name) = label.strip_prefix('@') {
        draw_icon(ui, rect.center(), size * 0.45, name, tc);
    } else {
        p.text(rect.center(), Align2::CENTER_CENTER, label, font(size), tc);
    }
    let (a, b) = press_edges(ui, &resp);
    (resp, a, b)
}

#[cfg(test)]
mod hv077_tests {
    use super::*;

    #[test]
    fn the_fitted_spectrum_is_orange_brown_on_bass_violet_blue_on_hats_and_pink_on_both() {
        // HV-077, Traktor 4.4.1's Spectrum on the user's track: a kick with a little of its
        // body's mids goes orange-brown, a hat blue, both together pink; never brighter than 200
        let kick = spectrum_fitted(0.5, 0.2, 0.01);
        assert!(kick.r() > kick.g() && kick.g() > kick.b() && kick.g() > 40, "{kick:?}");
        let hat = spectrum_fitted(0.02, 0.02, 0.2);
        assert!(hat.b() > hat.r() && hat.b() > hat.g(), "{hat:?}");
        let both = spectrum_fitted(0.4, 0.05, 0.14);
        assert!(both.r() > both.g() && both.b() > both.g(), "{both:?}");
        assert!([kick, hat, both].iter().all(|c| c.r().max(c.g()).max(c.b()) <= 200));
        assert_eq!(spectrum_fitted(0.0, 0.0, 0.0), SPEC_SILENT);
    }

    #[test]
    fn the_fitted_tone_puts_hats_near_white_and_bass_at_the_dark_end() {
        let bass = tone_fitted(0.5, 0.1, 0.005);
        let hat = tone_fitted(0.05, 0.05, 0.2);
        assert!(bass < 0.1 && hat > 0.8, "bass {bass}, hat {hat}");
        // the fitted ramps run dark to light in every mode
        for stops in [&ULTRAVIOLET_FIT, &INFRARED_FIT, &XRAY_FIT] {
            let lum = |t: f32| {
                let c = ramp(stops, t);
                c.r() as u32 + c.g() as u32 + c.b() as u32
            };
            assert!(lum(0.0) < lum(0.5) && lum(0.5) < lum(1.0));
        }
    }
}

#[cfg(test)]
mod widget_tip_tests {
    use super::*;

    /// 1.0.2 (rc.1 delta): the Loop Recorder GAIN tip's long sentence ran as one clipped line off the window's left edge.
    #[test]
    fn a_value_tip_keeps_only_its_value_in_the_value_place() {
        let (v, more) = split_value_tip("GAIN +2.5 dB
With External mixing the loop's GAIN starts at +2.5 dB to match a mixer with faders and EQs open; adjust the GAIN dial (-18...+18 dB) for your rig.");
        assert_eq!(v, "GAIN +2.5 dB");
        assert!(more.as_deref().is_some_and(|m| m.starts_with("With External mixing") && !m.contains('\n')));
        assert_eq!(split_value_tip("DRY/WET 50 %"), ("DRY/WET 50 %".to_string(), None));
        assert_eq!(split_value_tip("X 1
  
"), ("X 1".to_string(), None), "an empty rest is no explanation");
    }

    #[test]
    fn the_explanation_wraps_inside_a_window_even_at_the_left_edge() {
        use eframe::egui;
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        let mut seen = Rect::NOTHING;
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            // a tooltip-style area placed at the knob's left edge, as the hover is
            let r = egui::Area::new(egui::Id::new("tt")).fixed_pos(pos2(2.0, 100.0)).show(ui.ctx(), |ui| {
                ui.set_max_width(TIP_WIDE);
                ui.add(egui::Label::new("With External mixing the loop's GAIN starts at +2.5 dB to match a mixer with faders and EQs open; adjust the GAIN dial (-18...+18 dB) for your rig.").wrap());
            });
            seen = r.response.rect;
        });
        out.textures_delta.clear();
        assert!(seen.width() <= TIP_WIDE + 1.0, "wraps at the maximum width: {seen:?}");
        assert!(seen.height() > 20.0, "it is more than one line: {seen:?}");
        assert!(screen.contains_rect(seen), "inside the window: {seen:?}");
    }
}
