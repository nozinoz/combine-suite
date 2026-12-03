//! The empty states (EmptyStates board, 2 Dec): the place of a section that has no data shows one dashed box with the board's words. Used by the pages that
//! are built (Home, Customise the rail, Organise, Get music, Recordings, Editor); a page or a card that is not built shows nothing, as before.
use crate::theme;
use eframe::egui::{self, RichText};

/// The dashed box of the board: 1 px dashed line (#30343C), 8 px corners, 14 px padding, the text centred in muted grey.
pub(super) fn empty_box(ui: &mut egui::Ui, text: &str) {
    let g = ui.painter().layout(text.to_string(), egui::FontId::proportional(13.0), theme::GREY, ui.available_width() - 28.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), g.size().y + 28.0), egui::Sense::hover());
    let r = 8.0f32;
    let corner = |c: egui::Pos2, a0: f32| (0..=4).map(move |i| { let a = (a0 + 90.0 * i as f32 / 4.0).to_radians(); c + egui::vec2(a.cos(), a.sin()) * r }).collect::<Vec<_>>();
    let inner = rect.shrink(0.5);
    let mut path = Vec::new();
    path.extend(corner(egui::pos2(inner.left() + r, inner.top() + r), 180.0));
    path.extend(corner(egui::pos2(inner.right() - r, inner.top() + r), 270.0));
    path.extend(corner(egui::pos2(inner.right() - r, inner.bottom() - r), 0.0));
    path.extend(corner(egui::pos2(inner.left() + r, inner.bottom() - r), 90.0));
    path.push(path[0]);
    ui.painter().extend(egui::Shape::dashed_line(&path, egui::Stroke::new(1.0, theme::LINE2), 4.0, 3.0));
    ui.painter().galley(egui::pos2(rect.center().x - g.size().x / 2.0, rect.center().y - g.size().y / 2.0), g, theme::GREY);
}

/// A small uppercase section label (the board's `.lbl`).
pub(super) fn label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(10.5).color(theme::GREY));
}

/// EDT-047: the 112 x 112 dashed drop box of the Editor's Track info, with a camera icon and the words "Song image" and "drop an image here" inside.
pub(super) fn image_box(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(112.0, 112.0), egui::Sense::hover());
    let r = 8.0f32;
    let corner = |c: egui::Pos2, a0: f32| (0..=4).map(move |i| { let a = (a0 + 90.0 * i as f32 / 4.0).to_radians(); c + egui::vec2(a.cos(), a.sin()) * r }).collect::<Vec<_>>();
    let inner = rect.shrink(0.5);
    let mut path = Vec::new();
    path.extend(corner(egui::pos2(inner.left() + r, inner.top() + r), 180.0));
    path.extend(corner(egui::pos2(inner.right() - r, inner.top() + r), 270.0));
    path.extend(corner(egui::pos2(inner.right() - r, inner.bottom() - r), 0.0));
    path.extend(corner(egui::pos2(inner.left() + r, inner.bottom() - r), 90.0));
    path.push(path[0]);
    let p = ui.painter();
    p.extend(egui::Shape::dashed_line(&path, egui::Stroke::new(1.0, theme::LINE2), 4.0, 3.0));
    // a camera: body, lens and the little hump on top
    let c = egui::pos2(rect.center().x, rect.top() + 36.0);
    let col = theme::GREY;
    p.rect_stroke(egui::Rect::from_center_size(c + egui::vec2(0.0, 2.0), egui::vec2(28.0, 18.0)), 3.0, egui::Stroke::new(1.5, col), egui::StrokeKind::Inside);
    p.rect_stroke(egui::Rect::from_center_size(c + egui::vec2(-6.0, -8.0), egui::vec2(8.0, 4.0)), 1.0, egui::Stroke::new(1.5, col), egui::StrokeKind::Inside);
    p.circle_stroke(c + egui::vec2(0.0, 2.0), 5.0, egui::Stroke::new(1.5, col));
    p.text(egui::pos2(rect.center().x, rect.top() + 66.0), egui::Align2::CENTER_CENTER, "Song image", egui::FontId::proportional(12.0), theme::TEXT_2);
    p.text(egui::pos2(rect.center().x, rect.top() + 82.0), egui::Align2::CENTER_CENTER, "drop an image here", egui::FontId::proportional(10.0), col);
}
