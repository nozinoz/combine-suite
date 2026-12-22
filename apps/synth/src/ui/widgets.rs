//! Custom clean-room vector icons, rotary arc knobs, faders, and meters
//! matching Combine:Forage / Maschine 3 visual metrics without external assets.

use combine_synth::theme::*;
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    MenuDots,
    BrowserToggle,
    MixerToggle,
    Rewind,
    Play,
    Restart,
    Record,
    Loop,
    Metronome,
    FollowPlay,
    MidiKeyboard,
    Power,
    Search,
    Star(bool),
    Speaker(bool),
    Headphones,
    Folder,
    AudioFile,
    CatProjects,
    CatGroups,
    CatSounds,
    CatInstruments,
    CatFx,
    CatLoops,
    CatSamples,
    UserSilhouette,
    Eye,
    InfoI,
    IdeasGrid,
    ArrangerTimeline,
    ClockMacro,
    PlugSlot,
    PadGrid,
    PianoKeys,
    Waveform,
    Pencil,
    ChevronDown,
    ChevronRight,
    ChevronUp,
    Plus,
    InvertCircle,
}

pub fn paint_icon(painter: &Painter, center: Pos2, sz: f32, kind: IconKind, color: Color32) {
    let s = sz * 0.5;
    let st = Stroke::new(1.35, color);
    let thin = Stroke::new(1.1, color);

    match kind {
        IconKind::MenuDots => {
            for dx in [-s * 0.6, 0.0, s * 0.6] {
                painter.circle_filled(Pos2::new(center.x + dx, center.y), 1.3, color);
            }
        }
        IconKind::BrowserToggle => {
            // Left sidebar + magnifier/bars icon
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.9, sz * 0.78));
            painter.line_segment(
                [Pos2::new(r.left() + 2.0, r.top()), Pos2::new(r.left() + 2.0, r.bottom())],
                Stroke::new(1.4, color),
            );
            painter.line_segment(
                [Pos2::new(r.left() + 6.0, r.top()), Pos2::new(r.left() + 6.0, r.bottom())],
                Stroke::new(1.4, color),
            );
            for i in 0..3 {
                let y = r.top() + 2.0 + i as f32 * (r.height() - 4.0) / 2.0;
                painter.line_segment(
                    [Pos2::new(r.left() + 9.0, y), Pos2::new(r.right() - 1.0, y)],
                    Stroke::new(1.2, color),
                );
            }
        }
        IconKind::MixerToggle => {
            // 3 vertical faders with caps
            let xs = [center.x - s * 0.52, center.x, center.x + s * 0.52];
            let caps = [0.25, -0.35, 0.1];
            for (x, cy) in xs.iter().zip(caps.iter()) {
                painter.line_segment(
                    [Pos2::new(*x, center.y - s * 0.65), Pos2::new(*x, center.y + s * 0.65)],
                    thin,
                );
                let y = center.y + cy * s;
                painter.line_segment(
                    [Pos2::new(*x - 2.2, y), Pos2::new(*x + 2.2, y)],
                    Stroke::new(2.0, color),
                );
            }
        }
        IconKind::Rewind => {
            // |<<
            let x0 = center.x - s * 0.65;
            painter.line_segment(
                [Pos2::new(x0, center.y - s * 0.55), Pos2::new(x0, center.y + s * 0.55)],
                Stroke::new(1.6, color),
            );
            let t1 = vec![
                Pos2::new(center.x - s * 0.45, center.y),
                Pos2::new(center.x + s * 0.1, center.y - s * 0.5),
                Pos2::new(center.x + s * 0.1, center.y + s * 0.5),
            ];
            let t2 = vec![
                Pos2::new(center.x + s * 0.15, center.y),
                Pos2::new(center.x + s * 0.7, center.y - s * 0.5),
                Pos2::new(center.x + s * 0.7, center.y + s * 0.5),
            ];
            painter.add(egui::Shape::convex_polygon(t1, color, Stroke::NONE));
            painter.add(egui::Shape::convex_polygon(t2, color, Stroke::NONE));
        }
        IconKind::Play => {
            let pts = vec![
                Pos2::new(center.x - s * 0.45, center.y - s * 0.55),
                Pos2::new(center.x + s * 0.6, center.y),
                Pos2::new(center.x - s * 0.45, center.y + s * 0.55),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Restart => {
            let pts = vec![
                Pos2::new(center.x - s * 0.55, center.y - s * 0.52),
                Pos2::new(center.x + s * 0.2, center.y),
                Pos2::new(center.x - s * 0.55, center.y + s * 0.52),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            let x1 = center.x + s * 0.45;
            painter.line_segment(
                [Pos2::new(x1, center.y - s * 0.52), Pos2::new(x1, center.y + s * 0.52)],
                Stroke::new(1.6, color),
            );
        }
        IconKind::Record => {
            painter.circle_filled(center, s * 0.48, color);
        }
        IconKind::Loop => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.85, sz * 0.52));
            painter.rect_stroke(r, 4.0, st, StrokeKind::Middle);
            // small arrowhead break
            painter.circle_filled(Pos2::new(r.right(), center.y - 1.5), 1.6, color);
        }
        IconKind::Metronome => {
            let pts = vec![
                Pos2::new(center.x, center.y - s * 0.68),
                Pos2::new(center.x + s * 0.55, center.y + s * 0.62),
                Pos2::new(center.x - s * 0.55, center.y + s * 0.62),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y + s * 0.45),
                    Pos2::new(center.x + s * 0.42, center.y - s * 0.48),
                ],
                Stroke::new(1.5, color),
            );
        }
        IconKind::FollowPlay => {
            painter.line_segment(
                [Pos2::new(center.x - s * 0.65, center.y), Pos2::new(center.x + s * 0.15, center.y)],
                st,
            );
            let arrow = vec![
                Pos2::new(center.x + s * 0.25, center.y),
                Pos2::new(center.x - s * 0.05, center.y - s * 0.35),
                Pos2::new(center.x - s * 0.05, center.y + s * 0.35),
            ];
            painter.add(egui::Shape::convex_polygon(arrow, color, Stroke::NONE));
            for dx in [s * 0.45, s * 0.7] {
                painter.circle_filled(Pos2::new(center.x + dx, center.y), 1.0, color);
            }
        }
        IconKind::MidiKeyboard => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.85, sz * 0.62));
            painter.rect_stroke(r, 1.0, thin, StrokeKind::Middle);
            for i in 1..4 {
                let x = r.left() + i as f32 * r.width() / 4.0;
                painter.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], thin);
            }
            for i in [1, 2] {
                let x = r.left() + i as f32 * r.width() / 4.0;
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x - 1.5, r.top()), Vec2::new(3.0, r.height() * 0.55)),
                    0.0,
                    color,
                );
            }
        }
        IconKind::Power => {
            draw_arc(painter, center, s * 0.58, -0.35 * PI, 1.35 * PI, Stroke::new(1.5, color), 18);
            painter.line_segment(
                [Pos2::new(center.x, center.y - s * 0.72), Pos2::new(center.x, center.y - s * 0.05)],
                Stroke::new(1.6, color),
            );
        }
        IconKind::Search => {
            let c = Pos2::new(center.x - s * 0.16, center.y - s * 0.16);
            painter.circle_stroke(c, s * 0.42, st);
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.28, c.y + s * 0.28),
                    Pos2::new(center.x + s * 0.68, center.y + s * 0.68),
                ],
                Stroke::new(1.6, color),
            );
        }
        IconKind::Star(filled) => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let r_cur = if i % 2 == 0 { s * 0.72 } else { s * 0.30 };
                let ang = -PI * 0.5 + i as f32 * PI / 5.0;
                pts.push(Pos2::new(center.x + r_cur * ang.cos(), center.y + r_cur * ang.sin()));
            }
            if filled {
                painter.add(egui::Shape::closed_line(pts.clone(), Stroke::new(1.2, color)));
                painter.circle_filled(center, s * 0.32, color);
            } else {
                painter.add(egui::Shape::closed_line(pts, thin));
            }
        }
        IconKind::Speaker(muted) => {
            let body = vec![
                Pos2::new(center.x - s * 0.6, center.y - s * 0.25),
                Pos2::new(center.x - s * 0.2, center.y - s * 0.25),
                Pos2::new(center.x + s * 0.2, center.y - s * 0.58),
                Pos2::new(center.x + s * 0.2, center.y + s * 0.58),
                Pos2::new(center.x - s * 0.2, center.y + s * 0.25),
                Pos2::new(center.x - s * 0.6, center.y + s * 0.25),
            ];
            painter.add(egui::Shape::convex_polygon(body, color, Stroke::NONE));
            if !muted {
                draw_arc(painter, Pos2::new(center.x + s * 0.15, center.y), s * 0.35, -0.7, 0.7, thin, 8);
                draw_arc(painter, Pos2::new(center.x + s * 0.15, center.y), s * 0.6, -0.7, 0.7, thin, 8);
            }
        }
        IconKind::Headphones => {
            draw_arc(painter, Pos2::new(center.x, center.y + s * 0.08), s * 0.58, PI, 2.0 * PI, st, 12);
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(center.x - s * 0.55, center.y + s * 0.28), Vec2::new(3.0, 5.5)),
                1.0,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(center.x + s * 0.55, center.y + s * 0.28), Vec2::new(3.0, 5.5)),
                1.0,
                color,
            );
        }
        IconKind::Folder => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.8, sz * 0.62));
            let tab = Rect::from_min_size(Pos2::new(r.left(), r.top() - 2.0), Vec2::new(r.width() * 0.45, 3.0));
            painter.rect_filled(tab, 1.0, color);
            painter.rect_filled(r, 1.0, color);
        }
        IconKind::AudioFile => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.64, sz * 0.76));
            painter.rect_stroke(r, 1.0, thin, StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(center.x, center.y - 2.0), Pos2::new(center.x, center.y + 3.0)],
                thin,
            );
        }
        IconKind::CatProjects => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.78, sz * 0.6));
            painter.rect_stroke(r, 1.0, st, StrokeKind::Middle);
            painter.line_segment([Pos2::new(r.left(), r.top() + 3.5), Pos2::new(r.right(), r.top() + 3.5)], thin);
        }
        IconKind::CatGroups => {
            for row in 0..3 {
                for col in 0..3 {
                    let x = center.x + (col as f32 - 1.0) * (s * 0.48);
                    let y = center.y + (row as f32 - 1.0) * (s * 0.48);
                    painter.rect_filled(Rect::from_center_size(Pos2::new(x, y), Vec2::splat(3.4)), 0.5, color);
                }
            }
        }
        IconKind::CatSounds => {
            for row in 0..4 {
                for col in 0..4 {
                    let x = center.x + (col as f32 - 1.5) * (s * 0.36);
                    let y = center.y + (row as f32 - 1.5) * (s * 0.36);
                    painter.rect_filled(Rect::from_center_size(Pos2::new(x, y), Vec2::splat(2.3)), 0.0, color);
                }
            }
        }
        IconKind::CatInstruments => {
            paint_icon(painter, center, sz * 0.9, IconKind::MidiKeyboard, color);
        }
        IconKind::CatFx => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.86, sz * 0.62));
            painter.rect_stroke(r, 1.5, thin, StrokeKind::Middle);
            painter.text(center, egui::Align2::CENTER_CENTER, "FX", FontId::proportional(9.5), color);
        }
        IconKind::CatLoops => {
            paint_icon(painter, center, sz * 0.95, IconKind::Loop, color);
        }
        IconKind::CatSamples => {
            for (i, h) in [0.35, 0.8, 0.55, 0.9, 0.4].iter().enumerate() {
                let x = center.x + (i as f32 - 2.0) * (s * 0.34);
                let hh = s * 0.72 * *h;
                painter.line_segment([Pos2::new(x, center.y - hh), Pos2::new(x, center.y + hh)], st);
            }
        }
        IconKind::UserSilhouette => {
            painter.circle_stroke(Pos2::new(center.x, center.y - s * 0.32), s * 0.28, st);
            draw_arc(painter, Pos2::new(center.x, center.y + s * 0.65), s * 0.52, PI * 1.15, PI * 1.85, st, 10);
        }
        IconKind::Eye => {
            draw_arc(painter, Pos2::new(center.x, center.y + s * 0.3), s * 0.75, PI * 1.25, PI * 1.75, thin, 10);
            draw_arc(painter, Pos2::new(center.x, center.y - s * 0.3), s * 0.75, PI * 0.25, PI * 0.75, thin, 10);
            painter.circle_filled(center, s * 0.22, color);
        }
        IconKind::InfoI => {
            painter.circle_stroke(center, s * 0.72, thin);
            painter.text(center, egui::Align2::CENTER_CENTER, "i", FontId::proportional(10.5), color);
        }
        IconKind::IdeasGrid => {
            for row in 0..3 {
                for col in 0..3 {
                    let r = Rect::from_center_size(
                        Pos2::new(center.x + (col as f32 - 1.0) * 4.5, center.y + (row as f32 - 1.0) * 4.0),
                        Vec2::new(3.2, 2.4),
                    );
                    painter.rect_filled(r, 0.0, color);
                }
            }
        }
        IconKind::ArrangerTimeline => {
            for (i, (ox, w)) in [(-4.5, 6.0), (-2.0, 9.0), (-4.0, 5.0)].iter().enumerate() {
                let y = center.y + (i as f32 - 1.0) * 4.2;
                painter.rect_filled(Rect::from_min_size(Pos2::new(center.x + ox, y - 1.2), Vec2::new(*w, 2.4)), 0.0, color);
            }
        }
        IconKind::ClockMacro => {
            painter.circle_stroke(center, s * 0.65, st);
            painter.line_segment([center, Pos2::new(center.x, center.y - s * 0.38)], thin);
            painter.line_segment([center, Pos2::new(center.x + s * 0.32, center.y + s * 0.1)], thin);
        }
        IconKind::PlugSlot => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.44, sz * 0.48));
            painter.rect_filled(r, 1.5, color);
            painter.line_segment([Pos2::new(r.left() + 1.5, r.top() - 3.0), Pos2::new(r.left() + 1.5, r.top())], st);
            painter.line_segment([Pos2::new(r.right() - 1.5, r.top() - 3.0), Pos2::new(r.right() - 1.5, r.top())], st);
            painter.line_segment([Pos2::new(center.x, r.bottom()), Pos2::new(center.x, r.bottom() + 3.0)], st);
        }
        IconKind::PadGrid => {
            paint_icon(painter, center, sz, IconKind::CatSounds, color);
        }
        IconKind::PianoKeys => {
            paint_icon(painter, center, sz * 0.9, IconKind::MidiKeyboard, color);
        }
        IconKind::Waveform => {
            paint_icon(painter, center, sz, IconKind::CatSamples, color);
        }
        IconKind::Pencil => {
            painter.line_segment(
                [Pos2::new(center.x - s * 0.5, center.y + s * 0.5), Pos2::new(center.x + s * 0.5, center.y - s * 0.5)],
                Stroke::new(2.0, color),
            );
            painter.circle_filled(Pos2::new(center.x - s * 0.52, center.y + s * 0.52), 1.2, color);
        }
        IconKind::ChevronDown => {
            let pts = vec![
                Pos2::new(center.x - s * 0.48, center.y - s * 0.22),
                Pos2::new(center.x, center.y + s * 0.28),
                Pos2::new(center.x + s * 0.48, center.y - s * 0.22),
            ];
            painter.add(egui::Shape::line(pts, st));
        }
        IconKind::ChevronRight => {
            let pts = vec![
                Pos2::new(center.x - s * 0.22, center.y - s * 0.45),
                Pos2::new(center.x + s * 0.28, center.y),
                Pos2::new(center.x - s * 0.22, center.y + s * 0.45),
            ];
            painter.add(egui::Shape::line(pts, st));
        }
        IconKind::ChevronUp => {
            let pts = vec![
                Pos2::new(center.x - s * 0.48, center.y + s * 0.22),
                Pos2::new(center.x, center.y - s * 0.28),
                Pos2::new(center.x + s * 0.48, center.y + s * 0.22),
            ];
            painter.add(egui::Shape::line(pts, st));
        }
        IconKind::Plus => {
            painter.line_segment([Pos2::new(center.x - s * 0.55, center.y), Pos2::new(center.x + s * 0.55, center.y)], st);
            painter.line_segment([Pos2::new(center.x, center.y - s * 0.55), Pos2::new(center.x, center.y + s * 0.55)], st);
        }
        IconKind::InvertCircle => {
            draw_arc(painter, center, s * 0.55, -0.35 * PI, 1.35 * PI, Stroke::new(1.5, color), 16);
            painter.line_segment(
                [Pos2::new(center.x, center.y - s * 0.68), Pos2::new(center.x, center.y - s * 0.1)],
                Stroke::new(1.5, color),
            );
        }
    }
}

pub fn draw_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    stroke: Stroke,
    segments: usize,
) {
    if (end_angle - start_angle).abs() < 1e-4 || segments < 2 {
        return;
    }
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = start_angle + t * (end_angle - start_angle);
        pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    painter.add(egui::Shape::line(pts, stroke));
}

pub fn paint_forage_logo(painter: &Painter, rect: Rect, collapsed: bool) {
    if collapsed {
        // Compact CF vector badge (< 1299px)
        let r = Rect::from_center_size(rect.center(), Vec2::new(22.0, 18.0));
        painter.rect_stroke(r, 2.0, Stroke::new(1.4, CONTENT_HIGH), StrokeKind::Inside);
        painter.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            "CF",
            FontId::proportional(10.5),
            CONTENT_HIGH,
        );
    } else {
        painter.text(
            Pos2::new(rect.left() + 2.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "FORAGE",
            FontId::new(15.0, egui::FontFamily::Proportional),
            CONTENT_HIGH,
        );
    }
}

pub fn paint_combine_badge(painter: &Painter, rect: Rect) {
    let c = rect.center();
    let st = Stroke::new(2.0, CONTENT_LOW);
    // Clean-room geometric "//" mark
    painter.line_segment([Pos2::new(c.x - 8.0, c.y + 6.0), Pos2::new(c.x - 2.0, c.y - 6.0)], st);
    painter.line_segment([Pos2::new(c.x - 2.0, c.y - 6.0), Pos2::new(c.x + 2.0, c.y + 6.0)], st);
    painter.line_segment([Pos2::new(c.x + 2.0, c.y + 6.0), Pos2::new(c.x + 8.0, c.y - 6.0)], st);
}

// ---------------------------------------------------------------------------
// Rotary Arc Knob (FXR-005)
// ---------------------------------------------------------------------------

pub fn rotary_knob_at(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    top_left: Pos2,
    box_w: f32,
    radius: f32,
    norm: &mut f32,
    default_norm: f32,
    label: &str,
    value_text: &str,
    bipolar: bool,
    accent: Color32,
) -> (Response, bool) {
    let total_h = radius * 2.0 + 20.0;
    let rect = Rect::from_min_size(top_left, Vec2::new(box_w, total_h));
    let id = ui.make_persistent_id(id_salt);
    let resp = ui.interact(rect, id, Sense::click_and_drag());

    let mut changed = false;
    if resp.dragged() {
        let dy = resp.drag_delta().y;
        if dy.abs() > 0.0 {
            let sens = if ui.input(|i| i.modifiers.shift) { 0.0015 } else { 0.005 };
            *norm = (*norm - dy * sens).clamp(0.0, 1.0);
            changed = true;
        }
    }
    if resp.double_clicked() {
        *norm = default_norm.clamp(0.0, 1.0);
        changed = true;
    }

    let painter = ui.painter_at(rect.expand(4.0));
    let center = Pos2::new(rect.center().x, rect.top() + radius + 2.0);
    const START_A: f32 = 0.75 * PI; // 7:30 o'clock
    const SPAN_A: f32 = 1.5 * PI;   // 270 deg clockwise to 4:30 o'clock

    // Outer dark arc track
    let track_r = radius;
    draw_arc(
        &painter,
        center,
        track_r,
        START_A,
        START_A + SPAN_A,
        Stroke::new(3.2, Color32::from_rgb(0x16, 0x16, 0x16)),
        28,
    );
    draw_arc(
        &painter,
        center,
        track_r,
        START_A,
        START_A + SPAN_A,
        Stroke::new(1.5, Color32::from_rgb(0x36, 0x36, 0x36)),
        28,
    );

    // Value arc
    let v = norm.clamp(0.0, 1.0);
    let cur_a = START_A + v * SPAN_A;
    if bipolar {
        let mid_a = START_A + 0.5 * SPAN_A;
        if (v - 0.5).abs() > 0.01 {
            let (a0, a1) = if v >= 0.5 { (mid_a, cur_a) } else { (cur_a, mid_a) };
            draw_arc(&painter, center, track_r, a0, a1, Stroke::new(3.2, accent), 20);
        }
    } else if v > 0.01 {
        draw_arc(&painter, center, track_r, START_A, cur_a, Stroke::new(3.2, accent), 24);
    }

    // Inner recessed knob cap
    let cap_r = (radius - 4.5).max(6.0);
    painter.circle_filled(center, cap_r, Color32::from_rgb(0x1E, 0x1E, 0x1E));
    painter.circle_stroke(center, cap_r, Stroke::new(1.0, Color32::from_rgb(0x30, 0x30, 0x30)));

    // Pointer tick
    let tick_inner = cap_r * 0.28;
    let tick_outer = cap_r - 1.5;
    let (s, c) = (cur_a.sin(), cur_a.cos());
    let tick_col = if resp.hovered() || resp.dragged() {
        Color32::WHITE
    } else {
        CONTENT_MED
    };
    painter.line_segment(
        [
            Pos2::new(center.x + tick_inner * c, center.y + tick_inner * s),
            Pos2::new(center.x + tick_outer * c, center.y + tick_outer * s),
        ],
        Stroke::new(1.6, tick_col),
    );

    // Label below
    painter.text(
        Pos2::new(rect.center().x, rect.top() + radius * 2.0 + 7.0),
        egui::Align2::CENTER_TOP,
        label,
        FontId::proportional(10.5),
        if resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );

    let resp = resp.on_hover_text(format!("{label}: {value_text}"));
    (resp, changed)
}

pub fn mini_aux_knob(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    rect: Rect,
    val: &mut f32,
    accent: Color32,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() {
        let dy = resp.drag_delta().y;
        if dy.abs() > 0.0 {
            *val = (*val - dy * 0.008).clamp(0.0, 1.0);
            changed = true;
        }
    }
    if resp.double_clicked() {
        *val = 0.0;
        changed = true;
    }

    let painter = ui.painter_at(rect.expand(2.0));
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.5 - 1.5).max(4.0);
    const START_A: f32 = 0.75 * PI;
    const SPAN_A: f32 = 1.5 * PI;
    draw_arc(&painter, c, r, START_A, START_A + SPAN_A, Stroke::new(1.8, SURFACE_03), 14);
    let v = val.clamp(0.0, 1.0);
    if v > 0.01 {
        draw_arc(&painter, c, r, START_A, START_A + v * SPAN_A, Stroke::new(1.8, accent), 14);
    }
    painter.circle_filled(c, (r - 2.0).max(2.0), SURFACE_00);
    let ang = START_A + v * SPAN_A;
    painter.line_segment(
        [c, Pos2::new(c.x + (r - 1.5) * ang.cos(), c.y + (r - 1.5) * ang.sin())],
        Stroke::new(1.1, CONTENT_MED),
    );
    changed
}

// ---------------------------------------------------------------------------
// Stereo Peak Meter
// ---------------------------------------------------------------------------

pub fn draw_stereo_meter_v(painter: &Painter, rect: Rect, peak_l: f32, peak_r: f32) {
    painter.rect_filled(rect, 1.0, SURFACE_DEEP);
    let gap = 1.0;
    let w = ((rect.width() - gap) * 0.5).max(1.5);
    let bars = [
        (Rect::from_min_size(rect.min, Vec2::new(w, rect.height())), peak_l),
        (
            Rect::from_min_size(Pos2::new(rect.left() + w + gap, rect.top()), Vec2::new(w, rect.height())),
            peak_r,
        ),
    ];
    for (bar_rect, pk) in bars {
        let norm = pk.clamp(0.0, 1.0).powf(0.55);
        if norm > 0.01 {
            let h = bar_rect.height() * norm;
            let fill = Rect::from_min_max(
                Pos2::new(bar_rect.left(), bar_rect.bottom() - h),
                bar_rect.max,
            );
            let col = if norm > 0.9 {
                SEMANTIC_RED
            } else if norm > 0.72 {
                SEMANTIC_ORANGE
            } else {
                Color32::from_rgb(0x4E, 0xD2, 0x62)
            };
            painter.rect_filled(fill, 0.0, col);
        }
    }
}

pub fn draw_stereo_meter_h(painter: &Painter, rect: Rect, peak_l: f32, peak_r: f32) {
    painter.rect_filled(rect, 1.0, SURFACE_DEEP);
    let gap = 1.0;
    let h = ((rect.height() - gap) * 0.5).max(2.0);
    let bars = [
        (Rect::from_min_size(rect.min, Vec2::new(rect.width(), h)), peak_l),
        (
            Rect::from_min_size(Pos2::new(rect.left(), rect.top() + h + gap), Vec2::new(rect.width(), h)),
            peak_r,
        ),
    ];
    for (bar_rect, pk) in bars {
        let norm = pk.clamp(0.0, 1.0).powf(0.55);
        if norm > 0.01 {
            let w = bar_rect.width() * norm;
            let fill = Rect::from_min_size(bar_rect.min, Vec2::new(w, bar_rect.height()));
            let col = if norm > 0.9 {
                SEMANTIC_RED
            } else if norm > 0.72 {
                SEMANTIC_ORANGE
            } else {
                Color32::from_rgb(0x4E, 0xD2, 0x62)
            };
            painter.rect_filled(fill, 0.0, col);
        }
    }
}
