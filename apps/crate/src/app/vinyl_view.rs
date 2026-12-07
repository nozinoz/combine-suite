//! Vinyl sleeve & 12" LP stage for Crate's side panel, ported cleanly from
//! `standalone-vinyl` (`vinyl.js`, `physical.js`, `pictures.js`, `stage.js`):
//! exact RIAA 12" mm geometry, loudness-modulated sub-pixel grooves, `-41 deg`
//! lamp cone + swaying veil, rolled vinyl lip, rotating 33 1/3 RPM center label,
//! sharp square jacket with soft shadow, and `#C9A227` gold stylus wedge.
use crate::{covers, theme};
use eframe::egui::{self, Color32};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;

/// 12" LP physical constants in millimetres (matches `Vinyl.V` in `vinyl.js`).
pub mod mm {
    pub const RPM: f64 = 100.0 / 3.0;
    pub const REC_R: f32 = 151.0;
    pub const EDGE_R: f32 = 148.5;
    pub const LEADIN_OUT: f32 = 148.3;
    pub const MUSIC_OUT: f32 = 146.0;
    pub const MUSIC_IN_LIMIT: f32 = 60.0;
    pub const RUNOUT_END: f32 = 53.0;
    pub const LABEL_R: f32 = 50.0;
    pub const HOLE_R: f32 = 3.6;
    pub const SLEEVE: f32 = 314.0;
    pub const PIVOT_X: f32 = 160.0;
    pub const PIVOT_Y: f32 = -155.0;
    pub const ARM_L: f32 = 238.0;
}

/// Visual shader constants (matches `Pictures.LOOK` defaults).
pub mod look {
    pub const LIGHT_DEG: f32 = 49.0;
    pub const LIGHT_WIDTH: f32 = 1.9;
    pub const SHEEN: f32 = 1.05;
    pub const SWAY_DEG: f32 = 1.0;
    pub const SWAY_TIME: f32 = 1.8;
    pub const GRAIN: f32 = 0.40;
    pub const GRAIN_LEN: f32 = 34.0;
    pub const HIDE: f32 = 0.90;
    pub const WALLS: f32 = 1.0;
    pub const TONE: f32 = 0.04;
    pub const QUIET_S: f32 = 0.02;
    pub const MID_S: f32 = 0.14;
    pub const LOUD_S: f32 = 0.56;
    pub const QUIET_W: f32 = 0.06;
    pub const MID_W: f32 = 0.14;
    pub const LOUD_W: f32 = 0.36;
    pub const VINYL: f32 = 0.055;
    pub const GOLD: [u8; 3] = [0xC9, 0xA2, 0x27];
    pub const STAGE_DARK: [u8; 3] = [0x26, 0x24, 0x22];
}

#[derive(Default)]
pub struct VinylCache {
    key: Option<VinylKey>,
    shadow: Option<egui::TextureHandle>,
    base: Option<egui::TextureHandle>,
    lamp: Option<egui::TextureHandle>,
    veil: Option<egui::TextureHandle>,
    room: Option<egui::TextureHandle>,
    label: Option<egui::TextureHandle>,
    sleeve_shadow: Option<egui::TextureHandle>,
    sleeve_px: usize,

    // Playback spin + arm physics
    active_uid: Option<[u8; 16]>,
    was_playing: bool,
    spin_rad: f64,
    spin_vel: f64, // rad/s (accelerates to RPM omega over 1s)
    last_time: Option<f64>,
    slide_t: f32,
    cur_r_mm: f32,
}

#[derive(Clone, PartialEq, Eq)]
struct VinylKey {
    uid: [u8; 16],
    disc_px: usize,
    bars_hash: u64,
    art_sig: u64,
    title: String,
    artist: String,
}

pub struct VinylStageParams<'a> {
    pub uid: [u8; 16],
    pub path: Option<&'a str>,
    pub title: &'a str,
    pub artist: &'a str,
    pub bpm_text: &'a str,
    pub bars: &'a [u8],
    pub cover_tex: Option<&'a egui::TextureHandle>,
    pub playing: bool,
    pub position_frac: Option<f32>,
    pub is_shot: bool,
}

/// Exact `Vinyl.arcPoint(r)` for tonearm pivot `(160, -155)`, length `238`.
pub fn arc_point(r_mm: f32) -> (f32, f32) {
    let d = mm::PIVOT_X.hypot(mm::PIVOT_Y);
    let r = r_mm.max(1.0);
    let cos_beta = ((d * d + r * r - mm::ARM_L * mm::ARM_L) / (2.0 * d * r)).clamp(-1.0, 1.0);
    let base = mm::PIVOT_Y.atan2(mm::PIVOT_X);
    let ang = base + cos_beta.acos();
    (r * ang.cos(), r * ang.sin())
}

/// Wedge vertices matching `Stage.wedgePath` in `standalone-vinyl`.
/// Returns outer triangle and optional inner cutout triangle (when `lifted = true`).
pub fn wedge_geometry(len: f32, stroke_w: f32, lifted: bool) -> ([egui::Vec2; 3], Option<[egui::Vec2; 3]>) {
    let sp = 0.3_f32;
    let a = egui::vec2(0.0, 0.0);
    let b = egui::vec2(len * 0.85, 0.0);
    let c = egui::vec2(len * sp.cos(), len * sp.sin());
    if !lifted {
        return ([a, b, c], None);
    }
    let la = (b - c).length();
    let lb = (a - c).length();
    let lc = (a - b).length();
    let perim = (la + lb + lc).max(1e-4);
    let inc = egui::vec2(
        (la * a.x + lb * b.x + lc * c.x) / perim,
        (la * a.y + lb * b.y + lc * c.y) / perim,
    );
    let twice_area = ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs();
    let inradius = (twice_area / perim).max(1e-4);
    let k = ((inradius - stroke_w) / inradius).clamp(0.0, 1.0);
    let inset = |p: egui::Vec2| inc + (p - inc) * k;
    ([a, b, c], Some([inset(a), inset(b), inset(c)]))
}

fn hash2(ix: i32, iy: i32) -> f32 {
    let mut n = (ix.wrapping_mul(374761393)).wrapping_add(iy.wrapping_mul(668265263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as f32) / (u32::MAX as f32)
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Evaluates normalized loudness `(0.0..=1.0)` across `[MUSIC_OUT .. MUSIC_IN_LIMIT]`
/// from the track's overview bars (plus natural track-section land gaps).
pub fn radial_loudness(r_mm: f32, bars: &[u8]) -> (f32, bool) {
    if r_mm > mm::LEADIN_OUT || r_mm < mm::RUNOUT_END {
        return (0.0, false);
    }
    if r_mm > mm::MUSIC_OUT {
        // lead-in spiral
        return (0.14, true);
    }
    if r_mm < mm::MUSIC_IN_LIMIT {
        // run-out lead-out spiral & dead wax
        let phase = ((mm::MUSIC_IN_LIMIT - r_mm) * 0.65).fract();
        return (if phase < 0.14 { 0.16 } else { 0.0 }, false);
    }
    let span = mm::MUSIC_OUT - mm::MUSIC_IN_LIMIT;
    let frac = ((mm::MUSIC_OUT - r_mm) / span).clamp(0.0, 0.9999);
    if bars.is_empty() {
        // fallback synthetic dynamic variation so grooves remain lifelike before decode completes
        let w = 0.28 + 0.32 * (frac * 17.0).sin().abs() + 0.18 * (frac * 43.0).cos().abs();
        return (w.clamp(0.05, 0.9), true);
    }
    let pos = frac * (bars.len().saturating_sub(1)) as f32;
    let i0 = pos.floor() as usize;
    let i1 = (i0 + 1).min(bars.len() - 1);
    let f = pos - i0 as f32;
    let l0 = bars[i0] as f32 / 255.0;
    let l1 = bars[i1] as f32 / 255.0;
    ((l0 * (1.0 - f) + l1 * f).clamp(0.0, 1.0), true)
}

/// Radial groove lookup `(lamp, room)` for normalized distance `r_px / R_px`.
/// Uses pixel-integrated continuous loudness + non-periodic fine micro-ring texture
/// so there is zero Moire striping at panel resolution.
pub fn grooves_1d(bars: &[u8], n_r: usize) -> Vec<(f32, f32)> {
    let n = n_r.max(32);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let r_norm = i as f32 / (n - 1) as f32;
        let r_mm = r_norm * mm::REC_R;
        if r_mm < mm::LABEL_R + 0.8 || r_mm > mm::EDGE_R - 0.2 {
            out.push((0.0, 0.0));
            continue;
        }
        let (loud, has_groove) = radial_loudness(r_mm, bars);
        if !has_groove && r_mm >= mm::RUNOUT_END {
            // Smooth dead-wax subtle luster with 1-2 ultra-fine lead-out catchlights
            let ring = (hash2(i as i32, 91) > 0.86) as u8 as f32;
            out.push((ring * 0.10, ring * 0.025));
            continue;
        }
        // Silky non-aliasing micro-ring variance per radial texel
        let micro = 0.72 + 0.56 * hash2(i as i32, 17);
        // Subtle 1px dark land breaks (track / phrase markers across the LP face)
        let frac = ((mm::MUSIC_OUT - r_mm) / (mm::MUSIC_OUT - mm::MUSIC_IN_LIMIT)).clamp(0.0, 1.0);
        let land_gap = if (frac - 0.33).abs() < 0.011 || (frac - 0.67).abs() < 0.011 {
            0.22
        } else {
            1.0
        };
        let s_base = if loud < 0.25 {
            look::QUIET_S + (look::MID_S - look::QUIET_S) * (loud / 0.25)
        } else {
            look::MID_S + (look::LOUD_S - look::MID_S) * ((loud - 0.25) / 0.75)
        };
        let lamp_v = ((s_base * 0.75 + 0.14) * micro * land_gap * look::SHEEN).clamp(0.0, 1.0);
        let room_v = (look::TONE * 0.65 + (0.045 * micro + 0.05 * s_base) * land_gap).clamp(0.0, 1.0);
        out.push((lamp_v, room_v));
    }
    out
}

fn build_shadow_image(size: usize) -> egui::ColorImage {
    let mut img = egui::ColorImage::filled([size, size], Color32::TRANSPARENT);
    let c = size as f32 * 0.5;
    let disc_r = size as f32 * 0.445;
    let off_y = size as f32 * 0.015;
    let blur = (size as f32 * 0.032).max(2.0);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - (c + off_y);
            let d = dx.hypot(dy);
            let a = (1.0 - smoothstep(disc_r - blur, disc_r + blur, d)) * 0.34;
            if a > 0.002 {
                img[(x, y)] = Color32::from_black_alpha((a * 255.0).round() as u8);
            }
        }
    }
    img
}

fn build_box_shadow_image(size: usize) -> egui::ColorImage {
    let mut img = egui::ColorImage::filled([size, size], Color32::TRANSPARENT);
    let pad = size as f32 * 0.11;
    let blur = (size as f32 * 0.045).max(2.0);
    let off_y = size as f32 * 0.014;
    let min_x = pad;
    let max_x = size as f32 - pad;
    let min_y = pad + off_y;
    let max_y = size as f32 - pad + off_y;
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dx = (min_x - px).max(0.0).max(px - max_x);
            let dy = (min_y - py).max(0.0).max(py - max_y);
            let d = dx.hypot(dy);
            let a = (1.0 - smoothstep(0.0, blur, d)) * 0.30;
            if a > 0.002 {
                img[(x, y)] = Color32::from_black_alpha((a * 255.0).round() as u8);
            }
        }
    }
    img
}

fn build_base_image(size: usize) -> egui::ColorImage {
    let mut img = egui::ColorImage::filled([size, size], Color32::TRANSPARENT);
    let c = size as f32 * 0.5;
    let max_r = c - 1.0;
    let v_dark = (255.0 * look::VINYL).round();
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let r_px = dx.hypot(dy);
            if r_px > max_r + 1.0 {
                continue;
            }
            let r_norm = (r_px / max_r).clamp(0.0, 1.0);
            let r_mm = r_norm * mm::REC_R;
            let edge_alpha = 1.0 - smoothstep(max_r - 1.0, max_r + 0.4, r_px);

            let mut lum = v_dark;
            // Rolled lip radial gradient (EDGE_R/REC_R = 0.9834 -> 1.0)
            if r_norm >= 0.9834 {
                let t = ((r_norm - 0.9834) / (1.0 - 0.9834)).clamp(0.0, 1.0);
                lum = if t < 0.40 {
                    18.0 + (41.0 - 18.0) * (t / 0.40)
                } else if t < 0.80 {
                    41.0 + (28.0 - 41.0) * ((t - 0.40) / 0.40)
                } else {
                    28.0 + (5.0 - 28.0) * ((t - 0.80) / 0.20)
                };
            }
            // Three crisp micro bevel rings along the rolled edge
            if (r_mm - 148.4).abs() < 0.55 {
                lum += 10.0 * (1.0 - (r_mm - 148.4).abs() / 0.55);
            }
            if (r_mm - 149.3).abs() < 0.45 {
                lum *= 0.45;
            }
            if (r_mm - 150.4).abs() < 0.45 {
                lum += 20.0 * (1.0 - (r_mm - 150.4).abs() / 0.45);
            }
            let ch = lum.clamp(0.0, 255.0).round() as u8;
            let a = (edge_alpha * 255.0).round() as u8;
            img[(x, y)] = Color32::from_rgba_unmultiplied(ch, ch, ch, a);
        }
    }
    img
}

fn build_lamp_and_room_images(size: usize, bars: &[u8]) -> (egui::ColorImage, egui::ColorImage) {
    let mut lamp = egui::ColorImage::filled([size, size], Color32::TRANSPARENT);
    let mut room = egui::ColorImage::filled([size, size], Color32::TRANSPARENT);
    let c = size as f32 * 0.5;
    let max_r = c - 1.0;
    let r_lut = grooves_1d(bars, (size / 2 + 4).max(64));
    let lut_len = (r_lut.len() - 1) as f32;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let r_px = dx.hypot(dy);
            if r_px > max_r {
                continue;
            }
            let r_norm = (r_px / max_r).clamp(0.0, 1.0);
            let f_idx = r_norm * lut_len;
            let i0 = (f_idx.floor() as usize).min(r_lut.len() - 1);
            let i1 = (i0 + 1).min(r_lut.len() - 1);
            let tf = f_idx - i0 as f32;
            let base_lamp = r_lut[i0].0 * (1.0 - tf) + r_lut[i1].0 * tf;
            let base_room = r_lut[i0].1 * (1.0 - tf) + r_lut[i1].1 * tf;

            // Azimuthal micro-grain streaks along spinning grooves
            let ang = dy.atan2(dx) + PI;
            let ring_i = (r_norm * 140.0).round() as i32;
            let arc_f = (ang / TAU) * look::GRAIN_LEN * (0.5 + 0.5 * r_norm);
            let a0 = arc_f.floor() as i32;
            let af = arc_f - a0 as f32;
            let g0 = hash2(ring_i, a0);
            let g1 = hash2(ring_i, a0 + 1);
            let grain = g0 + (g1 - g0) * af;
            let mod_grain = 1.0 - look::GRAIN * (0.5 - grain);

            let la = (base_lamp * mod_grain).clamp(0.0, 1.0);
            if la > 0.004 {
                lamp[(x, y)] = Color32::from_rgba_unmultiplied(245, 245, 243, (la * 255.0).round() as u8);
            }
            let ra = (base_room * (0.88 + 0.24 * grain)).clamp(0.0, 1.0);
            if ra > 0.004 {
                room[(x, y)] = Color32::from_rgba_unmultiplied(238, 236, 232, (ra * 255.0).round() as u8);
            }
        }
    }
    (lamp, room)
}

fn build_veil_image(size: usize, theta_rad: f32) -> egui::ColorImage {
    let mut img = egui::ColorImage::filled([size, size], Color32::TRANSPARENT);
    let c = size as f32 * 0.5;
    let max_r = c - 1.0;
    let b = (0.05 * look::LIGHT_WIDTH).clamp(0.01, 0.24); // 0.10 turns (±36 deg)
    let v_dark = (255.0 * look::VINYL).round() as u8;
    let lb = (b * 0.8).min(0.2);

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let r_px = dx.hypot(dy);
            let r_mm = (r_px / max_r) * mm::REC_R;
            if r_mm < mm::LABEL_R - 0.3 || r_mm > mm::REC_R + 0.5 {
                continue;
            }
            let ang = dy.atan2(dx);
            // Distance in turns [0..0.5] to the nearest axis (theta or theta + PI)
            let d1 = ((ang - theta_rad).rem_euclid(TAU) / TAU).min(1.0 - ((ang - theta_rad).rem_euclid(TAU) / TAU));
            let d2 = ((ang - (theta_rad + PI)).rem_euclid(TAU) / TAU).min(1.0 - ((ang - (theta_rad + PI)).rem_euclid(TAU) / TAU));
            let d = d1.min(d2);

            if r_mm <= mm::EDGE_R + 0.5 {
                let u = (d / b).clamp(0.0, 1.0);
                // Smooth stop curve from physical.js: [0, 0.12, 0.45, 0.82, 1.0] * hide
                let hide = look::HIDE * smoothstep(0.0, 1.0, u).powf(1.1);
                let a = (hide * 255.0).round() as u8;
                if a > 0 {
                    img[(x, y)] = Color32::from_rgba_unmultiplied(v_dark, v_dark, v_dark, a);
                }
            }
            // Crisp specular rim glint along REC_R - 0.9 mm
            let rim_dist = (r_mm - (mm::REC_R - 0.9)).abs();
            if rim_dist < 0.75 {
                let rad_env = 1.0 - rim_dist / 0.75;
                let ang_env = 1.0 - smoothstep(0.0, lb, d);
                let ga = (0.85 * look::SHEEN * rad_env * ang_env).clamp(0.0, 1.0);
                if ga > 0.01 {
                    let prev = img[(x, y)];
                    let src_a = ga;
                    let inv = 1.0 - src_a;
                    let r = (255.0 * src_a + prev.r() as f32 * inv).round() as u8;
                    let g = (255.0 * src_a + prev.g() as f32 * inv).round() as u8;
                    let bl = (255.0 * src_a + prev.b() as f32 * inv).round() as u8;
                    let a = ((src_a + (prev.a() as f32 / 255.0) * inv) * 255.0).round().min(255.0) as u8;
                    img[(x, y)] = Color32::from_rgba_unmultiplied(r, g, bl, a);
                }
            }
        }
    }
    img
}

/// Samples a clean accent `[r, g, b]` color from an optional folder image for the pressed center label header.
fn find_label_art(path: Option<&str>) -> (Option<image::RgbaImage>, [u8; 3], u64) {
    let mut accent = [148u8, 68u8, 44u8]; // classic warm Tamla/terracotta fallback
    let mut sig = 0u64;
    let Some(p) = path.filter(|s| !s.is_empty()).map(Path::new) else {
        return (None, accent, sig);
    };
    if let Some(dir) = p.parent() {
        if let Some(lp) = covers::art_cache_file(dir, "label") {
            if let Ok(bytes) = std::fs::read(&lp) {
                sig = hash_bytes(&bytes);
                if let Ok(im) = image::load_from_memory(&bytes) {
                    return (Some(im.to_rgba8()), accent, sig);
                }
            }
        }
    }
    if let Some(found) = covers::find(p) {
        sig = hash_bytes(&found.bytes);
        if let Ok(im) = image::load_from_memory(&found.bytes) {
            let small = im.thumbnail(16, 16).to_rgba8();
            let (mut r_s, mut g_s, mut b_s, mut n) = (0u64, 0u64, 0u64, 0u64);
            for px in small.pixels() {
                let luma = (px[0] as u64 * 299 + px[1] as u64 * 587 + px[2] as u64 * 114) / 1000;
                if luma > 28 && luma < 235 {
                    r_s += px[0] as u64;
                    g_s += px[1] as u64;
                    b_s += px[2] as u64;
                    n += 1;
                }
            }
            if n > 0 {
                accent = [(r_s / n) as u8, (g_s / n) as u8, (b_s / n) as u8];
            }
        }
    }
    (None, accent, sig)
}

fn build_label_image(
    size: usize,
    title: &str,
    artist: &str,
    custom_art: Option<&image::RgbaImage>,
    accent: [u8; 3],
    uid: [u8; 16],
) -> egui::ColorImage {
    let mut img = egui::ColorImage::filled([size, size], Color32::TRANSPARENT);
    let c = size as f32 * 0.5;
    let label_r = c - 1.0;
    let hole_r = (mm::HOLE_R / mm::LABEL_R * label_r).max(1.8);

    // Classic vinyl ochre/cream paper body tinted gently
    let warm_gold = uid[0] % 2 == 0;
    let base_rgb: [f32; 3] = if warm_gold { [234.0, 198.0, 74.0] } else { [236.0, 227.0, 206.0] };
    let head_rgb: [f32; 3] = [accent[0] as f32, accent[1] as f32, accent[2] as f32];

    let art_resized = custom_art.map(|src| {
        let m = src.width().min(src.height());
        let x0 = (src.width() - m) / 2;
        let y0 = (src.height() - m) / 2;
        let cropped = image::imageops::crop_imm(src, x0, y0, m, m).to_image();
        image::imageops::resize(&cropped, size as u32, size as u32, image::imageops::FilterType::Triangle)
    });

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let r = dx.hypot(dy);
            if r > label_r + 1.0 || r < hole_r - 0.8 {
                continue;
            }
            let outer_a = 1.0 - smoothstep(label_r - 0.9, label_r + 0.4, r);
            let inner_a = smoothstep(hole_r - 0.7, hole_r + 0.6, r);
            let alpha = (outer_a * inner_a).clamp(0.0, 1.0);
            if alpha <= 0.004 {
                continue;
            }

            let mut rgb = if let Some(ref ar) = art_resized {
                let p = ar.get_pixel(x as u32, y as u32);
                [p[0] as f32, p[1] as f32, p[2] as f32]
            } else {
                // Classic two-tone pressed label: header band above y = -0.34 * label_r + inner badge
                let y_norm = dy / label_r;
                let mut col = if y_norm < -0.32 { head_rgb } else { base_rgb };
                // Crisp white/cream dividing bar & badge box on header
                if (y_norm + 0.32).abs() < 0.028 {
                    col = [242.0, 236.0, 220.0];
                } else if y_norm < -0.36 && y_norm > -0.72 && (dx / label_r).abs() < 0.26 {
                    col = [228.0, 198.0, 92.0];
                }
                // Faint printed horizontal text micro-stripes in lower body
                if y_norm > -0.10 && y_norm < 0.74 && (dx / label_r).abs() < 0.52 {
                    let row = ((y_norm + 0.10) * 14.0).fract();
                    let track_w = 0.25 + 0.25 * hash2(((y_norm * 20.0) as i32) ^ (uid[1] as i32), artist.len() as i32 + title.len() as i32);
                    if row > 0.25 && row < 0.58 && (dx / label_r).abs() < track_w {
                        col = [col[0] * 0.42, col[1] * 0.40, col[2] * 0.36];
                    }
                }
                // Subtle paper fiber grain
                let g = (hash2(x as i32, y as i32) - 0.5) * 9.0;
                [col[0] + g, col[1] + g, col[2] + g]
            };

            // Pressed inner stamper ridge at 0.38 * label_r & 0.88 * label_r
            let r_norm = r / label_r;
            let press1 = (r_norm - 0.38).abs();
            if press1 < 0.035 {
                let s = 1.0 - press1 / 0.035;
                let k = if r_norm < 0.38 { 1.0 + 0.08 * s } else { 1.0 - 0.14 * s };
                rgb = [rgb[0] * k, rgb[1] * k, rgb[2] * k];
            }
            if r_norm > 0.94 {
                let shade = 1.0 - 0.25 * ((r_norm - 0.94) / 0.06);
                rgb = [rgb[0] * shade, rgb[1] * shade, rgb[2] * shade];
            }
            img[(x, y)] = Color32::from_rgba_unmultiplied(
                rgb[0].clamp(0.0, 255.0).round() as u8,
                rgb[1].clamp(0.0, 255.0).round() as u8,
                rgb[2].clamp(0.0, 255.0).round() as u8,
                (alpha * 255.0).round() as u8,
            );
        }
    }
    img
}

fn paint_rotated_texture(
    painter: &egui::Painter,
    tex: &egui::TextureHandle,
    center: egui::Pos2,
    radius: f32,
    angle_rad: f32,
    tint: Color32,
) {
    let (s, c) = angle_rad.sin_cos();
    let rot = |lx: f32, ly: f32| egui::pos2(center.x + lx * c - ly * s, center.y + lx * s + ly * c);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let uvs = [
        egui::pos2(0.0, 0.0),
        egui::pos2(1.0, 0.0),
        egui::pos2(1.0, 1.0),
        egui::pos2(0.0, 1.0),
    ];
    let corners = [(-radius, -radius), (radius, -radius), (radius, radius), (-radius, radius)];
    for (&(lx, ly), uv) in corners.iter().zip(uvs) {
        mesh.vertices.push(egui::epaint::Vertex { pos: rot(lx, ly), uv, color: tint });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

pub fn paint_stage(
    ui: &mut egui::Ui,
    cache: &mut VinylCache,
    p_in: VinylStageParams<'_>,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);

    // Stage frame sizing matching `Stage.layout(V, bare)` landscape proportions
    let avail_w = ui.available_width().max(180.0);
    let stage_h = (avail_w * 0.56).clamp(132.0, 178.0);
    let (stage_rect, resp) = ui.allocate_exact_size(egui::vec2(avail_w, stage_h), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let pad_w = stage_rect.width();
    let pad_h = stage_rect.height();
    let sleeve_sz = (pad_w * 0.42).min(pad_h * 0.84).max(76.0);
    let scale = sleeve_sz / mm::SLEEVE;
    let disc_r = mm::REC_R * scale;

    // Track switch & slide-out animation
    let uid_changed = cache.active_uid != Some(p_in.uid);
    if uid_changed {
        cache.active_uid = Some(p_in.uid);
        cache.slide_t = if p_in.is_shot { 1.0 } else { 0.0 };
        cache.cur_r_mm = mm::MUSIC_OUT;
        cache.spin_rad = 0.0;
        cache.spin_vel = 0.0;
    }

    let dt = cache.last_time.map(|prev| (now - prev).clamp(0.0, 0.08)).unwrap_or(0.016);
    cache.last_time = Some(now);

    if p_in.is_shot {
        cache.slide_t = 1.0;
    } else if cache.slide_t < 1.0 {
        cache.slide_t = (cache.slide_t + dt as f32 / 0.42).min(1.0);
        ctx.request_repaint();
    }

    // Smooth quadratic spin-up (1.0s to 33 1/3 RPM = 5/9 rev/s) & coast-down
    let target_omega = std::f64::consts::TAU * (mm::RPM / 60.0);
    let accel = target_omega; // reaches target_omega in 1.0s
    if p_in.playing {
        cache.spin_vel = (cache.spin_vel + accel * dt).min(target_omega);
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    } else if cache.spin_vel > 0.0 {
        cache.spin_vel = (cache.spin_vel - accel * 2.5 * dt).max(0.0);
        if cache.spin_vel > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
    cache.was_playing = p_in.playing;
    cache.spin_rad = (cache.spin_rad + cache.spin_vel * dt).rem_euclid(std::f64::consts::TAU);

    // Groove position tracking for stylus needle
    let target_r_mm = match p_in.position_frac {
        Some(f) => mm::MUSIC_OUT - f.clamp(0.0, 1.0) * (mm::MUSIC_OUT - mm::MUSIC_IN_LIMIT),
        None => mm::MUSIC_OUT,
    };
    if p_in.is_shot {
        cache.cur_r_mm = target_r_mm;
    } else {
        let diff = target_r_mm - cache.cur_r_mm;
        if diff.abs() > 0.05 {
            cache.cur_r_mm += diff * (dt as f32 * 8.0).min(1.0);
        } else {
            cache.cur_r_mm = target_r_mm;
        }
    }

    // Build / refresh GPU textures when dimensions, track, or envelope bars change
    let ppp = ctx.pixels_per_point().max(1.0);
    let disc_px = ((2.0 * disc_r * ppp).round() as usize).clamp(160, 420);
    let label_px = ((2.0 * mm::LABEL_R * scale * ppp).round() as usize).clamp(64, 160);
    let sleeve_sh_px = ((sleeve_sz * ppp / 0.78).round() as usize).clamp(160, 400);
    let bars_hash = hash_bytes(p_in.bars);
    let need_static_disc = cache.base.as_ref().is_none_or(|t| t.size()[0] != disc_px);
    if need_static_disc {
        cache.shadow = Some(ctx.load_texture("vinyl-shadow", build_shadow_image(disc_px), egui::TextureOptions::LINEAR));
        cache.base = Some(ctx.load_texture("vinyl-base", build_base_image(disc_px), egui::TextureOptions::LINEAR));
        cache.veil = Some(ctx.load_texture(
            "vinyl-veil",
            build_veil_image(disc_px, look::LIGHT_DEG.to_radians()),
            egui::TextureOptions::LINEAR,
        ));
    }
    if cache.sleeve_shadow.is_none() || cache.sleeve_px != sleeve_sh_px {
        cache.sleeve_px = sleeve_sh_px;
        cache.sleeve_shadow = Some(ctx.load_texture("vinyl-box-shadow", build_box_shadow_image(sleeve_sh_px), egui::TextureOptions::LINEAR));
    }

    let key_probe = cache.key.as_ref().is_some_and(|k| {
        k.uid == p_in.uid && k.disc_px == disc_px && k.bars_hash == bars_hash && k.title == p_in.title && k.artist == p_in.artist
    });
    if !key_probe {
        let (custom_art, accent, art_sig) = find_label_art(p_in.path);
        let (lamp_img, room_img) = build_lamp_and_room_images(disc_px, p_in.bars);
        let label_img = build_label_image(label_px, p_in.title, p_in.artist, custom_art.as_ref(), accent, p_in.uid);
        cache.lamp = Some(ctx.load_texture("vinyl-lamp", lamp_img, egui::TextureOptions::LINEAR));
        cache.room = Some(ctx.load_texture("vinyl-room", room_img, egui::TextureOptions::LINEAR));
        cache.label = Some(ctx.load_texture("vinyl-label", label_img, egui::TextureOptions::LINEAR));
        cache.key = Some(VinylKey {
            uid: p_in.uid,
            disc_px,
            bars_hash,
            art_sig,
            title: p_in.title.to_string(),
            artist: p_in.artist.to_string(),
        });
    }

    // Paint stage tabletop background (dark tabletop matching standalone-vinyl dark mode)
    let p = ui.painter_at(stage_rect);
    let bg = Color32::from_rgb(look::STAGE_DARK[0], look::STAGE_DARK[1], look::STAGE_DARK[2]);
    p.rect_filled(stage_rect, 6.0, bg);
    p.rect_stroke(stage_rect, 6.0, egui::Stroke::new(1.0, theme::BOARD_LINE), egui::StrokeKind::Inside);

    let sc = egui::pos2(stage_rect.left() + pad_w * 0.25, stage_rect.center().y);
    let home = egui::pos2(stage_rect.left() + pad_w * 0.75, stage_rect.center().y);
    let ease = 1.0 - (1.0 - cache.slide_t).powi(3);
    let peek_start = sc + egui::vec2(sleeve_sz * 0.22, 0.0);
    let disc_center = peek_start + (home - peek_start) * ease;
    let roll_rad = -((home.x - disc_center.x) / disc_r.max(1.0));
    let total_spin = (cache.spin_rad as f32) + roll_rad;

    // 1. Disc shadow (only the portion outside the sleeve!)
    let shadow_alpha = ((ease - 0.15) / 0.85).clamp(0.0, 1.0);
    if shadow_alpha > 0.02 {
        if let Some(sh) = &cache.shadow {
            paint_rotated_texture(
                &p,
                sh,
                disc_center,
                disc_r * 1.12,
                0.0,
                Color32::from_white_alpha((shadow_alpha * 255.0).round() as u8),
            );
        }
    }

    // 2. Disc stack (base -> spinning lamp -> swaying veil -> spinning room -> spinning label -> hole)
    let label_r = mm::LABEL_R * scale;
    let hole_r = (mm::HOLE_R * scale).max(1.8);
    if let Some(base) = &cache.base {
        paint_rotated_texture(&p, base, disc_center, disc_r, 0.0, Color32::WHITE);
    }
    if let Some(lamp) = &cache.lamp {
        paint_rotated_texture(&p, lamp, disc_center, disc_r, total_spin, Color32::WHITE);
    }
    if let Some(veil) = &cache.veil {
        let t = if p_in.playing { now as f32 } else { 0.0 };
        let sway_rad = (look::SWAY_DEG
            * (0.65 * (t * PI / look::SWAY_TIME).sin() + 0.35 * (t * PI / (look::SWAY_TIME * 1.618)).sin()))
        .to_radians();
        paint_rotated_texture(&p, veil, disc_center, disc_r, sway_rad, Color32::WHITE);
    }
    if let Some(room) = &cache.room {
        paint_rotated_texture(&p, room, disc_center, disc_r, total_spin, Color32::WHITE);
    }
    if let Some(label) = &cache.label {
        paint_rotated_texture(&p, label, disc_center, label_r, total_spin, Color32::WHITE);
    }
    p.circle_filled(disc_center, hole_r, bg);

    // 3. Sharp square sleeve on the left (`sc`), drawn OVER the sliding record edge
    let sleeve_rect = egui::Rect::from_center_size(sc, egui::vec2(sleeve_sz, sleeve_sz));
    if let Some(ssh) = &cache.sleeve_shadow {
        let sh_rect = egui::Rect::from_center_size(sc, egui::vec2(sleeve_sz / 0.78, sleeve_sz / 0.78));
        p.image(ssh.id(), sh_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    if let Some(cov) = p_in.cover_tex {
        // Center-square crop preserving aspect ratio, zero corner rounding
        let [tw, th] = cov.size();
        let uv = if tw > 0 && th > 0 && tw != th {
            let m = tw.min(th) as f32;
            let u0 = ((tw as f32 - m) * 0.5) / tw as f32;
            let v0 = ((th as f32 - m) * 0.5) / th as f32;
            egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(1.0 - u0, 1.0 - v0))
        } else {
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
        };
        p.image(cov.id(), sleeve_rect, uv, Color32::WHITE);
        p.rect_stroke(sleeve_rect, 0.0, egui::Stroke::new(0.8, Color32::from_black_alpha(60)), egui::StrokeKind::Inside);
    } else {
        // Die-cut card sleeve showing a dark matte jacket & subtle center hole
        p.rect_filled(sleeve_rect, 0.0, Color32::from_rgb(38, 36, 33));
        p.rect_stroke(sleeve_rect, 0.0, egui::Stroke::new(1.0, Color32::from_white_alpha(20)), egui::StrokeKind::Inside);
        let hole_cut_r = (mm::LABEL_R + 4.0) * scale;
        p.circle_filled(sc, hole_cut_r, Color32::from_rgb(15, 15, 16));
        if let Some(label) = &cache.label {
            paint_rotated_texture(&p, label, sc, label_r, 0.0, Color32::WHITE);
        }
        p.circle_filled(sc, hole_r, Color32::from_rgb(38, 36, 33));
    }

    // 4. Gold stylus wedge (`#C9A227`) at ~4 o'clock along tonearm arc (only when disc has slid clear)
    let stylus_alpha = ((ease - 0.85) / 0.15).clamp(0.0, 1.0);
    if stylus_alpha > 0.05 {
        let (ax, ay) = arc_point(cache.cur_r_mm);
        let tan = ay.atan2(ax) - FRAC_PI_2;
        let (ts, tc) = tan.sin_cos();
        let origin = disc_center + egui::vec2(ax * scale, ay * scale);
        let to_screen = |v: egui::Vec2| origin + egui::vec2(v.x * tc - v.y * ts, v.x * ts + v.y * tc);
        let len = (30.0 * scale).max(7.0);
        let sw = (1.6 * scale).max(1.2);
        let lifted = !p_in.playing;
        let (outer, inner_opt) = wedge_geometry(len, sw, lifted);
        let gold = Color32::from_rgba_unmultiplied(
            look::GOLD[0],
            look::GOLD[1],
            look::GOLD[2],
            (stylus_alpha * 255.0).round() as u8,
        );
        let pts_outer = vec![to_screen(outer[0]), to_screen(outer[1]), to_screen(outer[2])];
        if let Some(inner) = inner_opt {
            let pts_inner = [to_screen(inner[0]), to_screen(inner[1]), to_screen(inner[2])];
            for i in 0..3 {
                let j = (i + 1) % 3;
                p.add(egui::Shape::convex_polygon(
                    vec![pts_outer[i], pts_outer[j], pts_inner[j], pts_inner[i]],
                    gold,
                    egui::Stroke::NONE,
                ));
            }
        } else {
            p.add(egui::Shape::convex_polygon(pts_outer, gold, egui::Stroke::NONE));
        }
    }

    let _ = &p_in.bpm_text;
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_point_places_outer_groove_at_four_oclock_bottom_right() {
        let (x, y) = arc_point(mm::MUSIC_OUT);
        let deg = y.atan2(x).to_degrees();
        assert!((deg - 33.2).abs() < 1.0, "expected ~33.2 deg, got {deg}");
        assert!((x.hypot(y) - mm::MUSIC_OUT).abs() < 1e-3);
    }

    #[test]
    fn wedge_lifted_insets_triangle_around_incenter() {
        let (outer, inner) = wedge_geometry(20.0, 1.5, true);
        assert!(inner.is_some());
        let inner = inner.unwrap();
        assert!(inner[0].x > outer[0].x && inner[1].x < outer[1].x);
        let (_, none) = wedge_geometry(20.0, 1.5, false);
        assert!(none.is_none());
    }

    #[test]
    fn veil_has_bright_channel_at_light_axis_and_hides_dark_sectors() {
        let img = build_veil_image(128, look::LIGHT_DEG.to_radians());
        let c = 64.0_f32;
        let mid_r = ((mm::MUSIC_OUT + mm::MUSIC_IN_LIMIT) * 0.5 / mm::REC_R) * (c - 1.0);
        let th = look::LIGHT_DEG.to_radians();
        let lx = (c + mid_r * th.cos()).round() as usize;
        let ly = (c + mid_r * th.sin()).round() as usize;
        let dx = (c + mid_r * (th + FRAC_PI_2).cos()).round() as usize;
        let dy = (c + mid_r * (th + FRAC_PI_2).sin()).round() as usize;
        assert!(img[(lx, ly)].a() < 30, "lamp axis should stay open: alpha={}", img[(lx, ly)].a());
        assert!(img[(dx, dy)].a() > 200, "orthogonal dark zone should hide grooves: alpha={}", img[(dx, dy)].a());
    }

    #[test]
    fn grooves_1d_modulates_loud_vs_quiet_regions() {
        let mut bars = vec![10u8; 90];
        for b in &mut bars[40..50] {
            *b = 240;
        }
        let lut = grooves_1d(&bars, 256);
        let quiet_peak = lut[200..235].iter().map(|v| v.0).fold(0.0f32, f32::max);
        let loud_peak = lut[140..175].iter().map(|v| v.0).fold(0.0f32, f32::max);
        assert!(loud_peak > quiet_peak, "loud section {loud_peak} must reflect more than quiet {quiet_peak}");
    }
}
