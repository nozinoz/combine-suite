//! The dark theme only (user 27 Nov), colours taken from the approved design canvas (Main.dc.html).
use eframe::egui::{self, Color32};

pub const BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x14);
pub const PANEL: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1E);
pub const PANEL_2: Color32 = Color32::from_rgb(0x23, 0x23, 0x29);
pub const LINE: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x35);
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
pub const GREY: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xAA);
pub const ACCENT: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);

// Analog Console suite tokens (Combine Suite, 4 Dec)
pub const BOARD_BAR: Color32 = Color32::from_rgb(0x16, 0x16, 0x1A);
pub const BOARD_PANEL: Color32 = Color32::from_rgb(0x12, 0x12, 0x14);
pub const BOARD_RAISE: Color32 = Color32::from_rgb(0x23, 0x23, 0x29);
pub const BOARD_LINE: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x35);
pub const BOARD_ROW_LINE: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x24);
pub const TEXT_2: Color32 = Color32::from_rgb(0xB9, 0xBD, 0xC4);
pub const OK_TEXT: Color32 = Color32::from_rgb(0x9F, 0xE0, 0xB4);
pub const OK: Color32 = Color32::from_rgb(0x5C, 0xC9, 0x8A);
pub const DANGER: Color32 = Color32::from_rgb(0xF2, 0x8B, 0x82);
pub const WARN: Color32 = Color32::from_rgb(0xE3, 0xC0, 0x6A);
pub const SEL: Color32 = Color32::from_rgb(0x2E, 0x25, 0x16);
pub const ART_TEXT: Color32 = Color32::from_rgb(0x71, 0x71, 0x7A);

pub const RAIL: Color32 = Color32::from_rgb(0x16, 0x16, 0x1A);
pub const LINE2: Color32 = Color32::from_rgb(0x3E, 0x3E, 0x48);
pub const ACCENT_FILL: Color32 = Color32::from_rgb(0x36, 0x27, 0x12);
pub const ACCENT_LINE: Color32 = Color32::from_rgb(0x78, 0x4F, 0x12);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0xFD, 0xE6, 0x8A);
pub const OK_FILL: Color32 = Color32::from_rgb(0x16, 0x25, 0x1C);
pub const OK_LINE: Color32 = Color32::from_rgb(0x2C, 0x5A, 0x3E);
pub const WARN_FILL: Color32 = Color32::from_rgb(0x2A, 0x21, 0x13);
pub const WARN_LINE: Color32 = Color32::from_rgb(0x5A, 0x45, 0x20);
pub const WARN_TEXT: Color32 = Color32::from_rgb(0xF1, 0xD3, 0xA0);
pub const DANGER_FILL: Color32 = Color32::from_rgb(0x3A, 0x1E, 0x1C);
pub const DANGER_LINE: Color32 = Color32::from_rgb(0x6A, 0x2E, 0x2A);

pub fn semibold(size: f32) -> egui::FontId {
    crate::inter::semibold(size)
}

pub fn install(ctx: &egui::Context) {
    // a symbol font after the built-in ones: the glyphs they lack (rail icons, the lock) come from it; nothing is changed if it is not there
    let mut fonts = egui::FontDefinitions::default();
    let mut has_symbols = false;
    for (name, path) in [("symbols", r"C:\Windows\Fonts\seguisym.ttf")] {
        if let Ok(bytes) = std::fs::read(path) {
            has_symbols = true;
            fonts.font_data.insert(name.to_string(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(name.to_string());
            }
        }
    }
    crate::inter::add_to(&mut fonts);
    if has_symbols {
        for fam in [crate::inter::MEDIUM_FAMILY, crate::inter::SEMIBOLD_FAMILY, crate::inter::LIGHT_FAMILY] {
            fonts.families.entry(egui::FontFamily::Name(fam.into())).or_default().push("symbols".to_string());
        }
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(egui::TextStyle::Heading, semibold(20.0));
    });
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
        let t = [(BG, "#121214"), (BOARD_BAR, "#16161A"), (BOARD_PANEL, "#121214"), (BOARD_RAISE, "#232329"), (BOARD_LINE, "#2D2D35"), (LINE2, "#3E3E48"), (TEXT, "#F4F4F5"), (TEXT_2, "#B9BDC4"), (GREY, "#A1A1AA"), (ACCENT, "#F59E0B"), (ACCENT_FILL, "#362712"), (SEL, "#2E2516"), (OK, "#5CC98A"), (WARN, "#E3C06A"), (DANGER, "#F28B82")];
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

    #[test]
    fn heading_text_style_uses_inter_semibold() {
        let ctx = egui::Context::default();
        install(&ctx);
        let style = ctx.global_style();
        let heading = &style.text_styles[&egui::TextStyle::Heading];
        assert_eq!(heading.family, egui::FontFamily::Name(crate::inter::SEMIBOLD_FAMILY.into()));
    }
}
