//! The Inter font (v4.1, SIL Open Font License, see assets/fonts/Inter-LICENSE.txt): Regular for body text at 13/400 and Medium for the 500 weights of the
//! design system (SYS-019/020/021). Embedded in the program; `add_to` puts it first in the Proportional family. The one call that makes it the app's body font
//! is `crate::inter::add_to(&mut fonts)` in `theme::install`, before `ctx.set_fonts` (theme.rs is DEV3's).
use eframe::egui;

const REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const LIGHT: &[u8] = include_bytes!("../assets/fonts/Inter-Light.ttf");

/// Name of the weight-500 family, for titles: `egui::FontFamily::Name("Inter Medium".into())`.
pub const MEDIUM_FAMILY: &str = "Inter Medium";
/// Name of the weight-600 family, for the boards' bold (e.g. a notice title): `egui::FontFamily::Name("Inter SemiBold".into())`.
pub const SEMIBOLD_FAMILY: &str = "Inter SemiBold";
/// Name of the weight-300 family: the thin face of the "Crate" wordmark (SYS-024; the board's Helvetica Neue Light is not shipped, Inter Light is the light face the app has).
pub const LIGHT_FAMILY: &str = "Inter Light";

pub fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(SEMIBOLD_FAMILY.into()))
}

pub fn add_to(fonts: &mut egui::FontDefinitions) {
    fonts.font_data.insert("Inter".to_string(), std::sync::Arc::new(egui::FontData::from_static(REGULAR)));
    fonts.font_data.insert("Inter Medium".to_string(), std::sync::Arc::new(egui::FontData::from_static(MEDIUM)));
    fonts.font_data.insert("Inter Light".to_string(), std::sync::Arc::new(egui::FontData::from_static(LIGHT)));
    fonts.families.entry(egui::FontFamily::Name(LIGHT_FAMILY.into())).or_default().extend(["Inter Light".to_string(), "Inter".to_string()]);
    fonts.font_data.insert("Inter SemiBold".to_string(), std::sync::Arc::new(egui::FontData::from_static(SEMIBOLD)));
    fonts.families.entry(egui::FontFamily::Name(SEMIBOLD_FAMILY.into())).or_default().extend(["Inter SemiBold".to_string(), "Inter".to_string()]);
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "Inter".to_string());
    fonts.families.entry(egui::FontFamily::Name(MEDIUM_FAMILY.into())).or_default().extend(["Inter Medium".to_string(), "Inter".to_string()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SYS-021: Inter is embedded, loads, comes first in the body family, and a 13 px label lays out with it.
    #[test]
    fn sys_021_inter_is_embedded_and_is_the_first_body_font() {
        assert_eq!(&REGULAR[..4], &[0, 1, 0, 0]);
        assert_eq!(&MEDIUM[..4], &[0, 1, 0, 0]);
        assert_eq!(&SEMIBOLD[..4], &[0, 1, 0, 0]);
        assert_eq!(&LIGHT[..4], &[0, 1, 0, 0]);
        let mut fonts = egui::FontDefinitions::default();
        add_to(&mut fonts);
        assert_eq!(fonts.families[&egui::FontFamily::Proportional][0], "Inter");
        assert_eq!(fonts.families[&egui::FontFamily::Name(MEDIUM_FAMILY.into())][0], "Inter Medium");
        assert_eq!(fonts.families[&egui::FontFamily::Name(SEMIBOLD_FAMILY.into())][0], "Inter SemiBold");
        assert_eq!(fonts.families[&egui::FontFamily::Name(LIGHT_FAMILY.into())][0], "Inter Light");
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0))), ..Default::default() };
        let mut w = 0.0;
        let mut out = ctx.run_ui(raw, |ui| {
            w = ui.painter().layout_no_wrap("Body 13 / 400, Inter".to_string(), egui::FontId::proportional(13.0), egui::Color32::WHITE).size().x;
        });
        out.textures_delta.clear(); // a test context never paints: epaint panics if a frame's texture changes are dropped unapplied
        assert!(w > 50.0, "the text did not lay out: {w}");
    }
}
