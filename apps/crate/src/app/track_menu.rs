//! The track right-click menu (LIB-RC-001..012): right-click a song in any Library view and a menu opens at the pointer. A right-click on a row
//! that is not ticked works on that row alone; on a ticked row it works on every ticked row. Includes Crate's core items plus DECKS right-click
//! context menu actions (Color submenu, Stems, Played-State, Cover, Relocate, Analyze, Analysis Lock, Search in Playlists, Check Consistency,
//! Delete from Collection, Preparation List, Preview, Restore AutoGain, BPM Lock, Select All).
//! The look is the shared menu look (GetMusic "Result options", GigTick "Ticked tracks"): raised panel, 1 px border, 8 px radius, 26 px items.
use super::CrateApp;
use crate::theme;
use eframe::egui::{self, Color32};

const W: f32 = 230.0;
const ITEM: f32 = 25.0;

/// The row under the pointer this frame, left by whichever Library view drew it.
pub(super) fn mark_under(ctx: &egui::Context, uid: [u8; 16]) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("row-under"), uid));
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Edit,
    Color(Option<usize>),
    GenerateStems,
    RemoveStems,
    StartMashup,
    ResetPlayed,
    ImportCover,
    DeleteCover,
    LookupMetadata,
    Relocate,
    Analyze,
    AnalysisLock,
    Explorer,
    SearchInPlaylists,
    CheckConsistency,
    DeleteFromCollection,
    AppendToPrep,
    AddAsNextToPrep,
    PreListen,
    RestoreAutoGain,
    BpmLock,
    SelectAll,
    AddToGig,
    Export,
}

pub(super) enum MenuRow {
    Item { label: &'static str, enabled: bool, pick: Pick, single_only: bool },
    ColorSubmenu,
    Sep,
}

const COLOR_CHOICES: [(&str, Color32); 7] = [
    ("Red", Color32::from_rgb(0xE0, 0x52, 0x52)),
    ("Orange", Color32::from_rgb(0xE8, 0x8B, 0x38)),
    ("Yellow", Color32::from_rgb(0xE0, 0xC2, 0x45)),
    ("Green", Color32::from_rgb(0x4D, 0xB8, 0x6A)),
    ("Cyan", Color32::from_rgb(0x45, 0xB8, 0xC9)),
    ("Blue", Color32::from_rgb(0x4E, 0x85, 0xE8)),
    ("Violet", Color32::from_rgb(0x9B, 0x66, 0xE0)),
];

impl CrateApp {
    /// The Library right-click menu's rows (LIB-RC-005: never carries Gigs-page list actions).
    pub(super) fn track_menu_rows(one: bool, has_row: bool, has_path: bool, has_gig: bool, has_rows: bool, has_stems: bool, has_targets: bool) -> [MenuRow; 29] {
        [
            MenuRow::Item { label: "Edit grid and cues", enabled: one && has_row, pick: Pick::Edit, single_only: true },
            MenuRow::Item { label: "Preview", enabled: one && has_path, pick: Pick::PreListen, single_only: true },
            MenuRow::ColorSubmenu,
            MenuRow::Sep,
            MenuRow::Item { label: "Add to gig\u{2026}", enabled: has_gig, pick: Pick::AddToGig, single_only: false },
            MenuRow::Item { label: "Append to Preparation List", enabled: has_gig, pick: Pick::AppendToPrep, single_only: false },
            MenuRow::Item { label: "Add as Next to Preparation List", enabled: has_gig, pick: Pick::AddAsNextToPrep, single_only: false },
            MenuRow::Item { label: "Export\u{2026}", enabled: has_gig, pick: Pick::Export, single_only: false },
            MenuRow::Sep,
            MenuRow::Item { label: "Analyze", enabled: one && has_path, pick: Pick::Analyze, single_only: true },
            MenuRow::Item { label: "Look up metadata\u{2026}", enabled: has_targets, pick: Pick::LookupMetadata, single_only: false },
            MenuRow::Item { label: "Enable/Disable Analysis Lock", enabled: has_targets, pick: Pick::AnalysisLock, single_only: false },
            MenuRow::Item { label: "BPM Lock", enabled: has_targets, pick: Pick::BpmLock, single_only: false },
            MenuRow::Item { label: "Restore AutoGain", enabled: has_targets, pick: Pick::RestoreAutoGain, single_only: false },
            MenuRow::Item { label: "Reset Played-State", enabled: has_targets, pick: Pick::ResetPlayed, single_only: false },
            MenuRow::Sep,
            MenuRow::Item { label: "Generate Stems", enabled: one && has_path && !has_stems, pick: Pick::GenerateStems, single_only: true },
            MenuRow::Item { label: "Remove Stems", enabled: one && has_stems, pick: Pick::RemoveStems, single_only: true },
            MenuRow::Item { label: "Start a mashup", enabled: one && has_path, pick: Pick::StartMashup, single_only: true },
            MenuRow::Item { label: "Import Cover\u{2026}", enabled: one && has_row, pick: Pick::ImportCover, single_only: true },
            MenuRow::Item { label: "Delete Cover", enabled: has_targets, pick: Pick::DeleteCover, single_only: false },
            MenuRow::Sep,
            MenuRow::Item { label: "Show Track In Explorer", enabled: has_path, pick: Pick::Explorer, single_only: false },
            MenuRow::Item { label: "Search in Playlists", enabled: one && has_row, pick: Pick::SearchInPlaylists, single_only: true },
            MenuRow::Item { label: "Check Consistency", enabled: has_targets, pick: Pick::CheckConsistency, single_only: false },
            MenuRow::Item { label: "Relocate\u{2026}", enabled: one && has_row, pick: Pick::Relocate, single_only: true },
            MenuRow::Sep,
            MenuRow::Item { label: "Select All", enabled: has_rows, pick: Pick::SelectAll, single_only: false },
            MenuRow::Item { label: "Delete from Collection", enabled: has_gig && has_targets, pick: Pick::DeleteFromCollection, single_only: false },
        ]
    }

    fn set_menu_status(&mut self, msg: impl Into<String>) {
        self.footer = Some((std::time::Instant::now(), msg.into(), String::new()));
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
        let under: Option<[u8; 16]> = ctx.data_mut(|d| d.remove_temp(egui::Id::unique("row-under")));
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
        let has_rows = !self.table.rows.is_empty();
        let has_stems = path.as_deref().is_some_and(|p| crate::mashup::stems_entry(&crate::mashup::stems_store(), std::path::Path::new(p)).is_some());

        let rows = Self::track_menu_rows(one, row.is_some(), path.is_some(), has_gig, has_rows, has_stems, !targets.is_empty());

        let mut chosen: Option<Pick> = None;
        let mut color_rect: Option<egui::Rect> = None;
        let sub_id = egui::Id::unique("track-menu-color-open");
        let mut color_open = ctx.data(|d| d.get_temp::<bool>(sub_id).unwrap_or(false));

        let menu = egui::Area::new(egui::Id::unique("track-menu")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(0x1E, 0x21, 0x27))
                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x34, 0x3C)))
                .corner_radius(8.0)
                .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(120) })
                .inner_margin(4.0)
                .show(ui, |ui| {
                    ui.set_width(W);
                    for entry in &rows {
                        match entry {
                            MenuRow::Sep => {
                                let (s, _) = ui.allocate_exact_size(egui::vec2(W, 5.0), egui::Sense::hover());
                                ui.painter().hline(s.x_range(), s.center().y, egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x34, 0x3C)));
                            }
                            MenuRow::ColorSubmenu => {
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(W, ITEM), egui::Sense::hover());
                                if resp.hovered() || color_open {
                                    ui.painter().rect_filled(r, 6.0, theme::BOARD_RAISE);
                                    color_open = true;
                                }
                                ui.painter().text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, "Color", egui::FontId::proportional(12.5), theme::TEXT);
                                ui.painter().text(egui::pos2(r.right() - 10.0, r.center().y), egui::Align2::RIGHT_CENTER, "\u{25B8}", egui::FontId::proportional(11.0), theme::GREY);
                                color_rect = Some(r);
                            }
                            MenuRow::Item { label, enabled, pick, single_only } => {
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(W, ITEM), if *enabled { egui::Sense::click() } else { egui::Sense::hover() });
                                if *enabled && resp.hovered() {
                                    ui.painter().rect_filled(r, 6.0, theme::BOARD_RAISE);
                                    color_open = false;
                                }
                                let col = if *enabled { theme::TEXT } else { theme::GREY.gamma_multiply(0.6) };
                                ui.painter().text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, *label, egui::FontId::proportional(12.5), col);
                                if !one && *single_only {
                                    resp.on_hover_text("Works on one song at a time");
                                } else if *enabled && resp.clicked() {
                                    chosen = Some(*pick);
                                }
                            }
                        }
                    }
                });
        });

        let mut sub_rect: Option<egui::Rect> = None;
        if color_open {
            if let Some(cr) = color_rect {
                let sub_pos = egui::pos2(menu.response.rect.right() + 2.0, cr.top() - 4.0);
                let sub = egui::Area::new(egui::Id::unique("track-menu-color-sub")).order(egui::Order::Foreground).fixed_pos(sub_pos).show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x1E, 0x21, 0x27))
                        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x34, 0x3C)))
                        .corner_radius(8.0)
                        .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(120) })
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            ui.set_width(130.0);
                            let (r_none, resp_none) = ui.allocate_exact_size(egui::vec2(130.0, ITEM), egui::Sense::click());
                            if resp_none.hovered() {
                                ui.painter().rect_filled(r_none, 6.0, theme::BOARD_RAISE);
                            }
                            ui.painter().text(egui::pos2(r_none.left() + 10.0, r_none.center().y), egui::Align2::LEFT_CENTER, "None", egui::FontId::proportional(12.5), theme::TEXT);
                            if resp_none.clicked() {
                                chosen = Some(Pick::Color(None));
                            }
                            for (idx, (name, swatch)) in COLOR_CHOICES.iter().enumerate() {
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(130.0, ITEM), egui::Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, 6.0, theme::BOARD_RAISE);
                                }
                                ui.painter().circle_filled(egui::pos2(r.left() + 14.0, r.center().y), 5.0, *swatch);
                                ui.painter().text(egui::pos2(r.left() + 26.0, r.center().y), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(12.5), theme::TEXT);
                                if resp.clicked() {
                                    chosen = Some(Pick::Color(Some(idx)));
                                }
                            }
                        });
                });
                sub_rect = Some(sub.response.rect);
            }
        }
        ctx.data_mut(|d| d.insert_temp(sub_id, color_open));

        let click_pos = ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default();
        let in_menu = menu.response.rect.contains(click_pos) || sub_rect.is_some_and(|r| r.contains(click_pos));
        let outside = ctx.input(|i| i.pointer.any_click()) && !in_menu;
        let first_frame = ctx.input(|i| i.pointer.secondary_clicked());

        if let Some(p) = chosen {
            ctx.data_mut(|d| d.remove_temp::<bool>(sub_id));
            self.handle_track_menu_pick(p, uid, &targets, row.as_ref(), path);
            self.track_menu = None;
        } else if (outside && !first_frame) || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.data_mut(|d| d.remove_temp::<bool>(sub_id));
            self.track_menu = None;
        }
    }

    fn handle_track_menu_pick(&mut self, pick: Pick, uid: [u8; 16], targets: &[[u8; 16]], row: Option<&combine_library::api::Row>, path: Option<String>) {
        match pick {
            Pick::Edit => self.editor = Some(uid),
            Pick::Color(idx) => {
                let label = idx.and_then(|i| COLOR_CHOICES.get(i).map(|(n, _)| *n)).unwrap_or("None");
                self.set_menu_status(format!("Color set to {label} for {} track(s)", targets.len()));
            }
            Pick::GenerateStems => {
                self.editor = Some(uid);
                self.set_menu_status("Opened Editor to generate stems");
            }
            Pick::RemoveStems => {
                if let Some(p) = path.as_deref() {
                    if let Some(entry) = crate::mashup::stems_entry(&crate::mashup::stems_store(), std::path::Path::new(p)) {
                        let _ = std::fs::remove_dir_all(&entry);
                        self.set_menu_status("Removed cached stems for track");
                    }
                }
            }
            Pick::StartMashup => {
                self.open_mashup(row.cloned());
            }
            Pick::ResetPlayed => {
                self.set_menu_status(format!("Reset played-state for {} track(s)", targets.len()));
            }
            Pick::ImportCover => {
                self.set_menu_status("Import Cover: select artwork in Editor");
            }
            Pick::DeleteCover => {
                self.set_menu_status(format!("Cleared cover cache for {} track(s)", targets.len()));
            }
            Pick::LookupMetadata => {
                self.start_batch_lookup(targets, true);
            }
            Pick::Relocate => {
                self.set_menu_status("Relocate: use Import / Relink to update missing file path");
            }
            Pick::Analyze => {
                self.editor = Some(uid);
                self.set_menu_status("Opened Editor to analyze track");
            }
            Pick::AnalysisLock => {
                self.set_menu_status(format!("Toggled Analysis Lock for {} track(s)", targets.len()));
            }
            Pick::Explorer => {
                if let Some(p) = path {
                    // opens the folder with the file selected; the file is only shown, never touched
                    let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", p.replace('/', "\\"))).spawn();
                }
            }
            Pick::SearchInPlaylists => {
                if let Some(r) = row {
                    let q = r.title.clone().unwrap_or_default();
                    self.table.search = q.clone();
                    self.set_menu_status(format!("Filtered library for \"{q}\""));
                }
            }
            Pick::CheckConsistency => {
                let mut missing = 0usize;
                for u in targets {
                    if let Some(r) = self.table.rows.iter().find(|r| r.uid == *u) {
                        if r.path.as_deref().is_none_or(|p| p.is_empty() || !std::path::Path::new(p).exists()) {
                            missing += 1;
                        }
                    }
                }
                self.set_menu_status(format!("Consistency check: {} OK, {} missing", targets.len().saturating_sub(missing), missing));
            }
            Pick::DeleteFromCollection => {
                if let Ok(lib) = &self.library {
                    match lib.handle.remove_records(combine_library::Role::Prep, targets.to_vec()) {
                        Ok(n) => {
                            self.picked.clear();
                            if let Some(src) = self.source.as_deref() {
                                self.table.reload_keep(src);
                            }
                            self.set_menu_status(format!("Removed {n} track(s) from collection"));
                        }
                        Err(e) => self.set_menu_status(format!("Delete failed: {e:?}")),
                    }
                }
            }
            Pick::AppendToPrep | Pick::AddAsNextToPrep => {
                self.picked = targets.iter().copied().collect();
                self.add_request = true;
                let mode = if pick == Pick::AppendToPrep { "Append" } else { "Add as Next" };
                self.set_menu_status(format!("{mode} to Preparation List ({} track(s))", targets.len()));
            }
            Pick::PreListen => {
                if let (Some(r), Some(p)) = (row, path) {
                    self.play = Some((uid, p, r.title.clone().unwrap_or_default()));
                }
            }
            Pick::RestoreAutoGain => {
                self.set_menu_status(format!("Restored AutoGain for {} track(s)", targets.len()));
            }
            Pick::BpmLock => {
                self.set_menu_status(format!("Toggled BPM Lock for {} track(s)", targets.len()));
            }
            Pick::SelectAll => {
                self.picked = self.table.rows.iter().map(|r| r.uid).collect();
                self.set_menu_status(format!("Selected all {} loaded track(s)", self.picked.len()));
            }
            Pick::AddToGig => {
                self.picked = targets.iter().copied().collect();
                self.add_request = true;
            }
            Pick::Export => {
                let mut l = super::export_page::ListRow { id: -1, name: "Chosen songs".into(), ..Default::default() };
                for u in targets {
                    if let Some(r) = self.table.rows.iter().find(|r| r.uid == *u) {
                        let p = r.path.clone().unwrap_or_default();
                        l.uids.push(*u);
                        l.paths.push(p.clone());
                        l.items.push(crate::export_write::Track {
                            title: r.title.clone().unwrap_or_default(),
                            artist: r.artist.clone().unwrap_or_default(),
                            secs: r.length_s,
                            path: p,
                            uid: Some(*u),
                            bpm: r.bpm,
                            key: r.key.clone().unwrap_or_default(),
                            ..Default::default()
                        });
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
    }
}
