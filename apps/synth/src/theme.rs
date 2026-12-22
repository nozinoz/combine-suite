//! Clean-room Combine:Forage visual design tokens, dark surface ramp,
//! 16-color Sound/Group/Scene palette, and layout geometry constants.

use eframe::egui::Color32;

// ---------------------------------------------------------------------------
// Core Dark Surface Ramp (SHL-002 / SHL-003 + NI NWL Colors.txt)
// ---------------------------------------------------------------------------
pub const BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const SURFACE_DEEP: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
pub const SURFACE_00: Color32 = Color32::from_rgb(0x18, 0x18, 0x18); // $colorSurface00
pub const SURFACE_00_ALT: Color32 = Color32::from_rgb(0x1D, 0x1D, 0x1D);
pub const SURFACE_05: Color32 = Color32::from_rgb(33, 33, 33); // #212121 ($colorSurface05)
pub const SURFACE_01: Color32 = Color32::from_rgb(0x26, 0x26, 0x26); // $colorSurface01
pub const SURFACE_02: Color32 = Color32::from_rgb(0x32, 0x32, 0x32); // $colorSurface02
pub const SURFACE_03: Color32 = Color32::from_rgb(0x3C, 0x3C, 0x3C); // $colorSurface03
pub const SURFACE_04: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x4A); // $colorSurface04
pub const SURFACE_ROW_SEL: Color32 = Color32::from_rgb(0x28, 0x28, 0x28);
pub const SURFACE_TEXT_EDIT: Color32 = Color32::from_rgb(24, 24, 24); // #181818 ($colorTextEditBackground)
pub const SURFACE_PRESET_BAR: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
pub const SURFACE_KEY: Color32 = Color32::from_rgb(0xE8, 0xE8, 0xE8);

pub const HEADER_GRAD_TOP: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1B);
pub const HEADER_GRAD_BOT: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);

pub const KNOB_TRACK_BG: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
pub const KNOB_CAP_FILL: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
pub const KNOB_RIM_STROKE: Color32 = Color32::from_rgb(0x34, 0x34, 0x34);
pub const FADER_THUMB_BODY: Color32 = Color32::from_rgb(0xEB, 0xEB, 0xEB);
pub const FADER_THUMB_GROOVE: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);

// ---------------------------------------------------------------------------
// Text / Content Opacity Hierarchy & NWL Strokes / Overlays (SHL-004)
// ---------------------------------------------------------------------------
pub const CONTENT_HIGH: Color32 = Color32::from_rgba_premultiplied(245, 245, 245, 245); // ~0.96
pub const CONTENT_MED: Color32 = Color32::from_rgba_premultiplied(163, 163, 163, 255);  // ~0.64
pub const CONTENT_LOW: Color32 = Color32::from_rgba_premultiplied(143, 143, 143, 255);  // ~0.56
pub const CONTENT_SUB: Color32 = Color32::from_rgba_premultiplied(96, 96, 96, 255);     // ~0.38 / muted
pub const CONTENT_DARK: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);

pub const STROKE_SUB_LIGHT: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
pub const STROKE_LOW_LIGHT: Color32 = Color32::from_rgba_premultiplied(40, 40, 40, 40);
pub const STROKE_MED_LIGHT: Color32 = Color32::from_rgba_premultiplied(92, 92, 92, 92);
pub const STROKE_HIGH_LIGHT: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 255);

pub const STATE_HOVERED: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
pub const STATE_ACTIVE: Color32 = Color32::from_rgba_premultiplied(40, 40, 40, 40);
pub const STATE_PRESSED: Color32 = Color32::from_rgba_premultiplied(82, 82, 82, 82);
pub const STATE_DRAGGED: Color32 = Color32::from_rgba_premultiplied(41, 41, 41, 41);

pub const PE_SHADE_END: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 80);

pub const BORDER_MED: Color32 = Color32::from_rgb(0x48, 0x48, 0x48);
pub const BORDER_LOW: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x2C);
pub const BORDER_SUB: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);

pub const GRID_BAR_LINE: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
pub const GRID_BEAT_LINE: Color32 = Color32::from_rgb(0x25, 0x25, 0x25);
pub const GRID_SUB_LINE: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1B);

pub const TIME_GRID_BAR_LINE: Color32 = Color32::from_rgb(138, 138, 138); // #8A8A8A
pub const TIME_GRID_BEAT_LINE: Color32 = Color32::from_rgb(72, 72, 72);   // #484848
pub const TIME_GRID_STEP_LINE: Color32 = Color32::from_rgb(33, 33, 33);   // #212121
pub const TIME_GRID_INACTIVE_BAR_LINE: Color32 = Color32::from_rgb(75, 75, 75);  // #4B4B4B
pub const TIME_GRID_INACTIVE_BEAT_LINE: Color32 = Color32::from_rgb(42, 42, 42); // #2A2A2A
pub const TIME_GRID_INACTIVE_STEP_LINE: Color32 = Color32::from_rgb(28, 28, 28); // #1C1C1C

// ---------------------------------------------------------------------------
// Semantic Accents
// ---------------------------------------------------------------------------
pub const SEMANTIC_BLUE: Color32 = Color32::from_rgb(0x44, 0x8B, 0xF6);
pub const SEMANTIC_RED: Color32 = Color32::from_rgb(0xE3, 0x42, 0x3F);
pub const SEMANTIC_ORANGE: Color32 = Color32::from_rgb(0xF7, 0x95, 0x25);
pub const SEMANTIC_GREEN: Color32 = Color32::from_rgb(0xBD, 0xF1, 0x64);
pub const KNOB_ORANGE: Color32 = Color32::from_rgb(0xFA, 0x72, 0x42);
pub const ACTIVE_ORANGE: Color32 = Color32::from_rgb(0xFF, 0x66, 0x00);

// ---------------------------------------------------------------------------
// 16-Color Label Palette + White (SHL-005)
// ---------------------------------------------------------------------------
pub const PALETTE_1: [Color32; 17] = [
    Color32::from_rgb(255, 66, 62),   // 0: Red
    Color32::from_rgb(255, 116, 66),  // 1: Orange
    Color32::from_rgb(252, 152, 36),  // 2: Light Orange
    Color32::from_rgb(255, 221, 26),  // 3: Warm Yellow
    Color32::from_rgb(255, 255, 25),  // 4: Yellow
    Color32::from_rgb(163, 255, 24),  // 5: Lime
    Color32::from_rgb(83, 255, 83),   // 6: Green
    Color32::from_rgb(25, 234, 163),  // 7: Mint
    Color32::from_rgb(25, 234, 235),  // 8: Turquoise
    Color32::from_rgb(24, 206, 255),  // 9: Cyan
    Color32::from_rgb(77, 148, 255),  // 10: Blue
    Color32::from_rgb(132, 114, 255), // 11: Plum
    Color32::from_rgb(182, 110, 255), // 12: Violet
    Color32::from_rgb(223, 95, 255),  // 13: Purple
    Color32::from_rgb(255, 83, 240),  // 14: Magenta
    Color32::from_rgb(255, 72, 128),  // 15: Fuchsia
    Color32::from_rgb(255, 255, 255), // 16: White
];

/// Dimmed palette (Palette 4 from NI Colors.txt, for muted items / subtle labels).
pub const PALETTE_MUTE: [Color32; 17] = [
    Color32::from_rgb(132, 44, 42),
    Color32::from_rgb(132, 67, 44),
    Color32::from_rgb(131, 84, 30),
    Color32::from_rgb(132, 117, 25),
    Color32::from_rgb(132, 132, 24),
    Color32::from_rgb(90, 133, 25),
    Color32::from_rgb(52, 132, 52),
    Color32::from_rgb(24, 122, 89),
    Color32::from_rgb(24, 122, 123),
    Color32::from_rgb(25, 109, 132),
    Color32::from_rgb(49, 83, 133),
    Color32::from_rgb(75, 66, 132),
    Color32::from_rgb(98, 64, 132),
    Color32::from_rgb(117, 57, 132),
    Color32::from_rgb(132, 51, 125),
    Color32::from_rgb(133, 47, 73),
    Color32::from_rgb(255, 255, 255),
];

/// Palette 17 from NI Colors.txt: Palette 1 with 20% `$colorSurface00` overlay.
pub const PALETTE_17: [Color32; 17] = [
    Color32::from_rgb(214, 63, 60),
    Color32::from_rgb(214, 103, 63),
    Color32::from_rgb(212, 132, 39),
    Color32::from_rgb(214, 187, 31),
    Color32::from_rgb(214, 214, 30),
    Color32::from_rgb(140, 214, 29),
    Color32::from_rgb(76, 214, 76),
    Color32::from_rgb(30, 197, 140),
    Color32::from_rgb(30, 197, 198),
    Color32::from_rgb(29, 175, 214),
    Color32::from_rgb(72, 128, 214),
    Color32::from_rgb(116, 101, 214),
    Color32::from_rgb(156, 98, 214),
    Color32::from_rgb(188, 86, 214),
    Color32::from_rgb(214, 76, 202),
    Color32::from_rgb(214, 68, 112),
    Color32::from_rgb(255, 255, 255),
];

/// Palette 24 from NI Colors.txt: Basic 16 colors mixed with 65% `$colorSurface00`
/// (dimmed pattern/scene/waveform fill).
pub const PALETTE_DIM_FILL: [Color32; 17] = [
    Color32::from_rgb(113, 52, 49),
    Color32::from_rgb(115, 70, 53),
    Color32::from_rgb(115, 83, 45),
    Color32::from_rgb(120, 108, 47),
    Color32::from_rgb(122, 121, 49),
    Color32::from_rgb(94, 120, 48),
    Color32::from_rgb(73, 120, 63),
    Color32::from_rgb(58, 112, 88),
    Color32::from_rgb(58, 112, 113),
    Color32::from_rgb(53, 102, 120),
    Color32::from_rgb(58, 80, 119),
    Color32::from_rgb(73, 69, 118),
    Color32::from_rgb(89, 67, 119),
    Color32::from_rgb(102, 64, 119),
    Color32::from_rgb(114, 60, 113),
    Color32::from_rgb(113, 55, 72),
    Color32::from_rgba_premultiplied(38, 38, 38, 38),
];

pub const PALETTE_24: [Color32; 17] = PALETTE_DIM_FILL;

/// Palette 27 from NI Colors.txt: Lightguide colors for software.
pub const PALETTE_27: [Color32; 16] = [
    Color32::from_rgb(251, 65, 62),
    Color32::from_rgb(250, 114, 66),
    Color32::from_rgb(247, 149, 37),
    Color32::from_rgb(251, 217, 26),
    Color32::from_rgb(250, 250, 25),
    Color32::from_rgb(161, 251, 26),
    Color32::from_rgb(82, 250, 82),
    Color32::from_rgb(25, 229, 160),
    Color32::from_rgb(25, 229, 230),
    Color32::from_rgb(26, 202, 250),
    Color32::from_rgb(77, 146, 251),
    Color32::from_rgb(130, 112, 250),
    Color32::from_rgb(178, 108, 250),
    Color32::from_rgb(218, 93, 250),
    Color32::from_rgb(250, 81, 235),
    Color32::from_rgb(251, 71, 126),
];

#[inline]
pub fn palette_color(idx: usize) -> Color32 {
    PALETTE_1[idx % PALETTE_1.len()]
}

#[inline]
pub fn palette_muted(idx: usize) -> Color32 {
    PALETTE_MUTE[idx % PALETTE_MUTE.len()]
}

#[inline]
pub fn palette_17(idx: usize) -> Color32 {
    PALETTE_17[idx % PALETTE_17.len()]
}

#[inline]
pub fn palette_dim_fill(idx: usize) -> Color32 {
    PALETTE_DIM_FILL[idx % PALETTE_DIM_FILL.len()]
}

#[inline]
pub fn palette_lightguide(idx: usize) -> Color32 {
    PALETTE_27[idx % PALETTE_27.len()]
}

#[inline]
pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

// ---------------------------------------------------------------------------
// Layout & Window Metrics
// ---------------------------------------------------------------------------
pub const MIN_WINDOW_WIDTH: f32 = 1129.0;
pub const MIN_WINDOW_HEIGHT: f32 = 631.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowPreset {
    Small,
    Medium,
    Large,
}

impl WindowPreset {
    pub fn size(self, browser_open: bool) -> [f32; 2] {
        match self {
            Self::Small => [if browser_open { 1194.0 } else { 1129.0 }, 631.0],
            Self::Medium => [1210.0, 758.0],
            Self::Large => [1500.0, 930.0],
        }
    }

    pub fn song_panel_height(self) -> f32 {
        match self {
            Self::Small => 167.0,
            Self::Medium => 210.0,
            Self::Large => 343.0,
        }
    }
}

pub const OUTER_MARGIN: f32 = 3.0;
pub const SPLITTER_SIZE: f32 = 1.0;
pub const MENU_BAR_HEIGHT: f32 = 22.0;
pub const HEADER_HEIGHT: f32 = 42.0;
pub const HEADER_BAR_H_NWL: f32 = 33.0;
pub const LOGO_COLLAPSE_THRESHOLD: f32 = 1299.0;

// Browser
pub const BROWSER_WIDTH: f32 = 324.0;
pub const BROWSER_TAB_HEIGHT: f32 = 32.0;
pub const BROWSER_FOOTER_HEIGHT: f32 = 28.0;

// Arranger, IdeaSpace & Parameter Area
pub const SONG_PANEL_MIN_H: f32 = 147.0;
pub const SONG_PANEL_MAX_H: f32 = 600.0;
pub const ARRANGER_HEADER_H: f32 = 32.0;
pub const ARRANGER_TIMELINE_H: f32 = 18.0;
pub const ARRANGER_TRACK_H: f32 = 26.0;
pub const IDEA_COL_W: f32 = 99.0;
pub const SLOT_STRIP_H: f32 = 82.0;
pub const PARAM_AREA_H_NORMAL: f32 = 140.0;
pub const PARAM_AREA_H_MAX: f32 = 192.0;
pub const PARAM_COL_W: f32 = 70.0;
pub const PARAM_COL_GAP: f32 = 13.0;
pub const SOUND_COL_WIDTH: f32 = 163.0;
pub const SOUND_ROW_HEIGHT: f32 = 24.0;
pub const PATTERN_HEADER_H: f32 = 39.0;
pub const PATTERN_TIMELINE_H: f32 = 18.0;
pub const MOD_SPLITTER_H: f32 = 7.0;
pub const MOD_LANE_MIN_H: f32 = 61.0;

// Mixer & FX Rack
pub const MIXER_RAIL_W: f32 = 32.0;
pub const MIXER_STRIP_W: f32 = 72.0;
pub const MIXER_STRIP_CONTENT_W: f32 = 71.0;
pub const MIXER_HEAD_H: f32 = 40.0;
pub const MIXER_MASTER_W: f32 = 88.0;
pub const FX_PRESET_BAR_H: f32 = 26.0;
pub const FX_MODULE_H: f32 = 200.0;
pub const FX_MODULE_W_158: f32 = 158.0;
pub const FX_MODULE_W_236: f32 = 236.0;
pub const FX_MODULE_W_316: f32 = 316.0;
pub const FX_MODULE_W_396: f32 = 396.0;
pub const FX_MODULE_W_474: f32 = 474.0;
pub const FX_MODULE_W_554: f32 = 554.0;
pub const FX_MODULE_W_633: f32 = 633.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nwl_tokens_and_dimensions_match_spec() {
        assert_eq!(SURFACE_05, Color32::from_rgb(33, 33, 33));
        assert_eq!(SURFACE_TEXT_EDIT, Color32::from_rgb(24, 24, 24));
        assert_eq!(STROKE_SUB_LIGHT.a(), 20);
        assert_eq!(STROKE_LOW_LIGHT.a(), 40);
        assert_eq!(STROKE_MED_LIGHT.a(), 92);
        assert_eq!(STATE_HOVERED.a(), 20);
        assert_eq!(STATE_ACTIVE.a(), 40);
        assert_eq!(STATE_PRESSED.a(), 82);
        assert_eq!(PE_SHADE_END, Color32::from_rgba_premultiplied(0, 0, 0, 80));

        assert_eq!(PALETTE_1[1], Color32::from_rgb(255, 116, 66));
        assert_eq!(PALETTE_MUTE[3], Color32::from_rgb(132, 117, 25));
        assert_eq!(PALETTE_MUTE[16], Color32::from_rgb(255, 255, 255));
        assert_eq!(PALETTE_17[1], Color32::from_rgb(214, 103, 63));
        assert_eq!(PALETTE_DIM_FILL[1], Color32::from_rgb(115, 70, 53));
        assert_eq!(PALETTE_27[1], Color32::from_rgb(250, 114, 66));

        assert_eq!(PARAM_AREA_H_NORMAL, 140.0);
        assert_eq!(PARAM_AREA_H_MAX, 192.0);
        assert_eq!(PARAM_COL_W, 70.0);
        assert_eq!(PARAM_COL_GAP, 13.0);
        assert_eq!(MIXER_STRIP_W, 72.0);
        assert_eq!(FX_MODULE_W_236, 236.0);
        assert_eq!(FX_MODULE_W_316, 316.0);
        assert_eq!(FX_MODULE_W_396, 396.0);
        assert_eq!(FX_MODULE_W_474, 474.0);
        assert_eq!(FX_MODULE_W_633, 633.0);
    }
}
