use crate::bridge_bus::{MidiDirection, PilotToneState, TalkLightState};
use crate::daemon::{CombineLinkDaemon, TransferStatus};
use crate::diagnostics::PeerReachability;
use crate::screenshot::write_rgba_png;
use crate::tray::{TrayAction, TrayController};
use combine_sync::{
    format_bytes, parse_audiolink_role, ProlinkRole, SyncConflictResolution, SyncDeltaPolicy,
    SyncFieldValue, SyncScope,
};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const BG_MAIN: Color32 = Color32::from_rgb(18, 21, 27);
const BG_CARD: Color32 = Color32::from_rgb(26, 31, 40);
const BORDER: Color32 = Color32::from_rgb(45, 53, 66);
const ACCENT: Color32 = Color32::from_rgb(46, 196, 182);
const WARN: Color32 = Color32::from_rgb(245, 158, 11);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
const TEXT_MAIN: Color32 = Color32::from_rgb(241, 245, 249);
const DANGER: Color32 = Color32::from_rgb(239, 68, 68);

pub const POPOVER_WIDTH: f32 = 820.0;
pub const POPOVER_HEIGHT: f32 = 640.0;
pub const TWO_COLUMN_MIN_WIDTH: f32 = 760.0;
const POPOVER_MARGIN: f32 = 12.0;

/// Top-level navigation tabs for Combine Link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkTab {
    DevicesAndTransfers,
    StageBridges,
    Diagnostics,
}

impl LinkTab {
    pub const ALL: [Self; 3] = [Self::DevicesAndTransfers, Self::StageBridges, Self::Diagnostics];

    pub fn label(self) -> &'static str {
        match self {
            Self::DevicesAndTransfers => "Devices & Transfers",
            Self::StageBridges => "Stage Bridges",
            Self::Diagnostics => "Diagnostics",
        }
    }
}

/// Returns true when the available viewport width supports a two-column split.
pub fn uses_two_column_layout(available_width: f32) -> bool {
    available_width >= TWO_COLUMN_MIN_WIDTH
}

/// Computes the outer top-left position for a tray popover anchored near the bottom-right work area.
pub fn compute_popover_outer_position(
    work_area_min: [f32; 2],
    work_area_size: [f32; 2],
    window_size: [f32; 2],
    margin: f32,
) -> [f32; 2] {
    let x = (work_area_min[0] + work_area_size[0] - window_size[0] - margin).max(work_area_min[0]);
    let y = (work_area_min[1] + work_area_size[1] - window_size[1] - margin).max(work_area_min[1]);
    [x, y]
}

#[cfg(windows)]
fn query_windows_work_area(pixels_per_point: f32) -> Option<([f32; 2], [f32; 2])> {
    #[repr(C)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut WinRect,
            f_win_ini: u32,
        ) -> i32;
    }
    const SPI_GETWORKAREA: u32 = 0x0030;
    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rect, 0) };
    if ok == 0 {
        return None;
    }
    let scale = pixels_per_point.max(0.5);
    let min = [rect.left as f32 / scale, rect.top as f32 / scale];
    let size = [
        (rect.right - rect.left).max(0) as f32 / scale,
        (rect.bottom - rect.top).max(0) as f32 / scale,
    ];
    if size[0] > 0.0 && size[1] > 0.0 {
        Some((min, size))
    } else {
        None
    }
}

#[cfg(not(windows))]
fn query_windows_work_area(_pixels_per_point: f32) -> Option<([f32; 2], [f32; 2])> {
    None
}

fn resolve_tray_popover_pos(ctx: &egui::Context) -> Option<egui::Pos2> {
    let ppp = ctx.pixels_per_point();
    let win_size = ctx
        .input(|i| i.viewport().outer_rect.map(|r| [r.width(), r.height()]))
        .unwrap_or([POPOVER_WIDTH, POPOVER_HEIGHT]);

    if let Some((min, size)) = query_windows_work_area(ppp) {
        let pos = compute_popover_outer_position(min, size, win_size, POPOVER_MARGIN);
        return Some(egui::pos2(pos[0], pos[1]));
    }
    if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
        // Reserve ~48pt at bottom when falling back to full monitor dimensions.
        let pos = compute_popover_outer_position(
            [0.0, 0.0],
            [mon.x, (mon.y - 48.0).max(win_size[1])],
            win_size,
            POPOVER_MARGIN,
        );
        return Some(egui::pos2(pos[0], pos[1]));
    }
    None
}

struct ScreenshotCapture {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
}

pub struct CombineLinkApp {
    daemon: CombineLinkDaemon,
    tray: Option<TrayController>,
    active_tab: LinkTab,
    default_folder_input: String,
    device_name_input: String,
    assist_endpoint_input: String,
    dlive_host_input: String,
    dlive_port_input: String,
    companion_port_input: String,
    failover_scene_input: String,
    scene_recall_input: String,
    window_visible: bool,
    quitting: bool,
    show_pin: bool,
    pin_copied_at: Option<std::time::Instant>,
    shot: Option<ScreenshotCapture>,
}

impl CombineLinkApp {
    pub fn new(
        daemon: CombineLinkDaemon,
        tray: Option<TrayController>,
        minimized: bool,
        screenshot: Option<PathBuf>,
        initial_tab: LinkTab,
    ) -> Self {
        let default_folder_input = daemon.config.default_dest_dir.display().to_string();
        let device_name_input = daemon.config.device_name.clone();
        let assist_endpoint_input = daemon.config.bridge.combine_assist_endpoint.clone();
        let dlive_host_input = daemon.config.bridge_bus.dlive_host.clone();
        let dlive_port_input = daemon.config.bridge_bus.dlive_port.to_string();
        let companion_port_input = daemon.config.bridge_bus.companion_port.to_string();
        let failover_scene_input = daemon.config.bridge_bus.pilot_tone.failover_scene.to_string();
        let shot = screenshot.map(|path| ScreenshotCapture {
            path,
            frames: 0,
            requested: false,
            done: Arc::new(AtomicBool::new(false)),
            error: Arc::new(Mutex::new(None)),
        });
        Self {
            daemon,
            tray,
            active_tab: initial_tab,
            default_folder_input,
            device_name_input,
            assist_endpoint_input,
            dlive_host_input,
            dlive_port_input,
            companion_port_input,
            failover_scene_input,
            scene_recall_input: "1".to_string(),
            window_visible: !minimized,
            quitting: false,
            show_pin: false,
            pin_copied_at: None,
            shot,
        }
    }

    fn step_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        ctx.request_repaint();
        shot.frames += 1;
        if shot.frames >= 18 && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            let done = Arc::clone(&shot.done);
            let err_slot = Arc::clone(&shot.error);
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for c in &img.pixels {
                    bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                }
                if let Err(err) = write_rgba_png(&path, w as u32, h as u32, &bytes) {
                    *err_slot.lock().unwrap() = Some(err);
                }
                done.store(true, Ordering::SeqCst);
            });
        }
        if shot.done.load(Ordering::SeqCst) {
            if let Some(err) = shot.error.lock().unwrap().take() {
                eprintln!("combine-link screenshot write error: {err}");
            }
            self.quitting = true;
            self.daemon.shutdown();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if shot.frames > 300 {
            eprintln!("combine-link screenshot timed out after {} frames", shot.frames);
            self.quitting = true;
            self.daemon.shutdown();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn open_folder_in_explorer(dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        let _ = Command::new("explorer").arg(dir).spawn();
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.window_visible = true;
        if let Some(pos) = resolve_tray_popover_pos(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.window_visible = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn render_pending_push_prompt(&mut self, ui: &mut egui::Ui) {
        if self.daemon.pending_prompts.is_empty() {
            return;
        }
        let pending_total = self.daemon.pending_prompts.len();
        let library_db = self.daemon.config.library_db_path.clone();
        let require_code = self.daemon.config.require_pairing_code_for_untrusted;
        let sender_id = self.daemon.pending_prompts[0]
            .request
            .manifest
            .sender_device_id
            .clone();
        let sender_trusted = self.daemon.config.trusted_device_ids.contains(&sender_id);

        let mut accept_clicked = false;
        let mut decline_clicked = false;
        let mut confirm_code_clicked: Option<String> = None;
        let mut confirm_match_clicked = false;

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
                    ui.label(RichText::new(details).size(11.5).color(TEXT_MUTED));
                }
                ui.label(
                    RichText::new(prompt.size_line())
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
                if prompt.delta_preview.missing_count() > 0 {
                    let toggle_lbl = if prompt.show_delta_files {
                        "Hide Delta Files"
                    } else {
                        "Inspect Delta Files"
                    };
                    if ui.small_button(toggle_lbl).clicked() {
                        prompt.show_delta_files = !prompt.show_delta_files;
                    }
                    if prompt.show_delta_files {
                        for tr in prompt.delta_preview.missing_tracks.iter().take(5) {
                            ui.label(
                                RichText::new(format!(
                                    "  + {} ({})",
                                    tr.relative_path,
                                    format_bytes(tr.size_bytes)
                                ))
                                .size(10.5)
                                .color(ACCENT),
                            );
                        }
                        let rem = prompt.delta_preview.missing_count().saturating_sub(5);
                        if rem > 0 {
                            ui.label(
                                RichText::new(format!("  ... and {rem} more new track(s)"))
                                    .size(10.5)
                                    .color(TEXT_MUTED),
                            );
                        }
                    }
                }
                ui.add_space(6.0);

                // Pairing verification row
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Expected code:").size(11.5).color(TEXT_MUTED));
                    ui.label(
                        RichText::new(&prompt.expected_code)
                            .size(12.5)
                            .strong()
                            .color(ACCENT),
                    );
                    if let Some(ref sent) = prompt.received_pairing_code {
                        let matched = sent.trim() == prompt.expected_code.trim();
                        ui.label(
                            RichText::new(format!("(Sender sent: {sent})"))
                                .size(11.0)
                                .color(if matched { ACCENT } else { DANGER }),
                        );
                    }
                });

                if sender_trusted || !require_code {
                    ui.label(
                        RichText::new(if sender_trusted {
                            "● Trusted peer — pairing verified"
                        } else {
                            "○ Pairing code check optional for this transfer"
                        })
                        .size(11.0)
                        .color(ACCENT),
                    );
                } else if prompt.pairing_confirmed {
                    ui.label(
                        RichText::new("● 6-digit pairing code confirmed")
                            .size(11.5)
                            .color(ACCENT),
                    );
                } else {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Verify 4–6 digits:").size(11.5).color(TEXT_MUTED));
                        ui.add_sized(
                            Vec2::new(90.0, 22.0),
                            egui::TextEdit::singleline(&mut prompt.pairing_code_input)
                                .hint_text("e.g. 482913"),
                        );
                        if ui.small_button("Confirm Code").clicked() {
                            confirm_code_clicked = Some(prompt.pairing_code_input.clone());
                        }
                        if prompt.received_pairing_code.as_deref() == Some(prompt.expected_code.as_str())
                            && ui.small_button("Confirm Match").clicked()
                        {
                            confirm_match_clicked = true;
                        }
                    });
                }

                if let Some(ref err) = prompt.pairing_error {
                    ui.label(RichText::new(err).size(11.0).color(DANGER));
                }

                ui.checkbox(&mut prompt.trust_sender, "Always trust this device on LAN");
                ui.add_space(4.0);

                ui.label(
                    RichText::new("Destination Folder")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
                ui.horizontal(|ui| {
                    let edit_resp = ui.add_sized(
                        Vec2::new((ui.available_width() - 88.0).max(80.0), 24.0),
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
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(!prompt.set_as_default_dest, "Use once")
                        .clicked()
                    {
                        prompt.set_as_default_dest = false;
                    }
                    if ui
                        .selectable_label(prompt.set_as_default_dest, "Set as default")
                        .clicked()
                    {
                        prompt.set_as_default_dest = true;
                    }
                });
                if let Some(ref derr) = prompt.dest_error {
                    ui.label(RichText::new(derr).size(11.0).color(DANGER));
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Decline").color(Color32::WHITE)).fill(DANGER))
                        .clicked()
                    {
                        decline_clicked = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                            accept_clicked = true;
                        }
                    });
                });
            });

        if let Some(code) = confirm_code_clicked {
            let _ = self.daemon.confirm_prompt_pairing(0, &code);
        } else if confirm_match_clicked {
            let _ = self.daemon.confirm_prompt_received_match(0);
        }

        if decline_clicked {
            self.daemon.decline_prompt(0, "Declined by user");
        } else if accept_clicked {
            let was_default = self
                .daemon
                .pending_prompts
                .first()
                .map(|p| p.set_as_default_dest)
                .unwrap_or(false);
            if self.daemon.accept_prompt(0).is_ok() && was_default {
                self.default_folder_input =
                    self.daemon.config.default_dest_dir.display().to_string();
            }
        }
        ui.add_space(8.0);
    }

    fn render_pending_pull_offers(&mut self, ui: &mut egui::Ui) {
        if self.daemon.pending_pull_offers.is_empty() {
            return;
        }
        let offer_count = self.daemon.pending_pull_offers.len();
        let require_code = self.daemon.config.require_pairing_code_for_untrusted;
        let sender_id = self.daemon.pending_pull_offers[0]
            .notice
            .sender_device_id
            .clone();
        let sender_trusted = self.daemon.config.trusted_device_ids.contains(&sender_id);

        let mut accept_clicked = false;
        let mut decline_clicked = false;
        let mut confirm_code_clicked: Option<String> = None;

        egui::Frame::NONE
            .fill(Color32::from_rgb(28, 32, 44))
            .stroke(egui::Stroke::new(1.3, WARN))
            .corner_radius(8.0)
            .inner_margin(12.0)
            .show(ui, |ui| {
                let offer = &mut self.daemon.pending_pull_offers[0];
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(offer.title())
                            .size(14.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    if offer_count > 1 {
                        ui.label(
                            RichText::new(format!("(1 of {offer_count} queued)"))
                                .size(11.0)
                                .color(WARN),
                        );
                    }
                });
                ui.label(
                    RichText::new("Inbound push unavailable — pull directly from sender offer:")
                        .size(11.0)
                        .color(WARN),
                );
                ui.label(
                    RichText::new(format!("Scope: {}", offer.scope_line()))
                        .size(12.0)
                        .color(TEXT_MAIN),
                );
                ui.label(
                    RichText::new(offer.size_line())
                        .size(11.5)
                        .color(TEXT_MUTED),
                );

                if !sender_trusted && require_code && !offer.pairing_confirmed {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Expected code {}:", offer.expected_code))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                        ui.add_sized(
                            Vec2::new(86.0, 22.0),
                            egui::TextEdit::singleline(&mut offer.pairing_code_input)
                                .hint_text("4-6 digits"),
                        );
                        if ui.small_button("Confirm Code").clicked() {
                            confirm_code_clicked = Some(offer.pairing_code_input.clone());
                        }
                    });
                }
                if let Some(ref err) = offer.pairing_error {
                    ui.label(RichText::new(err).size(11.0).color(DANGER));
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Sender offer code (if needed):")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                    ui.add_sized(
                        Vec2::new(86.0, 20.0),
                        egui::TextEdit::singleline(&mut offer.sender_pairing_code_input)
                            .hint_text("optional"),
                    );
                });

                ui.checkbox(&mut offer.trust_sender, "Always trust this device on LAN");
                ui.horizontal(|ui| {
                    ui.add_sized(
                        Vec2::new((ui.available_width() - 88.0).max(80.0), 24.0),
                        egui::TextEdit::singleline(&mut offer.chosen_dest_dir),
                    );
                    if ui.button("Browse...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            offer.chosen_dest_dir = dir.display().to_string();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(!offer.set_as_default_dest, "Use once")
                        .clicked()
                    {
                        offer.set_as_default_dest = false;
                    }
                    if ui
                        .selectable_label(offer.set_as_default_dest, "Set as default")
                        .clicked()
                    {
                        offer.set_as_default_dest = true;
                    }
                });
                if let Some(ref derr) = offer.dest_error {
                    ui.label(RichText::new(derr).size(11.0).color(DANGER));
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Decline").color(Color32::WHITE)).fill(DANGER))
                        .clicked()
                    {
                        decline_clicked = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Accept & Pull").strong().color(Color32::BLACK),
                                )
                                .fill(ACCENT),
                            )
                            .clicked()
                        {
                            accept_clicked = true;
                        }
                    });
                });
            });

        if let Some(code) = confirm_code_clicked {
            let _ = self.daemon.confirm_pull_offer_pairing(0, &code);
        }
        if decline_clicked {
            self.daemon.decline_pull_offer(0, "Declined by user");
        } else if accept_clicked {
            let was_default = self
                .daemon
                .pending_pull_offers
                .first()
                .map(|o| o.set_as_default_dest)
                .unwrap_or(false);
            if self.daemon.accept_pull_offer(0).is_ok() && was_default {
                self.default_folder_input =
                    self.daemon.config.default_dest_dir.display().to_string();
            }
        }
        ui.add_space(8.0);
    }

    fn render_lan_and_trusted_peers(
        &mut self,
        ui: &mut egui::Ui,
        online_peers: &[combine_sync::PeerDevice],
    ) {
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "LAN Devices ({} online)",
                            online_peers.len()
                        ))
                        .size(13.0)
                        .strong()
                        .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut aa = self.daemon.config.auto_accept_trusted;
                        if ui.checkbox(&mut aa, "Auto-accept trusted").changed() {
                            self.daemon.toggle_auto_accept_trusted();
                        }
                    });
                });
                ui.add_space(4.0);

                if online_peers.is_empty() {
                    let listen_msg = if self.daemon.discovery_port_fallback {
                        "Broadcasting on _combine-sync._tcp.local. (UDP 47421 shared with local Crate)"
                    } else {
                        "Listening on _combine-sync._tcp.local. (UDP 47421)..."
                    };
                    ui.label(RichText::new(listen_msg).size(11.5).color(TEXT_MUTED));
                } else {
                    let mut toggle_trust_for = None;
                    let mut probe_peer: Option<combine_sync::PeerDevice> = None;
                    let mut browse_peer: Option<combine_sync::PeerDevice> = None;
                    let mut sync_peer: Option<combine_sync::PeerDevice> = None;

                    for peer in online_peers {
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
                                .size(11.5)
                                .color(TEXT_MAIN),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            if ui.small_button("Browse").clicked() {
                                browse_peer = Some(peer.clone());
                            }
                            if ui
                                .add_enabled(
                                    !self.daemon.sync_running,
                                    egui::Button::new("Sync Δ").small(),
                                )
                                .clicked()
                            {
                                sync_peer = Some(peer.clone());
                            }
                            let testing = self.daemon.peer_probing.contains(&peer.device_id);
                            if ui
                                .add_enabled(
                                    !testing,
                                    egui::Button::new(if testing { "Testing..." } else { "Test" })
                                        .small(),
                                )
                                .clicked()
                            {
                                probe_peer = Some(peer.clone());
                            }
                            let label = if peer.trusted { "Trusted" } else { "Trust" };
                            if ui.small_button(label).clicked() {
                                toggle_trust_for = Some(peer.device_id.clone());
                            }
                        });
                        if let Some(reach) = self.daemon.peer_probes.get(&peer.device_id) {
                            let color = match reach {
                                PeerReachability::Reachable { .. } => ACCENT,
                                PeerReachability::InboundTcpBlockedByFirewall { .. } => WARN,
                                PeerReachability::Offline { .. } => DANGER,
                            };
                            ui.label(
                                RichText::new(format!("   ↳ {}", reach.label()))
                                    .size(11.0)
                                    .color(color),
                            );
                        }
                    }
                    if let Some(peer) = browse_peer {
                        self.daemon.open_remote_browser(peer);
                    }
                    if let Some(peer) = sync_peer {
                        let code = (!self.daemon.remote_browser.pairing_code_input.trim().is_empty())
                            .then(|| self.daemon.remote_browser.pairing_code_input.clone());
                        self.daemon.sync_delta_with_peer_async(&peer, code.as_deref());
                    }
                    if let Some(peer) = probe_peer {
                        self.daemon.probe_peer_async(&peer);
                    }
                    if let Some(id) = toggle_trust_for {
                        self.daemon.toggle_trust(&id);
                    }
                }

                // Saved Trusted Peers (always manageable even when offline)
                let saved_trusted = self.daemon.saved_trusted_peers();
                if !saved_trusted.is_empty() {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Saved Trusted Peers ({})", saved_trusted.len()))
                            .size(11.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    let online_ids: HashSet<&str> =
                        online_peers.iter().map(|p| p.device_id.as_str()).collect();
                    let mut revoke_id: Option<String> = None;
                    let mut set_aa: Option<(String, bool)> = None;

                    for rec in &saved_trusted {
                        let is_online = online_ids.contains(rec.device_id.as_str());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if is_online { "●" } else { "○" })
                                    .color(if is_online { ACCENT } else { TEXT_MUTED }),
                            );
                            let ip_note = if rec.last_seen_ip.is_empty() {
                                String::new()
                            } else {
                                format!(" ({})", rec.last_seen_ip)
                            };
                            let status_tag = if is_online { "online" } else { "offline" };
                            ui.label(
                                RichText::new(format!(
                                    "{}{ip_note} · {status_tag}",
                                    rec.friendly_name
                                ))
                                .size(11.5)
                                .color(if is_online { TEXT_MAIN } else { TEXT_MUTED }),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button(RichText::new("Revoke").color(DANGER))
                                        .clicked()
                                    {
                                        revoke_id = Some(rec.device_id.clone());
                                    }
                                    let mut aa = rec.auto_accept;
                                    if ui.checkbox(&mut aa, "Auto-Accept").changed() {
                                        set_aa = Some((rec.device_id.clone(), aa));
                                    }
                                },
                            );
                        });
                    }

                    if let Some((id, aa)) = set_aa {
                        self.daemon.set_peer_auto_accept(&id, aa);
                    }
                    if let Some(id) = revoke_id {
                        self.daemon.revoke_trust(&id);
                    }
                }
            });
    }

    fn render_diagnostics_card(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Network & Firewall Diagnostics")
                            .size(13.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let running = self.daemon.diagnostics_running;
                        if ui
                            .add_enabled(
                                !running,
                                egui::Button::new(if running {
                                    "Checking..."
                                } else {
                                    "Run Diagnostics"
                                })
                                .small(),
                            )
                            .clicked()
                        {
                            self.daemon.run_diagnostics_async();
                        }
                    });
                });
                ui.add_space(4.0);

                if let Some(ref rep) = self.daemon.last_diagnostics {
                    let ip_summary = if rep.local_ipv4_addrs.is_empty() {
                        "No non-loopback LAN IPv4 detected".to_string()
                    } else {
                        rep.local_ipv4_addrs
                            .iter()
                            .map(|a| {
                                if a.subnet_mask.is_empty() {
                                    a.ipv4.clone()
                                } else {
                                    format!("{} ({})", a.ipv4, a.subnet_mask)
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    status_row(ui, !rep.local_ipv4_addrs.is_empty(), "LAN IPv4:", &ip_summary);
                    status_row(ui, !rep.discovery_port_fallback, "UDP Beacon:", &rep.discovery_status);
                    status_row(ui, rep.tcp_loopback_ok, "TCP Loopback:", &rep.tcp_loopback_status);
                    status_row(
                        ui,
                        rep.firewall.rule_found,
                        "Firewall (read-only):",
                        &format!("{} — {}", rep.firewall.profile_summary, rep.firewall.detail),
                    );
                } else {
                    ui.label(
                        RichText::new("Click 'Run Diagnostics' to inspect LAN IPv4, UDP 47421, TCP loopback, and Windows Firewall rules.")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                }
            });
    }

    fn render_bridge_bus_card(&mut self, ui: &mut egui::Ui) {
        let bus_status = self.daemon.bridge_bus_status();
        let comp_snap = self.daemon.bridge_bus().companion_snapshot();
        let midi_log = self.daemon.bridge_bus_midi_log();
        let mut restart_bus = false;
        let mut update_thresholds = false;
        let mut comp_press: Option<(String, Option<u16>)> = None;

        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("dLive MIDI Pipe · TLT · PTT · Companion")
                            .size(13.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (tlt_bg, tlt_fg) = match bus_status.talk_light {
                            TalkLightState::Off => (Color32::from_rgb(38, 45, 58), TEXT_MUTED),
                            TalkLightState::TalkbackAmber => (WARN, Color32::BLACK),
                            TalkLightState::OnAirRed => (DANGER, Color32::WHITE),
                        };
                        egui::Frame::NONE
                            .fill(tlt_bg)
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("TLT: {}", bus_status.talk_light.badge_text()))
                                        .size(10.5)
                                        .strong()
                                        .color(tlt_fg),
                                );
                            });
                    });
                });
                ui.add_space(4.0);

                // dLive TCP + Pipe summary
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(&mut self.daemon.config.bridge_bus.dlive_enabled, "dLive TCP")
                        .changed()
                    {
                        restart_bus = true;
                    }
                    let host_resp = ui.add_sized(
                        Vec2::new(105.0, 20.0),
                        egui::TextEdit::singleline(&mut self.dlive_host_input),
                    );
                    let port_resp = ui.add_sized(
                        Vec2::new(52.0, 20.0),
                        egui::TextEdit::singleline(&mut self.dlive_port_input),
                    );
                    if host_resp.lost_focus() || port_resp.lost_focus() {
                        let h = self.dlive_host_input.trim().to_string();
                        if !h.is_empty() && h != self.daemon.config.bridge_bus.dlive_host {
                            self.daemon.config.bridge_bus.dlive_host = h;
                            restart_bus = true;
                        }
                        if let Ok(p) = self.dlive_port_input.trim().parse::<u16>() {
                            if p != self.daemon.config.bridge_bus.dlive_port {
                                self.daemon.config.bridge_bus.dlive_port = p;
                                restart_bus = true;
                            }
                        }
                    }
                    let conn_color = if bus_status.dlive_connected { ACCENT } else { TEXT_MUTED };
                    let scene_txt = bus_status
                        .current_scene
                        .map(|s| format!("SCN {s:03}"))
                        .unwrap_or_else(|| "SCN ---".to_string());
                    ui.label(
                        RichText::new(format!(
                            "{} {} · {scene_txt} · TX {} / RX {}",
                            if bus_status.dlive_connected { "●" } else { "○" },
                            if bus_status.dlive_connected { "Online" } else { "Offline" },
                            bus_status.tx_count,
                            bus_status.rx_count
                        ))
                        .size(11.0)
                        .color(conn_color),
                    );
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "MIDI Pipe: {} ({}, {} clients)",
                            bus_status.pipe_name,
                            if bus_status.pipe_active { "listening" } else { "inactive" },
                            bus_status.connected_pipe_clients
                        ))
                        .size(10.5)
                        .color(if bus_status.pipe_active { ACCENT } else { TEXT_MUTED }),
                    );
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Scene:").size(11.0).color(TEXT_MUTED));
                    ui.add_sized(
                        Vec2::new(44.0, 20.0),
                        egui::TextEdit::singleline(&mut self.scene_recall_input),
                    );
                    if ui.small_button("Recall").clicked() {
                        if let Ok(sc) = self.scene_recall_input.trim().parse::<u16>() {
                            let _ = self.daemon.bridge_bus().recall_scene(sc);
                        }
                    }
                    if ui
                        .small_button(if bus_status.talkback_active {
                            "TB: LIVE"
                        } else {
                            "Talkback"
                        })
                        .clicked()
                    {
                        let _ = self.daemon.bridge_bus().toggle_talkback();
                    }
                    let mut on_air = bus_status.on_air_active;
                    if ui.checkbox(&mut on_air, "On Air").changed() {
                        self.daemon.bridge_bus().set_on_air(on_air);
                    }
                });

                ui.separator();

                // Pilot Tone Trigger (PTT)
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(
                            &mut self.daemon.config.bridge_bus.pilot_tone.enabled,
                            "PTT Failover",
                        )
                        .changed()
                    {
                        update_thresholds = true;
                    }
                    let ptt_color = match bus_status.pilot_tone {
                        PilotToneState::Disabled => TEXT_MUTED,
                        PilotToneState::ArmedHealthy { .. } => ACCENT,
                        PilotToneState::DropWarning { .. } => WARN,
                        PilotToneState::FailoverTriggered { .. } => DANGER,
                    };
                    ui.label(
                        RichText::new(bus_status.pilot_tone.display_text())
                            .size(11.0)
                            .color(ptt_color),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Re-Arm").clicked() {
                            self.daemon.bridge_bus().rearm_pilot();
                        }
                        if ui.small_button("Sim Drop").clicked() {
                            self.daemon.bridge_bus().simulate_pilot_drop();
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Tone {:.0} Hz · Thresh {:.0} dBFS · Holdover {} ms · Failover Scene:",
                            self.daemon.config.bridge_bus.pilot_tone.target_freq_hz,
                            self.daemon.config.bridge_bus.pilot_tone.threshold_dbfs,
                            self.daemon.config.bridge_bus.pilot_tone.dropout_holdover_ms,
                        ))
                        .size(10.5)
                        .color(TEXT_MUTED),
                    );
                    let f_resp = ui.add_sized(
                        Vec2::new(40.0, 18.0),
                        egui::TextEdit::singleline(&mut self.failover_scene_input),
                    );
                    if f_resp.lost_focus() {
                        if let Ok(sc) = self.failover_scene_input.trim().parse::<u16>() {
                            if (1..=500).contains(&sc)
                                && sc != self.daemon.config.bridge_bus.pilot_tone.failover_scene
                            {
                                self.daemon.config.bridge_bus.pilot_tone.failover_scene = sc;
                                update_thresholds = true;
                            }
                        }
                    }
                });

                // Companion HTTP & Mobile FOH Web Bus
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(
                            &mut self.daemon.config.bridge_bus.companion_enabled,
                            "Companion & Mobile HTTP",
                        )
                        .changed()
                    {
                        restart_bus = true;
                    }
                    if ui
                        .checkbox(
                            &mut self.daemon.config.bridge_bus.companion_bind_lan,
                            "Bind LAN",
                        )
                        .changed()
                    {
                        restart_bus = true;
                    }
                    let cp_resp = ui.add_sized(
                        Vec2::new(54.0, 20.0),
                        egui::TextEdit::singleline(&mut self.companion_port_input),
                    );
                    if cp_resp.lost_focus() {
                        if let Ok(p) = self.companion_port_input.trim().parse::<u16>() {
                            if p != self.daemon.config.bridge_bus.companion_port {
                                self.daemon.config.bridge_bus.companion_port = p;
                                restart_bus = true;
                            }
                        }
                    }
                    let comp_txt = bus_status
                        .companion_addr
                        .as_deref()
                        .map(|a| format!("http://{a}/mobile (FOH faders + Talk Light + /api/state)"))
                        .unwrap_or_else(|| "Disabled".to_string());
                    ui.label(
                        RichText::new(comp_txt)
                            .size(10.5)
                            .color(if bus_status.companion_addr.is_some() {
                                ACCENT
                            } else {
                                TEXT_MUTED
                            }),
                    );
                });

                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Stream Deck / Companion Buttons (Stage: {} · {:.1} BPM · Preflight: {})",
                        comp_snap.stage_clock_role,
                        comp_snap.stage_clock_bpm,
                        comp_snap.stage_preflight_status
                    ))
                    .size(10.5)
                    .color(TEXT_MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    for btn in &comp_snap.buttons {
                        let fill = if btn.active {
                            Color32::from_rgb(24, 96, 92)
                        } else {
                            Color32::from_rgb(35, 42, 54)
                        };
                        let resp = ui.add(
                            egui::Button::new(
                                RichText::new(&btn.label).size(10.5).color(if btn.active {
                                    TEXT_MAIN
                                } else {
                                    TEXT_MUTED
                                }),
                            )
                            .fill(fill),
                        );
                        if resp.clicked() {
                            comp_press = Some((btn.action.clone(), btn.value));
                        }
                    }
                });

                ui.separator();

                // Console-language MIDI monitor
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("MIDI Monitor ({})", midi_log.len()))
                            .size(11.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.daemon.bridge_bus().clear_midi_log();
                        }
                    });
                });
                if midi_log.is_empty() {
                    ui.label(
                        RichText::new("No MIDI events yet.")
                            .size(10.5)
                            .color(TEXT_MUTED),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("combine_link_midi_monitor")
                        .max_height(96.0)
                        .show(ui, |ui| {
                            for entry in midi_log.iter().rev().take(30) {
                                let dir_color = match entry.direction {
                                    MidiDirection::Tx => ACCENT,
                                    MidiDirection::Rx => WARN,
                                    MidiDirection::System => TEXT_MUTED,
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("[{}]", entry.direction.label()))
                                            .size(10.5)
                                            .strong()
                                            .color(dir_color),
                                    );
                                    ui.label(
                                        RichText::new(&entry.summary)
                                            .size(10.5)
                                            .color(TEXT_MAIN),
                                    );
                                });
                            }
                        });
                }
            });

        if let Some((action, val)) = comp_press {
            if let Err(e) = self.daemon.bridge_bus().press_companion_button(&action, val) {
                self.daemon.last_error = Some(e);
            }
        }
        if restart_bus {
            self.daemon.apply_bridge_bus_config();
        } else if update_thresholds {
            self.daemon.update_bridge_bus_thresholds();
        }
    }

    fn render_remote_browser_card(&mut self, ui: &mut egui::Ui) {
        if self.daemon.remote_browser.peer.is_none() {
            return;
        }
        let mut close_browser = false;
        let mut refresh_catalog = false;
        let mut select_playlist: Option<Option<i64>> = None;
        let mut toggle_uid: Option<String> = None;
        let mut preview_req: Option<(String, String)> = None;
        let mut pull_single: Option<String> = None;
        let mut pull_picked = false;

        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, ACCENT))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                let peer_name = self
                    .daemon
                    .remote_browser
                    .peer
                    .as_ref()
                    .map(|p| format!("{} ({}:{})", p.name, p.addr, p.sync_port))
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Remote Look-and-Copy · {peer_name}"))
                            .size(13.0)
                            .strong()
                            .color(ACCENT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Close").clicked() {
                            close_browser = true;
                        }
                        if ui
                            .add_enabled(
                                !self.daemon.remote_browser.loading,
                                egui::Button::new("Refresh"),
                            )
                            .clicked()
                        {
                            refresh_catalog = true;
                        }
                    });
                });
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("PIN:").size(11.0).color(TEXT_MUTED));
                    ui.add_sized(
                        Vec2::new(66.0, 20.0),
                        egui::TextEdit::singleline(&mut self.daemon.remote_browser.pairing_code_input)
                            .hint_text("6-digit"),
                    );
                    ui.label(RichText::new("Search:").size(11.0).color(TEXT_MUTED));
                    ui.add_sized(
                        Vec2::new(ui.available_width().max(80.0), 20.0),
                        egui::TextEdit::singleline(&mut self.daemon.remote_browser.search_query)
                            .hint_text("Filter title, artist, key..."),
                    );
                });

                if self.daemon.remote_browser.loading {
                    ui.label(
                        RichText::new("Loading read-only remote catalog...")
                            .size(11.0)
                            .color(WARN),
                    );
                }
                if let Some(err) = &self.daemon.remote_browser.error {
                    ui.label(RichText::new(err).size(11.0).color(DANGER));
                } else if let Some(msg) = &self.daemon.remote_browser.status_message {
                    ui.label(RichText::new(msg).size(11.0).color(ACCENT));
                }

                if self.daemon.remote_browser.preview_loading {
                    ui.label(
                        RichText::new("Buffering remote audio preview...")
                            .size(11.0)
                            .color(WARN),
                    );
                } else if let Some(prev) = &self.daemon.remote_browser.preview {
                    ui.label(
                        RichText::new(format!("{} — {}", prev.label, prev.summary))
                            .size(11.0)
                            .color(ACCENT),
                    );
                }

                if let Some(catalog) = &self.daemon.remote_browser.catalog {
                    if !catalog.playlists.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            let all_sel = self.daemon.remote_browser.selected_playlist_id.is_none();
                            if ui.selectable_label(all_sel, format!("All ({})", catalog.total_tracks)).clicked() {
                                select_playlist = Some(None);
                            }
                            for pl in &catalog.playlists {
                                let sel = self.daemon.remote_browser.selected_playlist_id == Some(pl.id);
                                if ui
                                    .selectable_label(sel, format!("{} ({})", pl.name, pl.track_count))
                                    .clicked()
                                {
                                    select_playlist = Some(Some(pl.id));
                                }
                            }
                        });
                    }

                    let q = self.daemon.remote_browser.search_query.trim().to_ascii_lowercase();

                    egui::ScrollArea::vertical()
                        .id_salt("combine_link_remote_catalog")
                        .max_height(136.0)
                        .show(ui, |ui| {
                            let mut shown = 0usize;
                            for tr in &catalog.tracks {
                                if !q.is_empty() {
                                    let hay = format!("{} {} {} {}", tr.title, tr.artist, tr.key, tr.file_name)
                                        .to_ascii_lowercase();
                                    if !hay.contains(&q) {
                                        continue;
                                    }
                                }
                                shown += 1;
                                let checked = self.daemon.remote_browser.picked_uids.contains(&tr.uid_hex);
                                let mut chk = checked;
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut chk, "").changed() {
                                        toggle_uid = Some(tr.uid_hex.clone());
                                    }
                                    let label = if tr.artist.trim().is_empty() {
                                        tr.title.clone()
                                    } else {
                                        format!("{} - {}", tr.artist, tr.title)
                                    };
                                    let meta = format!(
                                        "{} · {} BPM · {}",
                                        label,
                                        tr.bpm.map(|b| format!("{b:.1}")).unwrap_or_else(|| "-".into()),
                                        tr.key
                                    );
                                    ui.label(RichText::new(meta).size(11.0).color(TEXT_MAIN));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("Pull").clicked() {
                                            pull_single = Some(tr.uid_hex.clone());
                                        }
                                        if ui.small_button("Listen").clicked() {
                                            preview_req = Some((tr.uid_hex.clone(), label));
                                        }
                                    });
                                });
                            }
                            if shown == 0 {
                                ui.label(
                                    RichText::new("No remote tracks match the current filter.")
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                );
                            }
                        });

                    let picked_count = self.daemon.remote_browser.picked_uids.len();
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let copy_btn = egui::Button::new(format!("Copy Picked ({picked_count}) → Crate"));
                        if ui
                            .add_enabled(picked_count > 0 && !self.daemon.remote_browser.pulling, copy_btn)
                            .clicked()
                        {
                            pull_picked = true;
                        }
                        if self.daemon.remote_browser.pulling {
                            ui.label(RichText::new("Pulling files...").size(11.0).color(WARN));
                        }
                    });
                }
            });

        if close_browser {
            self.daemon.close_remote_browser();
            return;
        }
        if let Some(pl) = select_playlist {
            self.daemon.remote_browser.selected_playlist_id = pl;
            refresh_catalog = true;
        }
        if refresh_catalog {
            self.daemon.browse_remote_peer_async();
        }
        if let Some(uid) = toggle_uid {
            if !self.daemon.remote_browser.picked_uids.remove(&uid) {
                self.daemon.remote_browser.picked_uids.insert(uid);
            }
        }
        if let Some((uid, label)) = preview_req {
            self.daemon.preview_remote_track_async(&uid, &label);
        }
        if let Some(uid) = pull_single {
            let dest = self.daemon.config.default_dest_dir.clone();
            if let Err(e) = self.daemon.pull_remote_selection_async(
                SyncScope::Tracks,
                Vec::new(),
                vec![uid],
                dest,
            ) {
                self.daemon.remote_browser.error = Some(e);
            }
        } else if pull_picked {
            let uids: Vec<String> = self
                .daemon
                .remote_browser
                .picked_uids
                .iter()
                .cloned()
                .collect();
            let dest = self.daemon.config.default_dest_dir.clone();
            if let Err(e) =
                self.daemon
                    .pull_remote_selection_async(SyncScope::Tracks, Vec::new(), uids, dest)
            {
                self.daemon.remote_browser.error = Some(e);
            }
        }
    }

    fn render_two_way_sync_card(&mut self, ui: &mut egui::Ui) {
        let mut resolve_action: Option<(String, SyncConflictResolution)> = None;

        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Two-Way Metadata Sync & Conflicts")
                            .size(13.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let count = self.daemon.pending_conflicts.len();
                        let badge_col = if count > 0 { WARN } else { ACCENT };
                        ui.label(
                            RichText::new(if count == 1 {
                                "1 conflict".to_string()
                            } else if count > 1 {
                                format!("{count} conflicts")
                            } else {
                                "In sync".to_string()
                            })
                            .size(11.0)
                            .strong()
                            .color(badge_col),
                        );
                    });
                });
                ui.add_space(4.0);

                let has_conflicts = !self.daemon.pending_conflicts.is_empty();
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(if has_conflicts {
                            "Policy (paused — resolve conflicts):"
                        } else {
                            "Policy:"
                        })
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                    if has_conflicts {
                        status_pill(ui, "Manual Resolution Active", WARN);
                    } else {
                        for (pol, lbl) in [
                            (SyncDeltaPolicy::LastWriteWins, "Last Write Wins"),
                            (SyncDeltaPolicy::MasterWins, "Master Wins"),
                            (SyncDeltaPolicy::FlagManual, "Manual Review"),
                        ] {
                            let sel = self.daemon.sync_policy == pol;
                            if ui.selectable_label(sel, lbl).clicked() {
                                self.daemon.sync_policy = pol;
                            }
                        }
                    }
                });

                if let Some(status) = &self.daemon.last_sync_status {
                    ui.label(
                        RichText::new(status)
                            .size(11.0)
                            .color(if self.daemon.sync_running { WARN } else { ACCENT }),
                    );
                }
                if let Some(rep) = &self.daemon.last_sync_report {
                    ui.label(
                        RichText::new(format!(
                            "Delta rev {} · matched {} SHA / {} UID · {} fields · {} cues",
                            rep.db_rev,
                            rep.tracks_matched_by_sha256,
                            rep.tracks_matched_by_uid,
                            rep.fields_merged,
                            rep.cues_merged
                        ))
                        .size(10.5)
                        .color(TEXT_MUTED),
                    );
                }

                if self.daemon.pending_conflicts.is_empty() {
                    ui.label(
                        RichText::new("No unresolved field conflicts.")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("combine_link_sync_conflicts")
                        .max_height(130.0)
                        .show(ui, |ui| {
                            for c in &self.daemon.pending_conflicts {
                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(33, 39, 50))
                                    .stroke(egui::Stroke::new(1.0, WARN))
                                    .corner_radius(6.0)
                                    .inner_margin(6.0)
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {:?} field",
                                                c.track_label, c.field
                                            ))
                                            .size(11.5)
                                            .strong()
                                            .color(TEXT_MAIN),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "Local ({}): {}  vs  Remote ({}): {}",
                                                c.local_origin.machine_name,
                                                format_sync_field_value(&c.local_value),
                                                c.remote_origin.machine_name,
                                                format_sync_field_value(&c.remote_value),
                                            ))
                                            .size(10.5)
                                            .color(TEXT_MUTED),
                                        );
                                        ui.horizontal(|ui| {
                                            if ui.small_button("Keep Local").clicked() {
                                                resolve_action = Some((
                                                    c.conflict_id.clone(),
                                                    SyncConflictResolution::KeepLocal,
                                                ));
                                            }
                                            if ui.small_button("Keep Remote").clicked() {
                                                resolve_action = Some((
                                                    c.conflict_id.clone(),
                                                    SyncConflictResolution::KeepRemote,
                                                ));
                                            }
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        });
                }
            });

        if let Some((cid, resolution)) = resolve_action {
            let _ = self.daemon.resolve_sync_conflict(&cid, resolution);
        }
    }

    fn render_stage_link_card(&mut self, ui: &mut egui::Ui) {
        let clk_st = self.daemon.stage_clock_status();
        let aud_st = self.daemon.stage_audio_stats();
        let ws_st = self.daemon.ws_guest().map(|w| w.state());
        let ws_reqs = self
            .daemon
            .ws_guest()
            .map(|w| w.pending_guest_requests().len())
            .unwrap_or(0);
        let mut apply_stage = false;
        let mut run_preflight = false;
        let mut new_role: Option<String> = None;

        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Stage Link · Clock, Audio & Guest QR")
                            .size(13.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let pf_btn = egui::Button::new(if self.daemon.stage_preflight_running {
                            "Checking..."
                        } else {
                            "Run Preflight"
                        });
                        if ui
                            .add_enabled(!self.daemon.stage_preflight_running, pf_btn)
                            .clicked()
                        {
                            run_preflight = true;
                        }
                    });
                });
                ui.add_space(4.0);

                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(
                            &mut self.daemon.config.stage_link.clock_enabled,
                            "Network Beat Clock",
                        )
                        .changed()
                    {
                        apply_stage = true;
                    }
                    for role in ["Watch", "Dj", "Master"] {
                        let sel = self.daemon.config.stage_link.clock_role == role;
                        if ui.selectable_label(sel, role).clicked() && !sel {
                            new_role = Some(role.to_string());
                        }
                    }
                });
                ui.label(
                    RichText::new(if clk_st.running {
                        format!(
                            "Clock: {:.1} BPM · phase {:.2} · DJs {}/{} · {} peers · drift {:.1} ppm · jitter {:.0} us · err {:.2} ms",
                            clk_st.bpm,
                            clk_st.phase,
                            clk_st.active_dj_count,
                            clk_st.max_djs,
                            clk_st.peer_count,
                            clk_st.drift_ppm,
                            clk_st.jitter_us,
                            clk_st.phase_err_ms
                        )
                    } else {
                        "Clock: Standby (off until enabled)".to_string()
                    })
                    .size(11.0)
                    .color(if clk_st.running { ACCENT } else { TEXT_MUTED }),
                );
                if clk_st.master_conflict {
                    ui.label(
                        RichText::new(format!(
                            "Role Negotiation Alert: {}",
                            clk_st.role_negotiation_note
                        ))
                        .size(11.0)
                        .strong()
                        .color(WARN),
                    );
                } else if !clk_st.role_negotiation_note.is_empty() {
                    ui.label(
                        RichText::new(&clk_st.role_negotiation_note)
                            .size(10.5)
                            .color(TEXT_MUTED),
                    );
                }

                if let Some(pf) = &self.daemon.last_stage_preflight {
                    let pf_color = match pf.overall_status.as_str() {
                        "PASS" => ACCENT,
                        "DEGRADED" => WARN,
                        _ => DANGER,
                    };
                    ui.label(
                        RichText::new(format!(
                            "Preflight [{}]: {} (RTT {:.0} us · jitter {:.0} us · multicast {})",
                            pf.overall_status,
                            pf.summary,
                            pf.measured_rtt_us,
                            pf.measured_jitter_us,
                            if pf.multicast_reachable { "OK" } else { "unicast-only" }
                        ))
                        .size(10.5)
                        .color(pf_color),
                    );
                }

                ui.separator();

                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(
                            &mut self.daemon.config.stage_link.stage_audio_enabled,
                            "Wired Stage Audio",
                        )
                        .changed()
                    {
                        apply_stage = true;
                    }
                    let mut delay = self.daemon.config.stage_link.jitter_buffer_ms;
                    ui.label(RichText::new("Buffer:").size(11.0).color(TEXT_MUTED));
                    if ui
                        .add(egui::Slider::new(&mut delay, 1.0..=20.0).suffix(" ms"))
                        .changed()
                    {
                        self.daemon.set_stage_audio_delay_ms(delay);
                    }
                });
                ui.label(
                    RichText::new(if self.daemon.stage_audio_addr().is_some() {
                        format!(
                            "Audio: {} Hz {}ch · fill {:.1} ms · rx {} · jitter {:.0} us · underruns {}",
                            aud_st.sample_rate,
                            aud_st.channels,
                            aud_st.buffer_fill_ms,
                            aud_st.packets_received,
                            aud_st.jitter_us,
                            aud_st.underruns
                        )
                    } else {
                        "Audio: Standby (off until enabled)".to_string()
                    })
                    .size(11.0)
                    .color(if self.daemon.stage_audio_addr().is_some() {
                        ACCENT
                    } else {
                        TEXT_MUTED
                    }),
                );

                ui.separator();

                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(
                            &mut self.daemon.config.stage_link.guest_ws_enabled,
                            "Guest QR WebSocket",
                        )
                        .changed()
                    {
                        apply_stage = true;
                    }
                    let ws_txt = match ws_st {
                        Some(st) if st.listening => format!(
                            "http://127.0.0.1:{}/ ({} clients · {} requests · token-gated)",
                            st.port, st.connected_clients, ws_reqs
                        ),
                        _ => "Standby (token-gated off until enabled)".to_string(),
                    };
                    ui.label(
                        RichText::new(ws_txt)
                            .size(11.0)
                            .color(if ws_st.map(|s| s.listening).unwrap_or(false) {
                                ACCENT
                            } else {
                                TEXT_MUTED
                            }),
                    );
                });
            });

        if run_preflight {
            self.daemon.run_stage_link_preflight_async();
        }
        if let Some(role) = new_role {
            self.daemon.set_stage_clock_role(parse_audiolink_role(&role));
        } else if apply_stage {
            self.daemon.apply_stage_link_settings();
        }
    }

    fn render_prolink_card(&mut self, ui: &mut egui::Ui) {
        let pl_st = self.daemon.prolink_status();
        let mut toggle_changed = false;

        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Pro DJ Link · Pioneer UDP (50000–50002)")
                            .size(13.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (badge_text, badge_col) = if pl_st.locked {
                            (format!("● LOCKED {:.2} BPM", pl_st.locked_bpm), ACCENT)
                        } else if pl_st.running {
                            ("● LISTENING".to_string(), WARN)
                        } else {
                            ("○ STANDBY".to_string(), TEXT_MUTED)
                        };
                        ui.label(
                            RichText::new(badge_text)
                                .size(10.5)
                                .strong()
                                .color(badge_col),
                        );
                    });
                });
                ui.add_space(4.0);

                let mut new_prolink_role: Option<ProlinkRole> = None;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(
                            &mut self.daemon.config.stage_link.prolink_enabled,
                            "Pro DJ Link",
                        )
                        .changed()
                    {
                        toggle_changed = true;
                    }
                    for (role_val, lbl) in [
                        (ProlinkRole::Follower, "Follower"),
                        (ProlinkRole::Auto, "Auto"),
                        (ProlinkRole::Leader, "Leader"),
                    ] {
                        let sel = pl_st.role == role_val;
                        if ui.selectable_label(sel, lbl).clicked() && !sel {
                            new_prolink_role = Some(role_val);
                        }
                    }
                    let summary = if pl_st.is_acting_master {
                        format!(
                            "Leader P{} · {:.2} BPM · Beat #{} ({}/4) · TX {}/{}",
                            pl_st.master_player.unwrap_or(5),
                            pl_st.locked_bpm,
                            pl_st.beat_count,
                            pl_st.beat_within_bar.clamp(1, 4),
                            pl_st.beat_tx,
                            pl_st.status_tx
                        )
                    } else if pl_st.locked {
                        format!(
                            "Master P{} ({}) · Beat #{} · {}/4 · phase {:.2}",
                            pl_st.master_player.unwrap_or(1),
                            pl_st.master_device_name.as_deref().unwrap_or("CDJ"),
                            pl_st.beat_count,
                            pl_st.beat_within_bar.clamp(1, 4),
                            pl_st.phase
                        )
                    } else if pl_st.running {
                        format!(
                            "Listening on UDP {}/{}/{} (0 players)",
                            self.daemon.config.stage_link.prolink_keepalive_port,
                            self.daemon.config.stage_link.prolink_beat_port,
                            self.daemon.config.stage_link.prolink_status_port
                        )
                    } else {
                        "Standby (off until enabled)".to_string()
                    };
                    ui.label(
                        RichText::new(summary)
                            .size(11.0)
                            .color(if pl_st.locked { ACCENT } else { TEXT_MUTED }),
                    );
                });
                if let Some(r) = new_prolink_role {
                    self.daemon.set_prolink_role(r);
                }

                if !pl_st.peers.is_empty() {
                    ui.add_space(4.0);
                    for peer in &pl_st.peers {
                        ui.horizontal(|ui| {
                            let dot_col = if peer.is_master { ACCENT } else { TEXT_MUTED };
                            ui.label(RichText::new("●").color(dot_col));
                            ui.label(
                                RichText::new(format!(
                                    "P{} {} · {:.2} BPM ({:+.1}%) · Beat #{} ({}/4)",
                                    peer.player_number,
                                    if peer.device_name.is_empty() {
                                        "CDJ"
                                    } else {
                                        &peer.device_name
                                    },
                                    peer.effective_bpm(),
                                    peer.pitch,
                                    peer.beat_count,
                                    peer.beat_within_bar.clamp(1, 4)
                                ))
                                .size(11.0)
                                .color(TEXT_MAIN),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if peer.on_air {
                                        ui.label(
                                            RichText::new("ON AIR")
                                                .size(10.0)
                                                .strong()
                                                .color(DANGER),
                                        );
                                    }
                                    if peer.is_master {
                                        ui.label(
                                            RichText::new("MASTER")
                                                .size(10.0)
                                                .strong()
                                                .color(ACCENT),
                                        );
                                    }
                                },
                            );
                        });
                    }
                }
            });

        if toggle_changed {
            self.daemon.apply_stage_link_settings();
        }
    }

    fn render_pinned_header(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        online_count: usize,
        pending_count: usize,
    ) {
        let bus_status = self.daemon.bridge_bus_status();
        let pl_st = self.daemon.prolink_status();
        let conflict_count = self.daemon.pending_conflicts.len();
        let active_transfer = self.daemon.active_transfer_banner().is_some();

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Combine Link")
                    .size(17.5)
                    .strong()
                    .color(TEXT_MAIN),
            );
            ui.label(
                RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(TEXT_MUTED),
            );
            ui.label(RichText::new("● Online").size(11.5).color(ACCENT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Hide").clicked() {
                    self.hide_window(ctx);
                }
                let port = self
                    .daemon
                    .sync_addr()
                    .map(|a| a.port())
                    .unwrap_or(self.daemon.config.transfer_port);
                ui.label(
                    RichText::new(format!("{} · :{port}", self.daemon.config.device_name))
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            status_pill(
                ui,
                &format!("LAN: {online_count}"),
                if online_count > 0 { ACCENT } else { TEXT_MUTED },
            );
            let (tx_txt, tx_col) = if pending_count > 0 {
                (format!("{pending_count} Pending"), WARN)
            } else if active_transfer {
                ("Transferring".to_string(), ACCENT)
            } else {
                ("Transfers Idle".to_string(), TEXT_MUTED)
            };
            status_pill(ui, &tx_txt, tx_col);
            status_pill(
                ui,
                &if conflict_count == 1 {
                    "1 Conflict".to_string()
                } else if conflict_count > 1 {
                    format!("{conflict_count} Conflicts")
                } else {
                    "Sync OK".to_string()
                },
                if conflict_count > 0 { WARN } else { ACCENT },
            );
            status_pill(
                ui,
                if bus_status.dlive_connected {
                    "dLive Online"
                } else if bus_status.pipe_active {
                    "Pipe Ready"
                } else {
                    "dLive Standby"
                },
                if bus_status.dlive_connected {
                    ACCENT
                } else {
                    TEXT_MUTED
                },
            );
            let (pl_txt, pl_col) = if pl_st.locked {
                (format!("ProDJ {:.1} BPM", pl_st.locked_bpm), ACCENT)
            } else if pl_st.running {
                ("ProDJ Listen".to_string(), WARN)
            } else {
                ("ProDJ Off".to_string(), TEXT_MUTED)
            };
            status_pill(ui, &pl_txt, pl_col);
            let pin_masked = if self.show_pin {
                format!("PIN {}", self.daemon.config.local_pairing_code)
            } else {
                "PIN ••••••".to_string()
            };
            status_pill(ui, &pin_masked, ACCENT);
            if ui
                .small_button(if self.show_pin { "Hide PIN" } else { "Show PIN" })
                .clicked()
            {
                self.show_pin = !self.show_pin;
            }
            let recently_copied = self
                .pin_copied_at
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2));
            if ui
                .small_button(if recently_copied { "Copied!" } else { "Copy PIN" })
                .clicked()
            {
                ctx.copy_text(self.daemon.config.local_pairing_code.clone());
                self.pin_copied_at = Some(std::time::Instant::now());
            }
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for tab in LinkTab::ALL {
                let selected = self.active_tab == tab;
                let label = if tab == LinkTab::DevicesAndTransfers && pending_count > 0 {
                    format!("{} ({pending_count})", tab.label())
                } else {
                    tab.label().to_string()
                };
                let fill = if selected {
                    Color32::from_rgb(24, 52, 58)
                } else {
                    BG_CARD
                };
                let stroke = if selected {
                    egui::Stroke::new(1.2, ACCENT)
                } else {
                    egui::Stroke::new(1.0, BORDER)
                };
                let text_col = if selected { TEXT_MAIN } else { TEXT_MUTED };
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(12.0)
                        .strong()
                        .color(text_col),
                )
                .fill(fill)
                .stroke(stroke)
                .corner_radius(6.0);
                if ui.add(btn).clicked() {
                    self.active_tab = tab;
                }
            }
        });
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
    }

    fn render_pairing_and_device_card(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Pairing & Device Folder")
                            .size(13.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Regenerate").clicked() {
                            self.daemon.regenerate_pairing_code();
                            self.pin_copied_at = None;
                        }
                        if ui
                            .small_button(if self.show_pin { "Hide" } else { "Show" })
                            .clicked()
                        {
                            self.show_pin = !self.show_pin;
                        }
                        let pin_text = if self.show_pin {
                            self.daemon.config.local_pairing_code.as_str()
                        } else {
                            "••••••"
                        };
                        ui.label(
                            RichText::new(pin_text)
                                .size(13.0)
                                .strong()
                                .color(ACCENT),
                        );
                        ui.label(
                            RichText::new("Code:")
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    });
                });
                ui.add_space(4.0);
                let mut req_code = self.daemon.config.require_pairing_code_for_untrusted;
                if ui
                    .checkbox(&mut req_code, "Require pairing code for untrusted peers")
                    .changed()
                {
                    self.daemon.set_require_pairing_code_for_untrusted(req_code);
                }

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Device Name:")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    let dev_w = (ui.available_width() - 96.0).clamp(110.0, 220.0);
                    let dev_resp = ui.add_sized(
                        Vec2::new(dev_w, 22.0),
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
                ui.add(
                    egui::Label::new(
                        RichText::new("Incoming Folder:")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    )
                    .wrap_mode(egui::TextWrapMode::Extend),
                );
                ui.horizontal(|ui| {
                    let folder_w = (ui.available_width() - 134.0).max(80.0);
                    let folder_resp = ui.add_sized(
                        Vec2::new(folder_w, 24.0),
                        egui::TextEdit::singleline(&mut self.default_folder_input),
                    )
                    .on_hover_text(&self.default_folder_input);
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
                    if ui.small_button("Browse...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.default_folder_input = dir.display().to_string();
                            self.daemon.set_default_dest_dir(dir);
                        }
                    }
                    if ui.small_button("Open").clicked() {
                        Self::open_folder_in_explorer(&self.daemon.config.default_dest_dir);
                    }
                });
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new("Crate DB:")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    )
                    .wrap_mode(egui::TextWrapMode::Extend),
                );
                ui.horizontal(|ui| {
                    let mut db_display = self.daemon.config.library_db_path.display().to_string();
                    let db_w = (ui.available_width() - 84.0).max(80.0);
                    ui.add_sized(
                        Vec2::new(db_w, 24.0),
                        egui::TextEdit::singleline(&mut db_display),
                    )
                    .on_hover_text(self.daemon.config.library_db_path.display().to_string());
                    if ui.small_button("Pick DB...").clicked() {
                        if let Some(db_file) = rfd::FileDialog::new()
                            .add_filter("SQLite DB", &["db"])
                            .pick_file()
                        {
                            self.daemon.set_library_db_path(db_file);
                        }
                    }
                });
            });
    }

    fn render_transfers_card(&mut self, ui: &mut egui::Ui) {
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
                    for act in self.daemon.activities.iter().take(6) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}: {}",
                                    act.sender_name,
                                    act.banner_text()
                                ))
                                .size(11.5)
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
    }

    fn render_suite_connectivity_card(
        &mut self,
        ui: &mut egui::Ui,
        online_peers: &[combine_sync::PeerDevice],
        snap: &crate::connectivity::LiveConnectivitySnapshot,
    ) {
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Suite Connectivity & Bridges")
                            .size(13.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Probe Now").clicked() {
                            self.daemon.probe_connectivity_now();
                        }
                    });
                });
                ui.add_space(4.0);

                let mut dirty = false;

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

                ui.horizontal_wrapped(|ui| {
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

                ui.horizontal_wrapped(|ui| {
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

                ui.horizontal_wrapped(|ui| {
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

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Clock Role:").size(11.0).color(TEXT_MUTED));
                    for role in ["Watch", "Dj", "Master"] {
                        let selected = self.daemon.config.bridge.clock_role == role;
                        if ui.selectable_label(selected, role).clicked() && !selected {
                            self.daemon.config.bridge.clock_role = role.to_string();
                            dirty = true;
                        }
                    }
                });

                ui.horizontal_wrapped(|ui| {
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

                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Assist Endpoint:")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                    let assist_resp = ui.add_sized(
                        Vec2::new(150.0, 20.0),
                        egui::TextEdit::singleline(&mut self.assist_endpoint_input),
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
    }

    fn render_diagnostics_actions_card(&mut self, ui: &mut egui::Ui) {
        let midi_log = self.daemon.bridge_bus_midi_log();
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Probe Actions & Config Log")
                        .size(13.0)
                        .strong()
                        .color(TEXT_MAIN),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !self.daemon.diagnostics_running,
                            egui::Button::new("Run Network Check").small(),
                        )
                        .clicked()
                    {
                        self.daemon.run_diagnostics_async();
                    }
                    if ui.small_button("Probe Suite Now").clicked() {
                        self.daemon.probe_connectivity_now();
                    }
                    if ui
                        .add_enabled(
                            !self.daemon.stage_preflight_running,
                            egui::Button::new("Run Stage Preflight").small(),
                        )
                        .clicked()
                    {
                        self.daemon.run_stage_link_preflight_async();
                    }
                    if ui.small_button("Open Incoming").clicked() {
                        Self::open_folder_in_explorer(&self.daemon.config.default_dest_dir);
                    }
                    if ui.small_button("Clear MIDI Log").clicked() {
                        self.daemon.bridge_bus().clear_midi_log();
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Config: {}", self.daemon.config_path.display()))
                        .size(10.5)
                        .color(TEXT_MUTED),
                );
                ui.label(
                    RichText::new(format!(
                        "Crate DB: {}",
                        self.daemon.config.library_db_path.display()
                    ))
                    .size(10.5)
                    .color(TEXT_MUTED),
                );
                if let Some(err) = &self.daemon.last_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("Last Error: {err}")).size(11.0).color(DANGER));
                }
                if !midi_log.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Recent Bridge Bus Log ({})", midi_log.len()))
                            .size(11.0)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    for entry in midi_log.iter().rev().take(6) {
                        ui.label(
                            RichText::new(format!("[{}] {}", entry.direction.label(), entry.summary))
                                .size(10.5)
                                .color(TEXT_MAIN),
                        );
                    }
                }
            });
    }

    fn render_devices_and_transfers_tab(
        &mut self,
        ui: &mut egui::Ui,
        online_peers: &[combine_sync::PeerDevice],
    ) {
        self.render_pending_push_prompt(ui);
        self.render_pending_pull_offers(ui);

        if uses_two_column_layout(ui.available_width()) {
            ui.columns(2, |cols| {
                self.render_pairing_and_device_card(&mut cols[0]);
                cols[0].add_space(8.0);
                self.render_lan_and_trusted_peers(&mut cols[0], online_peers);
                if self.daemon.remote_browser.peer.is_some() {
                    cols[0].add_space(8.0);
                    self.render_remote_browser_card(&mut cols[0]);
                }

                self.render_two_way_sync_card(&mut cols[1]);
                cols[1].add_space(8.0);
                self.render_transfers_card(&mut cols[1]);
            });
        } else {
            self.render_pairing_and_device_card(ui);
            ui.add_space(8.0);
            self.render_lan_and_trusted_peers(ui, online_peers);
            if self.daemon.remote_browser.peer.is_some() {
                ui.add_space(8.0);
                self.render_remote_browser_card(ui);
            }
            ui.add_space(8.0);
            self.render_two_way_sync_card(ui);
            ui.add_space(8.0);
            self.render_transfers_card(ui);
        }
    }

    fn render_stage_bridges_tab(&mut self, ui: &mut egui::Ui) {
        if uses_two_column_layout(ui.available_width()) {
            ui.columns(2, |cols| {
                self.render_bridge_bus_card(&mut cols[0]);
                self.render_prolink_card(&mut cols[1]);
                cols[1].add_space(8.0);
                self.render_stage_link_card(&mut cols[1]);
            });
        } else {
            self.render_bridge_bus_card(ui);
            ui.add_space(8.0);
            self.render_prolink_card(ui);
            ui.add_space(8.0);
            self.render_stage_link_card(ui);
        }
    }

    fn render_diagnostics_tab(
        &mut self,
        ui: &mut egui::Ui,
        online_peers: &[combine_sync::PeerDevice],
        snap: &crate::connectivity::LiveConnectivitySnapshot,
    ) {
        if uses_two_column_layout(ui.available_width()) {
            ui.columns(2, |cols| {
                self.render_diagnostics_card(&mut cols[0]);
                cols[0].add_space(8.0);
                self.render_diagnostics_actions_card(&mut cols[0]);
                self.render_suite_connectivity_card(&mut cols[1], online_peers, snap);
            });
        } else {
            self.render_diagnostics_card(ui);
            ui.add_space(8.0);
            self.render_suite_connectivity_card(ui, online_peers, snap);
            ui.add_space(8.0);
            self.render_diagnostics_actions_card(ui);
        }
    }
}

fn format_sync_field_value(val: &SyncFieldValue) -> String {
    match val {
        SyncFieldValue::Text(s) => format!("\"{s}\""),
        SyncFieldValue::OptInt(Some(v)) => v.to_string(),
        SyncFieldValue::OptInt(None) => "<none>".to_string(),
        SyncFieldValue::OptFloat(Some(v)) => format!("{v:.2}"),
        SyncFieldValue::OptFloat(None) => "<none>".to_string(),
        SyncFieldValue::Grid(Some(g)) => format!("{:.2} BPM (off {:.1}ms)", g.bpm, g.offset_ms),
        SyncFieldValue::Grid(None) => "<no grid>".to_string(),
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
        let pending_count =
            self.daemon.pending_prompts.len() + self.daemon.pending_pull_offers.len();
        let auto_accept = self.daemon.config.auto_accept_trusted;
        let bridge_short = self.daemon.bridge_summary_short();

        if let Some(tray) = &mut self.tray {
            tray.sync_state_with_bridge(
                online_peers.len(),
                pending_count,
                active_banner.as_deref(),
                auto_accept,
                &bridge_short,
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
            .frame(egui::Frame::NONE.fill(BG_MAIN).inner_margin(12.0))
            .show(ui, |ui| {
                self.render_pinned_header(ui, &ctx, online_peers.len(), pending_count);
                self.render_transfer_toast(ui);

                egui::ScrollArea::vertical()
                    .id_salt(("combine_link_tab_scroll", self.active_tab as u8))
                    .show(ui, |ui| {
                        match self.active_tab {
                            LinkTab::DevicesAndTransfers => {
                                self.render_devices_and_transfers_tab(ui, &online_peers);
                            }
                            LinkTab::StageBridges => {
                                self.render_stage_bridges_tab(ui);
                            }
                            LinkTab::Diagnostics => {
                                self.render_diagnostics_tab(ui, &online_peers, &snap);
                            }
                        }

                        if let Some(err) = &self.daemon.last_error {
                            ui.add_space(6.0);
                            ui.label(RichText::new(err).size(11.5).color(DANGER));
                        }
                    });
            });

        self.step_screenshot(&ctx);
    }
}

impl CombineLinkApp {
    fn render_transfer_toast(&mut self, ui: &mut egui::Ui) {
        let toast_item = self.daemon.activities.iter().find(|a| {
            !self.daemon.dismissed_toast_ids.contains(&a.transfer_id)
                && matches!(
                    a.status,
                    TransferStatus::Receiving { .. } | TransferStatus::Completed { .. }
                )
        });
        let Some(item) = toast_item.cloned() else {
            return;
        };

        let mut dismiss_id: Option<String> = None;
        let mut open_dir: Option<PathBuf> = None;
        let is_receiving = matches!(item.status, TransferStatus::Receiving { .. });
        let border_col = if is_receiving { WARN } else { ACCENT };
        let fill_col = if is_receiving {
            Color32::from_rgb(35, 32, 22)
        } else {
            Color32::from_rgb(18, 42, 42)
        };

        egui::Frame::NONE
            .fill(fill_col)
            .stroke(egui::Stroke::new(1.1, border_col))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let badge = if is_receiving { "SYNCING" } else { "READY" };
                    ui.label(RichText::new(badge).size(10.5).strong().color(border_col));
                    let ipc_note = if !is_receiving {
                        if let Some(sig) = &self.daemon.last_ipc_refresh {
                            format!(" · SQLite rev {} IPC notified", sig.db_rev)
                        } else {
                            " · SQLite IPC notified".to_string()
                        }
                    } else {
                        String::new()
                    };
                    ui.label(
                        RichText::new(format!("{}: {}{}", item.sender_name, item.banner_text(), ipc_note))
                            .size(11.5)
                            .color(TEXT_MAIN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !is_receiving && ui.small_button("Dismiss").clicked() {
                            dismiss_id = Some(item.transfer_id.clone());
                        }
                        if let TransferStatus::Completed { ref dest_dir, .. } = item.status {
                            if ui.small_button("Open Folder").clicked() {
                                open_dir = Some(dest_dir.clone());
                            }
                        }
                    });
                });
                if let TransferStatus::Receiving {
                    completed_files,
                    total_files,
                    ..
                } = item.status
                {
                    let frac = if total_files == 0 {
                        1.0
                    } else {
                        completed_files as f32 / total_files as f32
                    };
                    ui.add(egui::ProgressBar::new(frac).desired_width(f32::INFINITY));
                }
            });
        ui.add_space(6.0);

        if let Some(id) = dismiss_id {
            self.daemon.dismissed_toast_ids.insert(id);
        }
        if let Some(dir) = open_dir {
            Self::open_folder_in_explorer(&dir);
        }
    }
}

fn status_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .fill(Color32::from_rgb(22, 27, 35))
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(5.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        });
}

fn status_row(ui: &mut egui::Ui, active: bool, label: &str, value: &str) {
    ui.horizontal_wrapped(|ui| {
        let dot_color = if active { ACCENT } else { WARN };
        ui.label(RichText::new(if active { "●" } else { "○" }).color(dot_color));
        ui.label(RichText::new(label).size(11.5).color(TEXT_MUTED));
        ui.label(RichText::new(value).size(11.5).color(TEXT_MAIN));
    });
}

#[cfg(test)]
mod tests {
    use super::{compute_popover_outer_position, uses_two_column_layout, LinkTab, TWO_COLUMN_MIN_WIDTH};

    #[test]
    fn popover_anchors_cleanly_to_bottom_right_work_area() {
        let pos = compute_popover_outer_position([0.0, 0.0], [1920.0, 1032.0], [480.0, 660.0], 12.0);
        assert_eq!(pos, [1428.0, 360.0]);

        // Small screen clamps safely to work_area_min
        let small = compute_popover_outer_position([0.0, 0.0], [400.0, 500.0], [480.0, 660.0], 12.0);
        assert_eq!(small, [0.0, 0.0]);
    }

    #[test]
    fn link_tabs_and_responsive_breakpoint_match_spec() {
        let labels: Vec<&str> = LinkTab::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(
            labels,
            vec!["Devices & Transfers", "Stage Bridges", "Diagnostics"]
        );
        assert!(!uses_two_column_layout(400.0));
        assert!(!uses_two_column_layout(TWO_COLUMN_MIN_WIDTH - 1.0));
        assert!(uses_two_column_layout(TWO_COLUMN_MIN_WIDTH));
        assert!(uses_two_column_layout(820.0));
    }
}
