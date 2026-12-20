//! HV-288 / HV-108: the Vinyl layout, skin 3 (records only), two decks. Per specs/hv108-vinyl-mode.md "Skin 3 design from
//! the user": one big record per deck in its own half, cropped by it, cover art as the label, the deck number top-left in
//! its deck colour, the title bottom-left, a small level meter, and a gold wedge on the vinyl that is both the play
//! position and the needle marker. Grab and scratch: a hand on the record holds it, dragging turns it with the audio, letting
//! go plays on. No turntable, arm, mixer or buttons: control is from the controller and keyboard (right-click toggles play).

use eframe::egui::{self, Align2, Color32, ColorImage, CornerRadius, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, pos2, vec2};
use std::f32::consts::TAU;

use crate::app::App;
use crate::engine::Engine;
use crate::widgets::grey;

const DECKS: usize = 2;
/// 33 1/3 rpm: a turn takes 1.8 s.
const SECONDS_PER_TURN: f64 = 1.8;
/// The music runs from the outer edge to here (fraction of the record's radius); the label is the standard 100 mm of 300.
const OUTER: f32 = 0.97;
const INNER: f32 = 0.40;
const LABEL: f32 = 0.333;
const GOLD: Color32 = Color32::from_rgb(0xe8, 0xb4, 0x2a);
/// The needle sits at a fixed place on the screen (lower right of the record, as in the skin 3 capture); the record turns under it.
const NEEDLE_ANGLE: f32 = std::f32::consts::FRAC_PI_4;
/// The grooves are the same in every turn (the light sits still, the record turns under it), so they are drawn once into one
/// picture of the whole disc: dark vinyl, fine grooves, two opposite sheen arcs, bare vinyl by the label, a ring at the end of the
/// music and a thin lit rim.
fn groove_picture(n: usize) -> ColorImage {
    let c = n as f32 / 2.0;
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let r = (dx * dx + dy * dy).sqrt() / c;
            if r > 1.0 {
                continue;
            }
            let th = dy.atan2(dx);
            let sheen = (2.0 * (th - 0.7)).cos().max(0.0).powi(6);
            let groove = 0.5 + 0.5 * (r * c * TAU / 3.0).sin();
            let v = if r > 0.985 {
                70.0
            } else if r > INNER + 0.004 {
                11.0 + groove * 5.0 + sheen * groove * 60.0 * (1.0 - (r - INNER) * 0.4)
            } else if r > INNER - 0.004 {
                48.0
            } else if r > LABEL {
                8.0 + sheen * 6.0
            } else {
                8.0
            };
            let i = (y * n + x) * 4;
            let v = v.clamp(0.0, 255.0) as u8;
            px[i..i + 4].copy_from_slice(&[v, v, v.saturating_add(2), 255]);
        }
    }
    ColorImage::from_rgba_unmultiplied([n, n], &px)
}

fn grooves(ctx: &egui::Context) -> TextureHandle {
    let id = egui::Id::unique("hv288-grooves");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let t = ctx.load_texture("vinyl-grooves", groove_picture(640), TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// The Delay's RATE dial: 7 tempo-synced steps (the Delay's own `step(k, 7)`: 1 bar, 3/8, 1/4, 3/16, 1/8, 1/16, 1/32 from the left), so the
/// dial snaps to the centre of a step.
pub fn snap_steps(v: f32, n: usize) -> f32 {
    let i = crate::fx::step(v.clamp(0.0, 1.0), n);
    (i as f32 + 0.5) / n as f32
}

/// A channel level with a held peak: the peak jumps up with the level, stays for `PEAK_HOLD_SECS`, then falls back slowly.
pub const PEAK_HOLD_SECS: f32 = 0.8;
pub const PEAK_FALL_PER_SEC: f32 = 0.6;
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct PeakHold {
    pub peak: f32,
    hold: f32,
}
impl PeakHold {
    pub fn step(&mut self, level: f32, dt: f32) {
        if level >= self.peak {
            self.peak = level;
            self.hold = PEAK_HOLD_SECS;
        } else if self.hold > 0.0 {
            self.hold -= dt;
        } else {
            self.peak = (self.peak - PEAK_FALL_PER_SEC * dt * self.peak.max(0.1)).max(level);
        }
    }
}

/// What Vinyl mode changes in the FX units, so that leaving it puts it back (spec 2: the settings Vinyl mode changes are saved).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxSaved {
    mode: crate::fx::FxMode,
    kind: crate::fx::FxKind,
    k: [f32; 3],
    on: bool,
    dw: f32,
}

/// Entering Vinyl mode: FX unit 1 is the Delay and unit 2 the Reverb, Single mode, at Traktor's group-mode 1-knob values (the Delay's
/// FILTER off and FEEDB at medium, the Reverb's HP/LP open), both off.
pub fn vinyl_fx_enter(units: &mut [crate::fx::FxUnit]) -> [FxSaved; 2] {
    use crate::fx::{FxKind, FxMode};
    let saved = [0, 1].map(|u| FxSaved { mode: units[u].mode, kind: units[u].kinds[0], k: units[u].k, on: units[u].on, dw: units[u].dw });
    for (u, kind, k) in [(0usize, FxKind::Delay, [0.0, 0.5, units[0].k[2]]), (1, FxKind::Reverb, [0.0, 1.0, units[1].k[2]])] {
        units[u].mode = FxMode::Single;
        units[u].kinds[0] = kind;
        units[u].k = k;
        units[u].on = false;
    }
    // a unit that held another effect starts the new one from its defaults
    if saved[0].kind != FxKind::Delay {
        units[0].k[2] = (4.0 + 0.5) / 7.0;
    }
    if saved[1].kind != FxKind::Reverb {
        units[1].k[2] = 0.5;
    }
    saved
}

pub fn vinyl_fx_leave(units: &mut [crate::fx::FxUnit], saved: [FxSaved; 2]) {
    for (u, s) in saved.into_iter().enumerate() {
        units[u].mode = s.mode;
        units[u].kinds[0] = s.kind;
        units[u].k = s.k;
        units[u].on = s.on;
        units[u].dw = s.dw;
    }
}

/// Turns of the record at `pos` frames of a track at `sr`: a track of T minutes is T x 33 1/3 turns.
pub fn angle_at(pos: f64, sr: f64) -> f32 {
    ((pos / (sr * SECONDS_PER_TURN)).fract() as f32) * TAU
}

/// Turns of the record at `pos` frames for the selected DVS RPM mode (`33` or `45` RPM).
pub fn angle_at_rpm(pos: f64, sr: f64, rpm_mode: combine_engine::dvs::DvsRpmMode) -> f32 {
    let sec_per_turn = 60.0 / rpm_mode.nominal_rpm() as f64;
    ((pos / (sr * sec_per_turn)).fract() as f32) * TAU
}

/// Frames the record moves for a hand turning it by `da` radians.
pub fn frames_for(da: f32, sr: f64) -> f64 {
    da as f64 / TAU as f64 * sr * SECONDS_PER_TURN
}

/// Where the stylus is, as a fraction of the radius: outer edge at the start, the end of the music at the end.
pub fn needle_radius(progress: f64) -> f32 {
    OUTER + (INNER - OUTER) * progress.clamp(0.0, 1.0) as f32
}

fn wrap(a: f32) -> f32 {
    let a = (a + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
    if a.is_nan() { 0.0 } else { a }
}

/// Which look the Vinyl layout draws. Every variation is behind one flag so it is cheap to drop (HV-288 design check).
#[derive(Clone, Default)]
pub struct Look {
    /// Each whole record visible in its part (else the zoomed view: label top-left, the disc running off the edges).
    pub full: bool,
    /// Four records in a 2 x 2 grid (else two side by side).
    pub four: bool,
    /// The level-ring comparison sheet instead of the records (HV-288 design check).
    pub ring_compare: bool,
    /// The rotary mixer between the records (channel columns, master in the centre).
    pub mixer: bool,
    /// Cover pictures used as the labels of decks that have no art, deck d taking picture d % len (the picture tests only; real
    /// art comes from the library).
    pub cover_images: Vec<std::sync::Arc<ColorImage>>,
}

/// Deck colours of the skin 3 capture: A blue, B orange (decks 3 and 4: green, white).
const LETTER_COLOUR: [Color32; 4] = [Color32::from_rgb(0x4a, 0x90, 0xe0), Color32::from_rgb(0xe8, 0x8a, 0x2a), Color32::from_rgb(0x4c, 0xc2, 0x6a), Color32::from_rgb(0xee, 0xee, 0xee)];

/// The part of the screen of each record: the left ones and the right ones, in a column each (the mixer, when there is one, between).
fn quads(full: Rect, n: usize, mixer: bool) -> Vec<Rect> {
    let (l, r) = if mixer {
        let m = mixer_rect(full, n);
        (Rect::from_min_max(full.min, pos2(m.left(), full.bottom())), Rect::from_min_max(pos2(m.right(), full.top()), full.max))
    } else {
        (Rect::from_min_max(full.min, pos2(full.center().x, full.bottom())), Rect::from_min_max(pos2(full.center().x, full.top()), full.max))
    };
    let rows = if n > 2 { 2 } else { 1 };
    (0..n)
        .map(|i| {
            let area = if i % 2 == 0 { l } else { r };
            let h = area.height() / rows as f32;
            Rect::from_min_size(pos2(area.left(), area.top() + h * (i / 2) as f32), vec2(area.width(), h))
        })
        .collect()
}

/// Centre and radius of a record in its part: zoomed, the label sits top-left and the disc runs off the right and bottom edges
/// (as in the skin 3 capture, 20 % smaller: the label 22 px from the top and left edges); full, the whole disc fits.
fn geometry(q: Rect, full: bool) -> (egui::Pos2, f32) {
    if full {
        (q.center(), q.width().min(q.height()) * 0.47)
    } else {
        let rad = (q.width() * 0.87).min(q.height()) * 0.8;
        let lr = rad * LABEL;
        (pos2(q.left() + lr + 22.0, q.top() + lr + 22.0), rad)
    }
}

impl App {
    /// Entering the Vinyl layout: FX 1 and 2 become the Delay and the Reverb and the master isolator runs; leaving it puts back what was
    /// changed. Once per frame.
    pub fn vinyl_sync(&mut self, eng: &mut Engine, vinyl: bool) {
        if vinyl && self.vinyl_fx_saved.is_none() {
            self.vinyl_fx_saved = Some(vinyl_fx_enter(&mut eng.fx.units));
            eng.iso = [0.5; 3];
            eng.iso_on = true;
            eng.fx_ret_knob = 0.7;
        } else if !vinyl {
            if let Some(saved) = self.vinyl_fx_saved.take() {
                vinyl_fx_leave(&mut eng.fx.units, saved);
                eng.iso_on = false;
                eng.fx_ret_knob = 0.7;
            }
        }
    }

    pub fn vinyl_view(&mut self, ui: &mut Ui, eng: &mut Engine) {
        let full = ui.available_rect_before_wrap();
        if self.vinyl.ring_compare {
            return ring_sheet(ui, full, 0.85);
        }
        ui.painter().rect_filled(full, CornerRadius::ZERO, grey(7));
        let tex = grooves(ui.ctx());
        let look = self.vinyl.clone();
        let n = if look.four { 4 } else { DECKS };
        let spares: Vec<TextureHandle> = look
            .cover_images
            .iter()
            .enumerate()
            .map(|(i, img)| {
                let id = egui::Id::unique(("hv288-cover", i));
                ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
                    let t = ui.ctx().load_texture(format!("vinyl-cover-{i}"), (**img).clone(), TextureOptions::LINEAR);
                    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
                    t
                })
            })
            .collect();
        let mut any_playing = false;
        let mut vinyl_load: Option<usize> = None;
        let selected_track = self.selected.is_some();
        for (d, quad) in quads(full, n, look.mixer).into_iter().enumerate() {
            let p = ui.painter().with_clip_rect(quad);
            if d % 2 > 0 {
                p.line_segment([quad.left_top(), quad.left_bottom()], Stroke::new(1.0, grey(28)));
            }
            if d >= 2 {
                p.line_segment([quad.left_top(), quad.right_top()], Stroke::new(1.0, grey(28)));
            }
            let (c, rad) = geometry(quad, look.full);
            let deck = &mut eng.decks[d];
            let track = deck.track.clone();
            any_playing |= deck.playing;
            let sr = track.as_ref().map(|t| t.sr as f64).unwrap_or(44100.0);
            let frames = track.as_ref().map(|t| t.frames as f64).unwrap_or(1.0);
            let theta = if track.is_some() {
                if deck.dvs_enabled {
                    angle_at_rpm(deck.pos, sr, deck.dvs_rpm_mode)
                } else {
                    angle_at(deck.pos, sr)
                }
            } else {
                0.0
            };

            p.image(tex.id(), Rect::from_center_size(c, vec2(rad * 2.0, rad * 2.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

            // label: the cover art, turning with the record
            let lr = rad * LABEL;
            let lib_cover = deck.lib_idx.and_then(|i| self.cover_texture(i, 256));
            let deck = &mut eng.decks[d];
            match lib_cover.or_else(|| spares.get(d % spares.len().max(1)).cloned()).filter(|_| track.is_some()) {
                Some(t) => {
                    let mut m = egui::Mesh::with_texture(t.id());
                    const SEG: u32 = 64;
                    m.vertices.push(egui::epaint::Vertex { pos: c, uv: pos2(0.5, 0.5), color: Color32::WHITE });
                    for k in 0..=SEG {
                        let phi = k as f32 / SEG as f32 * TAU;
                        let (s, co) = phi.sin_cos();
                        let (sr_, cr_) = (phi + theta).sin_cos();
                        m.vertices.push(egui::epaint::Vertex { pos: c + vec2(cr_, sr_) * lr, uv: pos2(0.5 + 0.5 * co, 0.5 + 0.5 * s), color: Color32::WHITE });
                    }
                    for k in 0..SEG {
                        m.indices.extend_from_slice(&[0, k + 1, k + 2]);
                    }
                    p.add(Shape::mesh(m));
                }
                None => {
                    p.circle_filled(c, lr, Color32::from_rgb(0xc8, 0xc6, 0xbc));
                    // a mark on the plain label shows the turning
                    p.circle_filled(c + vec2(theta.cos(), theta.sin()) * lr * 0.8, lr * 0.05, grey(120));
                }
            }
            p.circle_filled(c, rad * 0.024, Color32::BLACK);

            // the gold wedge: play position and needle marker in one, moving inwards as the track plays; the record turns under it
            if track.is_some() {
                let r = needle_radius(deck.pos / frames) * rad;
                let (h, half) = (rad * 0.028, 0.020);
                let at = |rr: f32, a: f32| c + vec2(a.cos(), a.sin()) * rr;
                p.add(Shape::convex_polygon(
                    vec![at(r - h, NEEDLE_ANGLE - half), at(r + h, NEEDLE_ANGLE - half * 0.4), at(r + h, NEEDLE_ANGLE + half * 0.4), at(r - h, NEEDLE_ANGLE + half)],
                    GOLD,
                    Stroke::NONE,
                ));
            }

            // grab and scratch: a hand on the record holds it, dragging turns it, letting go plays on
            let hit = Rect::from_center_size(c, vec2(rad * 2.0, rad * 2.0)).intersect(quad);
            let resp = ui.interact(hit, ui.scope_id().with(("vinyl-record", d)), Sense::click_and_drag());
            let key = egui::Id::unique(("vinyl-grab", d));
            let rel = |pt: egui::Pos2| (pt - c).angle();
            if resp.drag_started() && track.is_some() {
                if let Some(pt) = resp.interact_pointer_pos().filter(|pt| (*pt - c).length() <= rad) {
                    deck.scratch_begin();
                    ui.data_mut(|dt| dt.insert_temp(key, rel(pt)));
                }
            }
            if let Some(last) = ui.data(|dt| dt.get_temp::<f32>(key)) {
                if resp.dragged() {
                    if let Some(pt) = resp.interact_pointer_pos() {
                        let a = rel(pt);
                        deck.pos = (deck.pos + frames_for(wrap(a - last), sr)).clamp(0.0, (frames - 1.0).max(0.0));
                        ui.data_mut(|dt| dt.insert_temp(key, a));
                    }
                }
                if resp.drag_stopped() || !resp.dragged() {
                    deck.scratch_end();
                    ui.data_mut(|dt| dt.remove_temp::<f32>(key));
                }
            }
            if resp.secondary_clicked() && track.is_some() {
                crate::playdiag::from("a click on the screen", || deck.toggle_play());
            }

            // deck letter top-left, title + compact Play/Cue/BPM/Load strip bottom-left, meter bottom-right
            let col = LETTER_COLOUR[d];
            p.text(pos2(quad.left() + 10.0, quad.top() + 4.0), Align2::LEFT_TOP, ["A", "B", "C", "D"][d], egui::FontId::proportional(if look.four { 22.0 } else { 20.0 }), col);
            let show_strip = quad.width() >= 210.0 && quad.height() >= 180.0;
            let name = track.as_ref().map(|t| if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) }).unwrap_or_default();
            let title_y = if show_strip { quad.bottom() - 30.0 } else { quad.bottom() - 8.0 };
            p.text(pos2(quad.left() + 10.0, title_y), Align2::LEFT_BOTTOM, name, egui::FontId::proportional(13.0), grey(if crate::darkbooth::active() { 185 } else { 120 }));
            if show_strip {
                let sy = quad.bottom() - 24.0;
                let sh = 18.0;
                let mut sx = quad.left() + 10.0;
                let has_track = track.is_some();
                let play_r = Rect::from_min_size(pos2(sx, sy), vec2(44.0, sh));
                sx = play_r.right() + 4.0;
                if crate::widgets::flat(ui, play_r, &format!("vyn-play-{d}"), if deck.playing { "PAUSE" } else { "PLAY" }, deck.playing, col).clicked() && has_track {
                    crate::playdiag::from("a click on the screen", || deck.toggle_play());
                }
                let cue_r = Rect::from_min_size(pos2(sx, sy), vec2(36.0, sh));
                sx = cue_r.right() + 4.0;
                let cresp = ui.interact(cue_r, ui.scope_id().with(("vyn-cue", d)), Sense::click());
                let cue_id = egui::Id::unique(("vyn-cue-down", d));
                let was_down = ui.data(|dt| dt.get_temp::<bool>(cue_id)).unwrap_or(false);
                let down = has_track && cresp.is_pointer_button_down_on();
                if down && !was_down {
                    deck.cue_down();
                } else if !down && was_down {
                    deck.cue_up();
                }
                ui.data_mut(|dt| dt.insert_temp(cue_id, down));
                let cue_lit = deck.hold.is_some() || down;
                p.rect_filled(cue_r, CornerRadius::from(2.0), if cue_lit { col } else if cresp.hovered() { grey(58) } else { grey(34) });
                p.rect_stroke(cue_r, CornerRadius::from(2.0), Stroke::new(1.0, grey(72)), egui::StrokeKind::Inside);
                p.text(cue_r.center(), Align2::CENTER_CENTER, "CUE", egui::FontId::proportional(10.0), if cue_lit { Color32::WHITE } else { grey(200) });

                let bpm_txt = track
                    .as_ref()
                    .and_then(|t| deck.track_bpm().or((t.bpm > 0.0).then_some(t.bpm)))
                    .map(|b| format!("{b:.1} BPM"))
                    .unwrap_or_else(|| "--- BPM".to_string());
                let bpm_r = Rect::from_min_size(pos2(sx, sy), vec2(62.0, sh));
                sx = bpm_r.right() + 4.0;
                p.rect_filled(bpm_r, CornerRadius::from(2.0), grey(22));
                p.rect_stroke(bpm_r, CornerRadius::from(2.0), Stroke::new(1.0, grey(52)), egui::StrokeKind::Inside);
                p.text(bpm_r.center(), Align2::CENTER_CENTER, bpm_txt, egui::FontId::proportional(10.0), grey(210));

                let load_r = Rect::from_min_size(pos2(sx, sy), vec2(42.0, sh));
                if load_r.right() <= quad.right() - 18.0
                    && crate::widgets::flat(ui, load_r, &format!("vyn-load-{d}"), "LOAD", selected_track, col)
                        .on_hover_text("Load the selected browser track onto this deck")
                        .clicked()
                {
                    vinyl_load = Some(d);
                }
            }
            if !look.mixer {
                level_meter(&p, Rect::from_min_max(pos2(quad.right() - 14.0, quad.bottom() - 60.0), pos2(quad.right() - 8.0, quad.bottom() - 8.0)), deck.meter);
            }
            // Live DVS Control Vinyl / CD tracking & calibration HUD (only drawn when DVS is enabled,
            // keeping default golden visual comparisons pixel-identical).
            if deck.dvs_enabled {
                use crate::v2_engine_bridge::{carrier_label, direction_label, next_carrier, rpm_mode_label};
                use combine_engine::dvs::DvsRpmMode;
                let hud = Rect::from_min_size(pos2(quad.right() - 196.0, quad.top() + 8.0), vec2(188.0, 56.0));
                p.rect_filled(hud, CornerRadius::from(4.0), Color32::from_rgba_unmultiplied(16, 18, 22, 220));
                p.rect_stroke(hud, CornerRadius::from(4.0), Stroke::new(1.0, col.gamma_multiply(0.7)), egui::StrokeKind::Inside);

                let dvs_out = deck.dvs_state;
                let sq = dvs_out.signal_quality.clamp(0.0, 1.0);
                let sq_col = if !dvs_out.signal_present {
                    grey(110)
                } else if sq >= 0.7 {
                    Color32::from_rgb(0x4c, 0xc2, 0x6a)
                } else {
                    Color32::from_rgb(0xe8, 0xa0, 0x30)
                };
                p.text(
                    pos2(hud.left() + 8.0, hud.top() + 11.0),
                    Align2::LEFT_CENTER,
                    format!("DVS {} {:+.1} RPM", direction_label(dvs_out.direction), dvs_out.rpm),
                    egui::FontId::proportional(10.5),
                    sq_col,
                );
                p.text(
                    pos2(hud.left() + 8.0, hud.top() + 26.0),
                    Align2::LEFT_CENTER,
                    format!("SQ {:3.0}%  REL {:+.1}s", sq * 100.0, dvs_out.relative_position_sec),
                    egui::FontId::proportional(9.5),
                    grey(190),
                );
                // Carrier, RPM, and CAL buttons
                let c_r = Rect::from_min_size(pos2(hud.left() + 6.0, hud.bottom() - 20.0), vec2(58.0, 15.0));
                if crate::widgets::flat(ui, c_r, &format!("dvs-car-{d}"), carrier_label(deck.dvs_carrier), true, col).clicked() {
                    deck.dvs_carrier = next_carrier(deck.dvs_carrier);
                }
                let rpm_r = Rect::from_min_size(pos2(c_r.right() + 4.0, hud.bottom() - 20.0), vec2(54.0, 15.0));
                let is_45 = deck.dvs_rpm_mode == DvsRpmMode::Rpm45;
                if crate::widgets::flat(ui, rpm_r, &format!("dvs-rpm-{d}"), rpm_mode_label(deck.dvs_rpm_mode), is_45, col).clicked() {
                    deck.dvs_rpm_mode = if is_45 { DvsRpmMode::Rpm33 } else { DvsRpmMode::Rpm45 };
                }
                let cal_r = Rect::from_min_size(pos2(rpm_r.right() + 4.0, hud.bottom() - 20.0), vec2(54.0, 15.0));
                if crate::widgets::flat(ui, cal_r, &format!("dvs-cal-{d}"), "CAL", dvs_out.signal_present, sq_col).clicked() {
                    deck.dvs_needle_drop_reset();
                }
            }
        }
        if let Some(d) = vinyl_load {
            if let Some(sel) = self.selected {
                self.request_load(d, sel, eng, false);
            } else {
                self.message = format!("Select a track in the browser first to load Deck {}.", ["A", "B", "C", "D"][d]);
            }
        }
        if look.mixer {
            self.vinyl_mixer(ui, eng, mixer_rect(full, n), n);
        }
        if any_playing {
            ui.ctx().request_repaint();
        }
    }
}

/// A small vertical LED meter: green, then amber, then red from the bottom.
fn level_meter(p: &egui::Painter, r: Rect, level: f32) {
    let n = 12;
    let lit = (level.clamp(0.0, 1.0) * n as f32).round() as usize;
    let h = r.height() / n as f32;
    for i in 0..n {
        let on = i < lit;
        let col = if i >= 10 { Color32::from_rgb(0xe0, 0x40, 0x40) } else if i >= 8 { Color32::from_rgb(0xe8, 0xa0, 0x30) } else { Color32::from_rgb(0x40, 0xc0, 0x60) };
        let y = r.bottom() - h * (i as f32 + 1.0);
        p.rect_filled(Rect::from_min_size(pos2(r.left(), y + 1.0), vec2(r.width(), h - 1.5)), CornerRadius::ZERO, if on { col } else { grey(26) });
    }
}

/// HV-288 "with mixer", the tall narrow rotary panel (the user's layout): the MASTER block on top, the four channel strips below in
/// Traktor's order C, A, B, D (with two records C and D are greyed). Master: FX1 DELAY and FX2 REVERB stacked on the left (ON, D/W, RATE or
/// SIZE), the FX RETURN VOLUME dial at the top right, then MAIN, PHONES, CUE/MIX, the 3-band isolator on large dials and tall L/R 12-LED ladders
/// at the right edge. Per channel: LINE/PHONO, FX1 / FX2, HI, MID, a large VOLUME dial with its level arc, CUE. Framed like hardware, in
/// Harvesta's own knob, cue and meter style. No faders and no crossfader. LINE/PHONO, the isolator and FX RETURN are drawings for the look (no
/// engine behind them yet).
/// The mock-up's panel is 637 x 1395 px; at 1920x1080 the full `MIX_SCALE` (`0.73`) fits inside
/// `full`, and on shorter windows (e.g. 1280x990) it scales uniformly so `EFFECTS` at top and
/// the bottom PFL rings never clip off the viewport.
const MIX_SCALE: f32 = 0.73;

fn mix_scale_for(full: Rect) -> f32 {
    let max_h = 1395.0 * MIX_SCALE;
    if full.height() >= max_h + 2.0 {
        MIX_SCALE
    } else {
        ((full.height() - 8.0).max(400.0) / 1395.0).min(MIX_SCALE)
    }
}

/// The rectangle of the panel, in the middle of the screen.
fn mixer_rect(full: Rect, _n: usize) -> Rect {
    Rect::from_center_size(full.center(), vec2(637.0, 1395.0) * mix_scale_for(full))
}

/// The channel level ring (option R4): 16 slim segments in a thin arc round the dial, 7 o'clock clockwise to 5 o'clock, green, amber from
/// the 12th, red the top two (the thresholds of `meter16`, -36..+6 dB), and one held peak segment just above the level (the real one falls
/// back slowly, see `PeakHold`). Shows the channel's audio level, not the dial position.
fn level_arc(p: &egui::Painter, c: egui::Pos2, r: f32, level: f32, peak: f32) {
    let lit = crate::widgets::meter16_lit(level);
    let n = 16;
    let seg = |i: usize, col: Color32| {
        let (t0, t1) = (i as f32 / n as f32 + 0.004, (i + 1) as f32 / n as f32 - 0.004);
        p.add(Shape::line((0..=6).map(|s| ring_at(c, r + 9.0, t0 + (t1 - t0) * s as f32 / 6.0)).collect(), Stroke::new(3.0, col)));
    };
    for i in 0..n {
        seg(i, if i < lit { ring_col((i + 1) as f32 / n as f32) } else { grey(0x2e) });
    }
    // the held peak: the highest segment the level reached, kept above the lit ones while it holds and falls back
    let held = crate::widgets::meter16_lit(peak);
    if held > lit {
        seg(held - 1, ring_col(held as f32 / n as f32));
    }
}

/// A master ladder of 12 LEDs over the same -36..+6 dB span: green, amber from the 9th, red the top two.
fn ladder12(p: &egui::Painter, r: Rect, level: f32) {
    let db = 20.0 * level.max(1e-5).log10();
    let lit = (((db + 36.0) / 42.0) * 12.0).clamp(0.0, 12.0) as usize;
    let h = r.height() / 12.0;
    for i in 0..12 {
        let col = if i >= lit {
            grey(0x2a)
        } else if i >= 10 {
            Color32::from_rgb(230, 40, 30)
        } else if i >= 8 {
            Color32::from_rgb(0xe8, 0xa0, 0x30)
        } else {
            Color32::from_rgb(0x40, 0xc0, 0x60)
        };
        p.rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom() - h * (i as f32 + 1.0) + 1.0), vec2(r.width(), h - 2.0)), CornerRadius::ZERO, col);
    }
}

impl App {
    /// The rotary mixer panel between the records, matched to the user's mock-up (625 x 1389 px; every position and size below is in the
    /// mock-up's pixels and drawn at `MIX_SCALE`): the master block on top (the EFFECTS section, then MASTER and ISOLATOR), four channel strips below in Traktor's order C, A, B, D (with two
    /// records C and D are greyed).
    fn vinyl_mixer(&mut self, ui: &mut Ui, eng: &mut Engine, m: Rect, n: usize) {
        use crate::widgets::{DECK_BLUE, HOTCUE_BLUE, KNOB_ARC, icon_toggle, knob, label, lit_box};
        let p = ui.painter().clone();
        let s = m.height() / 1395.0;
        // the held peaks of the channel rings
        let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
        for d in 0..4 {
            self.vinyl_peaks[d].step(eng.decks[d].meter, dt);
        }
        let peaks = self.vinyl_peaks;
        let ks = s * 0.96; // the knob widget draws its arc a little outside the radius it is given
        let at = |x: f32, y: f32| m.left_top() + vec2(x, y) * s;
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
        let line = |x0: f32, y0: f32, x1: f32, y1: f32| p.line_segment([at(x0, y0), at(x1, y1)], Stroke::new(1.0, grey(52)));
        // the panel: a bezel with screws, like hardware
        p.rect_filled(m, CornerRadius::from(8.0), grey(26));
        p.rect_stroke(m, CornerRadius::from(8.0), Stroke::new(2.0, grey(82)), egui::StrokeKind::Inside);
        p.rect_stroke(m.shrink(5.0), CornerRadius::from(5.0), Stroke::new(1.0, grey(46)), egui::StrokeKind::Inside);
        for (x, y) in [(27.0, 20.0), (617.0, 20.0), (27.0, 1383.0), (617.0, 1383.0)] {
            p.circle_filled(at(x, y), 6.0 * s, grey(70));
            p.line_segment([at(x - 3.0, y + 2.0), at(x + 3.0, y - 2.0)], Stroke::new(1.0, grey(30)));
        }
        p.rect_stroke(rect(35.0, 30.0, 614.0, 775.0), CornerRadius::from(4.0), Stroke::new(1.0, grey(52)), egui::StrokeKind::Inside);

        // ---- the master block on top
        let booth = crate::darkbooth::active();
        let dim = if booth { grey(205) } else { grey(0x80) };
        label(ui, at(54.0, 51.0), Align2::LEFT_CENTER, "EFFECTS", 19.0 * s, dim);
        // FX1 DELAY and FX2 REVERB stacked on the left (Harvesta's FX units 1 and 2, Traktor's group-mode 1-knob control): ON to the left of the
        // title, then DRY/WET and the second dial (the Delay's RATE in 7 tempo-synced steps at a fixed medium FEEDB; the Reverb's SIZE)
        // (ON centre, title x, title y, dial centres, label y, name, second label)
        let fx = [
            ((86.0, 80.0), (128.0, 79.0), [(106.0, 141.0), (193.0, 142.0)], 188.0, "FX1  DELAY", "RATE"),
            ((86.0, 243.0), (126.0, 242.0), [(110.0, 305.0), (205.0, 307.0)], 353.0, "FX2  REVERB", "SIZE"),
        ];
        for (u, (on_c, title, dials, ly, name, second)) in fx.into_iter().enumerate() {
            let unit = &mut eng.fx.units[u];
            let on_r = Rect::from_center_size(at(on_c.0, on_c.1), vec2(64.0, 22.0) * s);
            let resp = if unit.on {
                lit_box(ui, on_r, &format!("vmx-fx{u}-on"), "ON", true, HOTCUE_BLUE, 16.0 * s)
            } else {
                crate::widgets::lit_box_ex(ui, on_r, &format!("vmx-fx{u}-on"), "ON", false, HOTCUE_BLUE, 16.0 * s, grey(28), grey(130), 0.0)
            };
            if !unit.on {
                p.rect_stroke(on_r, CornerRadius::from(1.0), Stroke::new(1.0, grey(68)), egui::StrokeKind::Inside);
            } else if booth {
                p.rect_stroke(on_r, CornerRadius::from(1.0), Stroke::new(1.5, HOTCUE_BLUE.lerp_to_gamma(Color32::WHITE, 0.45)), egui::StrokeKind::Inside);
            }
            if resp.clicked() {
                unit.on = !unit.on;
            }
            label(ui, at(title.0, title.1), Align2::LEFT_CENTER, name, 20.0 * s, dim);
            knob(ui, at(dials[0].0, dials[0].1), 26.0 * ks, &format!("vmx-fx{u}-dw"), &mut unit.dw, 0.5, "", HOTCUE_BLUE, false);
            label(ui, at(dials[0].0, ly), Align2::CENTER_CENTER, "DRY/WET", 17.0 * s, dim);
            knob(ui, at(dials[1].0, dials[1].1), 26.0 * ks, &format!("vmx-fx{u}-2nd"), &mut unit.k[2], 0.5, "", HOTCUE_BLUE, false);
            if u == 0 {
                unit.k[2] = snap_steps(unit.k[2], 7);
            }
            label(ui, at(dials[1].0, ly), Align2::CENTER_CENTER, second, 17.0 * s, dim);
        }
        // the larger VOLUME dial beside FX1: the FX RETURN level
        knob(ui, at(320.0, 138.0), 43.0 * ks, "vmx-fxret", &mut eng.fx_ret_knob, 0.7, "", HOTCUE_BLUE, false);
        label(ui, at(320.0, 206.0), Align2::CENTER_CENTER, "VOLUME", 17.0 * s, dim);
        line(50.0, 428.0, 448.0, 428.0);
        // the MASTER section: its header in the style of ISOLATOR, then MAIN, PHONES, CUE/MIX
        label(ui, at(54.0, 440.0), Align2::LEFT_CENTER, "MASTER", 19.0 * s, dim);
        let row = [("MAIN", (104.0, 483.0), 35.0f32, (105.0, 543.0), 16.0f32), ("PHONES", (235.0, 487.0), 27.0, (235.0, 538.0), 15.0), ("CUE / MIX", (371.0, 487.0), 27.0, (376.0, 538.0), 15.0)];
        for (name, c, r, ly, fs) in row {
            let ctr = at(c.0, c.1);
            match name {
                "MAIN" => knob(ui, ctr, r * ks, "vmx-main", &mut eng.master_vol, 0.5, "", DECK_BLUE, false),
                "PHONES" => knob(ui, ctr, r * ks, "vmx-cuevol", &mut eng.cue_vol, 0.6, "", DECK_BLUE, false),
                _ => knob(ui, ctr, r * ks, "vmx-cuemix", &mut eng.cue_mix, 0.5, "", DECK_BLUE, true),
            };
            label(ui, at(ly.0, ly.1), Align2::CENTER_CENTER, name, (fs + 4.0) * s, dim);
        }
        // the L/R ladders in the right part of the master block
        line(472.0, 45.0, 472.0, 553.0);
        for (i, lv) in eng.master_meter.into_iter().enumerate() {
            let x0 = 507.0 + i as f32 * 44.0;
            ladder12(&p, rect(x0, 68.0, x0 + 20.0, 498.0), lv);
            label(ui, at(x0 + 10.0, 525.0), Align2::CENTER_CENTER, if i == 0 { "L" } else { "R" }, 17.0 * s, dim);
        }
        line(50.0, 567.0, 598.0, 567.0);
        // the 3-band isolator on the largest dials of the panel
        label(ui, at(54.0, 590.0), Align2::LEFT_CENTER, "ISOLATOR", 19.0 * s, dim);
        for (i, (name, x)) in [("HIGH", 127.0f32), ("MID", 315.0), ("LOW", 503.0)].into_iter().enumerate() {
            // the engine's LOW, MID, HIGH knobs run the other way round
            knob(ui, at(x, 660.0), 55.0 * ks, &format!("vmx-iso{i}"), &mut eng.iso[2 - i], 0.5, "", KNOB_ARC, true);
            label(ui, at(x, 726.0), Align2::CENTER_CENTER, name, 26.0 * s, if booth { grey(195) } else { grey(0x78) });
        }

        // ---- the channel strips below: always four, in Traktor's order C, A, B, D; with two records C and D are greyed
        let cols = [(35.0f32, 172.0f32), (182.0, 319.0), (329.0, 466.0), (475.0, 612.0)];
        for (k, d) in [2usize, 0, 1, 3].into_iter().enumerate() {
            let (x0, x1) = cols[k];
            let cx = (x0 + x1) / 2.0;
            let col = rect(x0, 792.0, x1, 1375.0);
            let live = d < n;
            p.rect_stroke(col, CornerRadius::from(3.0), Stroke::new(1.0, grey(52)), egui::StrokeKind::Inside);
            let strip_dim = if !live { grey(if booth { 190 } else { 155 }) } else { dim };
            ui.scope(|ui| {
                if !live {
                    ui.disable();
                }
                let dk = &mut eng.decks[d];
                let lcol = if !live && booth { LETTER_COLOUR[d].lerp_to_gamma(Color32::WHITE, 0.25) } else { LETTER_COLOUR[d] };
                label(ui, at(cx, 813.0), Align2::CENTER_CENTER, ["A", "B", "C", "D"][d], 22.0 * s, lcol);
                // VMX-027: LINE reads PHONO after a click and LINE after the next; PHONO also arms DVS timecode input for this deck.
                let phono = self.mx.vmx_phono[d];
                if lit_box(ui, Rect::from_center_size(at(cx, 852.5), vec2(95.0, 29.0) * s), &format!("vmx-src{d}"), if phono { "PHONO" } else { "LINE" }, false, DECK_BLUE, 16.0 * s).clicked() {
                    self.mx.vmx_phono[d] = !phono;
                    dk.dvs_enabled = self.mx.vmx_phono[d];
                }
                for u in 0..2 {
                    let r = Rect::from_center_size(at(cx - 24.5 + 51.5 * u as f32, 896.5), vec2(46.0, 27.0) * s);
                    if lit_box(ui, r, &format!("vmx-fx{d}-{u}"), if u == 0 { "FX1" } else { "FX2" }, dk.fx[u], HOTCUE_BLUE, 15.0 * s).clicked() {
                        dk.fx[u] = !dk.fx[u];
                    }
                }
                let arc_col = if !live && booth { grey(200) } else { KNOB_ARC };
                let vol_col = if !live && booth { DECK_BLUE.lerp_to_gamma(Color32::WHITE, 0.25) } else { DECK_BLUE };
                for (i, (name, band, cy, ly)) in [("HI", 0usize, 973.0f32, 1011.0f32), ("MID", 1, 1068.0, 1107.0)].into_iter().enumerate() {
                    let _ = i;
                    knob(ui, at(cx, cy), 32.5 * ks, &format!("vmx-eq{d}-{band}"), &mut dk.eq[band], 0.5, "", arc_col, true);
                    label(ui, at(cx, ly), Align2::CENTER_CENTER, name, 16.0 * s, strip_dim);
                }
                // the large VOLUME dial with the R4 level ring outside it
                let vc = at(cx, 1198.0);
                let vr = 43.0 * ks;
                level_arc(&p, vc, vr + 2.0 * s, if live { dk.meter } else { 0.0 }, if live { peaks[d].peak } else { 0.0 });
                knob(ui, vc, vr, &format!("vmx-vol{d}"), &mut dk.volume, 1.0, "", vol_col, false);
                label(ui, at(cx, 1282.0), Align2::CENTER_CENTER, "VOLUME", 16.0 * s, strip_dim);
                if icon_toggle(ui, Rect::from_center_size(at(cx, 1344.0), vec2(56.0, 40.0) * s), &format!("vmx-pfl{d}"), "phones", dk.cue_phones, DECK_BLUE).clicked() {
                    dk.cue_phones = !dk.cue_phones;
                }
            });
            if !live {
                // greyed: muted colours, no input, while keeping channel labels & rotary knobs legible
                p.rect_filled(col.shrink(1.0), CornerRadius::from(3.0), Color32::from_rgba_unmultiplied(26, 26, 26, if booth { 28 } else { 64 }));
            }
        }
    }
}



/// The colour of a level-ring element whose upper end is at `pos` (0..1 of the sweep): green, amber from the 12th of 16, red the top two.
fn ring_col(pos: f32) -> Color32 {
    if pos > 0.875 {
        Color32::from_rgb(230, 40, 30)
    } else if pos > 0.6875 {
        Color32::from_rgb(0xe8, 0xa0, 0x30)
    } else {
        Color32::from_rgb(0x40, 0xc0, 0x60)
    }
}

/// A point on a ring: the sweep runs from 7 o'clock clockwise to 5 o'clock (300 degrees); `t` is 0..1 along it.
fn ring_at(c: egui::Pos2, r: f32, t: f32) -> egui::Pos2 {
    let a = (120.0 + 300.0 * t).to_radians();
    c + vec2(a.cos(), a.sin()) * r
}

/// The comparison sheet of four level-ring options round the VOLUME dial, at 2x zoom, all at the same level (HV-288 design check):
/// R1 fine ticks, R2 smooth arc, R3 dot ring with glow, R4 thin segments with a held peak.
fn ring_sheet(ui: &mut Ui, full: Rect, level: f32) {
    use crate::widgets::{DECK_BLUE, TEXT_DIM, knob, label};
    let p = ui.painter().clone();
    p.rect_filled(full, CornerRadius::ZERO, grey(26));
    let frac = crate::widgets::meter16_lit(level) as f32 / 16.0;
    let titles = ["R1  fine ticks", "R2  smooth arc", "R3  dot ring", "R4  thin segments + peak hold"];
    let r = 52.0; // the dial at 2x
    for (k, title) in titles.into_iter().enumerate() {
        let c = pos2(full.left() + full.width() * (k as f32 + 0.5) / 4.0, full.center().y);
        let mut v = 1.0f32;
        knob(ui, c, r, &format!("ring-dial{k}"), &mut v, 1.0, "", DECK_BLUE, false);
        match k {
            0 => {
                // about 24 thin short ticks tight to the dial edge
                let n = 24;
                for i in 0..n {
                    let t = i as f32 / (n - 1) as f32;
                    let col = if (i + 1) as f32 / n as f32 <= frac + 1e-4 { ring_col((i + 1) as f32 / n as f32) } else { grey(0x2e) };
                    p.line_segment([ring_at(c, r + 5.0, t), ring_at(c, r + 12.0, t)], Stroke::new(1.6, col));
                }
            }
            1 => {
                // a thin continuous arc hugging the dial: an unlit track, then green, amber and red up to the level
                let steps = 150;
                let rr = r + 9.0;
                for i in 0..steps {
                    let (t0, t1) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
                    p.line_segment([ring_at(c, rr, t0), ring_at(c, rr, t1)], Stroke::new(3.5, grey(0x2e)));
                }
                for i in 0..steps {
                    let (t0, t1) = (i as f32 / steps as f32, ((i + 1) as f32 / steps as f32).min(frac));
                    if t0 >= frac {
                        break;
                    }
                    p.line_segment([ring_at(c, rr, t0), ring_at(c, rr, t1)], Stroke::new(3.5, ring_col(t1)));
                }
                p.circle_filled(ring_at(c, rr, 0.0), 1.75, if frac > 0.0 { ring_col(0.0) } else { grey(0x2e) });
            }
            2 => {
                // about 15 small round LED dots close to the dial, a soft glow on the lit ones
                let n = 15;
                for i in 0..n {
                    let t = i as f32 / (n - 1) as f32;
                    let on = (i + 1) as f32 / n as f32 <= frac + 1e-4;
                    let col = ring_col((i + 1) as f32 / n as f32);
                    let pos = ring_at(c, r + 9.0, t);
                    if on {
                        p.circle_filled(pos, 7.0, col.gamma_multiply(0.16));
                        p.circle_filled(pos, 5.0, col.gamma_multiply(0.30));
                    }
                    p.circle_filled(pos, 3.0, if on { col } else { grey(0x2e) });
                }
            }
            _ => {
                // about 16 slim segments in a thin arc, plus one held peak segment above the level
                let n = 16;
                let lit = (frac * n as f32).round() as usize;
                for i in 0..n {
                    let (t0, t1) = (i as f32 / n as f32 + 0.004, (i + 1) as f32 / n as f32 - 0.004);
                    let col = if i < lit { ring_col((i + 1) as f32 / n as f32) } else { grey(0x2e) };
                    p.add(Shape::line((0..=6).map(|s| ring_at(c, r + 9.0, t0 + (t1 - t0) * s as f32 / 6.0)).collect(), Stroke::new(3.0, col)));
                }
                let peak = (lit + 1).min(n - 1);
                let (t0, t1) = (peak as f32 / n as f32 + 0.004, (peak + 1) as f32 / n as f32 - 0.004);
                p.add(Shape::line((0..=6).map(|s| ring_at(c, r + 9.0, t0 + (t1 - t0) * s as f32 / 6.0)).collect(), Stroke::new(3.0, ring_col((peak + 1) as f32 / n as f32))));
            }
        }
        label(ui, c + vec2(0.0, r + 34.0), Align2::CENTER_CENTER, "VOLUME", 11.0, TEXT_DIM);
        label(ui, c + vec2(0.0, r + 60.0), Align2::CENTER_CENTER, title, 14.0, grey(0xb0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_dial_snaps_to_the_seven_steps_of_the_delay() {
        let mut seen = std::collections::BTreeSet::new();
        for k in 0..=100 {
            let v = snap_steps(k as f32 / 100.0, 7);
            assert_eq!(crate::fx::step(v, 7), crate::fx::step(k as f32 / 100.0, 7), "a snap keeps the step");
            assert!((v * 7.0 - (v * 7.0).floor() - 0.5).abs() < 1e-4, "{v} is a step centre");
            seen.insert((v * 1000.0) as i32);
        }
        assert_eq!(seen.len(), 7);
        assert_eq!(crate::fx::step(snap_steps(0.0, 7), 7), 0);
        assert_eq!(crate::fx::step(snap_steps(1.0, 7), 7), 6);
    }

    #[test]
    fn a_held_peak_stays_then_falls_back_slowly_and_never_below_the_level() {
        let mut p = PeakHold::default();
        p.step(0.8, 0.016);
        assert_eq!(p.peak, 0.8);
        // the level drops: the peak holds for the hold time
        for _ in 0..40 {
            p.step(0.2, 0.016);
        }
        assert_eq!(p.peak, 0.8, "held");
        // then it falls, slowly
        for _ in 0..30 {
            p.step(0.2, 0.016);
        }
        assert!(p.peak < 0.8 && p.peak > 0.5, "falling: {}", p.peak);
        for _ in 0..2000 {
            p.step(0.2, 0.016);
        }
        assert_eq!(p.peak, 0.2, "it comes to rest on the level");
        p.step(0.9, 0.016);
        assert_eq!(p.peak, 0.9, "a higher level takes the peak at once");
    }

    #[test]
    fn vinyl_mode_makes_fx_1_a_delay_and_fx_2_a_reverb_and_leaving_puts_it_back() {
        use crate::fx::{FxKind, FxMode, FxRack};
        let mut rack = FxRack::new(48000.0);
        rack.units[0].mode = FxMode::Group;
        rack.units[0].kinds[0] = FxKind::Flanger;
        rack.units[0].on = true;
        rack.units[0].dw = 0.8;
        rack.units[1].k = [0.3, 0.2, 0.9];
        let (before0, before1) = (rack.units[0].k, rack.units[1].k);
        let saved = vinyl_fx_enter(&mut rack.units);
        assert_eq!((rack.units[0].mode, rack.units[0].kinds[0], rack.units[0].on), (FxMode::Single, FxKind::Delay, false));
        assert_eq!((rack.units[1].mode, rack.units[1].kinds[0], rack.units[1].on), (FxMode::Single, FxKind::Reverb, false));
        assert_eq!(rack.units[0].k[1], 0.5, "the Delay's FEEDB is fixed at medium");
        assert_eq!(rack.units[0].k[0], 0.0, "no filter in the delay loop");
        assert_eq!(crate::fx::step(rack.units[0].k[2], 7), 4, "the Delay starts on its default step");
        vinyl_fx_leave(&mut rack.units, saved);
        assert_eq!((rack.units[0].mode, rack.units[0].kinds[0], rack.units[0].on, rack.units[0].dw), (FxMode::Group, FxKind::Flanger, true, 0.8));
        assert_eq!((rack.units[0].k, rack.units[1].k), (before0, before1));
    }

    #[test]
    fn the_vinyl_delay_and_reverb_are_the_traktor_matched_effects_with_the_expected_dials() {
        use crate::fx::FxKind;
        // RATE is the Delay's third knob, SIZE the Reverb's third knob
        assert_eq!(FxKind::Delay.info().knobs[2], "RATE");
        assert_eq!(FxKind::Delay.info().knobs[1], "FEEDB");
        assert_eq!(FxKind::Reverb.info().knobs[2], "SIZE");
    }

    #[test]
    fn a_track_of_t_minutes_is_t_times_33_and_a_third_turns() {
        let sr = 48000.0;
        // 90 s = 50 turns exactly: the angle is back at 0, 45 s in is half-way round each turn
        assert!(angle_at(sr * 90.0, sr).abs() < 1e-3);
        assert!((angle_at(sr * 0.9, sr) - std::f32::consts::PI).abs() < 1e-3);
    }

    #[test]
    fn a_hand_turning_the_record_moves_the_track_both_ways() {
        let sr = 44100.0;
        assert!((frames_for(TAU, sr) - sr * 1.8).abs() < 1e-6);
        assert!(frames_for(-0.5, sr) < 0.0);
        // the angle wraps across the -pi/pi seam instead of jumping a whole turn
        assert!(wrap(3.0 - -3.0).abs() < 0.3);
    }

    #[test]
    fn the_wedge_moves_inwards_from_the_outer_groove_to_the_end_of_the_music() {
        assert!((needle_radius(0.0) - OUTER).abs() < 1e-6);
        assert!((needle_radius(1.0) - INNER).abs() < 1e-6);
        assert!(needle_radius(0.5) < needle_radius(0.2));
        assert!((needle_radius(2.0) - INNER).abs() < 1e-6);
    }
}
