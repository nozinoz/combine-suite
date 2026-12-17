//! Q-51: "Customise the rail" (CustomiseRail board): the small menu a right-click on the rail opens ("Customise the railâ€¦", "Reset the rail") and the
//! dialog with the items in the rail (drag the handle to reorder, switch off to hide) and those not in it (switch on to add). Home is fixed first and
//! Preferences fixed last: no handle, no switch. The choice is saved by `crate::rail`.
use super::import_page::{draw_icon, Icon};
use super::CrateApp;
use crate::theme;
use eframe::egui::{self, Color32, RichText};

enum Act {
    Set(String, bool),
    Move(usize, usize),
    Reset,
    Done,
}

/// The rail's picture for an item.
pub(super) fn icon_of(name: &str) -> Icon {
    match name {
        "Home" => Icon::Home,
        "Library" => Icon::Note,
        "Sounds" => Icon::Notes,
        "Import" => Icon::Down,
        "Get music" => Icon::Search,
        "Organise" => Icon::Bolt,
        "Mashup" => Icon::Mashup,
        "Gigs" => Icon::Play,
        "Export" => Icon::Up,
        "Recordings" => Icon::Disc,
        "Want list" => Icon::Star,
        "Devices" => Icon::Device,
        _ => Icon::Gear,
    }
}

fn switch(ui: &mut egui::Ui, rect: egui::Rect, on: bool, id: egui::Id) -> bool {
    let r = ui.interact(rect, id, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, if on { "Switch on" } else { "Switch off" }));
    // on: the dark blue fill with a pale blue knob; off: the raised grey with a grey knob
    ui.painter().rect_filled(rect, 9.0, if on { theme::ACCENT_FILL } else { theme::BOARD_RAISE });
    ui.painter().rect_stroke(rect, 9.0, egui::Stroke::new(1.0, if on { theme::ACCENT_FILL } else { theme::LINE2 }), egui::StrokeKind::Inside);
    let kx = if on { rect.right() - 9.0 } else { rect.left() + 9.0 };
    ui.painter().circle_filled(egui::pos2(kx, rect.center().y), 6.5, if on { theme::ACCENT_TEXT } else { theme::GREY });
    r.clicked()
}

impl CrateApp {
    pub(super) fn rail_menu_and_dialog(&mut self, ctx: &egui::Context) {
        if let Some(pos) = self.rail_menu {
            let mut open = false;
            let mut reset = false;
            let menu = egui::Area::new(egui::Id::unique("rail-menu")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
                egui::Frame::new().fill(Color32::from_rgb(0x1A, 0x1D, 0x22)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3F, 0x48))).corner_radius(8.0).inner_margin(4.0).show(ui, |ui| {
                    ui.set_width(212.0);
                    for (text, hot) in [("Customise the rail\u{2026}", true), ("Reset the rail", false)] {
                        let (rr, resp) = ui.allocate_exact_size(egui::vec2(212.0, 28.0), egui::Sense::click());
                        if hot || resp.hovered() {
                            ui.painter().rect_filled(rr, 6.0, theme::BOARD_RAISE);
                        }
                        ui.painter().text(egui::pos2(rr.left() + 10.0, rr.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.5), if hot { theme::TEXT } else { theme::GREY });
                        if resp.clicked() {
                            if hot {
                                open = true;
                            } else {
                                reset = true;
                            }
                        }
                    }
                });
            });
            let outside = ctx.input(|i| i.pointer.any_click()) && !menu.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default());
            if open {
                self.rail_dlg = true;
            }
            if reset {
                self.rail.reset();
            }
            if open || reset || outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.rail_menu = None;
            }
        }
        if !self.rail_dlg {
            return;
        }
        let mut act: Option<Act> = None;
        egui::Area::new(egui::Id::unique("rail-veil")).order(egui::Order::Middle).fixed_pos(egui::pos2(0.0, 0.0)).show(ctx, |ui| {
            let screen = ctx.content_rect();
            ui.painter().rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 158));
            ui.allocate_rect(screen, egui::Sense::click());
        });
        if self.shot.is_some() && std::env::var_os("CRATE_SHOT_RAIL_ALL").is_some() {
            // test render only: every item switched on, to show the "Everything is in the rail" state
            for n in self.rail.off() {
                self.rail.set(n, true);
            }
        }
        let on: Vec<String> = self.rail.on.clone();
        let off = self.rail.off();
        const W: f32 = 420.0;
        const ROW: f32 = 40.0;
        let top_left = egui::pos2((ctx.content_rect().center().x - W / 2.0).max(8.0), 70.0);
        egui::Area::new(egui::Id::unique("rail-dialog")).order(egui::Order::Foreground).fixed_pos(top_left).show(ctx, |ui| {
            egui::Frame::new().fill(theme::BOARD_PANEL).stroke(egui::Stroke::new(1.0, theme::BOARD_LINE)).corner_radius(12.0).inner_margin(20.0).show(ui, |ui| {
                ui.set_width(W);
                ui.spacing_mut().item_spacing.y = 0.0;
                let (t, _) = ui.allocate_exact_size(egui::vec2(W, 28.0), egui::Sense::hover());
                ui.painter().text(t.left_center(), egui::Align2::LEFT_CENTER, "Customise the rail", egui::FontId::proportional(16.0), theme::TEXT);
                ui.painter().text(t.right_center(), egui::Align2::RIGHT_CENTER, "drag \u{22EE}\u{22EE} to reorder \u{00B7} switch off to hide", egui::FontId::proportional(11.5), theme::GREY);
                ui.add_space(8.0);
                ui.label(RichText::new("IN THE RAIL").size(10.5).color(theme::GREY));
                ui.add_space(4.0);
                // a row: [grip] icon, name, optional note, then the right-hand part
                // a row has no background, only a thin line under it; the small note sits near the right, before the switch (or "fixed")
                let row = |ui: &mut egui::Ui, name: &str, note: Option<&str>, grip: bool, muted: bool, note_off: f32| -> egui::Rect {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(W, ROW), egui::Sense::hover());
                    ui.painter().hline(r.x_range(), r.bottom(), egui::Stroke::new(1.0, theme::BOARD_LINE));
                    let col = if muted { theme::GREY } else { theme::TEXT };
                    if grip {
                        ui.painter().text(egui::pos2(r.left() + 16.0, r.center().y), egui::Align2::CENTER_CENTER, "\u{22EE}\u{22EE}", egui::FontId::proportional(13.0), theme::GREY);
                    }
                    draw_icon(ui.painter(), egui::pos2(r.left() + 46.0, r.center().y), icon_of(name), col);
                    let g = ui.painter().layout_no_wrap(if name == "Prefs" { "Preferences".to_string() } else { name.to_string() }, egui::FontId::proportional(13.5), col);
                    ui.painter().galley(egui::pos2(r.left() + 68.0, r.center().y - g.size().y / 2.0), g, col);
                    if let Some(n) = note {
                        ui.painter().text(egui::pos2(r.right() - note_off, r.center().y), egui::Align2::RIGHT_CENTER, n, egui::FontId::proportional(11.5), theme::GREY);
                    }
                    r
                };
                let fixed = |ui: &mut egui::Ui, r: egui::Rect| {
                    ui.painter().text(egui::pos2(r.right() - 14.0, r.center().y), egui::Align2::RIGHT_CENTER, "fixed", egui::FontId::proportional(11.5), theme::GREY);
                };
                let r = row(ui, "Home", Some("opening page \u{00B7} always first"), false, false, 58.0);
                fixed(ui, r);
                let first_y = ui.cursor().top();
                for (i, name) in on.iter().enumerate() {
                    let r = row(ui, name, None, true, false, 67.0);
                    let grip = egui::Rect::from_center_size(egui::pos2(r.left() + 16.0, r.center().y), egui::vec2(24.0, ROW - 6.0));
                    let gr = ui.interact(grip, egui::Id::unique(("rail-grip", name)), egui::Sense::drag()).on_hover_text("Drag to reorder");
                    if gr.hovered() || gr.dragged() {
                        ctx.set_cursor_icon(if gr.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                    }
                    if gr.drag_stopped() {
                        if let Some(p) = gr.interact_pointer_pos() {
                            let to = (((p.y - first_y) / ROW).floor().max(0.0) as usize).min(on.len() - 1);
                            act = Some(Act::Move(i, to));
                        }
                    }
                    if switch(ui, egui::Rect::from_center_size(egui::pos2(r.right() - 36.0, r.center().y), egui::vec2(38.0, 20.0)), true, egui::Id::unique(("rail-sw", name))) {
                        act = Some(Act::Set(name.clone(), false));
                    }
                }
                let r = row(ui, "Prefs", Some("always last"), false, false, 58.0);
                fixed(ui, r);
                if off.is_empty() {
                    // the board's note under "In the rail" (EmptyStates)
                    ui.add_space(6.0);
                    ui.label(RichText::new("Home and Preferences are fixed. The other six always have a switch, so this list is never empty.").size(11.5).color(theme::GREY));
                }
                ui.add_space(10.0);
                ui.label(RichText::new("NOT IN THE RAIL (SWITCH ON TO ADD)").size(10.5).color(theme::GREY));
                ui.add_space(4.0);
                if off.is_empty() {
                    super::empty_state::empty_box(ui, "Everything is in the rail");
                }
                for name in &off {
                    let note = match *name {
                        "Recordings" | "Sounds" => "shelf",
                        "Want list" => "from Get music",
                        _ => "other libraries",
                    };
                    let r = row(ui, name, Some(note), false, true, 67.0);
                    if switch(ui, egui::Rect::from_center_size(egui::pos2(r.right() - 36.0, r.center().y), egui::vec2(38.0, 20.0)), false, egui::Id::unique(("rail-sw", name))) {
                        act = Some(Act::Set(name.to_string(), true));
                    }
                }
                ui.add_space(12.0);
                let (f, _) = ui.allocate_exact_size(egui::vec2(W, 32.0), egui::Sense::hover());
                let reset_r = egui::Rect::from_min_size(f.min, egui::vec2(130.0, 32.0));
                ui.painter().text(reset_r.left_center(), egui::Align2::LEFT_CENTER, "Reset to default", egui::FontId::proportional(12.5), theme::ACCENT_TEXT);
                if ui.interact(reset_r, egui::Id::unique("rail-reset"), egui::Sense::click()).clicked() {
                    act = Some(Act::Reset);
                }
                let done_r = egui::Rect::from_min_size(egui::pos2(f.right() - 90.0, f.top()), egui::vec2(90.0, 32.0));
                if super::gigs_page::btn(ui, done_r, "Done", true, true) {
                    act = Some(Act::Done);
                }
            });
        });
        match act {
            Some(Act::Set(n, on)) => self.rail.set(&n, on),
            Some(Act::Move(a, b)) => self.rail.move_item(a, b),
            Some(Act::Reset) => self.rail.reset(),
            Some(Act::Done) => self.rail_dlg = false,
            None => {}
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.rail_dlg = false;
        }
    }
}
