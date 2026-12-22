//! Custom clean-room vector icons, rotary arc knobs, faders, etched separators,
//! and meters matching Combine:Forage / Maschine 3 visual metrics without external assets.

use combine_synth::theme::*;
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum IconKind {
    MenuDots,
    BrowserToggle,
    BrowserBooks,
    MixerToggle,
    MixerSliders,
    Rewind,
    Play,
    Restart,
    Record,
    Loop,
    Metronome,
    FollowPlay,
    FollowArrowDots,
    MidiKeyboard,
    Power,
    Search,
    QuickBrowse,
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
    CrateCube,
    UserSilhouette,
    UserIcon,
    Eye,
    InfoI,
    IdeasGrid,
    IdeasMatrix,
    ArrangerTimeline,
    SongClipArranger,
    ClockMacro,
    ChannelTile,
    PlugSlot,
    PlugInPlug,
    PadGrid,
    PadMatrix4x4,
    PianoKeys,
    Waveform,
    SamplingWave,
    DragAudio,
    DragMidi,
    Pencil,
    PencilTool,
    EraserTool,
    SliceScissors,
    UndockWindow,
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
        IconKind::BrowserToggle | IconKind::BrowserBooks => {
            // Maschine 3 Browser books: two upright spines + third leaning right
            let h = sz * 0.78;
            let top = center.y - h * 0.5;
            let bot = center.y + h * 0.5;
            let b1 = Rect::from_min_max(Pos2::new(center.x - s * 0.72, top), Pos2::new(center.x - s * 0.36, bot));
            let b2 = Rect::from_min_max(Pos2::new(center.x - s * 0.22, top + 1.0), Pos2::new(center.x + s * 0.14, bot));
            painter.rect_filled(b1, 0.5, color);
            painter.rect_filled(b2, 0.5, color);
            // Leaning third book
            let lean = vec![
                Pos2::new(center.x + s * 0.24, top + 1.2),
                Pos2::new(center.x + s * 0.56, top + 0.4),
                Pos2::new(center.x + s * 0.86, bot),
                Pos2::new(center.x + s * 0.52, bot),
            ];
            painter.add(egui::Shape::convex_polygon(lean, color, Stroke::NONE));
        }
        IconKind::MixerToggle | IconKind::MixerSliders => {
            // 3 vertical sliders with horizontal caps
            let xs = [center.x - s * 0.56, center.x, center.x + s * 0.56];
            let caps = [0.22, -0.34, 0.08];
            for (x, cy) in xs.iter().zip(caps.iter()) {
                painter.line_segment(
                    [Pos2::new(*x, center.y - s * 0.68), Pos2::new(*x, center.y + s * 0.68)],
                    thin,
                );
                let y = center.y + cy * s;
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(*x, y), Vec2::new(4.4, 2.2)),
                    0.5,
                    color,
                );
            }
        }
        IconKind::Rewind => {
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
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.84, sz * 0.52));
            painter.rect_stroke(r, 3.5, st, StrokeKind::Middle);
            let tip = Pos2::new(r.right(), center.y - 0.5);
            let arrow = vec![
                Pos2::new(tip.x, tip.y + 2.4),
                Pos2::new(tip.x - 2.6, tip.y - 1.4),
                Pos2::new(tip.x + 2.6, tip.y - 1.4),
            ];
            painter.add(egui::Shape::convex_polygon(arrow, color, Stroke::NONE));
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
        IconKind::FollowPlay | IconKind::FollowArrowDots => {
            painter.line_segment(
                [Pos2::new(center.x - s * 0.72, center.y), Pos2::new(center.x + s * 0.02, center.y)],
                st,
            );
            let arrow = vec![
                Pos2::new(center.x + s * 0.22, center.y),
                Pos2::new(center.x - s * 0.14, center.y - s * 0.34),
                Pos2::new(center.x - s * 0.14, center.y + s * 0.34),
            ];
            painter.add(egui::Shape::convex_polygon(arrow, color, Stroke::NONE));
            for dx in [s * 0.42, s * 0.64, s * 0.86] {
                painter.circle_filled(Pos2::new(center.x + dx, center.y), 1.0, color);
            }
        }
        IconKind::MidiKeyboard | IconKind::PianoKeys => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.86, sz * 0.64));
            painter.rect_stroke(r, 1.0, thin, StrokeKind::Middle);
            for i in 1..4 {
                let x = r.left() + i as f32 * r.width() / 4.0;
                painter.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], thin);
            }
            for i in [1, 2] {
                let x = r.left() + i as f32 * r.width() / 4.0;
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x - 1.5, r.top()), Vec2::new(3.0, r.height() * 0.56)),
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
        IconKind::Search | IconKind::QuickBrowse => {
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
                painter.add(egui::Shape::closed_line(pts, Stroke::new(1.2, color)));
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
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.82, sz * 0.64));
            painter.rect_stroke(r, 1.0, st, StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(r.left(), r.top() + r.height() * 0.34), Pos2::new(r.right(), r.top() + r.height() * 0.34)],
                thin,
            );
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
        IconKind::CatSounds | IconKind::PadGrid | IconKind::PadMatrix4x4 => {
            for row in 0..4 {
                for col in 0..4 {
                    let x = center.x + (col as f32 - 1.5) * (s * 0.38);
                    let y = center.y + (row as f32 - 1.5) * (s * 0.38);
                    painter.rect_filled(Rect::from_center_size(Pos2::new(x, y), Vec2::splat(2.3)), 0.0, color);
                }
            }
        }
        IconKind::CatInstruments => {
            paint_icon(painter, center, sz * 0.92, IconKind::PianoKeys, color);
        }
        IconKind::CatFx => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.88, sz * 0.64));
            painter.rect_stroke(r, 1.5, thin, StrokeKind::Middle);
            // Clean vector "FX" glyph
            let fx_h = r.height() * 0.54;
            let yt = center.y - fx_h * 0.5;
            let yb = center.y + fx_h * 0.5;
            let f_x = center.x - r.width() * 0.24;
            let f_w = r.width() * 0.18;
            let v_st = Stroke::new(1.2, color);
            painter.line_segment([Pos2::new(f_x, yt), Pos2::new(f_x, yb)], v_st);
            painter.line_segment([Pos2::new(f_x, yt), Pos2::new(f_x + f_w, yt)], v_st);
            painter.line_segment([Pos2::new(f_x, center.y), Pos2::new(f_x + f_w * 0.85, center.y)], v_st);
            let x_l = center.x + r.width() * 0.04;
            let x_r = x_l + f_w * 1.1;
            painter.line_segment([Pos2::new(x_l, yt), Pos2::new(x_r, yb)], v_st);
            painter.line_segment([Pos2::new(x_r, yt), Pos2::new(x_l, yb)], v_st);
        }
        IconKind::CatLoops => {
            paint_icon(painter, center, sz * 0.95, IconKind::Loop, color);
        }
        IconKind::CatSamples | IconKind::Waveform | IconKind::SamplingWave => {
            for (i, h) in [0.30, 0.72, 0.95, 0.52, 0.85, 0.42].iter().enumerate() {
                let x = center.x + (i as f32 - 2.5) * (s * 0.28);
                let hh = s * 0.72 * *h;
                painter.line_segment([Pos2::new(x, center.y - hh), Pos2::new(x, center.y + hh)], st);
            }
        }
        IconKind::CrateCube => {
            // Isometric 3D crate/cube for Combine Crate browser tab
            let rx = s * 0.68;
            let ry = s * 0.36;
            let top = Pos2::new(center.x, center.y - s * 0.74);
            let tr = Pos2::new(center.x + rx, center.y - ry);
            let br = Pos2::new(center.x + rx, center.y + ry);
            let bot = Pos2::new(center.x, center.y + s * 0.74);
            let bl = Pos2::new(center.x - rx, center.y + ry);
            let tl = Pos2::new(center.x - rx, center.y - ry);
            painter.add(egui::Shape::closed_line(vec![top, tr, br, bot, bl, tl], thin));
            painter.line_segment([tl, center], thin);
            painter.line_segment([tr, center], thin);
            painter.line_segment([center, bot], thin);
        }
        IconKind::UserSilhouette | IconKind::UserIcon => {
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
        IconKind::IdeasGrid | IconKind::IdeasMatrix => {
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
        IconKind::ArrangerTimeline | IconKind::SongClipArranger => {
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
        IconKind::ChannelTile => {
            // Maschine 3 Channel Mode icon: 2x2 mixer/knob control matrix tile
            let r = Rect::from_center_size(center, Vec2::splat(sz * 0.78));
            painter.rect_stroke(r, 1.0, thin, StrokeKind::Middle);
            let x1 = center.x - s * 0.28;
            let x2 = center.x + s * 0.28;
            painter.line_segment([Pos2::new(x1, r.top() + 2.0), Pos2::new(x1, r.bottom() - 2.0)], thin);
            painter.line_segment([Pos2::new(x2, r.top() + 2.0), Pos2::new(x2, r.bottom() - 2.0)], thin);
            painter.rect_filled(Rect::from_center_size(Pos2::new(x1, center.y - 1.8), Vec2::new(3.6, 2.0)), 0.0, color);
            painter.rect_filled(Rect::from_center_size(Pos2::new(x2, center.y + 1.8), Vec2::new(3.6, 2.0)), 0.0, color);
        }
        IconKind::PlugSlot | IconKind::PlugInPlug => {
            let r = Rect::from_center_size(center, Vec2::new(sz * 0.44, sz * 0.48));
            painter.rect_filled(r, 1.5, color);
            painter.line_segment([Pos2::new(r.left() + 1.5, r.top() - 3.0), Pos2::new(r.left() + 1.5, r.top())], st);
            painter.line_segment([Pos2::new(r.right() - 1.5, r.top() - 3.0), Pos2::new(r.right() - 1.5, r.top())], st);
            painter.line_segment([Pos2::new(center.x, r.bottom()), Pos2::new(center.x, r.bottom() + 3.0)], st);
        }
        IconKind::DragAudio => {
            // Audio waveform bars + subtle crosshair drag corners
            for (i, h) in [0.35, 0.78, 0.55, 0.85, 0.4].iter().enumerate() {
                let x = center.x + (i as f32 - 2.0) * (s * 0.28);
                let hh = s * 0.48 * *h;
                painter.line_segment([Pos2::new(x, center.y - hh), Pos2::new(x, center.y + hh)], thin);
            }
            let r = Rect::from_center_size(center, Vec2::splat(sz * 0.84));
            painter.rect_stroke(r, 1.5, Stroke::new(1.0, with_alpha(color, 180)), StrokeKind::Middle);
        }
        IconKind::DragMidi => {
            // Staggered MIDI event bars inside drag badge
            let r = Rect::from_center_size(center, Vec2::splat(sz * 0.84));
            painter.rect_stroke(r, 1.5, Stroke::new(1.0, with_alpha(color, 180)), StrokeKind::Middle);
            for (i, (ox, w)) in [(-0.46, 0.44), (-0.12, 0.54), (-0.36, 0.36)].iter().enumerate() {
                let y = center.y + (i as f32 - 1.0) * (s * 0.36);
                painter.line_segment(
                    [Pos2::new(center.x + *ox * s, y), Pos2::new(center.x + (*ox + *w) * s, y)],
                    Stroke::new(1.6, color),
                );
            }
        }
        IconKind::Pencil | IconKind::PencilTool => {
            let p0 = Pos2::new(center.x - s * 0.52, center.y + s * 0.52);
            let p1 = Pos2::new(center.x + s * 0.52, center.y - s * 0.52);
            painter.line_segment([p0, p1], Stroke::new(2.2, color));
            let nib = vec![
                Pos2::new(center.x - s * 0.66, center.y + s * 0.66),
                Pos2::new(center.x - s * 0.38, center.y + s * 0.56),
                Pos2::new(center.x - s * 0.56, center.y + s * 0.38),
            ];
            painter.add(egui::Shape::convex_polygon(nib, color, Stroke::NONE));
        }
        IconKind::EraserTool => {
            let pts = vec![
                Pos2::new(center.x - s * 0.15, center.y - s * 0.55),
                Pos2::new(center.x + s * 0.55, center.y - s * 0.05),
                Pos2::new(center.x + s * 0.10, center.y + s * 0.55),
                Pos2::new(center.x - s * 0.55, center.y + s * 0.10),
            ];
            painter.add(egui::Shape::closed_line(pts, st));
            painter.line_segment(
                [
                    Pos2::new(center.x - s * 0.35, center.y - s * 0.22),
                    Pos2::new(center.x + s * 0.32, center.y + s * 0.25),
                ],
                thin,
            );
        }
        IconKind::SliceScissors => {
            // Crossed blades + finger loops
            painter.line_segment(
                [Pos2::new(center.x - s * 0.35, center.y + s * 0.35), Pos2::new(center.x + s * 0.62, center.y - s * 0.55)],
                st,
            );
            painter.line_segment(
                [Pos2::new(center.x - s * 0.35, center.y - s * 0.35), Pos2::new(center.x + s * 0.62, center.y + s * 0.55)],
                st,
            );
            painter.circle_stroke(Pos2::new(center.x - s * 0.48, center.y + s * 0.45), s * 0.22, thin);
            painter.circle_stroke(Pos2::new(center.x - s * 0.48, center.y - s * 0.45), s * 0.22, thin);
        }
        IconKind::UndockWindow => {
            let back = Rect::from_center_size(Pos2::new(center.x - s * 0.12, center.y + s * 0.12), Vec2::splat(sz * 0.56));
            painter.rect_stroke(back, 1.0, thin, StrokeKind::Middle);
            let tr = Pos2::new(center.x + s * 0.62, center.y - s * 0.62);
            painter.line_segment([Pos2::new(center.x - s * 0.05, center.y + s * 0.05), tr], st);
            painter.line_segment([tr, Pos2::new(tr.x - s * 0.36, tr.y)], st);
            painter.line_segment([tr, Pos2::new(tr.x, tr.y + s * 0.36)], st);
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
// Etched Separators & Card Preset Bar
// ---------------------------------------------------------------------------

/// Draws an etched vertical separator (1px dark seam + 1px subtle light highlight).
#[allow(dead_code)]
pub fn draw_etched_vsep(painter: &Painter, x: f32, y_range: impl Into<egui::Rangef>) {
    let r = y_range.into();
    painter.vline(x, r, Stroke::new(1.0, BLACK));
    painter.vline(x + 1.0, r, Stroke::new(1.0, STROKE_SUB_LIGHT));
}

/// Draws an etched horizontal separator (1px dark seam + 1px subtle light highlight).
#[allow(dead_code)]
pub fn draw_etched_hsep(painter: &Painter, x_range: impl Into<egui::Rangef>, y: f32) {
    let r = x_range.into();
    painter.hline(r, y, Stroke::new(1.0, BLACK));
    painter.hline(r, y + 1.0, Stroke::new(1.0, STROKE_SUB_LIGHT));
}

/// Draws the Maschine 3 FX/Parameter card preset bar (`#2B2B2B` fill, dark bottom seam,
/// preset label on left, search icon on right) and returns its click `Response`.
#[allow(dead_code)]
pub fn draw_card_preset_bar(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    rect: Rect,
    preset_name: &str,
    enabled: bool,
) -> Response {
    let resp = ui.interact(rect, ui.make_persistent_id(id_salt), Sense::click());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 1.0, SURFACE_PRESET_BAR);
    if resp.hovered() {
        painter.rect_filled(rect, 1.0, STATE_HOVERED);
    }
    painter.rect_stroke(rect, 1.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, BLACK));

    painter.text(
        Pos2::new(rect.left() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        if enabled { preset_name } else { "<bypassed>" },
        FontId::proportional(11.0),
        if enabled { CONTENT_MED } else { CONTENT_SUB },
    );
    paint_icon(
        &painter,
        Pos2::new(rect.right() - 14.0, rect.center().y),
        12.0,
        IconKind::QuickBrowse,
        if resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    resp
}

// ---------------------------------------------------------------------------
// NI Maschine 3 Rotary Arc Knob (50px BigKnob / 34px SmallKnob)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnobSize {
    /// 50 px outer diameter (`diameter-outer: 50`, `diameter-inner: 40`).
    Big,
    /// 34 px outer diameter (`diameter-outer: 34`, `diameter-inner: 26`).
    Small,
}

impl KnobSize {
    #[inline]
    pub const fn outer_diameter(self) -> f32 {
        match self {
            Self::Big => 50.0,
            Self::Small => 34.0,
        }
    }

    #[inline]
    pub const fn track_radius(self) -> f32 {
        match self {
            Self::Big => 22.5,
            Self::Small => 15.0,
        }
    }

    #[inline]
    pub const fn cap_radius(self) -> f32 {
        match self {
            Self::Big => 18.0,
            Self::Small => 11.5,
        }
    }

    #[inline]
    pub const fn track_stroke(self) -> f32 {
        match self {
            Self::Big => 3.5,
            Self::Small => 2.8,
        }
    }

    #[inline]
    pub const fn needle_stroke(self) -> f32 {
        match self {
            Self::Big => 1.8,
            Self::Small => 1.5,
        }
    }
}

/// Computes `(start_angle, end_angle)` for a 270-deg knob arc (`norm` in `0.0..=1.0`).
/// When `bipolar` is true, anchors at 12 o'clock (`1.5 * PI`).
#[inline]
pub fn knob_arc_angles(norm: f32, bipolar: bool) -> Option<(f32, f32)> {
    const START_A: f32 = 0.75 * PI; // 7:30 o'clock
    const SPAN_A: f32 = 1.5 * PI;   // 270 deg clockwise to 4:30 o'clock
    const MID_A: f32 = 1.5 * PI;    // 12 o'clock

    let v = norm.clamp(0.0, 1.0);
    let cur_a = START_A + v * SPAN_A;
    if bipolar {
        if (v - 0.5).abs() <= 0.008 {
            None
        } else if v >= 0.5 {
            Some((MID_A, cur_a))
        } else {
            Some((cur_a, MID_A))
        }
    } else if v > 0.008 {
        Some((START_A, cur_a))
    } else {
        None
    }
}

/// Draws a NI Maschine 3 style rotary knob (`50px` BigKnob / `34px` SmallKnob):
/// `#111111` 270-deg track, `#181818` recessed cap, `#343434` rim,
/// `#FA7242` (or custom accent) outer arc supporting true 12-o'clock bipolar centering,
/// and crisp white radial needle.
pub fn draw_maschine_knob(
    painter: &Painter,
    center: Pos2,
    norm: f32,
    bipolar: bool,
    size: KnobSize,
    accent: Color32,
    highlighted: bool,
) {
    const START_A: f32 = 0.75 * PI;
    const SPAN_A: f32 = 1.5 * PI;
    const MID_A: f32 = 1.5 * PI;

    let v = norm.clamp(0.0, 1.0);
    let track_r = size.track_radius();
    let cap_r = size.cap_radius();
    let arc_w = size.track_stroke();

    // 1. #111111 270-degree recessed track
    draw_arc(
        painter,
        center,
        track_r,
        START_A,
        START_A + SPAN_A,
        Stroke::new(arc_w + 0.6, KNOB_TRACK_BG),
        28,
    );

    // 2. Active value arc (unipolar from 7:30 or bipolar centered at 12:00)
    if let Some((a0, a1)) = knob_arc_angles(v, bipolar) {
        draw_arc(painter, center, track_r, a0, a1, Stroke::new(arc_w, accent), 24);
    } else if bipolar {
        // Subtle 12 o'clock center pip when bipolar is at exact 0 / 50%
        painter.circle_filled(
            Pos2::new(center.x + track_r * MID_A.cos(), center.y + track_r * MID_A.sin()),
            1.4,
            accent,
        );
    }

    // 3. #181818 recessed cap + #343434 rim
    painter.circle_filled(center, cap_r, KNOB_CAP_FILL);
    let rim_col = if highlighted { BORDER_MED } else { KNOB_RIM_STROKE };
    painter.circle_stroke(center, cap_r, Stroke::new(1.0, rim_col));

    // 4. Crisp white radial needle
    let cur_a = START_A + v * SPAN_A;
    let (s, c) = (cur_a.sin(), cur_a.cos());
    let tick_inner = cap_r * 0.24;
    let tick_outer = cap_r - 1.2;
    let needle_col = if highlighted {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xEE, 0xEE, 0xEE)
    };
    painter.line_segment(
        [
            Pos2::new(center.x + tick_inner * c, center.y + tick_inner * s),
            Pos2::new(center.x + tick_outer * c, center.y + tick_outer * s),
        ],
        Stroke::new(size.needle_stroke(), needle_col),
    );
}

/// Interactive NI Maschine knob widget using `KnobSize::Big` (50px) or `KnobSize::Small` (34px).
#[allow(dead_code)]
pub fn maschine_knob_at(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    top_left: Pos2,
    box_w: f32,
    size: KnobSize,
    norm: &mut f32,
    default_norm: f32,
    label: &str,
    value_text: &str,
    bipolar: bool,
    accent: Color32,
) -> (Response, bool) {
    let radius = size.outer_diameter() * 0.5;
    let total_h = size.outer_diameter() + 20.0;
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
    draw_maschine_knob(
        &painter,
        center,
        *norm,
        bipolar,
        size,
        accent,
        resp.hovered() || resp.dragged(),
    );

    painter.text(
        Pos2::new(rect.center().x, rect.top() + size.outer_diameter() + 6.0),
        egui::Align2::CENTER_TOP,
        label,
        FontId::proportional(10.5),
        if resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );

    let resp = resp.on_hover_text(format!("{label}: {value_text}"));
    (resp, changed)
}

/// Legacy signature preserved for Wave A standalone compatibility;
/// renders using the upgraded Maschine 3 knob aesthetics (`#111111` track, `#181818` cap,
/// `#343434` rim, bipolar 12-o'clock arc, and crisp white radial needle).
#[allow(dead_code)]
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
    let size = if radius >= 18.0 { KnobSize::Big } else { KnobSize::Small };
    draw_maschine_knob(
        &painter,
        center,
        *norm,
        bipolar,
        size,
        accent,
        resp.hovered() || resp.dragged(),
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
    draw_arc(&painter, c, r, START_A, START_A + SPAN_A, Stroke::new(1.8, KNOB_TRACK_BG), 14);
    let v = val.clamp(0.0, 1.0);
    if v > 0.01 {
        draw_arc(&painter, c, r, START_A, START_A + v * SPAN_A, Stroke::new(1.8, accent), 14);
    }
    painter.circle_filled(c, (r - 2.0).max(2.0), KNOB_CAP_FILL);
    painter.circle_stroke(c, (r - 2.0).max(2.0), Stroke::new(0.8, KNOB_RIM_STROKE));
    let ang = START_A + v * SPAN_A;
    painter.line_segment(
        [c, Pos2::new(c.x + (r - 1.5) * ang.cos(), c.y + (r - 1.5) * ang.sin())],
        Stroke::new(1.1, Color32::WHITE),
    );
    changed
}

// ---------------------------------------------------------------------------
// Mixer Fader Thumb (`16x7px`, `#EBEBEB` + `#2A2A2A` groove + `1px` shadow)
// ---------------------------------------------------------------------------

/// Draws Maschine 3's grooved metallic white mixer fader cap (`16x7px` default):
/// `1px` drop shadow below, `#EBEBEB` body, subtle top highlight, and `#2A2A2A` center groove line.
#[allow(dead_code)]
pub fn draw_mixer_fader_thumb(painter: &Painter, center: Pos2, width: f32) {
    let w = if width > 0.0 { width } else { 16.0 };
    let h = 7.0;
    let body_r = Rect::from_center_size(center, Vec2::new(w, h));
    let shadow_r = Rect::from_center_size(Pos2::new(center.x, center.y + 1.0), Vec2::new(w, h));

    painter.rect_filled(shadow_r, 1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 150));
    painter.rect_filled(body_r, 1.0, FADER_THUMB_BODY);
    painter.hline(
        (body_r.left() + 1.0)..=(body_r.right() - 1.0),
        body_r.top() + 0.5,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 200)),
    );
    painter.hline(
        (body_r.left() + 1.0)..=(body_r.right() - 1.0),
        center.y,
        Stroke::new(1.0, FADER_THUMB_GROOVE),
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knob_sizes_and_bipolar_arc_angles_match_maschine_spec() {
        assert_eq!(KnobSize::Big.outer_diameter(), 50.0);
        assert_eq!(KnobSize::Small.outer_diameter(), 34.0);
        assert!(knob_arc_angles(0.5, true).is_none());
        let (a0, a1) = knob_arc_angles(0.75, true).expect("positive bipolar arc");
        assert!((a0 - 1.5 * PI).abs() < 1e-4);
        assert!(a1 > a0);
        let (b0, b1) = knob_arc_angles(0.25, true).expect("negative bipolar arc");
        assert!((b1 - 1.5 * PI).abs() < 1e-4);
        assert!(b0 < b1);
        assert!(knob_arc_angles(0.0, false).is_none());
        assert!(knob_arc_angles(0.5, false).is_some());
    }

    #[test]
    fn all_maschine_vector_icons_paint_headless_without_panic() {
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 240.0)));
        let all_icons = [
            IconKind::MenuDots,
            IconKind::BrowserToggle,
            IconKind::BrowserBooks,
            IconKind::MixerToggle,
            IconKind::MixerSliders,
            IconKind::Rewind,
            IconKind::Play,
            IconKind::Restart,
            IconKind::Record,
            IconKind::Loop,
            IconKind::Metronome,
            IconKind::FollowPlay,
            IconKind::FollowArrowDots,
            IconKind::MidiKeyboard,
            IconKind::Power,
            IconKind::Search,
            IconKind::QuickBrowse,
            IconKind::Star(false),
            IconKind::Star(true),
            IconKind::Speaker(false),
            IconKind::Speaker(true),
            IconKind::Headphones,
            IconKind::Folder,
            IconKind::AudioFile,
            IconKind::CatProjects,
            IconKind::CatGroups,
            IconKind::CatSounds,
            IconKind::CatInstruments,
            IconKind::CatFx,
            IconKind::CatLoops,
            IconKind::CatSamples,
            IconKind::CrateCube,
            IconKind::UserSilhouette,
            IconKind::UserIcon,
            IconKind::Eye,
            IconKind::InfoI,
            IconKind::IdeasGrid,
            IconKind::IdeasMatrix,
            IconKind::ArrangerTimeline,
            IconKind::SongClipArranger,
            IconKind::ClockMacro,
            IconKind::ChannelTile,
            IconKind::PlugSlot,
            IconKind::PlugInPlug,
            IconKind::PadGrid,
            IconKind::PadMatrix4x4,
            IconKind::PianoKeys,
            IconKind::Waveform,
            IconKind::SamplingWave,
            IconKind::DragAudio,
            IconKind::DragMidi,
            IconKind::Pencil,
            IconKind::PencilTool,
            IconKind::EraserTool,
            IconKind::SliceScissors,
            IconKind::UndockWindow,
            IconKind::ChevronDown,
            IconKind::ChevronRight,
            IconKind::ChevronUp,
            IconKind::Plus,
            IconKind::InvertCircle,
        ];
        let mut out = ctx.run_ui(raw, |ui| {
            let p = ui.painter();
            for (i, kind) in all_icons.iter().enumerate() {
                let c = Pos2::new(16.0 + (i % 10) as f32 * 24.0, 16.0 + (i / 10) as f32 * 24.0);
                paint_icon(p, c, 15.0, *kind, CONTENT_HIGH);
            }
            draw_maschine_knob(p, Pos2::new(50.0, 180.0), 0.72, true, KnobSize::Big, KNOB_ORANGE, true);
            draw_maschine_knob(p, Pos2::new(110.0, 180.0), 0.25, false, KnobSize::Small, KNOB_ORANGE, false);
            draw_mixer_fader_thumb(p, Pos2::new(170.0, 180.0), 16.0);
            draw_etched_vsep(p, 200.0, 150.0..=210.0);
            draw_etched_hsep(p, 150.0..=220.0, 212.0);
            let _ = draw_card_preset_bar(
                ui,
                "test_preset_bar",
                Rect::from_min_size(Pos2::new(210.0, 160.0), Vec2::new(100.0, 26.0)),
                "<noname>",
                true,
            );
            let mut kn = 0.5;
            let _ = maschine_knob_at(
                ui,
                "test_maschine_knob",
                Pos2::new(230.0, 180.0),
                70.0,
                KnobSize::Big,
                &mut kn,
                0.5,
                "Gain",
                "0.0 dB",
                true,
                KNOB_ORANGE,
            );
        });
        out.textures_delta.clear();
    }
}
