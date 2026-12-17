//! Missing-file Relink modal UI (`relink_plan.rs`, Q-8 / Q-9): lets the user remap moved drives/folders
//! via prefix rules, preview exact matches (`moves`, `still_missing`, `unmapped`), and commit DB path updates
//! without ever modifying or moving audio files.

use super::CrateApp;
use crate::nml::map::PathMap;
use crate::relink_plan::{self, Applied, RelinkPlan};
use crate::theme;
use combine_library::api::Uid;
use combine_library::LibraryHandle;
use eframe::egui::{self, Color32, RichText};
use std::path::Path;
use std::sync::mpsc::Receiver;

pub struct RelinkDlg {
    pub old_prefix: String,
    pub new_prefix: String,
    pub preview: Option<RelinkPlan>,
    pub applied: Option<Applied>,
    pub status: Option<String>,
    rx: Option<Receiver<Result<RelinkPlan, String>>>,
}

impl RelinkDlg {
    pub fn open_with_hint(missing_rows: &[combine_library::api::Row]) -> Self {
        let old_prefix = suggest_old_prefix(missing_rows);
        Self {
            old_prefix,
            new_prefix: String::new(),
            preview: None,
            applied: None,
            status: None,
            rx: None,
        }
    }
}

/// Suggests a common drive/folder prefix from currently visible missing track paths.
pub fn suggest_old_prefix(rows: &[combine_library::api::Row]) -> String {
    for r in rows {
        if let Some(ref p) = r.path {
            let norm = p.replace('/', "\\");
            if let Some(pos) = norm.rfind('\\') {
                let parent = &norm[..pos];
                if !parent.is_empty() {
                    return parent.to_string();
                }
            }
        }
    }
    String::new()
}

fn spawn_preview(handle: LibraryHandle, old_p: String, new_p: String, ctx: egui::Context) -> Receiver<Result<RelinkPlan, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let res = relink_plan::library_paths(&handle).map(|songs| {
            let mut map = PathMap::new();
            map.add(&old_p, &new_p);
            relink_plan::plan(&songs, &map, &|p| Path::new(p).exists())
        });
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

impl CrateApp {
    pub(super) fn open_relink_dialog(&mut self) {
        self.relink_dlg = Some(RelinkDlg::open_with_hint(&self.table.rows));
    }

    pub(super) fn relink_dialog_ui(&mut self, ctx: &egui::Context) {
        if self.relink_dlg.is_none() {
            return;
        }
        let mut close = false;
        let mut start_scan = false;
        let mut apply_now: Option<Vec<(Uid, String, String)>> = None;

        // Poll async preview result outside the Window closure so borrows stay clean.
        if let Some(dlg) = self.relink_dlg.as_mut() {
            if let Some(rx) = dlg.rx.take() {
                match rx.try_recv() {
                    Ok(Ok(p)) => {
                        dlg.status = Some(format!(
                            "Ready: {} to relink \u{00B7} {} still missing \u{00B7} {} outside rule",
                            p.moves.len(),
                            p.still_missing.len(),
                            p.unmapped.len()
                        ));
                        dlg.preview = Some(p);
                    }
                    Ok(Err(e)) => {
                        dlg.status = Some(format!("Scan failed: {e}"));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        dlg.rx = Some(rx);
                        ctx.request_repaint_after(std::time::Duration::from_millis(60));
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        dlg.status = Some("Scan worker exited unexpectedly.".to_string());
                    }
                }
            }
        }

        let dlg = self.relink_dlg.as_mut().unwrap();
        egui::Window::new("Relink missing files")
            .id(egui::Id::unique("relink-missing-modal"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([620.0, 400.0])
            .frame(
                egui::Frame::new()
                    .fill(theme::BOARD_PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::LINE2))
                    .corner_radius(10.0)
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Relink moved folders").size(16.0).color(theme::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Updates missing track paths in Crate's database only. Audio files are never moved or modified.")
                        .size(11.5)
                        .color(theme::GREY),
                );
                ui.add_space(10.0);

                egui::Grid::new("relink-prefix-grid")
                    .num_columns(3)
                    .spacing([8.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Old folder").size(12.0).color(theme::TEXT_2));
                        ui.add(
                            egui::TextEdit::singleline(&mut dlg.old_prefix)
                                .desired_width(410.0)
                                .hint_text(r"e.g. E:\Music"),
                        );
                        ui.label("");
                        ui.end_row();

                        ui.label(RichText::new("New folder").size(12.0).color(theme::TEXT_2));
                        ui.add(
                            egui::TextEdit::singleline(&mut dlg.new_prefix)
                                .desired_width(410.0)
                                .hint_text(r"e.g. D:\Music"),
                        );
                        if ui.button("Browse\u{2026}").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                dlg.new_prefix = folder.to_string_lossy().to_string();
                                dlg.preview = None;
                                dlg.applied = None;
                            }
                        }
                        ui.end_row();
                    });

                ui.add_space(8.0);
                let can_scan = dlg.rx.is_none()
                    && !dlg.old_prefix.trim().is_empty()
                    && !dlg.new_prefix.trim().is_empty();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(can_scan, egui::Button::new("Scan & preview"))
                        .clicked()
                    {
                        start_scan = true;
                    }
                    if dlg.rx.is_some() {
                        ui.spinner();
                        ui.label(RichText::new("Scanning library paths\u{2026}").size(11.5).color(theme::GREY));
                    } else if let Some(ref msg) = dlg.status {
                        ui.label(RichText::new(msg).size(11.5).color(theme::TEXT_2));
                    }
                });

                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(theme::BOARD_RAISE)
                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                    .corner_radius(6.0)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_min_height(150.0);
                        ui.set_max_height(150.0);
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            if let Some(ref applied) = dlg.applied {
                                ui.label(
                                    RichText::new(format!(
                                        "Relink complete: {} updated \u{00B7} {} unchanged \u{00B7} {} refused",
                                        applied.relinked,
                                        applied.unchanged,
                                        applied.refused.len()
                                    ))
                                    .size(12.5)
                                    .color(theme::OK_TEXT),
                                );
                                for (old, new, why) in applied.refused.iter().take(20) {
                                    ui.label(
                                        RichText::new(format!("Refused: {old} -> {new} ({why})"))
                                            .size(11.0)
                                            .color(Color32::from_rgb(0xF2, 0x8B, 0x82)),
                                    );
                                }
                            } else if let Some(ref p) = dlg.preview {
                                if p.moves.is_empty() {
                                    ui.label(
                                        RichText::new("No missing files found under that mapped new folder.")
                                            .size(12.0)
                                            .color(theme::GREY),
                                    );
                                } else {
                                    for (_, old, new) in p.moves.iter().take(40) {
                                        ui.label(RichText::new(format!("{old}  \u{2192}  {new}")).size(11.0).color(theme::TEXT_2));
                                    }
                                    if p.moves.len() > 40 {
                                        ui.label(
                                            RichText::new(format!("\u{2026} and {} more", p.moves.len() - 40))
                                                .size(11.0)
                                                .color(theme::GREY),
                                        );
                                    }
                                }
                            } else {
                                ui.label(
                                    RichText::new("Enter the old and new folder prefixes and click \"Scan & preview\".")
                                        .size(11.5)
                                        .color(theme::GREY),
                                );
                            }
                        });
                    });

                ui.add_space(10.0);
                let move_count = dlg.preview.as_ref().map(|p| p.moves.len()).unwrap_or(0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            move_count > 0 && dlg.applied.is_none(),
                            egui::Button::new(format!("Apply relink ({move_count})"))
                                .fill(theme::ACCENT)
                                .stroke(egui::Stroke::NONE),
                        )
                        .clicked()
                    {
                        if let Some(ref p) = dlg.preview {
                            apply_now = Some(p.moves.clone());
                        }
                    }
                });
            });

        if start_scan {
            if let (Some(dlg), Ok(lib)) = (self.relink_dlg.as_mut(), &self.library) {
                dlg.applied = None;
                dlg.preview = None;
                dlg.rx = Some(spawn_preview(
                    lib.handle.clone(),
                    dlg.old_prefix.clone(),
                    dlg.new_prefix.clone(),
                    ctx.clone(),
                ));
            }
        }
        if let Some(moves) = apply_now {
            if let Ok(lib) = &self.library {
                let res = relink_plan::apply(&lib.handle, &moves);
                if let Some(dlg) = self.relink_dlg.as_mut() {
                    dlg.status = Some(format!(
                        "Applied: {} relinked, {} refused",
                        res.relinked,
                        res.refused.len()
                    ));
                    dlg.applied = Some(res);
                }
                self.quick_counts = None;
                if let Some(src) = &self.source {
                    self.table.reset(src.as_ref());
                }
            }
        }
        if close {
            self.relink_dlg = None;
        }
    }
}
