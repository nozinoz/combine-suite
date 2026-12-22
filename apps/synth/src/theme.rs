//! Clean-room Combine:Forage visual design tokens, dark surface ramp,
//! 16-color Sound/Group/Scene palette, and layout geometry constants.

use eframe::egui::Color32;

// ---------------------------------------------------------------------------
// Core Dark Surface Ramp (SHL-002 / SHL-003)
// ---------------------------------------------------------------------------
pub const BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const SURFACE_DEEP: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
pub const SURFACE_00: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
pub const SURFACE_00_ALT: Color32 = Color32::from_rgb(0x1D, 0x1D, 0x1D);
pub const SURFACE_01: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const SURFACE_02: Color32 = Color32::from_rgb(0x32, 0x32, 0x32);
pub const SURFACE_03: Color32 = Color32::from_rgb(0x3C, 0x3C, 0x3C);
pub const SURFACE_04: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x4A);
pub const SURFACE_ROW_SEL: Color32 = Color32::from_rgb(0x28, 0x28, 0x28);
pub const SURFACE_KEY: Color32 = Color32::from_rgb(0xE8, 0xE8, 0xE8);

// ---------------------------------------------------------------------------
// Text / Content Opacity Hierarchy (SHL-004)
// ---------------------------------------------------------------------------
pub const CONTENT_HIGH: Color32 = Color32::from_rgba_premultiplied(245, 245, 245, 245); // ~0.96
pub const CONTENT_MED: Color32 = Color32::from_rgba_premultiplied(163, 163, 163, 255);  // ~0.64
pub const CONTENT_LOW: Color32 = Color32::from_rgba_premultiplied(143, 143, 143, 255);  // ~0.56
pub const CONTENT_SUB: Color32 = Color32::from_rgba_premultiplied(96, 96, 96, 255);     // ~0.38 / muted
pub const CONTENT_DARK: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);

pub const BORDER_MED: Color32 = Color32::from_rgb(0x48, 0x48, 0x48);
pub const BORDER_LOW: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x2C);
pub const BORDER_SUB: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);

pub const GRID_BAR_LINE: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
pub const GRID_BEAT_LINE: Color32 = Color32::from_rgb(0x25, 0x25, 0x25);
pub const GRID_SUB_LINE: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1B);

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

/// Dimmed palette (for muted items / subtle backgrounds).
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
    Color32::from_rgb(180, 180, 180),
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
pub const LOGO_COLLAPSE_THRESHOLD: f32 = 1299.0;

// Browser
pub const BROWSER_WIDTH: f32 = 324.0;
pub const BROWSER_TAB_HEIGHT: f32 = 32.0;
pub const BROWSER_FOOTER_HEIGHT: f32 = 28.0;

// Arranger & Pattern
pub const SONG_PANEL_MIN_H: f32 = 147.0;
pub const SONG_PANEL_MAX_H: f32 = 600.0;
pub const ARRANGER_HEADER_H: f32 = 32.0;
pub const ARRANGER_TIMELINE_H: f32 = 18.0;
pub const ARRANGER_TRACK_H: f32 = 26.0;
pub const SLOT_STRIP_H: f32 = 82.0;
pub const SOUND_COL_WIDTH: f32 = 163.0;
pub const SOUND_ROW_HEIGHT: f32 = 24.0;
pub const PATTERN_HEADER_H: f32 = 39.0;
pub const PATTERN_TIMELINE_H: f32 = 18.0;
pub const MOD_SPLITTER_H: f32 = 7.0;
pub const MOD_LANE_MIN_H: f32 = 61.0;

// Mixer & FX Rack
pub const MIXER_RAIL_W: f32 = 32.0;
pub const MIXER_STRIP_W: f32 = 71.0;
pub const MIXER_HEAD_H: f32 = 40.0;
pub const MIXER_MASTER_W: f32 = 88.0;
pub const FX_PRESET_BAR_H: f32 = 26.0;
pub const FX_MODULE_H: f32 = 200.0;
pub const FX_MODULE_W_316: f32 = 316.0;
pub const FX_MODULE_W_633: f32 = 633.0;
