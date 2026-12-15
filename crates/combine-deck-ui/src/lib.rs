//! Shared Advanced Deck egui drawing primitives for Combine Crate and Combine DECKS.
//!
//! Keeps waveform playhead caps, grid markers, numbered cue flags, and the hover-revealed
//! right-edge `+ / = / -` zoom bar visually identical across both apps.

use egui::{Align2, Color32, FontId, Painter, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

/// DECKS signature orange-red playhead colour (`#e3423f`).
pub const DECK_PLAYHEAD: Color32 = Color32::from_rgb(0xe3, 0x42, 0x3f);

/// DECKS active loop highlight green (`#bdf164`).
pub const DECK_LOOP_GREEN: Color32 = Color32::from_rgb(0xbd, 0xf1, 0x64);

/// Interaction outcome from the hover-revealed `+ / = / -` waveform zoom column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomAction {
    None,
    In,
    Reset,
    Out,
}

/// Draw a filled triangle marker anchored at `(x, y)` (pointing up for bottom grid triangles or
/// down for top floating-cue caps).
pub fn draw_triangle(
    painter: &Painter,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    point_up: bool,
    color: Color32,
) {
    let pts = if point_up {
        vec![
            pos2(x - width * 0.5, y),
            pos2(x + width * 0.5, y),
            pos2(x, y - height),
        ]
    } else {
        vec![
            pos2(x - width * 0.5, y),
            pos2(x + width * 0.5, y),
            pos2(x, y + height),
        ]
    };
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Draw a DECKS-style pentagonal hotcue / marker flag with an optional centered number label.
pub fn draw_cue_flag(
    painter: &Painter,
    x: f32,
    top: f32,
    width: f32,
    height: f32,
    color: Color32,
    label: &str,
    text_color: Color32,
) {
    let tip = (height * 0.4).min(width * 0.4);
    let pts = vec![
        pos2(x, top),
        pos2(x + width - tip, top),
        pos2(x + width, top + height * 0.5),
        pos2(x + width - tip, top + height),
        pos2(x, top + height),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    if !label.is_empty() {
        painter.text(
            pos2(x + (width - tip) * 0.5 + 0.5, top + height * 0.5 + 0.5),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(9.0),
            text_color,
        );
    }
}

/// Draw the 1.5 px vertical playhead line with its top pentagon cap and an optional clock/bar readout
/// positioned cleanly inside `rect` (flipping left near the right zoom column).
pub fn draw_playhead_needle(
    painter: &Painter,
    rect: Rect,
    x: f32,
    color: Color32,
    label: Option<(&str, Color32)>,
) {
    painter.vline(x, rect.y_range(), Stroke::new(1.5, color));
    painter.add(Shape::convex_polygon(
        vec![
            pos2(x - 3.5, rect.top()),
            pos2(x + 3.5, rect.top()),
            pos2(x + 3.5, rect.top() + 3.0),
            pos2(x, rect.top() + 6.5),
            pos2(x - 3.5, rect.top() + 3.0),
        ],
        color,
        Stroke::NONE,
    ));
    if let Some((text, text_color)) = label {
        let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(10.0), text_color);
        let lx = if x + 10.0 + galley.size().x <= rect.right() - 24.0 {
            x + 10.0
        } else {
            (x - 8.0 - galley.size().x).max(rect.left() + 4.0)
        };
        painter.galley(pos2(lx, rect.top() + 3.0), galley, text_color);
    }
}

/// Render and handle clicks on the hover-revealed right-edge `+ / = / -` waveform zoom column.
pub fn draw_zoom_controls(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl egui::AsIdSalt,
    reset_bg: Color32,
) -> ZoomAction {
    let painter = ui.painter().clone();
    let zoom_col = Rect::from_min_max(pos2(rect.right() - 18.0, rect.top()), rect.max);
    let base_id = ui.scope_id().with(id_salt);
    let h = (zoom_col.height() / 3.0).max(1.0);
    let hits: Vec<_> = (0..3)
        .map(|idx| {
            let r = Rect::from_min_size(
                pos2(zoom_col.left(), zoom_col.top() + idx as f32 * h),
                vec2(zoom_col.width(), h),
            );
            (idx, ui.interact(r, base_id.with(idx), Sense::click()))
        })
        .collect();

    let show = ui.rect_contains_pointer(rect) || hits.iter().any(|(_, resp)| resp.hovered());
    let mut action = ZoomAction::None;

    for (idx, resp) in hits {
        if resp.clicked() {
            action = match idx {
                0 => ZoomAction::In,
                1 => ZoomAction::Reset,
                _ => ZoomAction::Out,
            };
        }
        if !show {
            continue;
        }
        let cy = match idx {
            0 => rect.top() + 11.0,
            1 => rect.center().y,
            _ => rect.bottom() - 11.0,
        };
        let tip = match idx {
            0 => "Zoom in",
            1 => "Reset zoom (=)",
            _ => "Zoom out",
        };
        let resp = resp.on_hover_text(tip);
        if idx == 1 {
            painter.rect_filled(
                Rect::from_min_max(pos2(rect.right() - 14.0, cy - 7.5), pos2(rect.right(), cy + 7.5)),
                0.0,
                reset_bg,
            );
        }
        let gx = rect.right() - 7.0;
        let col = if resp.hovered() {
            Color32::WHITE
        } else {
            Color32::from_rgb(0xA0, 0xA0, 0xA0)
        };
        let stroke = Stroke::new(1.0, col);
        match idx {
            0 => {
                painter.line_segment([pos2(gx - 2.5, cy), pos2(gx + 2.5, cy)], stroke);
                painter.line_segment([pos2(gx, cy - 2.5), pos2(gx, cy + 2.5)], stroke);
            }
            1 => {
                painter.line_segment([pos2(gx - 2.5, cy - 1.0), pos2(gx + 2.5, cy - 1.0)], stroke);
                painter.line_segment([pos2(gx - 2.5, cy + 1.0), pos2(gx + 2.5, cy + 1.0)], stroke);
            }
            _ => {
                painter.line_segment([pos2(gx - 2.5, cy), pos2(gx + 2.5, cy)], stroke);
            }
        }
    }

    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_ui_constants_and_zoom_enum() {
        assert_eq!(DECK_PLAYHEAD, Color32::from_rgb(0xe3, 0x42, 0x3f));
        assert_eq!(DECK_LOOP_GREEN, Color32::from_rgb(0xbd, 0xf1, 0x64));
        assert_ne!(ZoomAction::In, ZoomAction::Out);
    }

    #[test]
    fn painters_execute_cleanly_in_headless_ctx() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(320.0, 96.0), Sense::hover());
            let p = ui.painter();
            draw_triangle(p, rect.center().x, rect.bottom(), 10.0, 9.0, true, Color32::WHITE);
            draw_cue_flag(p, rect.left() + 20.0, rect.top() + 1.0, 16.0, 12.0, DECK_LOOP_GREEN, "1", Color32::BLACK);
            draw_playhead_needle(p, rect, rect.center().x, DECK_PLAYHEAD, Some(("1:02.3   bar 4.1", Color32::WHITE)));
            let act = draw_zoom_controls(ui, rect, "test-zoom", Color32::BLACK);
            assert_eq!(act, ZoomAction::None);
        });
        out.textures_delta.clear();
    }
}
