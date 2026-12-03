//! The Editor's stem drawing (EDT-029, 034..036, 040..043, 045, 073..080). Crate has no stem engine, so every stem control is drawn as the board has it,
//! dimmed and doing nothing (Strategy, 3 Dec: "drawn controls are always shown"). In the app no song has stems, so only the dimmed "Stems" button shows.
//! Test renders only: `CRATE_SHOT_EDITOR_STEMS=on|off|working` shows the board's sample stems state (stems made, view on / off, or the 62 % progress).
use eframe::egui::{self, Color32, RichText};

use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    None,
    Working,
    Off,
    On,
}

/// The sample state of the board; always `None` outside a test render.
pub fn mode() -> Mode {
    match std::env::var("CRATE_SHOT_EDITOR_STEMS").ok().as_deref() {
        Some("working") => Mode::Working,
        Some("off") => Mode::Off,
        Some("") | None => Mode::None,
        Some(_) => Mode::On,
    }
}

pub const NAMES: [&str; 4] = ["Drums", "Bass", "Vocals", "Other"];
pub const COLOURS: [Color32; 4] = [Color32::from_rgb(0xF2, 0x8B, 0x82), Color32::from_rgb(0xE3, 0xA2, 0x4A), Color32::from_rgb(0x5C, 0xC9, 0x8A), Color32::from_rgb(0xB9, 0x8C, 0xF5)];
const BLEED: [(f32, bool); 4] = [(0.18, true), (0.30, true), (0.64, false), (0.22, true)];
const DIALS: [[(&str, u32); 4]; 4] = [
    [("HP", 20), ("LP", 90), ("Gate", 10), ("Level", 70)],
    [("HP", 10), ("LP", 50), ("Gate", 0), ("Level", 80)],
    [("HP", 45), ("LP", 85), ("Gate", 35), ("Level", 60)],
    [("HP", 15), ("LP", 80), ("Gate", 0), ("Level", 65)],
];
const GREEN: Color32 = Color32::from_rgb(0x5C, 0xC9, 0x8A);
const AMBER: Color32 = Color32::from_rgb(0xE3, 0xA2, 0x4A);
const LANE_GREY: Color32 = Color32::from_rgb(0x3A, 0x3F, 0x48);

/// EDT-029: four lanes in the zoomed section (label top-left in the lane colour; Vocals is the only one not muted in the board's sample).
pub fn lanes(p: &egui::Painter, zr: egui::Rect) {
    p.rect_filled(zr, 0.0, Color32::from_rgb(0x0B, 0x0C, 0x0F));
    let h = zr.height() / 4.0;
    for i in 0..4 {
        let lane = egui::Rect::from_min_size(egui::pos2(zr.left(), zr.top() + i as f32 * h), egui::vec2(zr.width(), h));
        let col = COLOURS[i];
        let mid = lane.center().y;
        let mut x = 0.0;
        while x < lane.width() {
            let t = x as f64 * 0.05 + i as f64 * 1.7;
            let a = (0.35 + 0.35 * (t * 0.7).sin().abs() + 0.2 * (t * 2.3).cos().abs()).min(1.0) as f32 * (h / 2.0 - 2.0);
            p.line_segment([egui::pos2(lane.left() + x + 1.0, mid - a), egui::pos2(lane.left() + x + 1.0, mid + a)], egui::Stroke::new(2.0, col.gamma_multiply(0.75)));
            x += 3.0;
        }
        p.text(lane.left_top() + egui::vec2(6.0, 2.0), egui::Align2::LEFT_TOP, NAMES[i], egui::FontId::proportional(9.5), col);
        if i < 3 {
            p.hline(lane.x_range(), lane.bottom(), egui::Stroke::new(1.0, LANE_GREY));
        }
    }
}

fn dial(ui: &mut egui::Ui, label: &str, pct: u32) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
    let c = r.center() - egui::vec2(0.0, 5.0);
    let p = ui.painter();
    let arc = |from: f32, to: f32, col: Color32| {
        let n = 20;
        let pts: Vec<egui::Pos2> = (0..=n).map(|k| {
            let a = from + (to - from) * k as f32 / n as f32;
            c + egui::vec2(a.cos(), a.sin()) * 11.0
        }).collect();
        p.add(egui::Shape::line(pts, egui::Stroke::new(2.5, col)));
    };
    let (a0, a1) = (std::f32::consts::PI * 0.75, std::f32::consts::PI * 2.25);
    arc(a0, a1, LANE_GREY);
    if pct > 0 {
        arc(a0, a0 + (a1 - a0) * pct as f32 / 100.0, theme::ACCENT_LINE);
    }
    p.text(egui::pos2(r.center().x, r.bottom() - 5.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(9.0), theme::GREY);
    resp.on_hover_text(format!("{pct} percent"));
}

/// EDT-040..043: the four 44 px stem strips (left border in the stem colour, label, bleed bar, M and S, four dials); dimmed.
pub fn strips(ui: &mut egui::Ui) {
    ui.add_enabled_ui(false, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for i in 0..4 {
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 6.0, theme::BOARD_BAR);
            p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), 1.0, COLOURS[i]);
            p.text(r.left_center() + egui::vec2(14.0, -8.0), egui::Align2::LEFT_CENTER, NAMES[i], egui::FontId::proportional(12.0), theme::TEXT);
            // the bleed mini-bar
            let br = egui::Rect::from_min_size(r.left_center() + egui::vec2(14.0, 4.0), egui::vec2(60.0, 4.0));
            p.rect_filled(br, 2.0, LANE_GREY);
            p.rect_filled(egui::Rect::from_min_size(br.min, egui::vec2(br.width() * BLEED[i].0, 4.0)), 2.0, if BLEED[i].1 { GREEN } else { AMBER });
            p.text(br.right_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("bleed {}%", (BLEED[i].0 * 100.0) as u32), egui::FontId::proportional(9.0), theme::GREY);
            // M and S
            for (k, t) in ["M", "S"].into_iter().enumerate() {
                let b = egui::Rect::from_min_size(egui::pos2(r.left() + 190.0 + k as f32 * 28.0, r.center().y - 10.0), egui::vec2(24.0, 20.0));
                p.rect_filled(b, 4.0, theme::BOARD_RAISE);
                p.rect_stroke(b, 4.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                p.text(b.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(11.0), theme::TEXT_2);
            }
            // the dials, at the right
            let mut x = r.right() - 4.0 * 44.0 - 8.0;
            for (label, pct) in DIALS[i] {
                let mut dr = egui::Rect::from_min_size(egui::pos2(x, r.top() + 5.0), egui::vec2(34.0, 34.0));
                dr = dr.intersect(r);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(dr).layout(egui::Layout::top_down(egui::Align::Min)));
                dial(&mut child, label, pct);
                x += 44.0;
            }
        }
    });
}

/// EDT-080: the line under the editor.
pub fn separated_line(ui: &mut egui::Ui) {
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 16.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new("Stems separated 27 Nov \u{00B7} HT-Demucs \u{00B7} 16-bit FLAC").size(10.0).color(theme::GREY));
    });
}

/// EDT-035: the working state of the Stems button, 62 % and the "skip ahead (mock)" button; dimmed.
pub fn working(ui: &mut egui::Ui) {
    ui.add_enabled_ui(false, |ui| {
        ui.add(egui::Button::new(RichText::new("skip ahead (mock)").size(11.0)).corner_radius(6.0));
        let (r, _) = ui.allocate_exact_size(egui::vec2(80.0, 6.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 3.0, LANE_GREY);
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * 0.62, 6.0)), 3.0, theme::ACCENT_LINE);
        ui.label(RichText::new("Making high-quality stems\u{2026} 62%").size(12.0).color(theme::TEXT_2));
    });
}

/// EDT-073..078: the Stems tab, five cards in a row; every control dimmed.
pub fn tab(ui: &mut egui::Ui) {
    let cards: [(&str, Color32, &str, [&str; 3]); 5] = [
        ("Clean up", GREEN, "Pick a stem, then remove what leaked into it", ["De-bleed", "De-reverb", "De-noise"]),
        ("Rebuild", theme::ACCENT_LINE, "Separate again, or split finer", ["Re-separate selection", "Finer split\u{2026}", "Move sound to stem\u{2026}"]),
        ("Vocal", AMBER, "Works on the vocals stem", ["Pitch / key \u{00B1}", "Tune to 8A", "Cut phrase"]),
        ("Check", COLOURS[3], "See and hear the result", ["Spectral view", "A/B with original", "Sum check"]),
        ("Versions", theme::GREY, "Version 2 \u{00B7} cleaned (1 earlier)", ["Earlier versions\u{2026}", "Export stems", "Remove stems"]),
    ];
    ui.add_enabled_ui(false, |ui| {
        ui.columns(5, |cols| {
            for (i, (title, col, desc, items)) in cards.iter().enumerate() {
                let ui = &mut cols[i];
                egui::Frame::new().fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(8.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(*title).size(12.0).strong().color(*col));
                    ui.label(RichText::new(*desc).size(10.0).color(theme::GREY));
                    ui.add_space(4.0);
                    if i == 0 {
                        ui.horizontal_wrapped(|ui| {
                            for (k, n) in NAMES.iter().enumerate() {
                                let on = k == 2;
                                ui.add(egui::Button::new(RichText::new(*n).size(10.0)).stroke(egui::Stroke::new(1.0, if on { COLOURS[k] } else { theme::LINE2 })).corner_radius(5.0));
                            }
                        });
                    }
                    for it in items {
                        let red = *it == "Remove stems";
                        ui.add(egui::Button::new(RichText::new(*it).size(11.0).color(if red { Color32::from_rgb(0xF2, 0x8B, 0x82) } else { theme::TEXT_2 })).corner_radius(5.0));
                    }
                });
            }
        });
    });
}
