//! NB-010: Read-only remote peer library browser (`OTHER DEVICES` sidebar section and main view).
//! Polls local `Combine Link` (`http://127.0.0.1:47422/v1/peers`) asynchronously, queries remote peers via
//! `GET /v1/library/browse`, and lets users pull selected tracks or playlists cleanly via `POST /v1/library/offer`
//! + `pull_from_sender_offer` into their local incoming folder & library DB.

use super::CrateApp;
use crate::theme;
use combine_sync::{
    default_device_id, default_device_name, fetch_remote_library, format_bytes,
    pull_from_sender_offer, request_remote_pull_offer, LibraryBrowseResponse,
    LibraryPullOfferRequest, PeerDevice, PullOfferOptions, SyncError, SyncScope,
    DEFAULT_TRANSFER_PORT,
};
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeSet;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Instant;

#[derive(Default)]
pub struct RemoteDevicesState {
    pub peers: Vec<PeerDevice>,
    last_peer_poll: Option<Instant>,
    peers_rx: Option<Receiver<Vec<PeerDevice>>>,

    pub active_peer: Option<PeerDevice>,
    pub pairing_code: String,
    pub pairing_required: bool,
    pub search: String,
    pub playlist_id: Option<i64>,
    pub catalog: Option<LibraryBrowseResponse>,
    pub error: Option<String>,
    pub picked_uids: BTreeSet<String>,

    browse_rx: Option<Receiver<Result<LibraryBrowseResponse, SyncError>>>,
    pull_rx: Option<Receiver<Result<String, String>>>,
    pub pull_status: Option<String>,
}

impl RemoteDevicesState {
    pub fn is_browsing(&self) -> bool {
        self.active_peer.is_some()
    }

    pub fn close_browser(&mut self) {
        self.active_peer = None;
        self.catalog = None;
        self.error = None;
        self.picked_uids.clear();
        self.playlist_id = None;
        self.pairing_required = false;
    }

    pub fn poll_background(&mut self, ctx: &egui::Context, allow_network: bool) {
        if let Some(rx) = self.peers_rx.take() {
            match rx.try_recv() {
                Ok(list) => {
                    self.peers = list;
                    self.last_peer_poll = Some(Instant::now());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.peers_rx = Some(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }

        if allow_network
            && self.peers_rx.is_none()
            && self
                .last_peer_poll
                .map_or(true, |t| t.elapsed() >= std::time::Duration::from_secs(4))
        {
            self.last_peer_poll = Some(Instant::now());
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx_bg = ctx.clone();
            std::thread::spawn(move || {
                let mut list = fetch_local_link_peers();
                for lp in crate::lan_peers::discovered_peers() {
                    if !list.iter().any(|p| p.addr == lp.addr || p.name == lp.name) {
                        list.push(PeerDevice {
                            device_id: format!("lan-{}", lp.addr),
                            name: lp.name,
                            apps: vec!["Crate".to_string()],
                            addr: lp.addr,
                            sync_port: DEFAULT_TRANSFER_PORT,
                            protocol_version: 1,
                            track_count: lp.tracks,
                            last_seen_ms: 0,
                            online: lp.online,
                            trusted: false,
                            pairing_code: None,
                        });
                    }
                }
                let _ = tx.send(list);
                ctx_bg.request_repaint();
            });
            self.peers_rx = Some(rx);
        }

        if let Some(rx) = self.browse_rx.take() {
            match rx.try_recv() {
                Ok(Ok(cat)) => {
                    self.pairing_required = false;
                    self.error = cat.error.clone();
                    self.catalog = Some(cat);
                }
                Ok(Err(SyncError::Declined(reason))) => {
                    self.pairing_required = true;
                    self.error = Some(reason);
                }
                Ok(Err(e)) => {
                    self.error = Some(e.to_string());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.browse_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }

        if let Some(rx) = self.pull_rx.take() {
            match rx.try_recv() {
                Ok(Ok(msg)) => {
                    self.pull_status = Some(msg);
                    self.picked_uids.clear();
                }
                Ok(Err(err)) => {
                    self.pull_status = Some(format!("Pull failed: {err}"));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.pull_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(120));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
    }

    pub fn open_peer(&mut self, peer: PeerDevice, ctx: &egui::Context) {
        self.pairing_code = peer.pairing_code.clone().unwrap_or_default();
        self.pairing_required = false;
        self.search.clear();
        self.playlist_id = None;
        self.picked_uids.clear();
        self.catalog = None;
        self.error = None;
        self.pull_status = None;
        self.active_peer = Some(peer);
        self.refresh_catalog(ctx);
    }

    pub fn refresh_catalog(&mut self, ctx: &egui::Context) {
        let Some(ref peer) = self.active_peer else {
            return;
        };
        let Ok(ip) = peer.addr.parse::<IpAddr>() else {
            self.error = Some(format!("Invalid peer address: {}", peer.addr));
            return;
        };
        let port = if peer.sync_port == 0 {
            DEFAULT_TRANSFER_PORT
        } else {
            peer.sync_port
        };
        let addr = SocketAddr::new(ip, port);
        let q = (!self.search.trim().is_empty()).then(|| self.search.clone());
        let pid = self.playlist_id;
        let code = (!self.pairing_code.trim().is_empty()).then(|| self.pairing_code.trim().to_string());
        let local_name = default_device_name();
        let local_id = default_device_id(&local_name);

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx_bg = ctx.clone();
        std::thread::spawn(move || {
            let res = fetch_remote_library(addr, &local_id, code.as_deref(), q.as_deref(), pid, 0, 200);
            let _ = tx.send(res);
            ctx_bg.request_repaint();
        });
        self.browse_rx = Some(rx);
    }

    fn start_pull(&mut self, library_dir: &Path, scope: SyncScope, playlist_ids: Vec<i64>, track_uids: Vec<String>, ctx: &egui::Context) {
        let Some(ref peer) = self.active_peer else {
            return;
        };
        let Ok(ip) = peer.addr.parse::<IpAddr>() else {
            self.pull_status = Some(format!("Invalid peer IP: {}", peer.addr));
            return;
        };
        let port = if peer.sync_port == 0 {
            DEFAULT_TRANSFER_PORT
        } else {
            peer.sync_port
        };
        let addr = SocketAddr::new(ip, port);
        let code = (!self.pairing_code.trim().is_empty()).then(|| self.pairing_code.trim().to_string());
        let local_name = default_device_name();
        let local_id = default_device_id(&local_name);
        let peer_name = peer.name.clone();
        let dest_dir = default_incoming_dir();
        let db_path = library_dir.join(crate::library::DB_NAME);
        let sess_path = library_dir.join(crate::library::SESSION_NAME);

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx_bg = ctx.clone();
        self.pull_status = Some(format!("Requesting transfer from {peer_name}\u{2026}"));
        std::thread::spawn(move || {
            let res = (|| -> Result<String, String> {
                let req = LibraryPullOfferRequest {
                    requester_device_id: local_id,
                    requester_name: local_name,
                    scope,
                    playlist_ids,
                    track_uids,
                };
                let offer = request_remote_pull_offer(addr, code.as_deref(), &req)
                    .map_err(|e| e.to_string())?;
                if !offer.accepted || offer.offer_id.is_empty() {
                    return Err(offer.reason.unwrap_or_else(|| "Remote peer declined offer".into()));
                }
                let done = pull_from_sender_offer(
                    addr,
                    &offer.offer_id,
                    PullOfferOptions {
                        dest_dir,
                        library_db_path: Some(db_path),
                        session_db_path: Some(sess_path),
                        pairing_code: code,
                        ..Default::default()
                    },
                    &mut |phase| {
                        let _ = phase;
                    },
                )
                .map_err(|e| e.to_string())?;
                match phase_summary(&done) {
                    Some(msg) => Ok(msg),
                    None => Ok(format!("Pulled {} tracks from {peer_name}", offer.track_count)),
                }
            })();
            let _ = tx.send(res);
            ctx_bg.request_repaint();
        });
        self.pull_rx = Some(rx);
    }
}

fn phase_summary(done: &combine_sync::TransferCompleteResponse) -> Option<String> {
    Some(format!(
        "Imported {} new ({} existing), {} playlists",
        done.imported_created, done.imported_existing, done.playlists_created
    ))
}

fn default_incoming_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
    home.join("Music").join("Combine").join("Incoming")
}

fn fetch_local_link_peers() -> Vec<PeerDevice> {
    let url = format!("http://127.0.0.1:{}/v1/peers", DEFAULT_TRANSFER_PORT);
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_millis(250))
        .build();
    let Ok(resp) = agent.get(&url).call() else {
        return Vec::new();
    };
    let Ok(raw) = resp.into_string() else {
        return Vec::new();
    };
    super::export_page::parse_peers_json(&raw)
}

impl CrateApp {
    pub(super) fn remote_library_panel_ui(&mut self, ui: &mut egui::Ui) {
        let mut back = false;
        let mut do_refresh = false;
        let mut pull_req: Option<(SyncScope, Vec<i64>, Vec<String>)> = None;

        let peer = match self.remote_browse.active_peer.clone() {
            Some(p) => p,
            None => return,
        };

        ui.horizontal(|ui| {
            if ui.button("\u{2190} My Library").clicked() {
                back = true;
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("{} \u{00B7} Read-only", peer.name))
                    .size(16.0)
                    .color(theme::TEXT),
            );
            ui.label(
                RichText::new(format!("({}:{})", peer.addr, peer.sync_port))
                    .size(12.0)
                    .color(theme::GREY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let busy = self.remote_browse.browse_rx.is_some() || self.remote_browse.pull_rx.is_some();
                if ui.add_enabled(!busy, egui::Button::new("Refresh")).clicked() {
                    do_refresh = true;
                }
                if !self.remote_browse.picked_uids.is_empty() {
                    let count = self.remote_browse.picked_uids.len();
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(format!("Pull {count} selected")).fill(theme::ACCENT),
                        )
                        .clicked()
                    {
                        pull_req = Some((
                            SyncScope::Tracks,
                            Vec::new(),
                            self.remote_browse.picked_uids.iter().cloned().collect(),
                        ));
                    }
                } else if let Some(pid) = self.remote_browse.playlist_id {
                    if ui
                        .add_enabled(!busy, egui::Button::new("Pull playlist").fill(theme::ACCENT))
                        .clicked()
                    {
                        pull_req = Some((SyncScope::Playlists, vec![pid], Vec::new()));
                    }
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let te = ui.add(
                egui::TextEdit::singleline(&mut self.remote_browse.search)
                    .desired_width(280.0)
                    .hint_text("Search remote tracks\u{2026}"),
            );
            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                do_refresh = true;
            }
            if ui.button("Search").clicked() {
                do_refresh = true;
            }
            if self.remote_browse.pairing_required || !self.remote_browse.pairing_code.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new("Pairing code:").size(12.0).color(theme::TEXT_2));
                ui.add(
                    egui::TextEdit::singleline(&mut self.remote_browse.pairing_code)
                        .desired_width(82.0)
                        .hint_text("6-digit"),
                );
                if ui.button("Unlock").clicked() {
                    do_refresh = true;
                }
            }
        });

        if let Some(ref status) = self.remote_browse.pull_status {
            ui.add_space(4.0);
            ui.label(RichText::new(status).size(12.0).color(theme::OK_TEXT));
        }
        if let Some(ref err) = self.remote_browse.error {
            ui.add_space(4.0);
            ui.label(
                RichText::new(err)
                    .size(12.0)
                    .color(Color32::from_rgb(0xF2, 0x8B, 0x82)),
            );
        }

        ui.add_space(8.0);
        if self.remote_browse.browse_rx.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Loading remote library\u{2026}").size(12.0).color(theme::GREY));
            });
        } else if let Some(cat) = self.remote_browse.catalog.clone() {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(
                        self.remote_browse.playlist_id.is_none(),
                        format!("All ({})", cat.total_tracks),
                    )
                    .clicked()
                {
                    self.remote_browse.playlist_id = None;
                    do_refresh = true;
                }
                for pl in cat.playlists.iter().filter(|p| p.kind != "folder").take(14) {
                    if ui
                        .selectable_label(
                            self.remote_browse.playlist_id == Some(pl.id),
                            format!("{} ({})", pl.name, pl.track_count),
                        )
                        .clicked()
                    {
                        self.remote_browse.playlist_id = Some(pl.id);
                        do_refresh = true;
                    }
                }
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("Showing {} of {} matching tracks", cat.tracks.len(), cat.total_matched))
                    .size(11.5)
                    .color(theme::GREY),
            );
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, 28.0, cat.tracks.len(), |ui, range| {
                    for idx in range {
                        let t = &cat.tracks[idx];
                        let mut checked = self.remote_browse.picked_uids.contains(&t.uid_hex);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    self.remote_browse.picked_uids.insert(t.uid_hex.clone());
                                } else {
                                    self.remote_browse.picked_uids.remove(&t.uid_hex);
                                }
                            }
                            ui.add_sized(
                                [240.0, 22.0],
                                egui::Label::new(RichText::new(&t.title).size(12.5).color(theme::TEXT)).truncate(),
                            );
                            ui.add_sized(
                                [170.0, 22.0],
                                egui::Label::new(RichText::new(&t.artist).size(12.0).color(theme::TEXT_2)).truncate(),
                            );
                            ui.add_sized(
                                [62.0, 22.0],
                                egui::Label::new(
                                    RichText::new(t.bpm.map(|b| format!("{b:.1}")).unwrap_or_default())
                                        .size(11.5)
                                        .color(theme::GREY),
                                ),
                            );
                            ui.add_sized(
                                [48.0, 22.0],
                                egui::Label::new(RichText::new(&t.key).size(11.5).color(theme::GREY)),
                            );
                            ui.label(
                                RichText::new(format_bytes(t.size_bytes))
                                    .size(11.0)
                                    .color(theme::GREY),
                            );
                        });
                    }
                });
        }

        if back {
            self.remote_browse.close_browser();
        } else if do_refresh {
            self.remote_browse.refresh_catalog(ui.ctx());
        }
        if let Some((scope, pids, uids)) = pull_req {
            let lib_dir = self.dir.clone();
            self.remote_browse.start_pull(&lib_dir, scope, pids, uids, ui.ctx());
        }
    }
}
