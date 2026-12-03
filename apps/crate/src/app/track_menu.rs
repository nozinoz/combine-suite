//! The track right-click menu (LIB-RC-001..012): right-click a song in any Library view and a small menu opens at the pointer. A right-click on a row
//! that is not ticked works on that row alone; on a ticked row it works on every ticked row. Items: Edit grid and cues, Add to gig…, Pre-listen,
//! Show in Explorer, Export…. An item whose feature is not built for the chosen rows is drawn dimmed and does nothing.
//! The look is the shared menu look (GetMusic "Result options", GigTick "Ticked tracks"): raised panel, 1 px border, 8 px radius, 30 px items.
use super::CrateApp;
use crate::theme;
use eframe::egui::{self, Color32};

const W: f32 = 210.0;
const ITEM: f32 = 30.0;

/// The row under the pointer this frame, left by whichever Library view drew it.
pub(super) fn mark_under(ctx: &egui::Context, uid: [u8; 16]) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("row-under"), uid));
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Edit,
    AddToGig,
    PreListen,
    Explorer,
    Export,
}

impl CrateApp {
    /// The Library right-click menu's items (label, enabled, pick), LIB-RC-005: a Library view never shows a gig list, so the gig-list items
    /// ("Remove from list", "Move to another list…") are the Gigs page's own menu (GTK-009..011) and are not here.
    pub(super) fn track_menu_items(one_with_row: bool, has_gig: bool, one_with_path: bool, has_path: bool) -> [(&'static str, bool, Pick); 5] {
        [
            ("Edit grid and cues", one_with_row, Pick::Edit),
            ("Add to gig\u{2026}", has_gig, Pick::AddToGig),
            ("Pre-listen", one_with_path, Pick::PreListen),
            ("Show in Explorer", has_path, Pick::Explorer),
            // LIB-RC-008: opens the Export page with the chosen songs as a list of their own
            ("Export\u{2026}", has_gig, Pick::Export),
        ]
    }

    pub(super) fn track_menu_ui(&mut self, ctx: &egui::Context) {
        // test render only: CRATE_SHOT_TRACK_MENU=1 opens the menu on the first song (CRATE_SHOT_TRACK_MENU=ticked: on the first two, ticked)
        if self.shot.is_some() && self.track_menu.is_none() && self.page == super::Page::Library {
            if let (Ok(v), Some(r)) = (std::env::var("CRATE_SHOT_TRACK_MENU"), self.table.rows.first()) {
                let mut t = vec![r.uid];
                if v == "ticked" {
                    t.extend(self.table.rows.get(1).map(|r| r.uid));
                    self.picked = t.iter().copied().collect();
                }
                self.track_menu = Some((egui::pos2(520.0, 240.0), r.uid, t));
            }
        }
        let under: Option<[u8; 16]> = ctx.data_mut(|d| d.remove_temp(egui::Id::new("row-under")));
        if self.page == super::Page::Library && ctx.input(|i| i.pointer.secondary_clicked()) {
            if let Some(uid) = under {
                // a right-click on an unticked row works on that row alone; on a ticked row, on every ticked row
                let targets: Vec<[u8; 16]> = if self.picked.contains(&uid) { self.picked.iter().copied().collect() } else { vec![uid] };
                if !self.picked.contains(&uid) {
                    self.sel_row = Some(uid);
                }
                let pos = ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default();
                self.track_menu = Some((pos, uid, targets));
            }
        }
        let Some((pos, uid, targets)) = self.track_menu.clone() else { return };
        let one = targets.len() == 1;
        let row = self.table.rows.iter().find(|r| r.uid == uid).cloned();
        let path = row.as_ref().and_then(|r| r.path.clone()).filter(|p| !p.is_empty());
        let has_gig = self.library.is_ok();
        // (label, enabled, pick)
        let items = Self::track_menu_items(one && row.is_some(), has_gig, one && path.is_some(), path.is_some());
        let mut chosen: Option<Pick> = None;
        let menu = egui::Area::new(egui::Id::new("track-menu")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(0x1E, 0x21, 0x27))
                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x34, 0x3C)))
                .corner_radius(8.0)
                .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(120) })
                .inner_margin(4.0)
                .show(ui, |ui| {
                    ui.set_width(W);
                    for (i, (label, on, pick)) in items.iter().enumerate() {
                        if i == 3 {
                            let (s, _) = ui.allocate_exact_size(egui::vec2(W, 5.0), egui::Sense::hover());
                            ui.painter().hline(s.x_range(), s.center().y, egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x34, 0x3C)));
                        }
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(W, ITEM), if *on { egui::Sense::click() } else { egui::Sense::hover() });
                        if *on && resp.hovered() {
                            ui.painter().rect_filled(r, 6.0, theme::BOARD_RAISE);
                        }
                        let col = if *on { theme::TEXT } else { theme::GREY.gamma_multiply(0.6) };
                        ui.painter().text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, *label, egui::FontId::proportional(12.5), col);
                        if !one && matches!(pick, Pick::Edit | Pick::PreListen) {
                            // one song at a time: the reason is in the tooltip
                            resp.on_hover_text("Works on one song at a time");
                        } else if *on && resp.clicked() {
                            chosen = Some(*pick);
                        }
                    }
                });
        });
        let outside = ctx.input(|i| i.pointer.any_click()) && !menu.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default());
        let first_frame = ctx.input(|i| i.pointer.secondary_clicked());
        if let Some(p) = chosen {
            match p {
                Pick::Edit => self.editor = Some(uid),
                Pick::AddToGig => {
                    self.picked = targets.iter().copied().collect();
                    self.add_request = true;
                }
                Pick::PreListen => {
                    if let (Some(r), Some(path)) = (row.as_ref(), path.as_ref()) {
                        self.play = Some((uid, path.clone(), r.title.clone().unwrap_or_default()));
                    }
                }
                Pick::Explorer => {
                    if let Some(path) = path {
                        // opens the folder with the file selected; the file is only shown, never touched
                        let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", path.replace('/', "\\"))).spawn();
                    }
                }
                Pick::Export => {
                    let mut l = super::export_page::ListRow { id: -1, name: "Chosen songs".into(), ..Default::default() };
                    for u in &targets {
                        if let Some(r) = self.table.rows.iter().find(|r| r.uid == *u) {
                            let path = r.path.clone().unwrap_or_default();
                            l.uids.push(*u);
                            l.paths.push(path.clone());
                            l.items.push(crate::export_write::Track { title: r.title.clone().unwrap_or_default(), artist: r.artist.clone().unwrap_or_default(), secs: r.length_s, path, uid: Some(*u), bpm: r.bpm, key: r.key.clone().unwrap_or_default(), ..Default::default() });
                        }
                    }
                    let n = l.uids.len();
                    self.export.chosen = Some(super::export_page::GigRow { id: -1, name: "Chosen songs".into(), title: format!("Chosen songs ({n})"), lists: vec![l] });
                    self.export.what = Default::default();
                    self.export.what.gig_lists.insert(-1);
                    self.export.what.open.insert(-1);
                    self.page = super::Page::Export;
                }
            }
            self.track_menu = None;
        } else if (outside && !first_frame) || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.track_menu = None;
        }
    }
}
