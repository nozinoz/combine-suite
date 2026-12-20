//! NB-011: Safe Duplicate Inspector modal (`duplicates.rs`).
//!
//! Shows probable and SHA-256-exact duplicate groups side by side, lets the user
//! pre-listen to any candidate before deciding, highlights the highest-quality copy
//! to keep, and archives confirmed duplicate copies cleanly to `<library>/Archive/Duplicates/`.

use super::CrateApp;
use crate::duplicates::{self, DuplicateEntry, DuplicateGroup};
use crate::inbox;
use crate::theme;
use combine_library::api::Uid;
use combine_library::LibraryHandle;
use eframe::egui::{self, Color32, RichText};
use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::Receiver;

pub struct DuplicatesDlg {
    pub groups: Vec<DuplicateGroup>,
    pub scanning: bool,
    pub status: Option<String>,
    pub confirm_target: Option<(String, DuplicateEntry)>,
    pub archived_uids: HashSet<Uid>,
    rx: Option<Receiver<Result<Vec<DuplicateGroup>, String>>>,
}

impl DuplicatesDlg {
    pub fn empty_scanning(rx: Receiver<Result<Vec<DuplicateGroup>, String>>) -> Self {
        Self {
            groups: Vec::new(),
            scanning: true,
            status: Some("Scanning library for duplicate tracks…".into()),
            confirm_target: None,
            archived_uids: HashSet::new(),
            rx: Some(rx),
        }
    }

    pub fn from_sample(groups: Vec<DuplicateGroup>) -> Self {
        let n = groups.len();
        Self {
            groups,
            scanning: false,
            status: Some(format!("Found {n} duplicate groups in library.")),
            confirm_target: None,
            archived_uids: HashSet::new(),
            rx: None,
        }
    }
}

fn spawn_dup_scan(
    handle: LibraryHandle,
    ctx: egui::Context,
) -> Receiver<Result<Vec<DuplicateGroup>, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let res = duplicates::scan_library_duplicates(&handle);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

fn specs_line(e: &DuplicateEntry) -> String {
    let mut parts = vec![e.format.clone()];
    if let Some(br) = e.bitrate_kbps {
        parts.push(format!("{br} kbps"));
    }
    if let Some(sr) = e.sample_rate_hz {
        if sr % 1000 == 0 {
            parts.push(format!("{} kHz", sr / 1000));
        } else {
            parts.push(format!("{:.1} kHz", sr as f64 / 1000.0));
        }
    }
    if let Some(sz) = e.size_bytes {
        parts.push(inbox::size_text(sz));
    }
    if let Some(dur) = e.duration_s.filter(|&d| d > 0.0) {
        let mins = (dur as u64) / 60;
        let secs = (dur as u64) % 60;
        parts.push(format!("{mins}:{secs:02}"));
    }
    if let Some(bpm) = e.bpm.filter(|&b| b > 0.0) {
        parts.push(format!("{bpm:.1} BPM"));
    }
    parts.push(if e.cue_count == 1 {
        "1 cue".into()
    } else {
        format!("{} cues", e.cue_count)
    });
    parts.push(if e.playlist_count == 1 {
        "1 playlist".into()
    } else {
        format!("{} playlists", e.playlist_count)
    });
    if !e.file_exists {
        parts.push("Missing on disk".into());
    }
    parts.join("  \u{00B7}  ")
}

impl CrateApp {
    pub(super) fn open_duplicates_dialog(&mut self, _ctx: &egui::Context) {
        if std::env::var_os("CRATE_SHOT_DUPLICATES").is_some() {
            self.dup_dlg = Some(DuplicatesDlg::from_sample(
                duplicates::sample_groups_for_shot(),
            ));
            return;
        }
        if let Ok(lib) = &self.library {
            let entries = duplicates::collect_visible_tracks(&lib.handle).unwrap_or_default();
            let track_count = entries.len();
            let total_bytes: u64 = entries.iter().filter_map(|e| e.size_bytes).sum();
            if track_count == 0 {
                self.dup_dlg = Some(DuplicatesDlg::from_sample(Vec::new()));
                return;
            }
            self.heavy_job_confirm = Some(crate::heavy_job::ConfirmHeavyJob::for_duplicate_scan(
                track_count,
                total_bytes,
            ));
        }
    }

    /// Starts the whole-library SHA-256 duplicate hash scan after NB-001 confirmation.
    pub(super) fn execute_duplicate_scan(&mut self, ctx: &egui::Context) {
        if let Ok(lib) = &self.library {
            let rx = spawn_dup_scan(lib.handle.clone(), ctx.clone());
            self.dup_dlg = Some(DuplicatesDlg::empty_scanning(rx));
        }
    }

    pub(super) fn duplicates_dialog_ui(&mut self, ctx: &egui::Context) {
        if self.dup_dlg.is_none() {
            return;
        }
        let mut close = false;
        let mut rescan = false;
        let mut prelisten_req: Option<(Uid, String, String)> = None;
        let mut stop_prelisten = false;
        let mut archive_req: Option<(String, DuplicateEntry)> = None;

        if let Some(dlg) = self.dup_dlg.as_mut() {
            if let Some(rx) = dlg.rx.take() {
                match rx.try_recv() {
                    Ok(Ok(groups)) => {
                        dlg.scanning = false;
                        dlg.status = Some(if groups.is_empty() {
                            "No duplicate tracks found.".into()
                        } else {
                            format!("Found {} duplicate groups ready to review.", groups.len())
                        });
                        dlg.groups = groups;
                    }
                    Ok(Err(e)) => {
                        dlg.scanning = false;
                        dlg.status = Some(format!("Duplicate scan failed: {e}"));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        dlg.rx = Some(rx);
                        ctx.request_repaint_after(std::time::Duration::from_millis(60));
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        dlg.scanning = false;
                        dlg.status = Some("Duplicate scan stopped unexpectedly.".into());
                    }
                }
            }
        }

        let currently_playing_uid = if self.pre.playing() {
            self.pre.uid
        } else {
            None
        };
        let lib_handle = self.library.as_ref().ok().map(|l| l.handle.clone());
        let lib_dir = self.dir.clone();

        {
            let dlg = self.dup_dlg.as_mut().unwrap();
            egui::Window::new("Duplicate inspector")
                .id(egui::Id::unique("duplicate-inspector-modal"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .fixed_size([740.0, 500.0])
                .frame(
                    egui::Frame::new()
                        .fill(theme::BOARD_PANEL)
                        .stroke(egui::Stroke::new(1.0, theme::LINE2))
                        .corner_radius(10.0)
                        .inner_margin(16),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Duplicate inspector")
                                .size(16.0)
                                .color(theme::TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                            if !dlg.scanning && ui.button("Rescan").clicked() {
                                rescan = true;
                            }
                        });
                    });
                    ui.label(
                        RichText::new(
                            "Compare quality and pre-listen before archiving. Archived copies are verified with SHA-256 and saved under Archive/Duplicates.",
                        )
                        .size(11.5)
                        .color(theme::GREY),
                    );
                    if let Some(status) = &dlg.status {
                        ui.add_space(4.0);
                        ui.label(RichText::new(status).size(11.5).color(theme::TEXT_2));
                    }
                    ui.add_space(8.0);

                    if let Some((group_key, target)) = dlg.confirm_target.clone() {
                        let is_best = target.recommended_keep;
                        egui::Frame::new()
                            .fill(if is_best { Color32::from_rgb(0x32, 0x1A, 0x1A) } else { Color32::from_rgb(0x28, 0x1D, 0x12) })
                            .stroke(egui::Stroke::new(1.0, if is_best { Color32::from_rgb(0xF2, 0x8B, 0x82) } else { Color32::from_rgb(0xE3, 0xA2, 0x4A) }))
                            .corner_radius(8.0)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(if is_best {
                                        "Confirm archiving Best copy"
                                    } else {
                                        "Confirm safe archive"
                                    })
                                    .size(13.0)
                                    .color(if is_best { Color32::from_rgb(0xF2, 0x8B, 0x82) } else { Color32::from_rgb(0xF7, 0xD2, 0x8F) }),
                                );
                                if is_best {
                                    ui.label(
                                        RichText::new("Warning: This track is marked as the Best copy in its group (highest quality / cues / playlists). Are you sure you want to archive it instead of a lower-ranked copy?")
                                            .size(11.5)
                                            .color(Color32::from_rgb(0xF2, 0x8B, 0x82)),
                                    );
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "Move '{}' out of Crate's active library into {}?",
                                        target.path,
                                        lib_dir.join("Archive").join("Duplicates").display()
                                    ))
                                    .size(11.5)
                                    .color(theme::TEXT_2),
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let btn_lbl = if is_best {
                                        "Yes, archive Best copy"
                                    } else {
                                        "Archive duplicate copy"
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(btn_lbl).color(Color32::from_rgb(0x12, 0x12, 0x14)))
                                                .fill(if is_best { Color32::from_rgb(0xF2, 0x8B, 0x82) } else { theme::ACCENT })
                                                .stroke(egui::Stroke::NONE),
                                        )
                                        .clicked()
                                    {
                                        archive_req = Some((group_key, target));
                                        dlg.confirm_target = None;
                                    }
                                    if ui.button("Cancel").clicked() {
                                        dlg.confirm_target = None;
                                    }
                                });
                            });
                        ui.add_space(8.0);
                    }

                    egui::ScrollArea::vertical()
                        .max_height(355.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if dlg.scanning {
                                ui.label(
                                    RichText::new("Checking sizes, hashes and tags…")
                                        .size(12.0)
                                        .color(theme::GREY),
                                );
                                return;
                            }
                            if dlg.groups.is_empty() {
                                ui.label(
                                    RichText::new("Every track in this library is unique.")
                                        .size(12.5)
                                        .color(theme::TEXT_2),
                                );
                                return;
                            }

                            for group in &dlg.groups {
                                let badge_bg = if group.exact_hash_match {
                                    Color32::from_rgb(0x14, 0x2B, 0x20)
                                } else {
                                    Color32::from_rgb(0x2A, 0x23, 0x16)
                                };
                                let badge_fg = if group.exact_hash_match {
                                    theme::OK_TEXT
                                } else {
                                    Color32::from_rgb(0xE3, 0xA2, 0x4A)
                                };
                                egui::Frame::new()
                                    .fill(theme::PANEL_2)
                                    .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                                    .corner_radius(8.0)
                                    .inner_margin(10)
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&group.label)
                                                    .size(13.0)
                                                    .color(theme::TEXT),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    egui::Frame::new()
                                                        .fill(badge_bg)
                                                        .corner_radius(10.0)
                                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                RichText::new(&group.reason)
                                                                    .size(10.5)
                                                                    .color(badge_fg),
                                                            );
                                                        });
                                                },
                                            );
                                        });
                                        ui.add_space(6.0);
                                        for entry in &group.entries {
                                            let is_archived = dlg.archived_uids.contains(&entry.uid);
                                            let playing_this = currently_playing_uid == Some(entry.uid);
                                            ui.horizontal(|ui| {
                                                let play_label = if playing_this { "Stop" } else { "Play" };
                                                if ui
                                                    .add_enabled(
                                                        entry.file_exists && !is_archived,
                                                        egui::Button::new(play_label).small(),
                                                    )
                                                    .clicked()
                                                {
                                                    if playing_this {
                                                        stop_prelisten = true;
                                                    } else {
                                                        prelisten_req = Some((
                                                            entry.uid,
                                                            entry.path.clone(),
                                                            format!("{} ({})", group.label, entry.format),
                                                        ));
                                                    }
                                                }
                                                ui.vertical(|ui| {
                                                    ui.horizontal(|ui| {
                                                        if entry.recommended_keep {
                                                            egui::Frame::new()
                                                                .fill(Color32::from_rgb(0x16, 0x33, 0x24))
                                                                .corner_radius(4.0)
                                                                .inner_margin(egui::Margin::symmetric(6, 1))
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        RichText::new("Best copy")
                                                                            .size(10.0)
                                                                            .color(theme::OK_TEXT),
                                                                    );
                                                                });
                                                        }
                                                        if is_archived {
                                                            ui.label(
                                                                RichText::new("Archived")
                                                                    .size(10.5)
                                                                    .color(theme::GREY),
                                                            );
                                                        }
                                                        ui.label(
                                                            RichText::new(specs_line(entry))
                                                                .size(11.0)
                                                                .color(theme::TEXT_2),
                                                        );
                                                    });
                                                    ui.label(
                                                        RichText::new(&entry.path)
                                                            .size(10.5)
                                                            .color(theme::GREY),
                                                    );
                                                });
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if !is_archived
                                                            && ui
                                                                .small_button("Archive\u{2026}")
                                                                .clicked()
                                                        {
                                                            dlg.confirm_target = Some((
                                                                group.key.clone(),
                                                                entry.clone(),
                                                            ));
                                                        }
                                                    },
                                                );
                                            });
                                            ui.add_space(3.0);
                                        }
                                    });
                                ui.add_space(6.0);
                            }
                        });
                });
        }

        if stop_prelisten {
            self.pre.stop();
        } else if let (Some((uid, path, title)), Some(h)) = (prelisten_req, lib_handle.as_ref()) {
            self.pre.play(h, uid, path, title);
        }

        if let (Some((_key, entry)), Some(h)) = (archive_req, lib_handle.as_ref()) {
            match duplicates::archive_duplicate_copy(&self.dir, h, entry.uid, Path::new(&entry.path))
            {
                Ok(out) => {
                    if let Some(dlg) = self.dup_dlg.as_mut() {
                        dlg.archived_uids.insert(entry.uid);
                        let msg = match out.archived_to {
                            Some(p) => format!("Archived safely to {}", p.display()),
                            None => "Removed missing duplicate entry from active library.".into(),
                        };
                        dlg.status = Some(msg);
                    }
                    if let Some(src) = self.source.as_ref() {
                        self.table.reset(src.as_ref());
                    }
                }
                Err(e) => {
                    if let Some(dlg) = self.dup_dlg.as_mut() {
                        dlg.status = Some(format!("Archive failed: {e}"));
                    }
                }
            }
        }

        if rescan {
            self.dup_dlg = None;
            self.open_duplicates_dialog(ctx);
        }

        if close {
            self.dup_dlg = None;
        }
    }
}
