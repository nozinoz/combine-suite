//! Test render only (CRATE_SHOT_VIEW=system, with --screenshot): the System board, the design-system reference sheet, drawn with the app's own tokens (theme.rs) and
//! widgets (the buttons, pills, switch and inputs the pages use), so it can be compared with the board pixel for pixel. SYS-003..041. No rail tile leads here and
//! nothing is saved. A token that differs from the sheet is a theme.rs matter (DEV3), not changed here.
use super::gigs_page::btn;
use crate::theme;
use eframe::egui::{self, Color32, RichText};

const COLOURS: [(&str, Color32, &str); 15] = [
    ("bg", theme::BG, "App ground"),
    ("bar", theme::BOARD_BAR, "Bars, table head"),
    ("panel", theme::BOARD_PANEL, "Panels, sidebars"),
    ("raise", theme::BOARD_RAISE, "Buttons, inputs"),
    ("line", theme::BOARD_LINE, "Dividers"),
    ("line2", theme::LINE2, "Control borders"),
    ("text", theme::TEXT, "Text"),
    ("text2", theme::TEXT_2, "Secondary text"),
    ("muted", theme::GREY, "Labels, hints"),
    ("accent", theme::ACCENT, "Accent"),
    ("accentfill", theme::ACCENT_FILL, "Accent fill"),
    ("sel", theme::SEL, "Selected row"),
    ("ok", theme::OK, "Good"),
    ("warn", theme::WARN, "Attention"),
    ("danger", theme::DANGER, "Problem"),
];

fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn card(ui: &mut egui::Ui, w: f32, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(theme::BOARD_BAR).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(10.0).inner_margin(16.0).show(ui, |ui| {
        ui.set_width(w - 34.0); // the 1 px border is outside the width: the cards sit exactly 24 px apart
        ui.set_min_height(530.0); // the board's three cards are stretched to one height, 564 px
        ui.label(RichText::new(title).size(15.0).color(theme::TEXT));
        ui.add_space(11.0);
        body(ui);
    });
}

fn pill(ui: &mut egui::Ui, text: &str, kind: u8) {
    super::CrateApp::pill(ui, text, kind);
}

pub(super) fn system_sheet_ui(ui: &mut egui::Ui) {
    let full = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full, 0.0, theme::BG);
    // SYS-002: the System board's rail carries a drag handle at the top-left of every tile between Home and Preferences. The real rail has none (HOM-003 /
    // ORG-003), so the sheet draws them itself, over the rail beside it: tiles 66x58, 4 apart, the first 12 below the rail's top, 7 in from its left.
    {
        let rail_left = full.left() - 80.0;
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("sys-rail-handles")));
        for n in 1..=6 {
            let tile_top = full.top() + 12.0 + n as f32 * 62.0;
            p.text(egui::pos2(rail_left + 7.0 + 8.0, tile_top + 6.0), egui::Align2::LEFT_TOP, "\u{22EE}\u{22EE}", egui::FontId::proportional(10.0), theme::GREY);
        }
    }
    // three cards in a 3-column grid: 28 px padding, 24 px gap
    let w = ((full.width() - 56.0 - 48.0) / 3.0).floor();
    for col in 0..3 {
        let area = egui::Rect::from_min_size(egui::pos2(full.left() + 28.0 + col as f32 * (w + 24.0), full.top() + 28.0), egui::vec2(w, full.height() - 56.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| match col {
            0 => card(ui, w, "Colour", |ui| {
                for (name, c, role) in COLOURS {
                    // the board's row: swatch 36x24, then name (90), hex (80) and role in columns 12 px apart, rows 34 px apart
                    let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::hover());
                    let r = egui::Rect::from_min_size(row.min, egui::vec2(36.0, 24.0));
                    ui.painter().rect_filled(r, 4.0, c);
                    ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                    let mid = row.center().y;
                    ui.painter().text(egui::pos2(row.left() + 48.0, mid), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), theme::TEXT);
                    ui.painter().text(egui::pos2(row.left() + 150.0, mid), egui::Align2::LEFT_CENTER, hex(c), egui::FontId::proportional(12.0), theme::GREY);
                    ui.painter().text(egui::pos2(row.left() + 242.0, mid), egui::Align2::LEFT_CENTER, role, egui::FontId::proportional(12.0), theme::GREY);
                    ui.add_space(10.0 - ui.spacing().item_spacing.y);
                }
            }),
            1 => card(ui, w, "Type, space, shape", |ui| {
                ui.spacing_mut().item_spacing.y = 15.0; // the board's lines sit 27-36 px apart
                ui.label(RichText::new("Page title 20 / 500").size(20.0).color(theme::TEXT));
                ui.label(RichText::new("Section title 15 / 500").size(15.0).color(theme::TEXT));
                ui.label(RichText::new("Body 13 / 400, Inter").size(13.0).color(theme::TEXT));
                ui.label(RichText::new("Secondary 12 \u{00B7} muted on dark, 5.5:1 or better").size(12.0).color(theme::GREY));
                ui.label(RichText::new("LABEL 11, CAPITALS").size(11.0).color(theme::GREY));
                // SYS-024: the wordmark is thin: the light face (the theme registers it with theme::install via inter::add_to)
                ui.label(RichText::new("Crate wordmark, thin Helvetica").font(egui::FontId::new(16.0, egui::FontFamily::Name(crate::inter::LIGHT_FAMILY.into()))).color(theme::TEXT));
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(4.0);
                for (k, v) in [("Spacing", "4 \u{00B7} 8 \u{00B7} 12 \u{00B7} 16 \u{00B7} 24"), ("Radius", "6 small \u{00B7} 8 controls \u{00B7} 10 cards \u{00B7} 12 windows"), ("Control height", "26 small \u{00B7} 32 standard \u{00B7} 36 search"), ("Shell", "top bar 40 \u{00B7} rail 80 \u{00B7} panel 340 \u{00B7} footer 36"), ("Page header", "64, title 20, actions right")] {
                    // the board: the value starts in a column 122 px from the label, in the text colour; rows 24 px apart, no dividers
                    let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
                    ui.painter().text(egui::pos2(row.left(), row.center().y), egui::Align2::LEFT_CENTER, k, egui::FontId::proportional(12.0), theme::GREY);
                    ui.painter().text(egui::pos2(row.left() + 122.0, row.center().y), egui::Align2::LEFT_CENTER, v, egui::FontId::proportional(12.0), theme::TEXT);
                }
            }),
            _ => card(ui, w, "Controls", |ui| {
                ui.spacing_mut().item_spacing.y = 14.0; // the board's controls are 14 px apart
                // buttons: secondary 32, primary 32, small 26, icon
                ui.horizontal(|ui| {
                    for (t, primary, h, wd) in [("Secondary", false, 32.0, 93.0), ("Primary", true, 32.0, 74.0), ("Small", false, 26.0, 53.0), ("\u{2261}", false, 32.0, 32.0)] {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(wd, h), egui::Sense::hover());
                        btn(ui, r, t, primary, false);
                    }
                });
                ui.horizontal(|ui| {
                    // the chip: key:8A with its remove mark
                    let g = ui.painter().layout_no_wrap("key:8A \u{00D7}".to_string(), egui::FontId::proportional(12.0), theme::ACCENT_TEXT);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(g.size().x + 16.0, 22.0), egui::Sense::hover());
                    ui.painter().rect(r, 11.0, theme::ACCENT_FILL, egui::Stroke::new(1.0, theme::ACCENT_LINE), egui::StrokeKind::Inside);
                    ui.painter().galley(r.center() - g.size() / 2.0, g, theme::ACCENT_TEXT);
                    pill(ui, "checked", 1);
                    pill(ui, "attention", 2);
                    pill(ui, "problem", 3);
                });
                ui.horizontal(|ui| {
                    super::prefs_page::switch(ui, true, "sys-on");
                    super::prefs_page::switch(ui, false, "sys-off");
                    ui.add_space(8.0);
                    // the board draws the switches and the two check boxes on one line
                    for (on, t) in [(true, "Checked"), (false, "Unchecked")] {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                        ui.painter().rect(r, 4.0, if on { theme::ACCENT_FILL } else { theme::BOARD_RAISE }, egui::Stroke::new(1.0, if on { theme::ACCENT } else { theme::LINE2 }), egui::StrokeKind::Inside);
                        if on {
                            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "\u{2713}", egui::FontId::proportional(12.0), theme::ACCENT_TEXT);
                        }
                        ui.label(RichText::new(t).size(12.5).color(theme::TEXT));
                        ui.add_space(8.0);
                    }
                });
                // the two notices
                egui::Frame::new().fill(theme::WARN_FILL).stroke(egui::Stroke::new(1.0, theme::WARN_LINE)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(24.0); // 38 px with its margin and line
                    ui.label(RichText::new("\u{24D8}  Notice, attention (amber)").size(12.0).color(theme::WARN_TEXT));
                });
                // the board's reassurance notice has no box: a 36 px row with the lock and the green text
                let (nr, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::hover());
                ui.painter().text(egui::pos2(nr.left() + 20.0, nr.center().y), egui::Align2::LEFT_CENTER, "\u{1F512}  Notice, reassurance (green), e.g. read only", egui::FontId::proportional(12.0), theme::OK_TEXT);
                // the choice row: a round check, selected fill, blue border
                let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
                ui.painter().rect(r, 10.0, theme::SEL, egui::Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
                ui.painter().circle_filled(egui::pos2(r.left() + 22.0, r.center().y), 9.0, theme::ACCENT);
                ui.painter().text(egui::pos2(r.left() + 22.0, r.center().y), egui::Align2::CENTER_CENTER, "\u{2713}", egui::FontId::proportional(11.0), Color32::WHITE);
                ui.painter().text(egui::pos2(r.left() + 42.0, r.center().y), egui::Align2::LEFT_CENTER, "Choice row (one of several)", egui::FontId::proportional(13.0), theme::TEXT);
                // the segmented switch: 274 x 32, segments 48 / 79 / 68 / 79 wide with a divider between them
                let (sr, _) = ui.allocate_exact_size(egui::vec2(274.0, 32.0), egui::Sense::hover());
                ui.painter().rect_stroke(sr, 7.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                let mut x = sr.left();
                for (i, (t, w)) in [("List", 48.0), ("Columns", 79.0), ("Covers", 68.0), ("Grouped", 79.0)].iter().enumerate() {
                    let seg = egui::Rect::from_min_size(egui::pos2(x, sr.top()), egui::vec2(*w, 32.0));
                    if i == 0 {
                        // SYS-038: "List" is the on segment: selected fill, bright text
                        ui.painter().rect_filled(seg.shrink(1.0), 6.0, theme::SEL);
                    } else {
                        ui.painter().vline(seg.left(), sr.top() + 1.0..=sr.bottom() - 1.0, egui::Stroke::new(1.0, theme::LINE2));
                    }
                    ui.painter().text(seg.center(), egui::Align2::CENTER_CENTER, *t, egui::FontId::proportional(13.0), if i == 0 { theme::TEXT } else { theme::GREY });
                    x += w;
                }
                // the input
                let mut text = "Input with text".to_string();
                ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()).margin(egui::Margin::symmetric(10, 8)));
                // the progress bar, 60 %
                let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
                ui.painter().rect_filled(bar, 3.0, theme::BOARD_LINE);
                ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * 0.6, 6.0)), 3.0, theme::ACCENT);
                ui.label(RichText::new("Right panels: \u{203A} in the header collapses to a 40 px strip with \u{2039} and a vertical label. Ctrl+B toggles. Home first and Preferences last in the rail, neither hideable; right-click the rail to customise. No channel letters, no version tags in any label.").size(11.5).color(theme::GREY));
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered_text() -> Vec<String> {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut out = Vec::new();
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() };
        let mut full = ctx.run_ui(raw, |ui| {
            system_sheet_ui(ui);
        });
        full.textures_delta.clear(); // a test context never paints: epaint panics if a frame's texture changes are dropped unapplied
        for cs in full.shapes {
            fn walk(s: &egui::epaint::Shape, out: &mut Vec<String>) {
                match s {
                    egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
                    egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)),
                    _ => {}
                }
            }
            walk(&cs.shape, &mut out);
        }
        out
    }

    /// SYS-003, SYS-019..041: the reference sheet draws every board text (type samples, the five table rows, the controls and the note) and the 15 colour rows
    /// with the board's hex values.
    #[test]
    fn sys_003_019_to_041_the_sheet_carries_every_board_text() {
        let t = rendered_text().join("\n");
        for want in [
            "Page title 20 / 500", "Section title 15 / 500", "Body 13 / 400, Inter", "LABEL 11, CAPITALS", "Crate wordmark, thin Helvetica",
            "4 \u{00B7} 8 \u{00B7} 12 \u{00B7} 16 \u{00B7} 24", "6 small \u{00B7} 8 controls \u{00B7} 10 cards \u{00B7} 12 windows", "26 small \u{00B7} 32 standard \u{00B7} 36 search",
            "top bar 40 \u{00B7} rail 80 \u{00B7} panel 340 \u{00B7} footer 36", "64, title 20, actions right",
            "Secondary", "Primary", "Small", "key:8A \u{00D7}", "checked", "attention", "problem", "Checked", "Unchecked",
            "Notice, attention (amber)", "Notice, reassurance (green), e.g. read only", "Choice row (one of several)", "List", "Columns", "Covers", "Grouped", "Input with text",
            "Ctrl+B toggles", "#F4F4F5", "#B9BDC4", "#A1A1AA", "#F59E0B", "#362712", "#2E2516", "#5CC98A", "#E3C06A", "#F28B82",
        ] {
            assert!(t.contains(want), "the sheet lacks: {want}");
        }
        assert_eq!(COLOURS.len(), 15);
    }
}
