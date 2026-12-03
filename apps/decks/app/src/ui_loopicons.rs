//! HV-156 (layout): the Loop Deck's hand-drawn icons and its dial, as small pure drawing functions (shapes in, nothing about the engine), so they can be
//! checked without a window. Coordinates follow the design canvas: every icon is drawn in a 12 x 12 box, scaled to `size` points and centred on `c`.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Rec,
    Play,
    Stop,
    Undo,
    Bin,
    List,
}

impl Icon {
    pub const ALL: [Icon; 6] = [Icon::Rec, Icon::Play, Icon::Stop, Icon::Undo, Icon::Bin, Icon::List];
}

/// The shapes of `icon` centred on `c`, `size` points across.
pub fn icon_shapes(icon: Icon, c: Pos2, size: f32, color: Color32) -> Vec<Shape> {
    let k = size / 12.0;
    let p = |x: f32, y: f32| pos2(c.x + (x - 6.0) * k, c.y + (y - 6.0) * k);
    let st = Stroke::new((1.5 * k).max(1.0), color);
    let line = |pts: &[(f32, f32)]| Shape::line(pts.iter().map(|&(x, y)| p(x, y)).collect(), st);
    match icon {
        Icon::Rec => vec![Shape::circle_filled(c, 4.0 * k, color)],
        Icon::Play => vec![Shape::convex_polygon(vec![p(3.0, 2.0), p(10.0, 6.0), p(3.0, 10.0)], color, Stroke::NONE)],
        Icon::Stop => vec![Shape::rect_filled(Rect::from_min_max(p(3.0, 3.0), p(9.0, 9.0)), 0.0, color)],
        Icon::Undo => {
            // the arrow head, and the stem that turns back: a straight run, a half turn (7 points) and a short return
            let mut turn = vec![(2.0, 5.5), (7.5, 5.5)];
            for i in 1..=6 {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 6.0;
                turn.push((7.5 + 2.75 * a.cos(), 8.25 + 2.75 * a.sin()));
            }
            turn.push((5.0, 11.0));
            vec![line(&[(4.0, 3.0), (1.5, 5.5), (4.0, 8.0)]), line(&turn)]
        }
        Icon::Bin => vec![line(&[(2.0, 3.5), (10.0, 3.5)]), line(&[(4.5, 3.5), (4.5, 2.0), (7.5, 2.0), (7.5, 3.5)]), line(&[(3.5, 3.5), (4.0, 10.5), (8.0, 10.5), (8.5, 3.5)])],
        Icon::List => vec![line(&[(2.0, 3.0), (10.0, 3.0)]), line(&[(2.0, 6.0), (10.0, 6.0)]), line(&[(2.0, 9.0), (10.0, 9.0)])],
    }
}

/// An icon button: the fill, the icon, a hover fill; returns the response.
pub fn icon_btn(ui: &mut Ui, rect: Rect, id: &str, icon: Icon, color: Color32, fill: Color32, hover: Color32) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    ui.painter().rect_filled(rect, 1.0, if resp.hovered() { hover } else { fill });
    let size = (rect.height() * 10.0 / 15.0).max(8.0);
    for s in icon_shapes(icon, rect.center(), size, color) {
        ui.painter().add(s);
    }
    resp
}

/// The pointer of a dial at `v` (0..1): from -135 degrees (pointing down-left) to +135 (down-right), 0 straight up.
pub fn dial_angle_deg(v: f32) -> f32 {
    -135.0 + v.clamp(0.0, 1.0) * 270.0
}

/// A dial of `rect`'s size: a ring in `ring`, a white pointer at the value. Drag up or down (or the wheel) to change it; `fine` steps are finer.
/// Returns the new value when it changed.
pub fn dial(ui: &mut Ui, rect: Rect, id: &str, v: f32, ring: Color32, tip: &str) -> Option<f32> {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag()).on_hover_text(tip);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5 - 1.0;
    ui.painter().circle(c, r, Color32::from_rgb(0x26, 0x26, 0x26), Stroke::new(1.5, ring));
    let a = dial_angle_deg(v).to_radians();
    let tip_pt = pos2(c.x + a.sin() * (r - 1.5), c.y - a.cos() * (r - 1.5));
    ui.painter().line_segment([c, tip_pt], Stroke::new(1.6, Color32::WHITE));
    let mut nv = v;
    if resp.dragged() {
        let fine = ui.input(|i| i.modifiers.shift);
        nv -= resp.drag_delta().y / if fine { 600.0 } else { 120.0 };
    }
    if resp.hovered() && ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| crate::ui_browser::wheel_free(ui, p)) {
        nv += ui.input(|i| i.smooth_scroll_delta.y) / 600.0;
    }
    let nv = nv.clamp(0.0, 1.0);
    (nv != v).then_some(nv)
}

/// A dial that moves by steps, for a trim: it shows `frac` (0..1) as the pointer; a click gives +1, a right-click gives -1, a wheel notch +1 or -1
/// (the caller applies Shift as a finer step). Returns the steps asked for.
pub fn step_dial(ui: &mut Ui, rect: Rect, id: &str, frac: f32, ring: Color32, tip: &str) -> Option<i32> {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click()).on_hover_text(tip);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5 - 1.0;
    ui.painter().circle(c, r, Color32::from_rgb(0x26, 0x26, 0x26), Stroke::new(1.5, ring));
    let a = dial_angle_deg(frac).to_radians();
    ui.painter().line_segment([c, pos2(c.x + a.sin() * (r - 1.5), c.y - a.cos() * (r - 1.5))], Stroke::new(1.6, Color32::WHITE));
    let mut steps = 0;
    if resp.clicked() {
        steps += 1;
    }
    if resp.secondary_clicked() {
        steps -= 1;
    }
    if resp.hovered() && ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| crate::ui_browser::wheel_free(ui, p)) {
        let w = ui.input(|i| i.smooth_scroll_delta.y);
        if w.abs() >= 1.0 {
            steps += if w > 0.0 { 1 } else { -1 };
        }
    }
    (steps != 0).then_some(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn every_icon_draws_something_inside_its_box() {
        let c = pos2(100.0, 50.0);
        for size in [10.0f32, 13.0, 16.0] {
            for icon in Icon::ALL {
                let shapes = icon_shapes(icon, c, size, Color32::WHITE);
                assert!(!shapes.is_empty(), "{icon:?} has shapes");
                let b = shapes.iter().map(|s| s.visual_bounding_rect()).fold(Rect::NOTHING, |a, r| a.union(r));
                let boxr = Rect::from_center_size(c, vec2(size * 1.1, size * 1.1));
                assert!(boxr.contains_rect(b), "{icon:?} at {size}: {b:?} is not inside {boxr:?}");
                assert!(b.width() > size * 0.3 && b.height() > size * 0.3, "{icon:?} at {size} is too small: {b:?}");
            }
        }
        // the icons differ from one another
        let sig = |i: Icon| icon_shapes(i, pos2(0.0, 0.0), 12.0, Color32::WHITE).iter().map(|s| format!("{:?}", s.visual_bounding_rect())).collect::<Vec<_>>().join("|");
        for (n, a) in Icon::ALL.iter().enumerate() {
            for b in &Icon::ALL[n + 1..] {
                assert_ne!(sig(*a), sig(*b), "{a:?} and {b:?} look the same");
            }
        }
    }

    #[test]
    fn the_dial_pointer_sweeps_270_degrees_from_down_left_to_down_right() {
        assert_eq!(dial_angle_deg(0.0), -135.0);
        assert_eq!(dial_angle_deg(0.5), 0.0);
        assert_eq!(dial_angle_deg(1.0), 135.0);
        assert_eq!(dial_angle_deg(2.0), 135.0, "clamped");
    }
}
