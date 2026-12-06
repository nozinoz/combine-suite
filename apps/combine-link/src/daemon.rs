use crate::connectivity::{BridgeSettings, ConnectivityMonitor, LiveConnectivitySnapshot};
use combine_sync::{
    compute_missing, default_device_id, default_device_name, default_transfer_port,
    derive_pairing_code, format_bytes, DeltaReport, DiscoveryConfig, DiscoveryHandle,
    IncomingTransferRequest, PeerDevice, PeerRegistry, ServerTransferEvent, SyncServerConfig,
    SyncServerHandle, TransferCompleteResponse, DEFAULT_DISCOVERY_PORT,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

fn default_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Persistent settings for the Combine Link tray daemon (`%LOCALAPPDATA%\Combine\combine-link.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CombineLinkConfig {
    pub device_id: String,
    pub device_name: String,
    pub default_dest_dir: PathBuf,
    pub library_db_path: PathBuf,
    pub session_db_path: PathBuf,
    pub discovery_port: u16,
    pub transfer_port: u16,
    pub trusted_device_ids: HashSet<String>,
    pub auto_accept_trusted: bool,
    pub advertised_apps: Vec<String>,
    pub bridge: BridgeSettings,
}

impl Default for CombineLinkConfig {
    fn default() -> Self {
        let name = default_device_name();
        let id = default_device_id(&name);
        let incoming = default_incoming_dir();
        let crate_dir = std::env::var_os("CRATE_LIBRARY_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\CrateLibrary"));
        Self {
            device_id: id,
            device_name: name,
            default_dest_dir: incoming,
            library_db_path: crate_dir.join("library.db"),
            session_db_path: crate_dir.join("session.db"),
            discovery_port: DEFAULT_DISCOVERY_PORT,
            transfer_port: default_transfer_port(),
            trusted_device_ids: HashSet::new(),
            auto_accept_trusted: false,
            advertised_apps: detect_installed_apps(&crate_dir),
            bridge: BridgeSettings::default(),
        }
    }
}

impl CombineLinkConfig {
    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Canonical persistent config path: `%LOCALAPPDATA%\Combine\combine-link.json`.
pub fn default_config_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("combine-link.json")
}

pub fn default_incoming_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join("Music").join("Combine").join("Incoming")
}

fn detect_installed_apps(crate_dir: &Path) -> Vec<String> {
    let mut apps = vec!["Combine Link".to_string()];
    if crate_dir.join("library.db").exists() {
        apps.push("Crate".to_string());
    }
    apps.push("DECKS".to_string());
    apps
}

/// Active incoming prompt waiting for the user's Accept / Decline decision.
pub struct PendingTransferPrompt {
    pub request: IncomingTransferRequest,
    pub chosen_dest_dir: String,
    pub last_delta_dest: String,
    pub delta_preview: DeltaReport,
    pub trust_sender: bool,
    pub pairing_code: String,
}

impl PendingTransferPrompt {
    pub fn title(&self) -> String {
        format!(
            "Incoming Library Transfer from {}",
            self.request.manifest.sender_name
        )
    }

    pub fn scope_line(&self) -> String {
        self.request.manifest.summary_text()
    }

    pub fn items_detail(&self) -> Option<String> {
        let mut parts = Vec::new();
        if !self.request.manifest.gig_names.is_empty() {
            parts.push(format!("Gigs: {}", format_name_list(&self.request.manifest.gig_names)));
        }
        if !self.request.manifest.playlist_names.is_empty() {
            parts.push(format!(
                "Playlists: {}",
                format_name_list(&self.request.manifest.playlist_names)
            ));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" · "))
        }
    }

    pub fn size_line(&self) -> String {
        let total_tracks = self.delta_preview.total_tracks;
        let total_bytes = format_bytes(self.delta_preview.total_bytes);
        let new_tracks = self.delta_preview.missing_count();
        let existing_tracks = self.delta_preview.present_count();
        format!(
            "{total_tracks} tracks · {total_bytes} ({new_tracks} new tracks to download, {existing_tracks} already on device)"
        )
    }

    pub fn recompute_delta_if_dest_changed(&mut self, library_db_path: Option<&Path>) {
        let trimmed = self.chosen_dest_dir.trim();
        if trimmed.is_empty() || trimmed == self.last_delta_dest {
            return;
        }
        if let Ok(updated) = compute_missing(&self.request.manifest, Path::new(trimmed), library_db_path) {
            self.delta_preview = updated;
            self.last_delta_dest = trimmed.to_string();
        }
    }
}

fn format_name_list(names: &[String]) -> String {
    if names.len() <= 3 {
        names.join(", ")
    } else {
        format!("{} +{} more", names[..3].join(", "), names.len() - 3)
    }
}

/// Progress or completion item shown in the tray popover status area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferStatus {
    Receiving {
        completed_files: usize,
        total_files: usize,
        last_file: String,
    },
    Completed {
        summary: TransferCompleteResponse,
        dest_dir: PathBuf,
    },
    Declined {
        reason: String,
    },
    Failed {
        error: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferActivity {
    pub transfer_id: String,
    pub sender_name: String,
    pub status: TransferStatus,
    pub updated_ms: i64,
}

impl TransferActivity {
    pub fn banner_text(&self) -> String {
        match &self.status {
            TransferStatus::Receiving {
                completed_files,
                total_files,
                last_file,
            } => format!("Receiving {completed_files} / {total_files}: {last_file}"),
            TransferStatus::Completed { summary, .. } => {
                let total = summary.imported_created + summary.imported_existing;
                format!("Ready for gig — {total} tracks imported")
            }
            TransferStatus::Declined { reason } => format!("Declined ({reason})"),
            TransferStatus::Failed { error } => format!("Transfer failed: {error}"),
        }
    }
}

/// Background networking controller + state model for Combine Link.
pub struct CombineLinkDaemon {
    pub config: CombineLinkConfig,
    pub config_path: PathBuf,
    pub registry: PeerRegistry,
    pub pending_prompts: Vec<PendingTransferPrompt>,
    pub activities: Vec<TransferActivity>,
    pub last_error: Option<String>,
    pub discovery_port_fallback: bool,
    disable_live_probes: bool,
    discovery: Option<DiscoveryHandle>,
    server: Option<SyncServerHandle>,
    connectivity: ConnectivityMonitor,
    prompt_rx: Receiver<IncomingTransferRequest>,
    event_rx: Receiver<ServerTransferEvent>,
}

impl CombineLinkDaemon {
    pub fn start(
        config: CombineLinkConfig,
        config_path: PathBuf,
        loopback_only: bool,
    ) -> Result<Self, String> {
        Self::start_with_options(config, config_path, loopback_only, loopback_only)
    }

    pub fn start_with_options(
        config: CombineLinkConfig,
        config_path: PathBuf,
        loopback_only: bool,
        disable_live_probes: bool,
    ) -> Result<Self, String> {
        let registry = PeerRegistry::new();
        let (prompt_tx, prompt_rx) = channel();
        let (event_tx, event_rx) = channel();

        let bind_addr = if loopback_only {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
        } else {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), config.transfer_port)
        };

        let server = SyncServerHandle::start_with_registry(
            SyncServerConfig {
                bind_addr,
                default_dest_dir: config.default_dest_dir.clone(),
                library_db_path: Some(config.library_db_path.clone()),
                session_db_path: Some(config.session_db_path.clone()),
                accept_timeout: Duration::from_secs(300),
            },
            prompt_tx,
            Some(event_tx),
            Some(registry.clone()),
        )
        .map_err(|e| e.to_string())?;

        let actual_sync_port = server.local_addr().port();
        let track_count = Arc::new(AtomicU64::new(0));

        let mut disc_cfg = if loopback_only {
            DiscoveryConfig::loopback_test(
                config.device_id.clone(),
                config.device_name.clone(),
                config.advertised_apps.clone(),
                actual_sync_port,
            )
        } else {
            let mut c = DiscoveryConfig::lan_default(
                config.device_id.clone(),
                config.device_name.clone(),
                config.advertised_apps.clone(),
                actual_sync_port,
            );
            c.listen_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), config.discovery_port);
            c
        };
        disc_cfg.track_count = Arc::clone(&track_count);

        let (discovery, discovery_port_fallback) =
            DiscoveryHandle::start_with_port_fallback(disc_cfg, registry.clone())
                .map_err(|e| e.to_string())?;

        let connectivity = ConnectivityMonitor::start(
            config.bridge.clone(),
            config.library_db_path.clone(),
            track_count,
            disable_live_probes,
        );

        Ok(Self {
            config,
            config_path,
            registry,
            pending_prompts: Vec::new(),
            activities: Vec::new(),
            last_error: None,
            discovery_port_fallback,
            disable_live_probes,
            discovery: Some(discovery),
            server: Some(server),
            connectivity,
            prompt_rx,
            event_rx,
        })
    }

    pub fn sync_addr(&self) -> Option<SocketAddr> {
        self.server.as_ref().map(|s| s.local_addr())
    }

    /// Drains newly arrived transfer prompts and server progress events. Returns `true` if a
    /// new user confirmation prompt was queued (so the UI should surface the popover/modal).
    pub fn poll(&mut self) -> bool {
        let mut new_prompt = false;
        while let Ok(req) = self.prompt_rx.try_recv() {
            let sender_id = req.manifest.sender_device_id.clone();
            let trusted = self.config.trusted_device_ids.contains(&sender_id);
            if trusted && self.config.auto_accept_trusted {
                let dest_dir = self.config.default_dest_dir.clone();
                req.accept(dest_dir, true);
                continue;
            }

            let pairing_code = req.pairing_code.clone().unwrap_or_else(|| {
                derive_pairing_code(&self.config.device_id, &sender_id)
            });
            let chosen_dest_dir = self.config.default_dest_dir.display().to_string();
            let delta_preview = req.delta_preview.clone();
            self.pending_prompts.push(PendingTransferPrompt {
                request: req,
                last_delta_dest: chosen_dest_dir.clone(),
                chosen_dest_dir,
                delta_preview,
                trust_sender: trusted,
                pairing_code,
            });
            new_prompt = true;
        }

        while let Ok(ev) = self.event_rx.try_recv() {
            let now = default_now_ms();
            match ev {
                ServerTransferEvent::Accepted {
                    transfer_id,
                    sender_name,
                    missing_files,
                    ..
                } => {
                    self.upsert_activity(TransferActivity {
                        transfer_id,
                        sender_name,
                        status: TransferStatus::Receiving {
                            completed_files: 0,
                            total_files: missing_files,
                            last_file: "Starting...".to_string(),
                        },
                        updated_ms: now,
                    });
                }
                ServerTransferEvent::FileReceived {
                    transfer_id,
                    rel_path,
                    completed_files,
                    total_files,
                    ..
                } => {
                    if let Some(item) = self
                        .activities
                        .iter_mut()
                        .find(|a| a.transfer_id == transfer_id)
                    {
                        item.status = TransferStatus::Receiving {
                            completed_files,
                            total_files,
                            last_file: rel_path,
                        };
                        item.updated_ms = now;
                    }
                }
                ServerTransferEvent::Completed {
                    transfer_id,
                    summary,
                    dest_dir,
                    sender_name,
                } => {
                    self.upsert_activity(TransferActivity {
                        transfer_id,
                        sender_name,
                        status: TransferStatus::Completed { summary, dest_dir },
                        updated_ms: now,
                    });
                }
                ServerTransferEvent::Failed { transfer_id, error } => {
                    let sender_name = self
                        .activities
                        .iter()
                        .find(|a| a.transfer_id == transfer_id)
                        .map(|a| a.sender_name.clone())
                        .unwrap_or_else(|| "Transfer".to_string());
                    self.upsert_activity(TransferActivity {
                        transfer_id,
                        sender_name,
                        status: TransferStatus::Failed { error },
                        updated_ms: now,
                    });
                }
            }
        }

        let online_count = self.online_peers().len();
        self.connectivity.update_inputs(
            &self.config.bridge,
            &self.config.library_db_path,
            online_count,
        );

        new_prompt
    }

    pub fn connectivity_snapshot(&self) -> LiveConnectivitySnapshot {
        self.connectivity.snapshot()
    }

    pub fn active_transfer_banner(&self) -> Option<String> {
        self.activities.iter().find_map(|a| match &a.status {
            TransferStatus::Receiving { .. } => Some(a.banner_text()),
            _ => None,
        })
    }

    pub fn online_peers(&self) -> Vec<PeerDevice> {
        let mut peers = self.registry.online_peers(10_000, default_now_ms());
        for p in &mut peers {
            if self.config.trusted_device_ids.contains(&p.device_id) {
                p.trusted = true;
            }
        }
        peers
    }

    pub fn accept_prompt(&mut self, index: usize) {
        if index >= self.pending_prompts.len() {
            return;
        }
        let prompt = self.pending_prompts.remove(index);
        let dest = PathBuf::from(prompt.chosen_dest_dir.trim());
        let dest_dir = if dest.as_os_str().is_empty() {
            self.config.default_dest_dir.clone()
        } else {
            dest
        };

        if prompt.trust_sender {
            self.config
                .trusted_device_ids
                .insert(prompt.request.manifest.sender_device_id.clone());
            self.registry
                .set_trusted(&prompt.request.manifest.sender_device_id, true);
        }
        self.set_default_dest_dir(dest_dir.clone());

        prompt.request.accept(dest_dir, prompt.trust_sender);
    }

    pub fn decline_prompt(&mut self, index: usize, reason: &str) {
        if index >= self.pending_prompts.len() {
            return;
        }
        let prompt = self.pending_prompts.remove(index);
        self.upsert_activity(TransferActivity {
            transfer_id: prompt.request.transfer_id.clone(),
            sender_name: prompt.request.manifest.sender_name.clone(),
            status: TransferStatus::Declined {
                reason: reason.to_string(),
            },
            updated_ms: default_now_ms(),
        });
        prompt.request.decline(reason);
    }

    pub fn set_device_name(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed == self.config.device_name {
            return;
        }
        self.config.device_name = trimmed.to_string();
        if let Some(d) = &self.discovery {
            d.set_device_name(trimmed);
        }
        self.save_config();
    }

    pub fn set_default_dest_dir(&mut self, dir: PathBuf) {
        if dir.as_os_str().is_empty() {
            return;
        }
        self.config.default_dest_dir = dir.clone();
        if let Some(s) = &self.server {
            s.set_default_dest_dir(dir);
        }
        self.save_config();
    }

    pub fn set_library_db_path(&mut self, db_path: PathBuf) {
        if db_path.as_os_str().is_empty() {
            return;
        }
        let sess_path = db_path.with_file_name("session.db");
        self.config.library_db_path = db_path.clone();
        self.config.session_db_path = sess_path.clone();
        if let Some(s) = &self.server {
            s.set_library_paths(Some(db_path.clone()), Some(sess_path));
        }
        let online = self.online_peers().len();
        self.connectivity
            .update_inputs(&self.config.bridge, &db_path, online);
        self.connectivity.probe_now(!self.disable_live_probes);
        self.save_config();
    }

    pub fn probe_connectivity_now(&self) {
        self.connectivity.probe_now(!self.disable_live_probes);
    }

    pub fn toggle_trust(&mut self, device_id: &str) {
        if self.config.trusted_device_ids.contains(device_id) {
            self.config.trusted_device_ids.remove(device_id);
            self.registry.set_trusted(device_id, false);
        } else {
            self.config.trusted_device_ids.insert(device_id.to_string());
            self.registry.set_trusted(device_id, true);
        }
        self.save_config();
    }

    pub fn toggle_auto_accept_trusted(&mut self) {
        self.config.auto_accept_trusted = !self.config.auto_accept_trusted;
        self.save_config();
    }

    pub fn save_config(&mut self) {
        if let Err(e) = self.config.save(&self.config_path) {
            self.last_error = Some(e);
        } else {
            self.last_error = None;
        }
    }

    pub fn shutdown(&mut self) {
        self.connectivity.stop();
        if let Some(mut d) = self.discovery.take() {
            d.stop();
        }
        if let Some(mut s) = self.server.take() {
            s.stop();
        }
    }

    fn upsert_activity(&mut self, activity: TransferActivity) {
        if let Some(existing) = self
            .activities
            .iter_mut()
            .find(|a| a.transfer_id == activity.transfer_id)
        {
            *existing = activity;
        } else {
            self.activities.insert(0, activity);
            if self.activities.len() > 20 {
                self.activities.truncate(20);
            }
        }
    }
}

impl Drop for CombineLinkDaemon {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::compute_snapshot;
    use combine_sync::{
        send_manifest_and_files, sha256_file, SyncError, SyncManifest, SyncScope, SyncTrackEntry,
    };
    use std::collections::HashMap;

    fn scratch_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "combine-link-test-{label}-{}-{nanos}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn config_roundtrip_on_scratch_path() {
        let root = scratch_dir("cfg");
        let cfg_path = root.join("combine-link.json");
        let mut cfg = CombineLinkConfig {
            device_id: "dev-yoga".into(),
            device_name: "YOGA".into(),
            default_dest_dir: root.join("Incoming"),
            library_db_path: root.join("library.db"),
            session_db_path: root.join("session.db"),
            discovery_port: 47421,
            transfer_port: 47422,
            trusted_device_ids: HashSet::new(),
            auto_accept_trusted: true,
            advertised_apps: vec!["DECKS".into()],
            bridge: BridgeSettings {
                clock_role: "Master".into(),
                combine_assist_endpoint: "127.0.0.1:47435".into(),
                ..BridgeSettings::default()
            },
        };
        cfg.trusted_device_ids.insert("dev-mini".into());
        cfg.save(&cfg_path).unwrap();

        let loaded = CombineLinkConfig::load_or_default(&cfg_path);
        assert_eq!(loaded, cfg);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn daemon_receives_prompt_accepts_and_imports_to_scratch_db() {
        let root = scratch_dir("daemon-accept");
        let src_dir = root.join("src");
        let dest_dir = root.join("Incoming");
        let db_dir = root.join("crate_db");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dest_dir).unwrap();
        std::fs::create_dir_all(&db_dir).unwrap();

        let audio_file = src_dir.join("club_anthem.wav");
        std::fs::write(&audio_file, b"COMBINE-LINK-AUDIO-TEST").unwrap();
        let (sha, size) = sha256_file(&audio_file).unwrap();

        let mut manifest = SyncManifest::new("dev-mini", "Mini PC", "Crate", SyncScope::Playlists);
        manifest.playlist_names.push("Friday Warmup".into());
        manifest.tracks.push(SyncTrackEntry {
            uid_hex: sha[..32].to_string(),
            relative_path: "club_anthem.wav".into(),
            file_name: "club_anthem.wav".into(),
            size_bytes: size,
            sha256: sha,
            title: "Club Anthem".into(),
            artist: "DJ Test".into(),
            ..Default::default()
        });
        manifest.recompute_totals();

        let mut source_files = HashMap::new();
        source_files.insert("club_anthem.wav".into(), audio_file);

        let cfg = CombineLinkConfig {
            device_id: "dev-yoga".into(),
            device_name: "YOGA".into(),
            default_dest_dir: dest_dir.clone(),
            library_db_path: db_dir.join("library.db"),
            session_db_path: db_dir.join("session.db"),
            discovery_port: 0,
            transfer_port: 0,
            trusted_device_ids: HashSet::new(),
            auto_accept_trusted: false,
            advertised_apps: vec!["DECKS".into()],
            bridge: BridgeSettings::default(),
        };
        let mut daemon =
            CombineLinkDaemon::start(cfg, root.join("combine-link.json"), true).unwrap();
        let sync_addr = daemon.sync_addr().unwrap();

        let sender = std::thread::spawn(move || {
            send_manifest_and_files(sync_addr, &manifest, &source_files, Some("654321"), &mut |_| {})
        });

        let mut arrived = false;
        for _ in 0..50 {
            if daemon.poll() {
                arrived = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(arrived, "incoming transfer prompt should arrive in daemon");
        assert_eq!(
            daemon.pending_prompts[0].title(),
            "Incoming Library Transfer from Mini PC"
        );
        daemon.pending_prompts[0].trust_sender = true;
        daemon.accept_prompt(0);

        let resp = sender.join().unwrap().unwrap();
        assert_eq!(resp.files_written, 1);
        assert_eq!(resp.imported_created, 1);

        for _ in 0..20 {
            daemon.poll();
            if daemon
                .activities
                .iter()
                .any(|a| matches!(a.status, TransferStatus::Completed { .. }))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(daemon
            .activities
            .iter()
            .any(|a| a.banner_text() == "Ready for gig — 1 tracks imported"));
        assert!(daemon.config.trusted_device_ids.contains("dev-mini"));
        assert!(dest_dir.join("club_anthem.wav").is_file());

        daemon.shutdown();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn daemon_auto_accepts_trusted_sender_and_declines_untrusted() {
        let root = scratch_dir("daemon-auto-trust");
        let src_dir = root.join("src");
        let dest_dir = root.join("Incoming");
        let db_dir = root.join("crate_db");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dest_dir).unwrap();
        std::fs::create_dir_all(&db_dir).unwrap();

        let f1 = src_dir.join("trusted_track.wav");
        std::fs::write(&f1, b"TRUSTED-BYTES").unwrap();
        let (sha1, size1) = sha256_file(&f1).unwrap();

        let mut trusted_manifest =
            SyncManifest::new("dev-trusted", "Studio-PC", "Crate", SyncScope::Tracks);
        trusted_manifest.tracks.push(SyncTrackEntry {
            uid_hex: sha1[..32].to_string(),
            relative_path: "trusted_track.wav".into(),
            file_name: "trusted_track.wav".into(),
            size_bytes: size1,
            sha256: sha1,
            title: "Trusted Track".into(),
            ..Default::default()
        });
        trusted_manifest.recompute_totals();

        let mut trusted_files = HashMap::new();
        trusted_files.insert("trusted_track.wav".into(), f1);

        let mut trusted = HashSet::new();
        trusted.insert("dev-trusted".to_string());

        let cfg = CombineLinkConfig {
            device_id: "dev-yoga".into(),
            device_name: "YOGA".into(),
            default_dest_dir: dest_dir.clone(),
            library_db_path: db_dir.join("library.db"),
            session_db_path: db_dir.join("session.db"),
            discovery_port: 0,
            transfer_port: 0,
            trusted_device_ids: trusted,
            auto_accept_trusted: true,
            advertised_apps: vec!["DECKS".into()],
            bridge: BridgeSettings::default(),
        };

        let mut daemon =
            CombineLinkDaemon::start(cfg, root.join("combine-link.json"), true).unwrap();
        let sync_addr = daemon.sync_addr().unwrap();

        // Trusted sender should be auto-accepted without queuing a modal prompt.
        let sender_ok = std::thread::spawn(move || {
            send_manifest_and_files(sync_addr, &trusted_manifest, &trusted_files, None, &mut |_| {})
        });
        for _ in 0..50 {
            let prompted = daemon.poll();
            assert!(!prompted, "trusted peer with auto_accept should not queue prompt");
            if daemon
                .activities
                .iter()
                .any(|a| matches!(a.status, TransferStatus::Completed { .. }))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let ok_res = sender_ok.join().unwrap().unwrap();
        assert_eq!(ok_res.files_written, 1);
        assert!(dest_dir.join("trusted_track.wav").is_file());

        // Untrusted sender must still prompt and respect Decline.
        let f2 = src_dir.join("untrusted_track.wav");
        std::fs::write(&f2, b"UNTRUSTED-BYTES").unwrap();
        let (sha2, size2) = sha256_file(&f2).unwrap();
        let mut untrusted_manifest =
            SyncManifest::new("dev-stranger", "Stranger", "Crate", SyncScope::Tracks);
        untrusted_manifest.tracks.push(SyncTrackEntry {
            uid_hex: sha2[..32].to_string(),
            relative_path: "untrusted_track.wav".into(),
            file_name: "untrusted_track.wav".into(),
            size_bytes: size2,
            sha256: sha2,
            title: "Stranger Track".into(),
            ..Default::default()
        });
        untrusted_manifest.recompute_totals();
        let mut untrusted_files = HashMap::new();
        untrusted_files.insert("untrusted_track.wav".into(), f2);

        let sender_declined = std::thread::spawn(move || {
            send_manifest_and_files(sync_addr, &untrusted_manifest, &untrusted_files, None, &mut |_| {})
        });
        let mut prompted = false;
        for _ in 0..50 {
            if daemon.poll() {
                prompted = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(prompted);
        daemon.decline_prompt(0, "Unknown sender");
        let err = sender_declined.join().unwrap().unwrap_err();
        assert!(matches!(err, SyncError::Declined(_)));
        assert!(!dest_dir.join("untrusted_track.wav").exists());

        daemon.shutdown();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn connectivity_snapshot_never_fakes_offline_connections() {
        let root = scratch_dir("connectivity");
        let missing_db = root.join("missing_library.db");
        let settings = BridgeSettings::default();
        let snap = compute_snapshot(&settings, &missing_db, 0, false);
        assert!(!snap.engine_pipe_connected);
        assert!(!snap.combine_assist_connected);
        assert!(snap.audio_status.contains("0 LAN peers"));
        assert!(snap.midi_status.contains("0 LAN peers"));
        assert!(snap.library_track_count.is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn live_device_name_and_dest_dir_updates_propagate_to_server_and_config() {
        let root = scratch_dir("live-update");
        let dest1 = root.join("in1");
        let dest2 = root.join("in2");
        let db_dir = root.join("db");
        std::fs::create_dir_all(&dest1).unwrap();
        std::fs::create_dir_all(&dest2).unwrap();
        std::fs::create_dir_all(&db_dir).unwrap();

        let cfg_path = root.join("combine-link.json");
        let cfg = CombineLinkConfig {
            device_id: "dev-yoga".into(),
            device_name: "YOGA".into(),
            default_dest_dir: dest1,
            library_db_path: db_dir.join("library.db"),
            session_db_path: db_dir.join("session.db"),
            discovery_port: 0,
            transfer_port: 0,
            trusted_device_ids: HashSet::new(),
            auto_accept_trusted: false,
            advertised_apps: vec!["DECKS".into()],
            bridge: BridgeSettings::default(),
        };
        let mut daemon = CombineLinkDaemon::start(cfg, cfg_path.clone(), true).unwrap();
        daemon.set_device_name("YOGA-Stage");
        daemon.set_default_dest_dir(dest2.clone());

        let saved = CombineLinkConfig::load_or_default(&cfg_path);
        assert_eq!(saved.device_name, "YOGA-Stage");
        assert_eq!(saved.default_dest_dir, dest2);

        // Verify SyncServerHandle reports the live updated destination dir via /v1/health.
        let addr = daemon.sync_addr().unwrap();
        let mut stream = std::net::TcpStream::connect(addr).unwrap();
        use std::io::{Read, Write};
        stream
            .write_all(b"GET /v1/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).unwrap();
        assert!(raw.contains("in2"));

        daemon.shutdown();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn connectivity_snapshot_detects_real_scratch_db_ipc_signal_and_tcp_endpoint() {
        let root = scratch_dir("conn-live");
        let db_dir = root.join("db");
        std::fs::create_dir_all(&db_dir).unwrap();
        let db_path = db_dir.join("library.db");
        let sess_path = db_dir.join("session.db");

        // Create a real scratch library with 1 track and IPC refresh signal.
        let src_file = root.join("track.wav");
        std::fs::write(&src_file, b"AUDIO-CONN-TEST").unwrap();
        let (sha, size) = sha256_file(&src_file).unwrap();
        let mut m = SyncManifest::new("dev-mini", "Mini PC", "Crate", SyncScope::Tracks);
        m.tracks.push(SyncTrackEntry {
            uid_hex: sha[..32].to_string(),
            relative_path: "track.wav".into(),
            file_name: "track.wav".into(),
            size_bytes: size,
            sha256: sha,
            title: "Conn Test".into(),
            ..Default::default()
        });
        m.recompute_totals();
        let summary = combine_sync::import_manifest_to_library(&db_path, &sess_path, &root, &m).unwrap();
        combine_sync::write_ipc_refresh_signal(&db_dir, &summary, &m).unwrap();

        // Bind a localhost TCP listener to simulate Combine Assist endpoint being online.
        let assist_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let assist_addr = assist_listener.local_addr().unwrap();

        let settings = BridgeSettings {
            combine_assist_endpoint: assist_addr.to_string(),
            ..BridgeSettings::default()
        };
        let snap = compute_snapshot(&settings, &db_path, 1, true);
        assert_eq!(snap.library_track_count, Some(1));
        assert!(snap.library_status.contains("1 tracks"));
        assert!(snap.ipc_sync_status.contains("Mini PC"));
        assert!(snap.combine_assist_connected);
        assert!(snap.audio_status.contains("1 LAN peer online"));
        assert!(snap.midi_status.contains("1 LAN peer online"));

        drop(assist_listener);
        let _ = std::fs::remove_dir_all(&root);
    }
}
