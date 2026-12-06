use crate::daemon::{CombineLinkDaemon, TransferStatus};
use crate::tray::{TrayAction, TrayController};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::path::Path;
use std::process::Command;

const BG_MAIN: Color32 = Color32::from_rgb(18, 21, 27);
const BG_CARD: Color32 = Color32::from_rgb(26, 31, 40);
const BORDER: Color32 = Color32::from_rgb(45, 53, 66);
const ACCENT: Color32 = Color32::from_rgb(46, 196, 182);
const WARN: Color32 = Color32::from_rgb(245, 158, 11);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
const TEXT_MAIN: Color32 = Color32::from_rgb(241, 245, 249);
const DANGER: Color32 = Color32::from_rgb(239, 68, 68);

pub struct CombineLinkApp {
    daemon: CombineLinkDaemon,
    tray: Option<TrayController>,
    default_folder_input: String,
    device_name_input: String,
    assist_endpoint_input: String,
    window_visible: bool,
    quitting: bool,
}

impl CombineLinkApp {
    pub fn new(daemon: CombineLinkDaemon, tray: Option<TrayController>, minimized: bool) -> Self {
        let default_folder_input = daemon.config.default_dest_dir.display().to_string();
        let device_name_input = daemon.config.device_name.clone();
        let assist_endpoint_input = daemon.config.bridge.combine_assist_endpoint.clone();
        Self {
            daemon,
            tray,
            default_folder_input,
            device_name_input,
            assist_endpoint_input,
            window_visible: !minimized,
            quitting: false,
        }
    }

    fn open_folder_in_explorer(dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        let _ = Command::new("explorer").arg(dir).spawn();
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.window_visible = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.window_visible = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

impl eframe::App for CombineLinkApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(std::time::Duration::from_millis(250));

        if self.daemon.poll() {
            self.show_window(&ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }

        let online_peers = self.daemon.online_peers();
        let active_banner = self.daemon.active_transfer_banner();
        let pending_count = self.daemon.pending_prompts.len();
        let auto_accept = self.daemon.config.auto_accept_trusted;

        if let Some(tray) = &mut self.tray {
            tray.sync_state(
                online_peers.len(),
                pending_count,
                active_banner.as_deref(),
                auto_accept,
            );
            for action in tray.poll_actions() {
                match action {
                    TrayAction::ToggleWindow => {
                        if self.window_visible {
                            self.hide_window(&ctx);
                        } else {
                            self.show_window(&ctx);
                        }
                    }
                    TrayAction::ToggleAutoAcceptTrusted => {
                        self.daemon.toggle_auto_accept_trusted();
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

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window(&ctx);
        }

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_MAIN;
        visuals.widgets.noninteractive.bg_fill = BG_CARD;
        ctx.set_visuals(visuals);

        let snap = self.daemon.connectivity_snapshot();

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
                        if ui.small_button("Hide").clicked() {
                            self.hide_window(&ctx);
                        }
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
                    RichText::new(
                        "Audio Streams · MIDI · Telemetry/Clock · LAN Library Sync · Combine Assist",
                    )
                    .size(11.0)
                    .color(TEXT_MUTED),
                );
                ui.add_space(10.0);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Incoming transfer confirmation modal card
                    if !self.daemon.pending_prompts.is_empty() {
                        let pending_total = self.daemon.pending_prompts.len();
                        let library_db = self.daemon.config.library_db_path.clone();
                        let mut action: Option<bool> = None;
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(24, 34, 46))
                            .stroke(egui::Stroke::new(1.3, ACCENT))
                            .corner_radius(8.0)
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                let prompt = &mut self.daemon.pending_prompts[0];
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(prompt.title())
                                            .size(14.5)
                                            .strong()
                                            .color(TEXT_MAIN),
                                    );
                                    if pending_total > 1 {
                                        ui.label(
                                            RichText::new(format!("(1 of {pending_total} queued)"))
                                                .size(11.0)
                                                .color(WARN),
                                        );
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("Scope: {}", prompt.scope_line()))
                                        .size(12.5)
                                        .color(TEXT_MAIN),
                                );
                                if let Some(details) = prompt.items_detail() {
                                    ui.label(
                                        RichText::new(details)
                                            .size(11.5)
                                            .color(TEXT_MUTED),
                                    );
                                }
                                ui.label(
                                    RichText::new(prompt.size_line())
                                        .size(12.0)
                                        .color(TEXT_MUTED),
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Pairing code:")
                                            .size(11.5)
                                            .color(TEXT_MUTED),
                                    );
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
                                    let edit_resp = ui.add_sized(
                                        Vec2::new(ui.available_width() - 88.0, 24.0),
                                        egui::TextEdit::singleline(&mut prompt.chosen_dest_dir),
                                    );
                                    if edit_resp.lost_focus()
                                        || (edit_resp.has_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                    {
                                        prompt.recompute_delta_if_dest_changed(Some(&library_db));
                                    }
                                    if ui.button("Browse...").clicked() {
                                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                            prompt.chosen_dest_dir = dir.display().to_string();
                                            prompt.recompute_delta_if_dest_changed(Some(&library_db));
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
                                self.default_folder_input =
                                    self.daemon.config.default_dest_dir.display().to_string();
                            } else {
                                self.daemon.decline_prompt(0, "Declined by user");
                            }
                        }
                        ui.add_space(8.0);
                    }

                    // LAN Devices card
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(egui::Stroke::new(1.0, BORDER))
                        .corner_radius(8.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "LAN Devices ({} online)",
                                        online_peers.len()
                                    ))
                                    .size(13.0)
                                    .strong()
                                    .color(TEXT_MAIN),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let mut aa = self.daemon.config.auto_accept_trusted;
                                        if ui.checkbox(&mut aa, "Auto-accept trusted").changed() {
                                            self.daemon.toggle_auto_accept_trusted();
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            if online_peers.is_empty() {
                                let listen_msg = if self.daemon.discovery_port_fallback {
                                    "Broadcasting on _combine-sync._tcp.local. (UDP 47421 shared with local Crate)"
                                } else {
                                    "Listening on _combine-sync._tcp.local. (UDP 47421)..."
                                };
                                ui.label(
                                    RichText::new(listen_msg)
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                );
                            } else {
                                let mut toggle_trust_for = None;
                                for peer in &online_peers {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("●").color(ACCENT));
                                        let tracks_note = if peer.track_count > 0 {
                                            format!(" · {} tracks", peer.track_count)
                                        } else {
                                            String::new()
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "{} — {}:{}{}",
                                                peer.display_label(),
                                                peer.addr,
                                                peer.sync_port,
                                                tracks_note
                                            ))
                                            .size(12.0)
                                            .color(TEXT_MAIN),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let label = if peer.trusted {
                                                    "Trusted"
                                                } else {
                                                    "Trust"
                                                };
                                                if ui.small_button(label).clicked() {
                                                    toggle_trust_for =
                                                        Some(peer.device_id.clone());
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
                                        if let TransferStatus::Completed { dest_dir, .. } =
                                            &act.status
                                        {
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
                                        ui.add(
                                            egui::ProgressBar::new(frac)
                                                .desired_width(f32::INFINITY),
                                        );
                                    }
                                }
                                if let Some(dir) = open_dir {
                                    Self::open_folder_in_explorer(&dir);
                                }
                            }
                        });

                    ui.add_space(8.0);

                    // Live Suite Connectivity Panel (honest probed status, never fabricated)
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(egui::Stroke::new(1.0, BORDER))
                        .corner_radius(8.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Suite Connectivity & Bridges")
                                        .size(13.0)
                                        .strong()
                                        .color(TEXT_MAIN),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Probe Now").clicked() {
                                            self.daemon.probe_connectivity_now();
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);

                            let mut dirty = false;

                            // Local Suite Apps, Library & IPC status
                            status_row(
                                ui,
                                snap.crate_running || snap.decks_running,
                                "Local Suite Apps:",
                                &snap.local_apps_status,
                            );
                            status_row(
                                ui,
                                snap.library_track_count.is_some(),
                                "Crate / DECKS Library:",
                                &snap.library_status,
                            );
                            status_row(
                                ui,
                                snap.ipc_sync_status.contains("active")
                                    || snap.ipc_sync_status.contains("IPC signal ready"),
                                "Sync IPC:",
                                &snap.ipc_sync_status,
                            );

                            ui.separator();

                            // Audio Streams
                            ui.horizontal(|ui| {
                                if ui
                                    .checkbox(
                                        &mut self.daemon.config.bridge.audio_streams_enabled,
                                        "Audio Streams",
                                    )
                                    .changed()
                                {
                                    dirty = true;
                                }
                                ui.label(
                                    RichText::new(&snap.audio_status)
                                        .size(11.5)
                                        .color(if !online_peers.is_empty()
                                            && self.daemon.config.bridge.audio_streams_enabled
                                        {
                                            ACCENT
                                        } else {
                                            TEXT_MUTED
                                        }),
                                );
                            });

                            // MIDI Bridge
                            ui.horizontal(|ui| {
                                if ui
                                    .checkbox(
                                        &mut self.daemon.config.bridge.midi_bridge_enabled,
                                        "MIDI Bridge",
                                    )
                                    .changed()
                                {
                                    dirty = true;
                                }
                                ui.label(
                                    RichText::new(&snap.midi_status)
                                        .size(11.5)
                                        .color(if !online_peers.is_empty()
                                            && self.daemon.config.bridge.midi_bridge_enabled
                                        {
                                            ACCENT
                                        } else {
                                            TEXT_MUTED
                                        }),
                                );
                            });

                            // Telemetry & Clock + Role selector
                            ui.horizontal(|ui| {
                                if ui
                                    .checkbox(
                                        &mut self.daemon.config.bridge.telemetry_clock_enabled,
                                        "Telemetry / Clock",
                                    )
                                    .changed()
                                {
                                    dirty = true;
                                }
                                ui.label(
                                    RichText::new(&snap.engine_pipe_status)
                                        .size(11.5)
                                        .color(if snap.engine_pipe_connected {
                                            ACCENT
                                        } else {
                                            TEXT_MUTED
                                        }),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Clock Role:")
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                );
                                for role in ["Watch", "Dj", "Master"] {
                                    let selected =
                                        self.daemon.config.bridge.clock_role == role;
                                    if ui.selectable_label(selected, role).clicked() && !selected {
                                        self.daemon.config.bridge.clock_role = role.to_string();
                                        dirty = true;
                                    }
                                }
                            });

                            // Combine Assist endpoint
                            ui.horizontal(|ui| {
                                if ui
                                    .checkbox(
                                        &mut self.daemon.config.bridge.combine_assist_enabled,
                                        "Combine Assist",
                                    )
                                    .changed()
                                {
                                    dirty = true;
                                }
                                ui.label(
                                    RichText::new(&snap.combine_assist_status)
                                        .size(11.5)
                                        .color(if snap.combine_assist_connected {
                                            ACCENT
                                        } else {
                                            TEXT_MUTED
                                        }),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Assist Endpoint:")
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                );
                                let assist_resp = ui.add_sized(
                                    Vec2::new(150.0, 20.0),
                                    egui::TextEdit::singleline(
                                        &mut self.assist_endpoint_input,
                                    ),
                                );
                                if assist_resp.lost_focus()
                                    || (assist_resp.has_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                {
                                    let trimmed = self.assist_endpoint_input.trim().to_string();
                                    if trimmed != self.daemon.config.bridge.combine_assist_endpoint {
                                        self.daemon.config.bridge.combine_assist_endpoint = trimmed;
                                        dirty = true;
                                    }
                                }
                            });

                            if dirty {
                                self.daemon.save_config();
                                self.daemon.probe_connectivity_now();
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
                                RichText::new("Device & Incoming Folder")
                                    .size(12.5)
                                    .strong()
                                    .color(TEXT_MAIN),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Device Name:")
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                );
                                let dev_resp = ui.add_sized(
                                    Vec2::new(160.0, 22.0),
                                    egui::TextEdit::singleline(&mut self.device_name_input),
                                );
                                if dev_resp.lost_focus()
                                    || (dev_resp.has_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                {
                                    self.daemon.set_device_name(&self.device_name_input);
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let folder_resp = ui.add_sized(
                                    Vec2::new(ui.available_width() - 142.0, 24.0),
                                    egui::TextEdit::singleline(&mut self.default_folder_input),
                                );
                                if folder_resp.lost_focus()
                                    || (folder_resp.has_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                {
                                    let trimmed = self.default_folder_input.trim();
                                    if !trimmed.is_empty() {
                                        self.daemon
                                            .set_default_dest_dir(std::path::PathBuf::from(trimmed));
                                    }
                                }
                                if ui.button("Browse...").clicked() {
                                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                        self.default_folder_input = dir.display().to_string();
                                        self.daemon.set_default_dest_dir(dir);
                                    }
                                }
                                if ui.button("Open").clicked() {
                                    Self::open_folder_in_explorer(&self.daemon.config.default_dest_dir);
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Crate DB: {}",
                                        self.daemon.config.library_db_path.display()
                                    ))
                                    .size(10.5)
                                    .color(TEXT_MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Pick DB...").clicked() {
                                            if let Some(db_file) = rfd::FileDialog::new()
                                                .add_filter("SQLite DB", &["db"])
                                                .pick_file()
                                            {
                                                self.daemon.set_library_db_path(db_file);
                                            }
                                        }
                                    },
                                );
                            });
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(format!(
                                    "Config: {}",
                                    self.daemon.config_path.display()
                                ))
                                .size(10.5)
                                .color(TEXT_MUTED),
                            );
                        });

                    if let Some(err) = &self.daemon.last_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(11.5).color(DANGER));
                    }
                });
            });
    }
}

fn status_row(ui: &mut egui::Ui, active: bool, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let dot_color = if active { ACCENT } else { WARN };
        ui.label(RichText::new(if active { "●" } else { "○" }).color(dot_color));
        ui.label(RichText::new(label).size(11.5).color(TEXT_MUTED));
        ui.label(RichText::new(value).size(11.5).color(TEXT_MAIN));
    });
}
