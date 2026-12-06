use crate::daemon::{CombineLinkDaemon, TransferStatus};
use crate::tray::{TrayAction, TrayController};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::path::Path;
use std::process::Command;

const BG_MAIN: Color32 = Color32::from_rgb(18, 21, 27);
const BG_CARD: Color32 = Color32::from_rgb(26, 31, 40);
const BORDER: Color32 = Color32::from_rgb(45, 53, 66);
const ACCENT: Color32 = Color32::from_rgb(46, 196, 182);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
const TEXT_MAIN: Color32 = Color32::from_rgb(241, 245, 249);
const DANGER: Color32 = Color32::from_rgb(239, 68, 68);

pub struct CombineLinkApp {
    daemon: CombineLinkDaemon,
    tray: Option<TrayController>,
    default_folder_input: String,
    window_visible: bool,
    quitting: bool,
}

impl CombineLinkApp {
    pub fn new(daemon: CombineLinkDaemon, tray: Option<TrayController>, minimized: bool) -> Self {
        let default_folder_input = daemon.config.default_dest_dir.display().to_string();
        Self {
            daemon,
            tray,
            default_folder_input,
            window_visible: !minimized,
            quitting: false,
        }
    }

    fn open_folder_in_explorer(dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        let _ = Command::new("explorer").arg(dir).spawn();
    }
}

impl eframe::App for CombineLinkApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(std::time::Duration::from_millis(250));

        if self.daemon.poll() {
            self.window_visible = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        if let Some(tray) = &self.tray {
            for action in tray.poll_actions() {
                match action {
                    TrayAction::OpenWindow => {
                        self.window_visible = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    TrayAction::OpenIncomingFolder => {
                        Self::open_folder_in_explorer(&self.daemon.config.default_dest_dir);
                    }
                    TrayAction::Quit => {
                        self.quitting = true;
                        self.daemon.shutdown();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }

        // Hide to tray when user closes the popover unless Quit was explicitly triggered.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.window_visible = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_MAIN;
        visuals.widgets.noninteractive.bg_fill = BG_CARD;
        ctx.set_visuals(visuals);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG_MAIN).inner_margin(14.0))
            .show(ui, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Combine Link")
                            .size(18.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.label(RichText::new("● Online").size(12.0).color(ACCENT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let port = self
                            .daemon
                            .sync_addr()
                            .map(|a| a.port())
                            .unwrap_or(self.daemon.config.transfer_port);
                        ui.label(
                            RichText::new(format!("{} · :{port}", self.daemon.config.device_name))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    });
                });
                ui.label(
                    RichText::new("Audio Streams · MIDI · Telemetry/Clock · LAN Library Sync · Combine Assist")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(10.0);

                // Incoming transfer confirmation modal card
                if !self.daemon.pending_prompts.is_empty() {
                    let mut action: Option<bool> = None;
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(24, 34, 46))
                        .stroke(egui::Stroke::new(1.2, ACCENT))
                        .corner_radius(8.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            let prompt = &mut self.daemon.pending_prompts[0];
                            ui.label(
                                RichText::new(prompt.title())
                                    .size(14.5)
                                    .strong()
                                    .color(TEXT_MAIN),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("Scope: {}", prompt.scope_line()))
                                    .size(12.5)
                                    .color(TEXT_MAIN),
                            );
                            ui.label(
                                RichText::new(prompt.size_line())
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Pairing code:").size(11.5).color(TEXT_MUTED));
                                ui.label(
                                    RichText::new(&prompt.pairing_code)
                                        .size(12.5)
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.checkbox(
                                    &mut prompt.trust_sender,
                                    "Always trust this device on LAN",
                                );
                            });
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Destination Folder")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(ui.available_width() - 88.0, 24.0),
                                    egui::TextEdit::singleline(&mut prompt.chosen_dest_dir),
                                );
                                if ui.button("Browse...").clicked() {
                                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                        prompt.chosen_dest_dir = dir.display().to_string();
                                    }
                                }
                            });
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Decline").color(Color32::WHITE),
                                        )
                                        .fill(DANGER),
                                    )
                                    .clicked()
                                {
                                    action = Some(false);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Accept & Download")
                                                        .strong()
                                                        .color(Color32::BLACK),
                                                )
                                                .fill(ACCENT),
                                            )
                                            .clicked()
                                        {
                                            action = Some(true);
                                        }
                                    },
                                );
                            });
                        });
                    if let Some(accepted) = action {
                        if accepted {
                            self.daemon.accept_prompt(0);
                        } else {
                            self.daemon.decline_prompt(0, "Declined by user");
                        }
                    }
                    ui.add_space(10.0);
                }

                // Online Devices card
                egui::Frame::NONE
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new("LAN Devices").size(13.0).strong().color(TEXT_MAIN));
                        ui.add_space(4.0);
                        let peers = self.daemon.online_peers();
                        if peers.is_empty() {
                            ui.label(
                                RichText::new("Listening for Crate / DECKS / Combine Link on LAN...")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        } else {
                            let mut toggle_trust_for = None;
                            for peer in peers {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("●").color(ACCENT));
                                    ui.label(
                                        RichText::new(format!(
                                            "{} — {}:{}",
                                            peer.display_label(),
                                            peer.addr,
                                            peer.sync_port
                                        ))
                                        .size(12.0)
                                        .color(TEXT_MAIN),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let label = if peer.trusted { "Trusted" } else { "Trust" };
                                            if ui.small_button(label).clicked() {
                                                toggle_trust_for = Some(peer.device_id.clone());
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(id) = toggle_trust_for {
                                self.daemon.toggle_trust(&id);
                            }
                        }
                    });

                ui.add_space(8.0);

                // Active & Recent Transfers card
                egui::Frame::NONE
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Recent & Active Transfers")
                                .size(13.0)
                                .strong()
                                .color(TEXT_MAIN),
                        );
                        ui.add_space(4.0);
                        if self.daemon.activities.is_empty() {
                            ui.label(
                                RichText::new("No transfers yet.")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        } else {
                            let mut open_dir = None;
                            for act in self.daemon.activities.iter().take(5) {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}: {}",
                                            act.sender_name,
                                            act.banner_text()
                                        ))
                                        .size(12.0)
                                        .color(TEXT_MAIN),
                                    );
                                    if let TransferStatus::Completed { dest_dir, .. } = &act.status {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button("Open Folder").clicked() {
                                                    open_dir = Some(dest_dir.clone());
                                                }
                                            },
                                        );
                                    }
                                });
                                if let TransferStatus::Receiving {
                                    completed_files,
                                    total_files,
                                    ..
                                } = &act.status
                                {
                                    let frac = if *total_files == 0 {
                                        1.0
                                    } else {
                                        *completed_files as f32 / *total_files as f32
                                    };
                                    ui.add(egui::ProgressBar::new(frac).desired_width(f32::INFINITY));
                                }
                            }
                            if let Some(dir) = open_dir {
                                Self::open_folder_in_explorer(&dir);
                            }
                        }
                    });

                ui.add_space(8.0);

                // Settings card
                egui::Frame::NONE
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Default Incoming Folder")
                                .size(12.0)
                                .strong()
                                .color(TEXT_MAIN),
                        );
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                Vec2::new(ui.available_width() - 88.0, 24.0),
                                egui::TextEdit::singleline(&mut self.default_folder_input),
                            );
                            if ui.button("Browse...").clicked() {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.default_folder_input = dir.display().to_string();
                                    self.daemon.config.default_dest_dir = dir;
                                    let _ = self.daemon.config.save(&self.daemon.config_path);
                                }
                            }
                        });
                    });

                if let Some(err) = &self.daemon.last_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(11.5).color(DANGER));
                }
            });
    }
}
