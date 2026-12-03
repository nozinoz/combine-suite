//! The dark theme only (user 27 Nov), colours taken from the approved design canvas (Main.dc.html).
use eframe::egui::{self, Color32};

pub const BG: Color32 = Color32::from_rgb(0x0E, 0x0F, 0x12);
pub const PANEL: Color32 = Color32::from_rgb(0x1C, 0x1F, 0x24);
pub const PANEL_2: Color32 = Color32::from_rgb(0x26, 0x29, 0x30);
pub const LINE: Color32 = Color32::from_rgb(0x3A, 0x3F, 0x48);
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xE9, 0xEB);
pub const GREY: Color32 = Color32::from_rgb(0x8A, 0x8F, 0x98);
pub const ACCENT: Color32 = Color32::from_rgb(0x4C, 0x9A, 0xFF);

// the approved Library board's tokens (Design Studio, 1 Dec)
pub const BOARD_BAR: Color32 = Color32::from_rgb(0x15, 0x17, 0x1B);
pub const BOARD_PANEL: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
pub const BOARD_RAISE: Color32 = Color32::from_rgb(0x1E, 0x21, 0x27);
pub const BOARD_LINE: Color32 = Color32::from_rgb(0x26, 0x29, 0x30);
pub const BOARD_ROW_LINE: Color32 = Color32::from_rgb(0x1C, 0x1F, 0x24);
pub const TEXT_2: Color32 = Color32::from_rgb(0xB9, 0xBD, 0xC4);
pub const OK_TEXT: Color32 = Color32::from_rgb(0x9F, 0xE0, 0xB4);
pub const OK: Color32 = Color32::from_rgb(0x5C, 0xC9, 0x8A);
pub const DANGER: Color32 = Color32::from_rgb(0xF2, 0x8B, 0x82);
pub const WARN: Color32 = Color32::from_rgb(0xE3, 0xC0, 0x6A);
pub const SEL: Color32 = Color32::from_rgb(0x1D, 0x2A, 0x3D);
pub const ART_TEXT: Color32 = Color32::from_rgb(0x6F, 0x74, 0x7D);

pub const RAIL: Color32 = Color32::from_rgb(0x10, 0x12, 0x16);
pub const LINE2: Color32 = Color32::from_rgb(0x30, 0x34, 0x3C);
pub const ACCENT_FILL: Color32 = Color32::from_rgb(0x1D, 0x3A, 0x66);
pub const ACCENT_LINE: Color32 = Color32::from_rgb(0x36, 0x50, 0x6F);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0xCF, 0xE2, 0xFF);
pub const OK_FILL: Color32 = Color32::from_rgb(0x16, 0x25, 0x1C);
pub const OK_LINE: Color32 = Color32::from_rgb(0x2C, 0x5A, 0x3E);
pub const WARN_FILL: Color32 = Color32::from_rgb(0x2A, 0x21, 0x13);
pub const WARN_LINE: Color32 = Color32::from_rgb(0x5A, 0x45, 0x20);
pub const WARN_TEXT: Color32 = Color32::from_rgb(0xF1, 0xD3, 0xA0);
pub const DANGER_FILL: Color32 = Color32::from_rgb(0x3A, 0x1E, 0x1C);
pub const DANGER_LINE: Color32 = Color32::from_rgb(0x6A, 0x2E, 0x2A);

pub fn install(ctx: &egui::Context) {
    // a symbol font after the built-in ones: the glyphs they lack (rail icons, the lock) come from it; nothing is changed if it is not there
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [("symbols", r"C:\Windows\Fonts\seguisym.ttf")] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.to_string(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(name.to_string());
            }
        }
    }
    crate::inter::add_to(&mut fonts);
    ctx.set_fonts(fonts);
    let mut v = egui::Visuals::dark();
    // SYS-005/006/007: panels and the table body are the board's "panel" #121418, bars "bar" #15171B (set on the top bar and footer), buttons and inputs "raise" #1E2127
    v.panel_fill = BOARD_PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = BG;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = BOARD_RAISE;
    v.widgets.inactive.weak_bg_fill = BOARD_RAISE;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, LINE2);
    v.widgets.hovered.weak_bg_fill = PANEL_2;
    v.widgets.hovered.bg_fill = PANEL_2;
    v.widgets.noninteractive.weak_bg_fill = BOARD_RAISE;
    ctx.set_visuals(v);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(c: Color32) -> String {
        format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
    }

    /// SYS-004..018: the colour card's fifteen tokens, by name, as the System board draws them.
    #[test]
    fn sys_004_to_018_the_colour_tokens_are_the_boards() {
        let t = [(BG, "#0E0F12"), (BOARD_BAR, "#15171B"), (BOARD_PANEL, "#121418"), (BOARD_RAISE, "#1E2127"), (BOARD_LINE, "#262930"), (LINE2, "#30343C"), (TEXT, "#E8E9EB"), (TEXT_2, "#B9BDC4"), (GREY, "#8A8F98"), (ACCENT, "#4C9AFF"), (ACCENT_FILL, "#1D3A66"), (SEL, "#1D2A3D"), (OK, "#5CC98A"), (WARN, "#E3C06A"), (DANGER, "#F28B82")];
        for (c, h) in t {
            assert_eq!(hex(c), h);
        }
    }

    /// SYS-005/006/007: the visuals the widgets draw with use the board's panel and raise fills.
    #[test]
    fn sys_005_006_007_panels_and_buttons_use_the_board_fills() {
        let ctx = egui::Context::default();
        install(&ctx);
        let v = ctx.global_style().visuals.clone();
        assert_eq!(v.panel_fill, BOARD_PANEL);
        assert_eq!(v.widgets.inactive.weak_bg_fill, BOARD_RAISE);
        assert_eq!(v.widgets.inactive.bg_fill, BOARD_RAISE);
    }
}
