use combine_sync::{
    default_device_id, default_device_name, default_transfer_port, derive_pairing_code,
    format_bytes, DiscoveryConfig, DiscoveryHandle, IncomingTransferRequest, PeerDevice,
    PeerRegistry, ServerTransferEvent, SyncServerConfig, SyncServerHandle, TransferCompleteResponse,
    DEFAULT_DISCOVERY_PORT,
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

/// Persistent settings for the Combine Link tray daemon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombineLinkConfig {
    pub device_id: String,
    pub device_name: String,
    pub default_dest_dir: PathBuf,
    pub library_db_path: PathBuf,
    pub session_db_path: PathBuf,
    pub discovery_port: u16,
    pub transfer_port: u16,
    pub trusted_device_ids: HashSet<String>,
    pub advertised_apps: Vec<String>,
}

impl Default for CombineLinkConfig {
    fn default() -> Self {
        let name = default_device_name();
        let id = default_device_id(&name);
        let incoming = default_incoming_dir();
        let crate_dir = PathBuf::from(r"C:\CrateLibrary");
        Self {
            device_id: id,
            device_name: name,
            default_dest_dir: incoming,
            library_db_path: crate_dir.join("library.db"),
            session_db_path: crate_dir.join("session.db"),
            discovery_port: DEFAULT_DISCOVERY_PORT,
            transfer_port: default_transfer_port(),
            trusted_device_ids: HashSet::new(),
            advertised_apps: detect_installed_apps(),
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

pub fn default_config_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("combine-link").join("config.json")
}

pub fn default_incoming_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join("Music").join("Combine").join("Incoming")
}

fn detect_installed_apps() -> Vec<String> {
    let mut apps = vec!["Combine Link".to_string()];
    if Path::new(r"C:\CrateLibrary").exists() {
        apps.push("Crate".to_string());
    }
    apps.push("DECKS".to_string());
    apps
}

/// Active incoming prompt waiting for the user's Accept / Decline decision.
pub struct PendingTransferPrompt {
    pub request: IncomingTransferRequest,
    pub chosen_dest_dir: String,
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

    pub fn size_line(&self) -> String {
        let total_tracks = self.request.delta_preview.total_tracks;
        let total_bytes = format_bytes(self.request.delta_preview.total_bytes);
        let new_tracks = self.request.delta_preview.missing_count();
        let existing_tracks = self.request.delta_preview.present_count();
        format!(
            "{total_tracks} tracks · {total_bytes} ({new_tracks} new tracks to download, {existing_tracks} already on device)"
        )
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
    discovery: Option<DiscoveryHandle>,
    server: Option<SyncServerHandle>,
    prompt_rx: Receiver<IncomingTransferRequest>,
    event_rx: Receiver<ServerTransferEvent>,
}

impl CombineLinkDaemon {
    /// Starts discovery + transfer server using `config` (or ephemeral loopback ports when
    /// `loopback_only` is true in tests).
    pub fn start(
        config: CombineLinkConfig,
        config_path: PathBuf,
        loopback_only: bool,
    ) -> Result<Self, String> {
        let registry = PeerRegistry::new();
        for trusted_id in &config.trusted_device_ids {
            // Seed trusted flags when beacons arrive via upsert_from_beacon or manual checks.
            let _ = trusted_id;
        }

        let (prompt_tx, prompt_rx) = channel();
        let (event_tx, event_rx) = channel();

        let bind_addr = if loopback_only {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
        } else {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), config.transfer_port)
        };

        let server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr,
                default_dest_dir: config.default_dest_dir.clone(),
                library_db_path: Some(config.library_db_path.clone()),
                session_db_path: Some(config.session_db_path.clone()),
                accept_timeout: Duration::from_secs(300),
            },
            prompt_tx,
            Some(event_tx),
        )
        .map_err(|e| e.to_string())?;

        let actual_sync_port = server.local_addr().port();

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
        disc_cfg.track_count = Arc::new(AtomicU64::new(0));

        let discovery = DiscoveryHandle::start(disc_cfg, registry.clone())
            .map_err(|e| e.to_string())?;

        Ok(Self {
            config,
            config_path,
            registry,
            pending_prompts: Vec::new(),
            activities: Vec::new(),
            last_error: None,
            discovery: Some(discovery),
            server: Some(server),
            prompt_rx,
            event_rx,
        })
    }

    pub fn sync_addr(&self) -> Option<SocketAddr> {
        self.server.as_ref().map(|s| s.local_addr())
    }

    /// Drains any newly arrived transfer prompts and server progress events. Returns `true` if a
    /// new incoming transfer prompt arrived this tick (so UI can surface the window).
    pub fn poll(&mut self) -> bool {
        let mut new_prompt = false;
        while let Ok(req) = self.prompt_rx.try_recv() {
            let pairing_code = req.pairing_code.clone().unwrap_or_else(|| {
                derive_pairing_code(&self.config.device_id, &req.manifest.sender_device_id)
            });
            let trusted = self
                .config
                .trusted_device_ids
                .contains(&req.manifest.sender_device_id);
            let chosen_dest_dir = self.config.default_dest_dir.display().to_string();
            self.pending_prompts.push(PendingTransferPrompt {
                request: req,
                chosen_dest_dir,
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
                    self.upsert_activity(TransferActivity {
                        transfer_id,
                        sender_name: "Transfer".to_string(),
                        status: TransferStatus::Failed { error },
                        updated_ms: now,
                    });
                }
            }
        }

        new_prompt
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
        self.config.default_dest_dir = dest_dir.clone();
        if let Err(e) = self.config.save(&self.config_path) {
            self.last_error = Some(e);
        }

        prompt.request.accept(dest_dir, prompt.trust_sender);
    }

    pub fn decline_prompt(&mut self, index: usize, reason: &str) {
        if index >= self.pending_prompts.len() {
            return;
        }
        let prompt = self.pending_prompts.remove(index);
        prompt.request.decline(reason);
    }

    pub fn toggle_trust(&mut self, device_id: &str) {
        if self.config.trusted_device_ids.contains(device_id) {
            self.config.trusted_device_ids.remove(device_id);
            self.registry.set_trusted(device_id, false);
        } else {
            self.config.trusted_device_ids.insert(device_id.to_string());
            self.registry.set_trusted(device_id, true);
        }
        let _ = self.config.save(&self.config_path);
    }

    pub fn shutdown(&mut self) {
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
    use combine_sync::{send_manifest_and_files, sha256_file, SyncManifest, SyncScope, SyncTrackEntry};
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
        let cfg_path = root.join("config.json");
        let mut cfg = CombineLinkConfig {
            device_id: "dev-yoga".into(),
            device_name: "YOGA".into(),
            default_dest_dir: root.join("Incoming"),
            library_db_path: root.join("library.db"),
            session_db_path: root.join("session.db"),
            discovery_port: 47421,
            transfer_port: 47422,
            trusted_device_ids: HashSet::new(),
            advertised_apps: vec!["DECKS".into()],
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
            advertised_apps: vec!["DECKS".into()],
        };
        let mut daemon = CombineLinkDaemon::start(cfg, root.join("config.json"), true).unwrap();
        let sync_addr = daemon.sync_addr().unwrap();

        let sender = std::thread::spawn(move || {
            send_manifest_and_files(sync_addr, &manifest, &source_files, Some("654321"), &mut |_| {})
        });

        // Poll until prompt arrives, then accept with trust enabled.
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

        // Drain completion event into daemon activities.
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
}
