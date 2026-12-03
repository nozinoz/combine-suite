//! The name drawn as a LOGO (the splash, the installer's painted banner, the About box, the top bar): "HARVESTA", capitals, Helvetica
//! Light (the user, 19 Nov). Window titles, menus and running text keep "Harvesta" in the app's normal font. The face is the user's own
//! font file, embedded unchanged and used for this text only.

/// The logo text.
pub const LOGO_TEXT: &str = "HARVESTA";
/// The face's family name (as the font file itself names it).
pub const LOGO_FACE: &str = "Helvetica Light";
/// The font file, as the user has it (helvetica-light-587ebe5a59211.ttf).
pub const LOGO_FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/helvetica-light.ttf");
/// The egui font family that holds it (installed by `widgets::install_ui_font`).
/// The word next to the mark (title bar, installer): a capital H, then lowercase, in the same face (user rule 27 Nov).
pub const LOGO_WORD: &str = "Harvesta";
/// The face's metrics in em (units per em 2048): the capital H is 1474 units tall, the ascent is 2005 (hhea).
pub const CAP_EM: f32 = 1474.0 / 2048.0;
pub const ASCENT_EM: f32 = 2005.0 / 2048.0;
/// The user's mark file: a 550 px transparent square whose drawn box is x 49..500, y 122..438 (451 x 316 px).
pub const MARK_ART_LEFT: f32 = 49.0 / 550.0;
pub const MARK_ART_RIGHT: f32 = 500.0 / 550.0;
pub const MARK_ART_TOP: f32 = 122.0 / 550.0;
pub const MARK_ART_BOTTOM: f32 = 438.0 / 550.0;

/// The mark and the word side by side: the DRAWN box of the mark is exactly the word's cap height (top of the H to the baseline) and sits on
/// its baseline. `art_left` is where the box starts, `baseline` the text's baseline, `pt` the word's font size.
pub struct Lockup {
    /// The mark file's whole square (draw the texture into it, uv 0..1).
    pub mark: eframe::egui::Rect,
    /// Where the word's top-left goes (paint it with `Align2::LEFT_TOP`).
    pub word: eframe::egui::Pos2,
}

pub fn lockup(art_left: f32, baseline: f32, pt: f32) -> Lockup {
    lockup_box([MARK_ART_LEFT, MARK_ART_TOP, MARK_ART_RIGHT, MARK_ART_BOTTOM], art_left, baseline, pt)
}

/// HV-263: the same layout for any mark file: `art` is the file's opaque box as fractions of its square side `[left, top, right, bottom]`
/// (measured from the file, only used for placing it: the file is never cropped or edited).
pub fn lockup_box(art: [f32; 4], art_left: f32, baseline: f32, pt: f32) -> Lockup {
    use eframe::egui::{pos2, vec2, Rect};
    let [l, t, r, b] = art;
    let sq = pt * CAP_EM / (b - t);
    let mark = Rect::from_min_size(pos2(art_left - l * sq, baseline - b * sq), vec2(sq, sq));
    let word = pos2(mark.left() + r * sq + 0.42 * pt, baseline - ASCENT_EM * pt);
    Lockup { mark, word }
}

pub const LOGO_FAMILY: &str = "logo";

/// The logo's font at `size`.
pub fn logo_font(size: f32) -> eframe::egui::FontId {
    eframe::egui::FontId::new(size, eframe::egui::FontFamily::Name(LOGO_FAMILY.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TrueType name-table string (name id `id`, Windows platform), or None.
    fn name_of(d: &[u8], id: u16) -> Option<String> {
        let be16 = |o: usize| u16::from_be_bytes([d[o], d[o + 1]]);
        let be32 = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize;
        for i in 0..be16(4) as usize {
            let rec = 12 + 16 * i;
            if &d[rec..rec + 4] == b"name" {
                let off = be32(rec + 8);
                let (count, strings) = (be16(off + 2) as usize, be16(off + 4) as usize);
                for j in 0..count {
                    let r = off + 6 + 12 * j;
                    if be16(r) == 3 && be16(r + 6) == id {
                        let (len, o) = (be16(r + 8) as usize, be16(r + 10) as usize);
                        let u: Vec<u16> = d[off + strings + o..off + strings + o + len].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                        return String::from_utf16(&u).ok();
                    }
                }
            }
        }
        None
    }

    /// The logo text is "HARVESTA" in capitals, and its face is the user's Helvetica Light file, unchanged.
    #[test]
    fn the_title_bar_word_is_lowercase_harvesta() {
        assert_eq!(LOGO_WORD, "Harvesta");
    }

    /// The H's height, the ascent and the unit size in the user's font file, read from the file itself (cmap, loca, glyf).
    fn font_h_metrics() -> (u16, i16, i16) {
        let d = LOGO_FONT_BYTES;
        let u16_at = |o: usize| u16::from_be_bytes([d[o], d[o + 1]]);
        let i16_at = |o: usize| i16::from_be_bytes([d[o], d[o + 1]]);
        let u32_at = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
        let table = |tag: &[u8; 4]| -> usize { (0..u16_at(4) as usize).map(|i| 12 + 16 * i).find(|&o| &d[o..o + 4] == tag).map(|o| u32_at(o + 8) as usize).unwrap() };
        let (head, hhea, cmap, loca, glyf) = (table(b"head"), table(b"hhea"), table(b"cmap"), table(b"loca"), table(b"glyf"));
        let upm = u16_at(head + 18);
        let long_loca = i16_at(head + 50) != 0;
        let sub = (0..u16_at(cmap + 2) as usize).map(|i| cmap + u32_at(cmap + 4 + 8 * i + 4) as usize).find(|&o| u16_at(o) == 4).unwrap();
        let segs = u16_at(sub + 6) as usize / 2;
        let (ends, starts) = (sub + 14, sub + 16 + 2 * segs);
        let (deltas, ranges) = (starts + 2 * segs, starts + 4 * segs);
        let c = 'H' as u16;
        let k = (0..segs).find(|&k| u16_at(ends + 2 * k) >= c).unwrap();
        assert!(u16_at(starts + 2 * k) <= c);
        let glyph = if u16_at(ranges + 2 * k) == 0 {
            c.wrapping_add(u16_at(deltas + 2 * k))
        } else {
            u16_at(ranges + 2 * k + u16_at(ranges + 2 * k) as usize + 2 * (c - u16_at(starts + 2 * k)) as usize).wrapping_add(u16_at(deltas + 2 * k))
        } as usize;
        let off = if long_loca { u32_at(loca + 4 * glyph) as usize } else { 2 * u16_at(loca + 2 * glyph) as usize };
        (upm, i16_at(glyf + off + 8), i16_at(hhea + 4))
    }

    /// HV-244d: the constants match the user's font file (H height, ascent) and the mark file's drawn box, and the lockup puts the drawn box
    /// exactly at the cap height, on the baseline, for every size we use.
    #[test]
    fn the_drawn_mark_is_exactly_the_cap_height_of_the_word() {
        let (upm, h_top, ascent) = font_h_metrics();
        assert_eq!(upm, 2048);
        assert_eq!(h_top as f32 / upm as f32, CAP_EM);
        assert_eq!(ascent as f32 / upm as f32, ASCENT_EM);
        let img = image::load_from_memory(crate::brand::MARK_WHITE_2X).unwrap().to_rgba8();
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for (x, y, p) in img.enumerate_pixels() {
            if p[3] > 8 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
        assert_eq!((x0, y0, x1, y1), (49, 122, 500, 438), "the drawn box of the user's mark file");
        for pt in [12.0f32, 17.0, 32.0, 17.0 * 1.5, 32.0 * 2.0] {
            let l = lockup(10.0, 100.0, pt);
            let art_top = l.mark.top() + MARK_ART_TOP * l.mark.height();
            let art_bottom = l.mark.top() + MARK_ART_BOTTOM * l.mark.height();
            let cap_top = l.word.y + ASCENT_EM * pt - CAP_EM * pt;
            assert!((art_bottom - 100.0).abs() < 1e-3, "the box sits on the baseline");
            assert!((art_top - cap_top).abs() < 1e-3, "the box top is the top of the H");
            assert!(((art_bottom - art_top) - CAP_EM * pt).abs() < 1e-3, "box height == cap height");
            assert!((l.mark.left() + MARK_ART_LEFT * l.mark.width() - 10.0).abs() < 1e-3);
        }
    }

    #[test]
    fn the_logo_is_harvesta_in_capitals_in_helvetica_light() {
        assert_eq!(LOGO_TEXT, "HARVESTA");
        assert_eq!(LOGO_TEXT, LOGO_TEXT.to_uppercase());
        assert_eq!(name_of(LOGO_FONT_BYTES, 1).as_deref(), Some(LOGO_FACE));
        assert_eq!(name_of(LOGO_FONT_BYTES, 4).as_deref(), Some("Helvetica Light"));
        assert_eq!(LOGO_FONT_BYTES.len(), 50583);
        use sha2::{Digest, Sha256};
        let hex: String = Sha256::digest(LOGO_FONT_BYTES).iter().map(|x| format!("{x:02x}")).collect();
        assert_eq!(hex, "8d8b2f230f9949e136bb787117197b08798316a7155ccbcc8ddca8e0238c4e3d");
    }

    /// Where the name is drawn as a logo the code uses the logo text and face, not a literal (the splash, the painted banner, About, the top bar).
    #[test]
    fn the_logo_places_use_the_logo_text_and_face() {
        for (file, src) in [("splash.rs", include_str!("splash.rs")), ("ui_master.rs", include_str!("ui_master.rs"))] {
            let code = src.split("
#[cfg(test)]
mod ").next().unwrap();
            assert!(code.contains("LOGO_TEXT"), "{file} does not draw LOGO_TEXT");
            for (n, line) in code.lines().enumerate() {
                let l = line.trim_start();
                let literal = l.contains("\"HARVESTA\"") || l.contains("\"HARVESTA PRO\"");
                assert!(l.starts_with("//") || !literal, "{file}:{} draws the logo from a literal: {l}", n + 1);
            }
        }
    }
}
