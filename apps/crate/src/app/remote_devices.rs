//! NB-010: Read-only remote peer library browser (`OTHER DEVICES` sidebar section and main view).
//! Polls local `Combine Link` (`http://127.0.0.1:47422/v1/peers`) asynchronously, queries remote peers via
//! `GET /v1/library/browse`, and lets users pull selected tracks or playlists cleanly via `POST /v1/library/offer`
//! + `pull_from_sender_offer` into their local incoming folder & library DB.

use super::CrateApp;
use crate::theme;
use combine_sync::{
    default_device_id, default_device_name, fetch_remote_library, format_bytes,
    pull_from_sender_offer, request_remote_pull_offer, CdjTrackMetadata, DbMediaSlot,
    LibraryBrowseResponse, LibraryPullOfferRequest, PeerDevice, PullOfferOptions, SyncError,
    SyncScope, DEFAULT_DBSERVER_DISCOVERY_PORT, DEFAULT_TRANSFER_PORT,
};
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeSet;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CdjSlotChoice {
    Usb,
    Sd,
    Rekordbox,
    Cd,
}

impl Default for CdjSlotChoice {
    fn default() -> Self {
        Self::Usb
    }
}

impl CdjSlotChoice {
    const ALL: [Self; 4] = [Self::Usb, Self::Sd, Self::Rekordbox, Self::Cd];

    fn label(self) -> &'static str {
        match self {
            Self::Usb => "USB",
            Self::Sd => "SD",
            Self::Rekordbox => "rekordbox",
            Self::Cd => "CD",
        }
    }

    fn to_sync_slot(self) -> DbMediaSlot {
        match self {
            Self::Usb => DbMediaSlot::Usb,
            Self::Sd => DbMediaSlot::Sd,
            Self::Rekordbox => DbMediaSlot::Rekordbox,
            Self::Cd => DbMediaSlot::Cd,
        }
    }
}

pub struct CdjInspectState {
    pub open: bool,
    pub host_ip: String,
    pub port_text: String,
    pub player_num: u8,
    pub slot: CdjSlotChoice,
    pub track_id_text: String,
    query_rx: Option<Receiver<Result<CdjTrackMetadata, String>>>,
    pub metadata: Option<CdjTrackMetadata>,
    pub status: Option<String>,
    pub error: Option<String>,
}

impl Default for CdjInspectState {
    fn default() -> Self {
        Self {
            open: false,
            host_ip: "127.0.0.1".to_string(),
            port_text: String::new(),
            player_num: 1,
            slot: CdjSlotChoice::Usb,
            track_id_text: "1".to_string(),
            query_rx: None,
            metadata: None,
            status: None,
            error: None,
        }
    }
}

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
    pub cdj: CdjInspectState,
}

impl RemoteDevicesState {
    pub fn is_browsing(&self) -> bool {
        self.active_peer.is_some() || self.cdj.open
    }

    pub fn open_cdj_inspector(&mut self, host_ip: Option<&str>) {
        if let Some(ip) = host_ip.map(str::trim).filter(|s| !s.is_empty()) {
            self.cdj.host_ip = ip.to_string();
        }
        self.cdj.open = true;
        self.cdj.error = None;
    }

    pub fn close_browser(&mut self) {
        self.active_peer = None;
        self.catalog = None;
        self.error = None;
        self.picked_uids.clear();
        self.playlist_id = None;
        self.pairing_required = false;
        self.cdj.open = false;
        self.cdj.error = None;
        self.cdj.status = None;
    }

    pub fn query_cdj_metadata(&mut self, ctx: &egui::Context) {
        if self.cdj.query_rx.is_some() {
            return;
        }
        let Ok(ip) = self.cdj.host_ip.trim().parse::<IpAddr>() else {
            self.cdj.error = Some(format!("Invalid CDJ IP address: {}", self.cdj.host_ip));
            return;
        };
        let Ok(track_id) = self.cdj.track_id_text.trim().parse::<u32>() else {
            self.cdj.error = Some("Enter a numeric CDJ track ID".to_string());
            return;
        };
        let explicit_port = if self.cdj.port_text.trim().is_empty() {
            None
        } else {
            match self.cdj.port_text.trim().parse::<u16>() {
                Ok(p) if p > 0 => Some(p),
                _ => {
                    self.cdj.error = Some("Invalid dbserver TCP port".to_string());
                    return;
                }
            }
        };
        let target_player = self.cdj.player_num.clamp(1, 4);
        let slot = self.cdj.slot.to_sync_slot();
        self.cdj.error = None;
        self.cdj.status = Some("Querying CDJ dbserver\u{2026}".to_string());

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx_bg = ctx.clone();
        std::thread::spawn(move || {
            let timeout = std::time::Duration::from_millis(1200);
            let res = match explicit_port {
                Some(port) => crate::lan_peers::query_cdj_track_metadata(
                    SocketAddr::new(ip, port),
                    5,
                    target_player,
                    slot,
                    track_id,
                    timeout,
                ),
                None => crate::lan_peers::inspect_cdj_track_via_port_mapper(
                    ip,
                    DEFAULT_DBSERVER_DISCOVERY_PORT,
                    5,
                    target_player,
                    slot,
                    track_id,
                    timeout,
                ),
            };
            let _ = tx.send(res);
            ctx_bg.request_repaint();
        });
        self.cdj.query_rx = Some(rx);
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

        if let Some(rx) = self.cdj.query_rx.take() {
            match rx.try_recv() {
                Ok(Ok(meta)) => {
                    self.cdj.status = Some(format!(
                        "Loaded track #{} metadata from {}",
                        meta.track_id, self.cdj.host_ip
                    ));
                    self.cdj.error = None;
                    self.cdj.metadata = Some(meta);
                }
                Ok(Err(err)) => {
                    self.cdj.status = None;
                    self.cdj.error = Some(err);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.cdj.query_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.cdj.status = None;
                }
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
        if self.remote_browse.active_peer.is_none() && self.remote_browse.cdj.open {
            self.cdj_inspector_panel_ui(ui);
            return;
        }
        let mut back = false;
        let mut do_refresh = false;
        let mut open_cdj = false;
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
                if ui.button("CDJ dbserver\u{2026}").on_hover_text("Inspect Pro DJ Link CDJ dbserver metadata on this host").clicked() {
                    open_cdj = true;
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

        if open_cdj {
            let ip = peer.addr.clone();
            self.remote_browse.active_peer = None;
            self.remote_browse.open_cdj_inspector(Some(&ip));
            return;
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

    fn cdj_inspector_panel_ui(&mut self, ui: &mut egui::Ui) {
        let mut back = false;
        let mut run_query = false;
        let mut import_meta: Option<CdjTrackMetadata> = None;

        ui.horizontal(|ui| {
            if ui.button("\u{2190} My Library").clicked() {
                back = true;
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("Pro DJ Link CDJ dbserver \u{00B7} Read-only")
                    .size(16.0)
                    .color(theme::TEXT),
            );
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("CDJ IP:").size(12.0).color(theme::TEXT_2));
            ui.add(
                egui::TextEdit::singleline(&mut self.remote_browse.cdj.host_ip)
                    .desired_width(130.0)
                    .hint_text("192.168.0.50"),
            );
            ui.label(RichText::new("Port:").size(12.0).color(theme::TEXT_2));
            ui.add(
                egui::TextEdit::singleline(&mut self.remote_browse.cdj.port_text)
                    .desired_width(64.0)
                    .hint_text("auto (12523)"),
            );
            ui.label(RichText::new("Player:").size(12.0).color(theme::TEXT_2));
            egui::ComboBox::from_id_salt("cdj_player_num")
                .selected_text(format!("P{}", self.remote_browse.cdj.player_num))
                .width(56.0)
                .show_ui(ui, |ui| {
                    for p in 1..=4u8 {
                        ui.selectable_value(&mut self.remote_browse.cdj.player_num, p, format!("P{p}"));
                    }
                });
            ui.label(RichText::new("Slot:").size(12.0).color(theme::TEXT_2));
            egui::ComboBox::from_id_salt("cdj_media_slot")
                .selected_text(self.remote_browse.cdj.slot.label())
                .width(86.0)
                .show_ui(ui, |ui| {
                    for s in CdjSlotChoice::ALL {
                        ui.selectable_value(&mut self.remote_browse.cdj.slot, s, s.label());
                    }
                });
            ui.label(RichText::new("Track ID:").size(12.0).color(theme::TEXT_2));
            ui.add(
                egui::TextEdit::singleline(&mut self.remote_browse.cdj.track_id_text)
                    .desired_width(72.0)
                    .hint_text("1"),
            );
            let busy = self.remote_browse.cdj.query_rx.is_some();
            if ui.add_enabled(!busy, egui::Button::new("Query CDJ").fill(theme::ACCENT)).clicked() {
                run_query = true;
            }
        });

        if let Some(ref status) = self.remote_browse.cdj.status {
            ui.add_space(6.0);
            ui.label(RichText::new(status).size(12.0).color(theme::OK_TEXT));
        }
        if let Some(ref err) = self.remote_browse.cdj.error {
            ui.add_space(6.0);
            ui.label(
                RichText::new(err)
                    .size(12.0)
                    .color(Color32::from_rgb(0xF2, 0x8B, 0x82)),
            );
        }

        if let Some(meta) = self.remote_browse.cdj.metadata.clone() {
            ui.add_space(10.0);
            egui::Frame::new()
                .fill(theme::BOARD_PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
                .corner_radius(8.0)
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().min(620.0));
                    ui.label(RichText::new(&meta.title).size(15.0).color(theme::TEXT));
                    ui.label(RichText::new(&meta.artist).size(13.0).color(theme::TEXT_2));
                    ui.add_space(6.0);
                    let bpm_str = meta.bpm.map(|b| format!("{b:.2} BPM")).unwrap_or_else(|| "\u{2014}".into());
                    let dur_str = meta.duration_s.map(|s| format!("{}:{:02}", s / 60, s % 60)).unwrap_or_else(|| "\u{2014}".into());
                    egui::Grid::new("cdj-meta-grid").num_columns(2).spacing([18.0, 4.0]).show(ui, |ui| {
                        for (k, v) in [
                            ("Track ID", meta.track_id.to_string()),
                            ("Album", meta.album.clone()),
                            ("Genre", meta.genre.clone()),
                            ("Key", meta.key.clone()),
                            ("BPM", bpm_str),
                            ("Duration", dur_str),
                            ("Artwork ID", meta.artwork_id.to_string()),
                            ("Comment", meta.comment.clone()),
                        ] {
                            ui.label(RichText::new(k).size(12.0).color(theme::GREY));
                            ui.label(RichText::new(if v.trim().is_empty() { "\u{2014}".to_string() } else { v }).size(12.0).color(theme::TEXT));
                            ui.end_row();
                        }
                    });
                    ui.add_space(8.0);
                    if ui.button("Import metadata to Library").clicked() {
                        import_meta = Some(meta);
                    }
                });
        }

        if back {
            self.remote_browse.close_browser();
        } else if run_query {
            self.remote_browse.query_cdj_metadata(ui.ctx());
        }
        if let Some(meta) = import_meta {
            let label = format!("{}-P{}", self.remote_browse.cdj.host_ip, self.remote_browse.cdj.player_num);
            if let Ok(lib) = &self.library {
                match crate::lan_peers::import_cdj_metadata_to_library(&lib.handle, &label, &meta) {
                    Ok(_) => {
                        self.remote_browse.cdj.status = Some(format!("Imported '{}' into Library (prolink reference)", meta.title));
                        self.remote_browse.cdj.error = None;
                        self.library_reload();
                    }
                    Err(e) => {
                        self.remote_browse.cdj.error = Some(format!("Import failed: {e}"));
                    }
                }
            } else {
                self.remote_browse.cdj.error = Some("No library database is currently open".to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_sync::DbServerMockResponder;
    use std::collections::BTreeMap;

    #[test]
    fn remote_devices_cdj_inspector_queries_loopback_dbserver() {
        let mut tracks = BTreeMap::new();
        tracks.insert(
            77,
            CdjTrackMetadata {
                track_id: 77,
                slot: DbMediaSlot::Usb,
                title: "Remote UI Track".to_string(),
                artist: "DJ Loopback".to_string(),
                album: "Crate Wave 2".to_string(),
                genre: "House".to_string(),
                key: "9A".to_string(),
                comment: "loopback".to_string(),
                bpm: Some(124.0),
                duration_s: Some(300),
                artwork_id: 5,
            },
        );
        let mut server = DbServerMockResponder::start(tracks).unwrap();
        let port = server.local_addr().port();

        let ctx = egui::Context::default();
        let mut state = RemoteDevicesState::default();
        state.open_cdj_inspector(Some("127.0.0.1"));
        assert!(state.is_browsing());
        state.cdj.port_text = port.to_string();
        state.cdj.track_id_text = "77".to_string();
        state.query_cdj_metadata(&ctx);

        for _ in 0..40 {
            state.poll_background(&ctx, false);
            if state.cdj.metadata.is_some() || state.cdj.error.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }

        let meta = state.cdj.metadata.expect("expected loopback CDJ metadata");
        assert_eq!(meta.title, "Remote UI Track");
        assert_eq!(meta.key, "9A");
        server.stop();
    }
}
