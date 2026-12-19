use crate::bridge_bus::{
    BridgeBusConfig, BridgeBusHandle, BridgeBusStatus, CompanionTrackStatus, MidiMonitorEntry,
    TalkLightState, DEFAULT_DLIVE_HOST, DEFAULT_MIDI_PIPE_NAME,
};
use crate::connectivity::{
    bridge_summary_short, write_ipc_status_file, BridgeSettings, CombineLinkIpcStatus,
    ConnectivityMonitor, IpcTransferSummary, LiveConnectivitySnapshot,
};
use crate::diagnostics::{
    collect_diagnostics, probe_peer_connection, NetworkDiagnosticsReport, PeerReachability,
};
use combine_sync::{
    audiolink_role_str, build_sync_delta_from_library, compute_missing, default_device_id,
    default_device_name, default_transfer_port, derive_pairing_code, exchange_sync_delta,
    fetch_remote_library, fetch_remote_track_preview, format_bytes, parse_audiolink_role,
    pull_from_sender_offer, read_ipc_refresh_signal, read_sync_conflicts,
    request_remote_pull_offer, resolve_sync_conflict as sync_resolve_conflict,
    run_stage_link_preflight, send_pull_offer_notice, write_ipc_refresh_signal, AudioLinkRole,
    DeltaReport, DiscoveryConfig, DiscoveryHandle, IncomingTransferRequest, IpcRefreshSignal,
    LibraryBrowseResponse, LibraryPullOfferRequest, PairingPolicy, PeerDevice, PeerRegistry,
    ProlinkConfig, ProlinkHandle, ProlinkRole, ProlinkStatus, PullOfferNotice, PullOfferOptions,
    RemoteTrackPreview, ServerTransferEvent, SqliteImportSummary, StageAudioConfig,
    StageAudioJitterStats, StageAudioStreamHandle, StageClockConfig, StageClockHandle,
    StageClockStatus, StageLinkPreflightReport, SyncConflict, SyncConflictResolution,
    SyncDeltaExchangeResponse, SyncDeltaMergeReport, SyncDeltaPolicy, SyncEditOrigin, SyncManifest,
    SyncScope, SyncServerConfig, SyncServerHandle, TransferCompleteResponse, TransferPhase,
    WsGuestServerConfig, WsGuestServerHandle, DEFAULT_DISCOVERY_PORT, DEFAULT_PROLINK_BEAT_PORT,
    DEFAULT_PROLINK_KEEPALIVE_PORT, DEFAULT_PROLINK_STATUS_PORT, DEFAULT_STAGE_AUDIO_PORT,
    DEFAULT_STAGE_CLOCK_PORT, DEFAULT_WS_GUEST_PORT,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

static CODE_NONCE: AtomicU64 = AtomicU64::new(1);

fn default_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Generates a non-zero 6-digit pairing code for local device verification.
pub fn generate_pairing_code() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(123_456);
    let nonce = CODE_NONCE.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id() as u64;
    let mixed = nanos
        .wrapping_mul(6364136223846793005)
        .wrapping_add(nonce.wrapping_mul(1442695040888963407))
        .wrapping_add(pid.wrapping_mul(2654435761));
    let code_num = ((mixed >> 16) % 900_000) + 100_000;
    format!("{code_num:06}")
}

/// Validates a 4–6 digit numeric pairing code string.
pub fn is_valid_pairing_code_format(code: &str) -> bool {
    let trimmed = code.trim();
    (4..=6).contains(&trimmed.len()) && trimmed.bytes().all(|b| b.is_ascii_digit())
}

/// Validates a pairing code input against an expected code, returning a clear error on mismatch.
pub fn verify_pairing_code_input(input: &str, expected: &str) -> Result<(), String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter the 4–6 digit pairing code before accepting".to_string());
    }
    if !is_valid_pairing_code_format(trimmed) {
        return Err("Pairing code must be 4–6 numeric digits".to_string());
    }
    if trimmed != expected.trim() {
        return Err("Pairing code mismatch — check the code on the sending device".to_string());
    }
    Ok(())
}

/// Validates that a chosen incoming destination folder is writable and avoids raw Serato or OS
/// system conflicts.
pub fn validate_incoming_dest_dir(
    dir: &Path,
    library_db_path: Option<&Path>,
) -> Result<PathBuf, String> {
    let raw = dir.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Destination folder cannot be empty".to_string());
    }
    let candidate = PathBuf::from(trimmed);
    if candidate.parent().is_none() {
        return Err("Choose a subfolder rather than a filesystem root".to_string());
    }

    for comp in candidate.components() {
        let s = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if s == "_serato_" || s == "_serato_backup" {
            return Err(
                "Destination cannot be inside a _Serato_ system folder (use a music/incoming folder)"
                    .to_string(),
            );
        }
    }

    let lower_full = candidate.to_string_lossy().to_ascii_lowercase();
    for forbidden in [
        r"c:\windows",
        r"c:\program files",
        r"c:\program files (x86)",
        r"c:\programdata",
    ] {
        if lower_full == forbidden || lower_full.starts_with(&format!("{forbidden}\\")) {
            return Err("Destination cannot point inside Windows system directories".to_string());
        }
    }

    if let Some(db_path) = library_db_path {
        if candidate == db_path {
            return Err("Destination must be a folder, not the library.db file".to_string());
        }
    }
    if candidate
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("db"))
        .unwrap_or(false)
        && candidate.is_file()
    {
        return Err("Destination must be a folder, not a database file".to_string());
    }

    std::fs::create_dir_all(&candidate)
        .map_err(|e| format!("Cannot create destination folder '{}': {e}", candidate.display()))?;

    let probe = candidate.join(format!(
        ".combine-link-write-probe-{}-{}",
        std::process::id(),
        CODE_NONCE.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&probe, b"ok").map_err(|e| {
        format!(
            "Destination folder '{}' is not writable: {e}",
            candidate.display()
        )
    })?;
    let _ = std::fs::remove_file(&probe);
    Ok(candidate)
}

/// Rich metadata record for a paired / trusted LAN peer persisted in `combine-link.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrustedPeerRecord {
    pub device_id: String,
    pub friendly_name: String,
    pub paired_at_epoch_ms: i64,
    pub last_seen_ip: String,
    pub auto_accept: bool,
}

impl Default for TrustedPeerRecord {
    fn default() -> Self {
        Self {
            device_id: String::new(),
            friendly_name: String::new(),
            paired_at_epoch_ms: 0,
            last_seen_ip: String::new(),
            auto_accept: false,
        }
    }
}

/// Persistent settings for Link-compatible network clock, wired stage audio, and Guest WS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageLinkSettings {
    pub clock_enabled: bool,
    pub clock_port: u16,
    pub clock_role: String,
    pub clock_bpm: f64,
    pub stage_audio_enabled: bool,
    pub stage_audio_port: u16,
    pub jitter_buffer_ms: f32,
    pub guest_ws_enabled: bool,
    pub guest_ws_port: u16,
    pub ws_request_token: String,
    pub ws_curate_token: String,
    pub prolink_enabled: bool,
    #[serde(default)]
    pub prolink_role: String,
    pub prolink_keepalive_port: u16,
    pub prolink_beat_port: u16,
    pub prolink_status_port: u16,
}

impl Default for StageLinkSettings {
    fn default() -> Self {
        Self {
            clock_enabled: false,
            clock_port: DEFAULT_STAGE_CLOCK_PORT,
            clock_role: "Watch".to_string(),
            clock_bpm: 124.0,
            stage_audio_enabled: false,
            stage_audio_port: DEFAULT_STAGE_AUDIO_PORT,
            jitter_buffer_ms: 3.0,
            guest_ws_enabled: false,
            guest_ws_port: DEFAULT_WS_GUEST_PORT,
            ws_request_token: String::new(),
            ws_curate_token: String::new(),
            prolink_enabled: false,
            prolink_role: "Follower".to_string(),
            prolink_keepalive_port: DEFAULT_PROLINK_KEEPALIVE_PORT,
            prolink_beat_port: DEFAULT_PROLINK_BEAT_PORT,
            prolink_status_port: DEFAULT_PROLINK_STATUS_PORT,
        }
    }
}

/// Persistent settings for the Combine Link tray daemon (`%LOCALAPPDATA%\Combine\combine-link.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    pub trusted_peers: Vec<TrustedPeerRecord>,
    pub auto_accept_trusted: bool,
    pub local_pairing_code: String,
    pub require_pairing_code_for_untrusted: bool,
    pub advertised_apps: Vec<String>,
    pub bridge: BridgeSettings,
    #[serde(default)]
    pub bridge_bus: BridgeBusConfig,
    #[serde(default)]
    pub stage_link: StageLinkSettings,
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
            trusted_peers: Vec::new(),
            auto_accept_trusted: false,
            local_pairing_code: generate_pairing_code(),
            require_pairing_code_for_untrusted: true,
            advertised_apps: detect_installed_apps(&crate_dir),
            bridge: BridgeSettings::default(),
            bridge_bus: BridgeBusConfig::default(),
            stage_link: StageLinkSettings::default(),
        }
    }
}

impl CombineLinkConfig {
    /// Migrates legacy `trusted_device_ids` into `trusted_peers` and ensures pairing code +
    /// trust sets stay consistent.
    pub fn normalize(&mut self) {
        let now = default_now_ms();
        let mut by_id: HashMap<String, TrustedPeerRecord> = HashMap::new();

        for mut rec in self.trusted_peers.drain(..) {
            let id = rec.device_id.trim().to_string();
            if id.is_empty() {
                continue;
            }
            rec.device_id = id.clone();
            if rec.friendly_name.trim().is_empty() {
                rec.friendly_name = id.clone();
            }
            if rec.paired_at_epoch_ms == 0 {
                rec.paired_at_epoch_ms = now;
            }
            self.trusted_device_ids.insert(id.clone());
            by_id.insert(id, rec);
        }

        let legacy_ids: Vec<String> = self
            .trusted_device_ids
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self.trusted_device_ids.clear();
        for id in legacy_ids {
            self.trusted_device_ids.insert(id.clone());
            by_id.entry(id.clone()).or_insert_with(|| TrustedPeerRecord {
                device_id: id.clone(),
                friendly_name: id,
                paired_at_epoch_ms: now,
                last_seen_ip: String::new(),
                auto_accept: self.auto_accept_trusted,
            });
        }

        let mut peers: Vec<TrustedPeerRecord> = by_id.into_values().collect();
        peers.sort_by(|a, b| {
            a.friendly_name
                .to_ascii_lowercase()
                .cmp(&b.friendly_name.to_ascii_lowercase())
                .then_with(|| a.device_id.cmp(&b.device_id))
        });
        self.trusted_peers = peers;

        let trimmed_code = self.local_pairing_code.trim();
        if trimmed_code.len() != 6
            || !trimmed_code.bytes().all(|b| b.is_ascii_digit())
            || trimmed_code == "000000"
        {
            self.local_pairing_code = generate_pairing_code();
        } else if trimmed_code != self.local_pairing_code {
            self.local_pairing_code = trimmed_code.to_string();
        }

        if self.stage_link.ws_curate_token.trim().is_empty() {
            self.stage_link.ws_curate_token = format!("curate-{}", generate_pairing_code());
        }
        if self.stage_link.ws_request_token.trim().is_empty() {
            self.stage_link.ws_request_token = format!("req-{}", generate_pairing_code());
        }
        if self
            .bridge_bus
            .companion_token
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
        {
            self.bridge_bus.companion_token = Some(self.local_pairing_code.clone());
        }
        self.bridge.clock_role = self.stage_link.clock_role.clone();
    }

    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&raw) {
                cfg.normalize();
                return cfg;
            }
        }
        let mut def = Self::default();
        def.normalize();
        def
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

/// Active incoming push prompt waiting for the user's Accept / Decline decision.
pub struct PendingTransferPrompt {
    pub request: IncomingTransferRequest,
    pub chosen_dest_dir: String,
    pub last_delta_dest: String,
    pub delta_preview: DeltaReport,
    pub trust_sender: bool,
    pub pairing_code: String,
    pub expected_code: String,
    pub received_pairing_code: Option<String>,
    pub pairing_code_input: String,
    pub pairing_confirmed: bool,
    pub pairing_error: Option<String>,
    pub set_as_default_dest: bool,
    pub dest_error: Option<String>,
    pub show_delta_files: bool,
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
        let missing_bytes = format_bytes(self.delta_preview.missing_bytes);
        format!(
            "{total_tracks} tracks · {total_bytes} ({new_tracks} new / {missing_bytes} to download, {existing_tracks} already on device)"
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

/// Active incoming outbound-pull offer awaiting user Accept / Decline.
#[derive(Clone, Debug)]
pub struct PendingPullOffer {
    pub notice: PullOfferNotice,
    pub chosen_dest_dir: String,
    pub trust_sender: bool,
    pub expected_code: String,
    pub received_pairing_code: Option<String>,
    pub pairing_code_input: String,
    pub sender_pairing_code_input: String,
    pub pairing_confirmed: bool,
    pub pairing_error: Option<String>,
    pub set_as_default_dest: bool,
    pub dest_error: Option<String>,
}

impl PendingPullOffer {
    pub fn title(&self) -> String {
        format!(
            "Outbound Pull Offer from {}",
            self.notice.sender_name
        )
    }

    pub fn scope_line(&self) -> String {
        if self.notice.scope_label.trim().is_empty() {
            self.notice.scope.as_label().to_string()
        } else {
            self.notice.scope_label.clone()
        }
    }

    pub fn size_line(&self) -> String {
        format!(
            "{} tracks · {} (from {}:{})",
            self.notice.total_tracks,
            format_bytes(self.notice.total_bytes),
            self.notice.sender_addr,
            self.notice.sender_port
        )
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

    fn state_label(&self) -> &'static str {
        match &self.status {
            TransferStatus::Receiving { .. } => "receiving",
            TransferStatus::Completed { .. } => "completed",
            TransferStatus::Declined { .. } => "declined",
            TransferStatus::Failed { .. } => "failed",
        }
    }
}

enum PullWorkerEvent {
    Started {
        transfer_id: String,
        sender_name: String,
        total_files: usize,
    },
    Progress {
        transfer_id: String,
        completed_files: usize,
        total_files: usize,
        current_file: String,
    },
    Completed {
        transfer_id: String,
        sender_name: String,
        summary: TransferCompleteResponse,
        dest_dir: PathBuf,
    },
    Failed {
        transfer_id: String,
        sender_name: String,
        error: String,
    },
}

/// Decoded pre-listen preview summary for a remote track (`Look-and-Copy`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteTrackPreviewState {
    pub uid_hex: String,
    pub label: String,
    pub content_type: String,
    pub total_bytes: u64,
    pub buffered_bytes: usize,
    pub summary: String,
}

/// State for browsing a remote peer's library read-only and pulling selected tracks/playlists.
#[derive(Clone, Debug, Default)]
pub struct RemoteBrowserState {
    pub peer: Option<PeerDevice>,
    pub pairing_code_input: String,
    pub search_query: String,
    pub selected_playlist_id: Option<i64>,
    pub catalog: Option<LibraryBrowseResponse>,
    pub picked_uids: BTreeSet<String>,
    pub preview: Option<RemoteTrackPreviewState>,
    pub loading: bool,
    pub preview_loading: bool,
    pub pulling: bool,
    pub status_message: Option<String>,
    pub error: Option<String>,
}

enum RemoteWorkerEvent {
    Catalog(Result<LibraryBrowseResponse, String>),
    Preview {
        uid_hex: String,
        label: String,
        res: Result<RemoteTrackPreview, String>,
    },
}

enum SyncDeltaWorkerEvent {
    Finished {
        peer_name: String,
        res: Result<(SyncDeltaExchangeResponse, Option<SyncDeltaMergeReport>), String>,
    },
}

/// Background networking controller + state model for Combine Link.
pub struct CombineLinkDaemon {
    pub config: CombineLinkConfig,
    pub config_path: PathBuf,
    pub registry: PeerRegistry,
    pub pending_prompts: Vec<PendingTransferPrompt>,
    pub pending_pull_offers: Vec<PendingPullOffer>,
    pub activities: Vec<TransferActivity>,
    pub dismissed_toast_ids: HashSet<String>,
    pub last_ipc_refresh: Option<IpcRefreshSignal>,
    pub peer_probes: HashMap<String, PeerReachability>,
    pub peer_probing: HashSet<String>,
    pub last_diagnostics: Option<NetworkDiagnosticsReport>,
    pub diagnostics_running: bool,
    pub last_stage_preflight: Option<StageLinkPreflightReport>,
    pub stage_preflight_running: bool,
    pub remote_browser: RemoteBrowserState,
    pub sync_policy: SyncDeltaPolicy,
    pub pending_conflicts: Vec<SyncConflict>,
    pub last_sync_report: Option<SyncDeltaMergeReport>,
    pub last_sync_status: Option<String>,
    pub sync_running: bool,
    pub last_error: Option<String>,
    pub discovery_port_fallback: bool,
    disable_live_probes: bool,
    discovery: Option<DiscoveryHandle>,
    server: Option<SyncServerHandle>,
    connectivity: ConnectivityMonitor,
    bridge_bus: BridgeBusHandle,
    stage_clock: StageClockHandle,
    stage_audio: StageAudioStreamHandle,
    ws_guest: Option<WsGuestServerHandle>,
    prolink: ProlinkHandle,
    loopback_only: bool,
    last_bus_sig: (bool, Option<u16>, TalkLightState, &'static str),
    prompt_rx: Receiver<IncomingTransferRequest>,
    event_rx: Receiver<ServerTransferEvent>,
    pull_tx: Sender<PullWorkerEvent>,
    pull_rx: Receiver<PullWorkerEvent>,
    probe_tx: Sender<(String, PeerReachability)>,
    probe_rx: Receiver<(String, PeerReachability)>,
    diag_tx: Sender<NetworkDiagnosticsReport>,
    diag_rx: Receiver<NetworkDiagnosticsReport>,
    stage_pf_tx: Sender<StageLinkPreflightReport>,
    stage_pf_rx: Receiver<StageLinkPreflightReport>,
    remote_tx: Sender<RemoteWorkerEvent>,
    remote_rx: Receiver<RemoteWorkerEvent>,
    sync_tx: Sender<SyncDeltaWorkerEvent>,
    sync_rx: Receiver<SyncDeltaWorkerEvent>,
    last_ipc_write: Instant,
    last_ipc_payload: Option<CombineLinkIpcStatus>,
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
        mut config: CombineLinkConfig,
        config_path: PathBuf,
        loopback_only: bool,
        disable_live_probes: bool,
    ) -> Result<Self, String> {
        config.normalize();

        let registry = PeerRegistry::new();
        registry.seed_trusted(config.trusted_device_ids.iter().cloned());

        let (prompt_tx, prompt_rx) = channel();
        let (event_tx, event_rx) = channel();
        let (pull_tx, pull_rx) = channel();
        let (probe_tx, probe_rx) = channel();
        let (diag_tx, diag_rx) = channel();
        let (stage_pf_tx, stage_pf_rx) = channel();
        let (remote_tx, remote_rx) = channel();
        let (sync_tx, sync_rx) = channel();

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

        server.seed_trusted_devices(config.trusted_device_ids.iter().cloned());
        server.set_pairing_policy(build_pairing_policy(&config));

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
        // Never leak the local verification pairing code in UDP broadcast beacons.
        disc_cfg.pairing_code = "000000".to_string();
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

        let mut bus_cfg = config.bridge_bus.clone();
        if disable_live_probes {
            // Avoid hitting live desk IP or colliding on global named pipe in loopback tests
            // unless explicitly overridden for a bridge bus test.
            if bus_cfg.dlive_host == DEFAULT_DLIVE_HOST {
                bus_cfg.dlive_enabled = false;
            }
            if bus_cfg.pipe_name == DEFAULT_MIDI_PIPE_NAME {
                bus_cfg.pipe_enabled = false;
            }
        }
        let bridge_bus = BridgeBusHandle::start(bus_cfg);
        let stage_clock = start_stage_clock(&config, loopback_only);
        let stage_audio = start_stage_audio(&config, loopback_only);
        let ws_guest = start_ws_guest(&config, loopback_only);
        let prolink = start_prolink(&config, loopback_only);
        let initial_bus_st = bridge_bus.status();
        let last_bus_sig = (
            initial_bus_st.dlive_connected,
            initial_bus_st.current_scene,
            initial_bus_st.talk_light,
            initial_bus_st.pilot_tone.short_label(),
        );

        let initial_conflicts = config
            .library_db_path
            .parent()
            .map(read_sync_conflicts)
            .unwrap_or_default();
        let initial_ipc_refresh = config
            .library_db_path
            .parent()
            .and_then(read_ipc_refresh_signal);

        let mut daemon = Self {
            config,
            config_path,
            registry,
            pending_prompts: Vec::new(),
            pending_pull_offers: Vec::new(),
            activities: Vec::new(),
            dismissed_toast_ids: HashSet::new(),
            last_ipc_refresh: initial_ipc_refresh,
            peer_probes: HashMap::new(),
            peer_probing: HashSet::new(),
            last_diagnostics: None,
            diagnostics_running: false,
            last_stage_preflight: None,
            stage_preflight_running: false,
            remote_browser: RemoteBrowserState::default(),
            sync_policy: SyncDeltaPolicy::LastWriteWins,
            pending_conflicts: initial_conflicts,
            last_sync_report: None,
            last_sync_status: None,
            sync_running: false,
            last_error: None,
            discovery_port_fallback,
            disable_live_probes,
            discovery: Some(discovery),
            server: Some(server),
            connectivity,
            bridge_bus,
            stage_clock,
            stage_audio,
            ws_guest,
            prolink,
            loopback_only,
            last_bus_sig,
            prompt_rx,
            event_rx,
            pull_tx,
            pull_rx,
            probe_tx,
            probe_rx,
            diag_tx,
            diag_rx,
            stage_pf_tx,
            stage_pf_rx,
            remote_tx,
            remote_rx,
            sync_tx,
            sync_rx,
            last_ipc_write: Instant::now() - Duration::from_secs(10),
            last_ipc_payload: None,
        };
        daemon.write_ipc_status(true);
        Ok(daemon)
    }

    pub fn sync_addr(&self) -> Option<SocketAddr> {
        self.server.as_ref().map(|s| s.local_addr())
    }

    pub fn discovery_addr(&self) -> Option<SocketAddr> {
        self.discovery.as_ref().map(|d| d.local_addr())
    }

    pub fn mdns_discovery_addr(&self) -> Option<SocketAddr> {
        self.discovery.as_ref().and_then(|d| d.mdns_local_addr())
    }

    pub fn add_discovery_target(&self, addr: SocketAddr) {
        if let Some(d) = &self.discovery {
            d.add_target(addr);
        }
    }

    pub fn add_mdns_discovery_target(&self, addr: SocketAddr) {
        if let Some(d) = &self.discovery {
            d.add_mdns_target(addr);
        }
    }

    pub fn ipc_status_path(&self) -> PathBuf {
        self.config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("combine-link-status.json")
    }

    fn expected_code_for_sender(&self, sender_device_id: &str) -> String {
        let local = self.config.local_pairing_code.trim();
        if !local.is_empty() && local != "000000" {
            local.to_string()
        } else {
            derive_pairing_code(&self.config.device_id, sender_device_id)
        }
    }

    fn should_auto_accept(&self, sender_device_id: &str) -> bool {
        if !self.config.trusted_device_ids.contains(sender_device_id) {
            return false;
        }
        if let Some(rec) = self
            .config
            .trusted_peers
            .iter()
            .find(|p| p.device_id == sender_device_id)
        {
            rec.auto_accept
        } else {
            self.config.auto_accept_trusted
        }
    }

    fn refresh_trusted_peer_seen(&mut self, device_id: &str, name: &str, ip: &str) {
        let mut changed = false;
        if let Some(rec) = self
            .config
            .trusted_peers
            .iter_mut()
            .find(|p| p.device_id == device_id)
        {
            if !name.trim().is_empty() && rec.friendly_name != name {
                rec.friendly_name = name.to_string();
                changed = true;
            }
            if !ip.trim().is_empty() && rec.last_seen_ip != ip {
                rec.last_seen_ip = ip.to_string();
                changed = true;
            }
        }
        if changed {
            self.save_config();
        }
    }

    /// Drains newly arrived transfer prompts, outbound-pull offers, worker events, and
    /// diagnostic results. Returns `true` if a new user confirmation prompt or pull offer arrived.
    pub fn poll(&mut self) -> bool {
        let mut new_prompt = false;
        let mut state_changed = false;

        while let Ok(req) = self.prompt_rx.try_recv() {
            let sender_id = req.manifest.sender_device_id.clone();
            let sender_name = req.manifest.sender_name.clone();
            let sender_ip = req.sender_addr.clone();
            let trusted = self.config.trusted_device_ids.contains(&sender_id);
            if trusted {
                self.refresh_trusted_peer_seen(&sender_id, &sender_name, &sender_ip);
            }
            if self.should_auto_accept(&sender_id) {
                let dest_dir = self.config.default_dest_dir.clone();
                req.accept(dest_dir, true);
                state_changed = true;
                continue;
            }

            let expected_code = self.expected_code_for_sender(&sender_id);
            let received_pairing_code = req.pairing_code.clone();
            let chosen_dest_dir = self.config.default_dest_dir.display().to_string();
            let delta_preview = req.delta_preview.clone();
            let pairing_confirmed = trusted || !self.config.require_pairing_code_for_untrusted;
            self.pending_prompts.push(PendingTransferPrompt {
                request: req,
                last_delta_dest: chosen_dest_dir.clone(),
                chosen_dest_dir,
                delta_preview,
                trust_sender: trusted,
                pairing_code: expected_code.clone(),
                expected_code,
                received_pairing_code,
                pairing_code_input: String::new(),
                pairing_confirmed,
                pairing_error: None,
                set_as_default_dest: false,
                dest_error: None,
                show_delta_files: false,
            });
            new_prompt = true;
            state_changed = true;
        }

        if let Some(server) = &self.server {
            let notices = server.take_offer_notices();
            for notice in notices {
                let sender_id = notice.sender_device_id.clone();
                let sender_name = notice.sender_name.clone();
                let sender_ip = notice.sender_addr.clone();
                let trusted = self.config.trusted_device_ids.contains(&sender_id);
                if trusted {
                    self.refresh_trusted_peer_seen(&sender_id, &sender_name, &sender_ip);
                }
                if self.should_auto_accept(&sender_id) {
                    self.spawn_outbound_pull(
                        notice,
                        self.config.default_dest_dir.clone(),
                        None,
                    );
                    state_changed = true;
                    continue;
                }

                let expected_code = self.expected_code_for_sender(&sender_id);
                let received_pairing_code = notice.pairing_code.clone();
                let pairing_confirmed = trusted || !self.config.require_pairing_code_for_untrusted;
                self.pending_pull_offers.push(PendingPullOffer {
                    notice,
                    chosen_dest_dir: self.config.default_dest_dir.display().to_string(),
                    trust_sender: trusted,
                    expected_code,
                    received_pairing_code,
                    pairing_code_input: String::new(),
                    sender_pairing_code_input: String::new(),
                    pairing_confirmed,
                    pairing_error: None,
                    set_as_default_dest: false,
                    dest_error: None,
                });
                new_prompt = true;
                state_changed = true;
            }
        }

        while let Ok(ev) = self.event_rx.try_recv() {
            state_changed = true;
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
                    self.bridge_bus.broadcast_library_import(
                        &transfer_id,
                        &sender_name,
                        summary.imported_created,
                        summary.imported_existing,
                        summary.db_rev,
                    );
                    self.last_ipc_refresh = self
                        .config
                        .library_db_path
                        .parent()
                        .and_then(read_ipc_refresh_signal);
                    self.dismissed_toast_ids.remove(&transfer_id);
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

        while let Ok(ev) = self.pull_rx.try_recv() {
            state_changed = true;
            let now = default_now_ms();
            match ev {
                PullWorkerEvent::Started {
                    transfer_id,
                    sender_name,
                    total_files,
                } => {
                    self.upsert_activity(TransferActivity {
                        transfer_id,
                        sender_name,
                        status: TransferStatus::Receiving {
                            completed_files: 0,
                            total_files,
                            last_file: "Pulling manifest...".to_string(),
                        },
                        updated_ms: now,
                    });
                }
                PullWorkerEvent::Progress {
                    transfer_id,
                    completed_files,
                    total_files,
                    current_file,
                } => {
                    if let Some(item) = self
                        .activities
                        .iter_mut()
                        .find(|a| a.transfer_id == transfer_id)
                    {
                        item.status = TransferStatus::Receiving {
                            completed_files,
                            total_files,
                            last_file: current_file,
                        };
                        item.updated_ms = now;
                    }
                }
                PullWorkerEvent::Completed {
                    transfer_id,
                    sender_name,
                    summary,
                    dest_dir,
                } => {
                    self.remote_browser.pulling = false;
                    self.remote_browser.picked_uids.clear();
                    self.remote_browser.status_message = Some(format!(
                        "Copied {} files from {} ({} imported)",
                        summary.files_written,
                        sender_name,
                        summary.imported_created + summary.imported_existing
                    ));
                    self.bridge_bus.broadcast_library_import(
                        &transfer_id,
                        &sender_name,
                        summary.imported_created,
                        summary.imported_existing,
                        summary.db_rev,
                    );
                    self.last_ipc_refresh = self
                        .config
                        .library_db_path
                        .parent()
                        .and_then(read_ipc_refresh_signal);
                    self.dismissed_toast_ids.remove(&transfer_id);
                    self.upsert_activity(TransferActivity {
                        transfer_id,
                        sender_name,
                        status: TransferStatus::Completed { summary, dest_dir },
                        updated_ms: now,
                    });
                }
                PullWorkerEvent::Failed {
                    transfer_id,
                    sender_name,
                    error,
                } => {
                    self.remote_browser.pulling = false;
                    self.remote_browser.error = Some(error.clone());
                    self.upsert_activity(TransferActivity {
                        transfer_id,
                        sender_name,
                        status: TransferStatus::Failed { error },
                        updated_ms: now,
                    });
                }
            }
        }

        while let Ok((device_id, reachability)) = self.probe_rx.try_recv() {
            self.peer_probing.remove(&device_id);
            self.peer_probes.insert(device_id, reachability);
        }

        while let Ok(report) = self.diag_rx.try_recv() {
            self.diagnostics_running = false;
            self.last_diagnostics = Some(report);
        }

        while let Ok(pf) = self.stage_pf_rx.try_recv() {
            self.stage_preflight_running = false;
            self.last_stage_preflight = Some(pf);
            state_changed = true;
        }

        while let Ok(ev) = self.remote_rx.try_recv() {
            state_changed = true;
            match ev {
                RemoteWorkerEvent::Catalog(res) => {
                    self.remote_browser.loading = false;
                    match res {
                        Ok(cat) => {
                            self.remote_browser.error = cat.error.clone();
                            self.remote_browser.catalog = Some(cat);
                        }
                        Err(e) => {
                            self.remote_browser.error = Some(e);
                        }
                    }
                }
                RemoteWorkerEvent::Preview {
                    uid_hex,
                    label,
                    res,
                } => {
                    self.remote_browser.preview_loading = false;
                    match res {
                        Ok(prev) => {
                            self.remote_browser.preview =
                                Some(summarize_audio_preview(&uid_hex, &label, &prev));
                            self.remote_browser.error = None;
                        }
                        Err(e) => {
                            self.remote_browser.error = Some(e);
                        }
                    }
                }
            }
        }

        while let Ok(ev) = self.sync_rx.try_recv() {
            state_changed = true;
            self.sync_running = false;
            match ev {
                SyncDeltaWorkerEvent::Finished { peer_name, res } => match res {
                    Ok((resp, local_rep)) => {
                        let remote_merged = resp.report.fields_merged + resp.report.cues_merged;
                        let local_merged = local_rep
                            .as_ref()
                            .map(|r| r.fields_merged + r.cues_merged)
                            .unwrap_or(0);
                        let conflicts_n = local_rep
                            .as_ref()
                            .map(|r| r.conflicts.len())
                            .unwrap_or(0);
                        if let Some(rep) = local_rep {
                            self.last_sync_report = Some(rep);
                        } else {
                            self.last_sync_report = Some(resp.report);
                        }
                        self.refresh_sync_conflicts();
                        self.last_sync_status = Some(format!(
                            "Synced with {peer_name}: {local_merged} local + {remote_merged} remote changes, {} active conflicts",
                            self.pending_conflicts.len().max(conflicts_n)
                        ));
                    }
                    Err(e) => {
                        self.last_sync_status = Some(format!("Sync with {peer_name} failed: {e}"));
                    }
                },
            }
        }

        let online_peers = self.online_peers();
        for p in &online_peers {
            if self.config.trusted_device_ids.contains(&p.device_id) {
                self.refresh_trusted_peer_seen(&p.device_id, &p.name, &p.addr);
            }
            if !self.loopback_only && self.config.stage_link.clock_enabled {
                if let Ok(ip) = p.addr.parse::<IpAddr>() {
                    self.stage_clock
                        .add_target(SocketAddr::new(ip, self.config.stage_link.clock_port));
                }
            }
        }
        self.connectivity.update_inputs(
            &self.config.bridge,
            &self.config.library_db_path,
            online_peers.len(),
        );

        // Bi-directional Companion <-> Stage Link routing
        for action in self.bridge_bus.take_pending_stage_actions() {
            state_changed = true;
            if action == "stage_clock_play_pause" {
                let st = self.stage_clock.status();
                self.stage_clock.set_transport(st.bpm, !st.playing, None);
            } else if action == "stage_run_preflight" {
                self.run_stage_link_preflight_async();
            } else if let Some(role_str) = action.strip_prefix("stage_role:") {
                self.set_stage_clock_role(parse_audiolink_role(role_str));
            } else if let Some(bpm_str) = action.strip_prefix("stage_bpm:") {
                if let Ok(bpm) = bpm_str.parse::<f64>() {
                    let st = self.stage_clock.status();
                    self.stage_clock.set_transport(bpm, st.playing, None);
                }
            } else if let Some(play_str) = action.strip_prefix("stage_playing:") {
                if let Ok(playing) = play_str.parse::<bool>() {
                    let st = self.stage_clock.status();
                    self.stage_clock.set_transport(st.bpm, playing, None);
                }
            }
        }

        let clk_st = self.stage_clock.status();
        let pf_label = self
            .last_stage_preflight
            .as_ref()
            .map(|p| p.overall_status.as_str())
            .unwrap_or("Standby");
        self.bridge_bus.update_stage_link_state(
            clk_st.running,
            clk_st.bpm,
            clk_st.playing,
            &clk_st.role,
            clk_st.peer_count,
            clk_st.drift_ppm,
            clk_st.jitter_us,
            pf_label,
        );

        let pl_st = self.prolink.status();
        let ws_np = self.ws_guest.as_ref().and_then(|w| w.snapshot().now_playing);
        let track_st = if ws_np.is_some() || pl_st.locked {
            let np = ws_np.unwrap_or_default();
            Some(CompanionTrackStatus {
                deck: if np.deck.is_empty() {
                    pl_st
                        .master_player
                        .map(|p| format!("CDJ P{p}"))
                        .unwrap_or_else(|| "Deck".to_string())
                } else {
                    np.deck
                },
                title: np.title,
                artist: np.artist,
                bpm: np.bpm.or_else(|| (pl_st.locked_bpm > 0.0).then_some(pl_st.locked_bpm)),
                key: np.key,
                prolink_locked: pl_st.locked,
                prolink_bpm: pl_st.locked_bpm,
                prolink_master_player: pl_st.master_player,
                prolink_beat_within_bar: pl_st.beat_within_bar,
            })
        } else {
            None
        };
        self.bridge_bus.update_track_status(track_st);

        let bus_st = self.bridge_bus.status();
        let bus_sig = (
            bus_st.dlive_connected,
            bus_st.current_scene,
            bus_st.talk_light,
            bus_st.pilot_tone.short_label(),
        );
        if bus_sig != self.last_bus_sig {
            self.last_bus_sig = bus_sig;
            state_changed = true;
        }

        if state_changed || self.last_ipc_write.elapsed() >= Duration::from_millis(900) {
            self.write_ipc_status(true);
        }

        new_prompt
    }

    pub fn bridge_bus(&self) -> &BridgeBusHandle {
        &self.bridge_bus
    }

    pub fn bridge_bus_status(&self) -> BridgeBusStatus {
        self.bridge_bus.status()
    }

    pub fn bridge_bus_midi_log(&self) -> Vec<MidiMonitorEntry> {
        self.bridge_bus.midi_log()
    }

    pub fn companion_addr(&self) -> Option<SocketAddr> {
        self.bridge_bus.companion_addr()
    }

    pub fn apply_bridge_bus_config(&mut self) {
        self.save_config();
        self.bridge_bus.stop();
        let mut bus_cfg = self.config.bridge_bus.clone();
        if self.disable_live_probes {
            if bus_cfg.dlive_host == DEFAULT_DLIVE_HOST {
                bus_cfg.dlive_enabled = false;
            }
            if bus_cfg.pipe_name == DEFAULT_MIDI_PIPE_NAME {
                bus_cfg.pipe_enabled = false;
            }
        }
        self.bridge_bus = BridgeBusHandle::start(bus_cfg);
        self.write_ipc_status(true);
    }

    pub fn update_bridge_bus_thresholds(&mut self) {
        self.bridge_bus.update_runtime_thresholds(
            self.config.bridge_bus.pilot_tone.clone(),
            self.config.bridge_bus.talk_light.clone(),
        );
        self.save_config();
        self.write_ipc_status(true);
    }

    pub fn set_stage_clock_role(&mut self, role: AudioLinkRole) {
        let role_str = audiolink_role_str(role).to_string();
        self.config.stage_link.clock_role = role_str.clone();
        self.config.bridge.clock_role = role_str;
        self.stage_clock.set_role(role);
        self.save_config();
        self.write_ipc_status(true);
    }

    /// Runs wired-LAN Stage Link preflight checks asynchronously.
    pub fn run_stage_link_preflight_async(&mut self) {
        if self.stage_preflight_running {
            return;
        }
        self.stage_preflight_running = true;
        let clock_port = self.config.stage_link.clock_port;
        let audio_port = self.config.stage_link.stage_audio_port;
        let test_mcast = !self.loopback_only;
        let tx = self.stage_pf_tx.clone();
        std::thread::spawn(move || {
            let rep =
                run_stage_link_preflight(clock_port, audio_port, test_mcast, Duration::from_millis(120));
            let _ = tx.send(rep);
        });
    }

    /// Runs wired-LAN Stage Link preflight checks synchronously (for tests & headless checks).
    pub fn run_stage_link_preflight_sync(&mut self, test_multicast: bool) -> StageLinkPreflightReport {
        let rep = run_stage_link_preflight(
            self.config.stage_link.clock_port,
            self.config.stage_link.stage_audio_port,
            test_multicast,
            Duration::from_millis(120),
        );
        self.last_stage_preflight = Some(rep.clone());
        rep
    }

    /// Reloads persisted field-level `SyncConflict` entries from `<library_dir>/sync/sync-conflicts.json`.
    pub fn refresh_sync_conflicts(&mut self) {
        self.pending_conflicts = self
            .config
            .library_db_path
            .parent()
            .map(read_sync_conflicts)
            .unwrap_or_default();
    }

    /// Resolves a field-level two-way `SyncConflict`, writes the choice to SQLite if remote/custom,
    /// clears the conflict record, and emits an IPC refresh signal.
    pub fn resolve_sync_conflict(
        &mut self,
        conflict_id: &str,
        choice: SyncConflictResolution,
    ) -> Result<SyncConflict, String> {
        let origin = SyncEditOrigin {
            user: self.config.device_name.clone(),
            machine_id: self.config.device_id.clone(),
            machine_name: self.config.device_name.clone(),
            updated_at_ms: default_now_ms(),
        };
        let resolved = sync_resolve_conflict(
            &self.config.library_db_path,
            &self.config.session_db_path,
            conflict_id,
            choice,
            origin,
        )
        .map_err(|e| e.to_string())?;
        self.refresh_sync_conflicts();
        self.last_sync_status = Some(format!(
            "Resolved {} on '{}' ({})",
            resolved.field.as_str(),
            resolved.track_label,
            resolved.resolution_note
        ));
        self.write_ipc_status(true);
        Ok(resolved)
    }

    /// Opens the remote read-only library browser for `peer` and immediately starts fetching its catalog.
    pub fn open_remote_browser(&mut self, peer: PeerDevice) {
        let pairing = peer.pairing_code.clone().unwrap_or_default();
        self.remote_browser = RemoteBrowserState {
            peer: Some(peer),
            pairing_code_input: pairing,
            ..RemoteBrowserState::default()
        };
        self.browse_remote_peer_async();
    }

    pub fn close_remote_browser(&mut self) {
        self.remote_browser = RemoteBrowserState::default();
    }

    /// Fetches the remote peer's read-only library catalog asynchronously (`GET /v1/library/browse`).
    pub fn browse_remote_peer_async(&mut self) {
        let Some(ref peer) = self.remote_browser.peer else {
            return;
        };
        let Ok(ip) = peer.addr.parse::<IpAddr>() else {
            self.remote_browser.error = Some(format!("Invalid peer address '{}'", peer.addr));
            return;
        };
        let addr = SocketAddr::new(ip, peer.sync_port);
        let local_id = self.config.device_id.clone();
        let code = (!self.remote_browser.pairing_code_input.trim().is_empty())
            .then(|| self.remote_browser.pairing_code_input.trim().to_string());
        let query = (!self.remote_browser.search_query.trim().is_empty())
            .then(|| self.remote_browser.search_query.trim().to_string());
        let pid = self.remote_browser.selected_playlist_id;
        let tx = self.remote_tx.clone();
        self.remote_browser.loading = true;
        self.remote_browser.error = None;
        std::thread::spawn(move || {
            let res = fetch_remote_library(
                addr,
                &local_id,
                code.as_deref(),
                query.as_deref(),
                pid,
                0,
                150,
            )
            .map_err(|e| e.to_string());
            let _ = tx.send(RemoteWorkerEvent::Catalog(res));
        });
    }

    /// Synchronous remote library browse helper (for tests and scripts).
    pub fn browse_remote_peer_sync(
        &mut self,
        peer: &PeerDevice,
        pairing_code: Option<&str>,
        query: Option<&str>,
        playlist_id: Option<i64>,
    ) -> Result<LibraryBrowseResponse, String> {
        let ip: IpAddr = peer
            .addr
            .parse()
            .map_err(|e| format!("Invalid peer address: {e}"))?;
        let addr = SocketAddr::new(ip, peer.sync_port);
        let cat = fetch_remote_library(
            addr,
            &self.config.device_id,
            pairing_code,
            query,
            playlist_id,
            0,
            150,
        )
        .map_err(|e| e.to_string())?;
        self.remote_browser.peer = Some(peer.clone());
        self.remote_browser.catalog = Some(cat.clone());
        Ok(cat)
    }

    /// Streams a bounded Look-and-Copy pre-listen audio chunk asynchronously (`GET /v1/library/preview`).
    pub fn preview_remote_track_async(&mut self, uid_hex: &str, label: &str) {
        let Some(ref peer) = self.remote_browser.peer else {
            return;
        };
        let Ok(ip) = peer.addr.parse::<IpAddr>() else {
            self.remote_browser.error = Some(format!("Invalid peer address '{}'", peer.addr));
            return;
        };
        let addr = SocketAddr::new(ip, peer.sync_port);
        let local_id = self.config.device_id.clone();
        let code = (!self.remote_browser.pairing_code_input.trim().is_empty())
            .then(|| self.remote_browser.pairing_code_input.trim().to_string());
        let uid = uid_hex.to_string();
        let lbl = label.to_string();
        let tx = self.remote_tx.clone();
        self.remote_browser.preview_loading = true;
        self.remote_browser.error = None;
        std::thread::spawn(move || {
            let res = fetch_remote_track_preview(addr, &local_id, code.as_deref(), &uid, 262_144)
                .map_err(|e| e.to_string());
            let _ = tx.send(RemoteWorkerEvent::Preview {
                uid_hex: uid,
                label: lbl,
                res,
            });
        });
    }

    /// Synchronous Look-and-Copy pre-listen preview helper.
    pub fn preview_remote_track_sync(
        &mut self,
        peer: &PeerDevice,
        pairing_code: Option<&str>,
        uid_hex: &str,
        label: &str,
    ) -> Result<RemoteTrackPreviewState, String> {
        let ip: IpAddr = peer
            .addr
            .parse()
            .map_err(|e| format!("Invalid peer address: {e}"))?;
        let addr = SocketAddr::new(ip, peer.sync_port);
        let prev = fetch_remote_track_preview(
            addr,
            &self.config.device_id,
            pairing_code,
            uid_hex,
            262_144,
        )
        .map_err(|e| e.to_string())?;
        let state = summarize_audio_preview(uid_hex, label, &prev);
        self.remote_browser.preview = Some(state.clone());
        Ok(state)
    }

    /// Requests a pull offer for picked tracks or playlist from the browsed peer and copies into
    /// `dest_dir` + local SQLite DB + IPC refresh signal (`Look-and-Copy`).
    pub fn pull_remote_selection_async(
        &mut self,
        scope: SyncScope,
        playlist_ids: Vec<i64>,
        track_uids: Vec<String>,
        dest_dir: PathBuf,
    ) -> Result<(), String> {
        let Some(ref peer) = self.remote_browser.peer else {
            return Err("No remote peer selected".to_string());
        };
        let ip: IpAddr = peer
            .addr
            .parse()
            .map_err(|e| format!("Invalid peer address: {e}"))?;
        let addr = SocketAddr::new(ip, peer.sync_port);
        let code = (!self.remote_browser.pairing_code_input.trim().is_empty())
            .then(|| self.remote_browser.pairing_code_input.trim().to_string());
        let valid_dest = validate_incoming_dest_dir(&dest_dir, Some(&self.config.library_db_path))?;

        let req = LibraryPullOfferRequest {
            requester_device_id: self.config.device_id.clone(),
            requester_name: self.config.device_name.clone(),
            scope,
            playlist_ids,
            track_uids,
        };
        let peer_id = peer.device_id.clone();
        let peer_name = peer.name.clone();
        let lib_db = self.config.library_db_path.clone();
        let sess_db = self.config.session_db_path.clone();
        let tx = self.pull_tx.clone();
        self.remote_browser.pulling = true;
        self.remote_browser.status_message = Some(format!("Requesting copy from {peer_name}..."));

        std::thread::spawn(move || {
            let offer = match request_remote_pull_offer(addr, code.as_deref(), &req) {
                Ok(o) if o.accepted => o,
                Ok(o) => {
                    let _ = tx.send(PullWorkerEvent::Failed {
                        transfer_id: format!("copy-{}", default_now_ms()),
                        sender_name: peer_name,
                        error: o.reason.unwrap_or_else(|| "Offer declined".to_string()),
                    });
                    return;
                }
                Err(e) => {
                    let _ = tx.send(PullWorkerEvent::Failed {
                        transfer_id: format!("copy-{}", default_now_ms()),
                        sender_name: peer_name,
                        error: e.to_string(),
                    });
                    return;
                }
            };
            let _ = tx.send(PullWorkerEvent::Started {
                transfer_id: offer.offer_id.clone(),
                sender_name: peer_name.clone(),
                total_files: offer.track_count,
            });
            let tid = offer.offer_id.clone();
            let res = pull_from_sender_offer(
                addr,
                &offer.offer_id,
                PullOfferOptions {
                    dest_dir: valid_dest.clone(),
                    library_db_path: Some(lib_db),
                    session_db_path: Some(sess_db),
                    pairing_code: code,
                    range_chunk_bytes: Some(262_144),
                },
                &mut |phase| {
                    if let TransferPhase::Transferring {
                        completed_files,
                        total_files,
                        current_file,
                        ..
                    } = phase
                    {
                        let _ = tx.send(PullWorkerEvent::Progress {
                            transfer_id: tid.clone(),
                            completed_files,
                            total_files,
                            current_file,
                        });
                    }
                },
            );
            let _ = peer_id;
            match res {
                Ok(summary) => {
                    let _ = tx.send(PullWorkerEvent::Completed {
                        transfer_id: tid,
                        sender_name: peer_name,
                        summary,
                        dest_dir: valid_dest,
                    });
                }
                Err(e) => {
                    let _ = tx.send(PullWorkerEvent::Failed {
                        transfer_id: tid,
                        sender_name: peer_name,
                        error: e.to_string(),
                    });
                }
            }
        });
        Ok(())
    }

    /// Triggers an asynchronous bidirectional `SyncDelta` exchange with `peer` (`V3-010`).
    pub fn sync_delta_with_peer_async(&mut self, peer: &PeerDevice, pairing_code: Option<&str>) {
        if self.sync_running {
            return;
        }
        let Ok(ip) = peer.addr.parse::<IpAddr>() else {
            self.last_sync_status = Some(format!("Invalid peer address '{}'", peer.addr));
            return;
        };
        let addr = SocketAddr::new(ip, peer.sync_port);
        let peer_name = peer.name.clone();
        let db_path = self.config.library_db_path.clone();
        let sess_path = self.config.session_db_path.clone();
        let dev_id = self.config.device_id.clone();
        let dev_name = self.config.device_name.clone();
        let is_master = self.config.stage_link.clock_role == "Master";
        let policy = self.sync_policy;
        let code = pairing_code
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| peer.pairing_code.clone());
        let tx = self.sync_tx.clone();
        self.sync_running = true;
        self.last_sync_status = Some(format!("Syncing metadata delta with {peer_name}..."));

        std::thread::spawn(move || {
            let res = (|| -> Result<(SyncDeltaExchangeResponse, Option<SyncDeltaMergeReport>), String> {
                let local_delta = build_sync_delta_from_library(
                    &db_path,
                    &dev_id,
                    &dev_name,
                    &dev_name,
                    is_master,
                    policy,
                    0,
                )
                .map_err(|e| e.to_string())?;
                let (resp, local_rep) = exchange_sync_delta(
                    addr,
                    code.as_deref(),
                    &local_delta,
                    Some(&db_path),
                    Some(&sess_path),
                )
                .map_err(|e| e.to_string())?;
                if let Some(ref rep) = local_rep {
                    if rep.fields_merged > 0 || rep.cues_merged > 0 {
                        if let Some(lib_dir) = db_path.parent() {
                            let mut sig_manifest =
                                SyncManifest::new(&dev_id, &peer_name, "Combine Link", SyncScope::Tracks);
                            sig_manifest.transfer_id = local_delta.delta_id.clone();
                            let summary = SqliteImportSummary {
                                existing: rep.tracks_matched_by_sha256 + rep.tracks_matched_by_uid,
                                db_rev: rep.db_rev,
                                ..Default::default()
                            };
                            let _ = write_ipc_refresh_signal(lib_dir, &summary, &sig_manifest);
                        }
                    }
                }
                Ok((resp, local_rep))
            })();
            let _ = tx.send(SyncDeltaWorkerEvent::Finished { peer_name, res });
        });
    }

    /// Synchronous bidirectional `SyncDelta` exchange with `peer` (`V3-010`).
    pub fn sync_delta_with_peer_sync(
        &mut self,
        peer: &PeerDevice,
        pairing_code: Option<&str>,
    ) -> Result<(SyncDeltaExchangeResponse, Option<SyncDeltaMergeReport>), String> {
        let ip: IpAddr = peer
            .addr
            .parse()
            .map_err(|e| format!("Invalid peer address: {e}"))?;
        let addr = SocketAddr::new(ip, peer.sync_port);
        let is_master = self.config.stage_link.clock_role == "Master";
        let local_delta = build_sync_delta_from_library(
            &self.config.library_db_path,
            &self.config.device_id,
            &self.config.device_name,
            &self.config.device_name,
            is_master,
            self.sync_policy,
            0,
        )
        .map_err(|e| e.to_string())?;
        let (resp, local_rep) = exchange_sync_delta(
            addr,
            pairing_code,
            &local_delta,
            Some(&self.config.library_db_path),
            Some(&self.config.session_db_path),
        )
        .map_err(|e| e.to_string())?;
        if let Some(ref rep) = local_rep {
            if rep.fields_merged > 0 || rep.cues_merged > 0 {
                if let Some(lib_dir) = self.config.library_db_path.parent() {
                    let mut sig_manifest = SyncManifest::new(
                        &self.config.device_id,
                        &peer.name,
                        "Combine Link",
                        SyncScope::Tracks,
                    );
                    sig_manifest.transfer_id = local_delta.delta_id.clone();
                    let summary = SqliteImportSummary {
                        existing: rep.tracks_matched_by_sha256 + rep.tracks_matched_by_uid,
                        db_rev: rep.db_rev,
                        ..Default::default()
                    };
                    let _ = write_ipc_refresh_signal(lib_dir, &summary, &sig_manifest);
                }
            }
            self.last_sync_report = Some(rep.clone());
        }
        self.refresh_sync_conflicts();
        self.write_ipc_status(true);
        Ok((resp, local_rep))
    }

    pub fn stage_clock_status(&self) -> StageClockStatus {
        self.stage_clock.status()
    }

    pub fn stage_clock_addr(&self) -> Option<SocketAddr> {
        self.stage_clock.local_addr()
    }

    pub fn add_stage_clock_target(&self, addr: SocketAddr) {
        self.stage_clock.add_target(addr);
    }

    pub fn set_stage_clock_transport(&self, bpm: f64, playing: bool, phase: Option<f64>) {
        self.stage_clock.set_transport(bpm, playing, phase);
    }

    pub fn stage_audio_stats(&self) -> StageAudioJitterStats {
        self.stage_audio.stats()
    }

    pub fn stage_audio_addr(&self) -> Option<SocketAddr> {
        self.stage_audio.local_addr()
    }

    pub fn stage_audio_stream(&self) -> &StageAudioStreamHandle {
        &self.stage_audio
    }

    pub fn set_stage_audio_delay_ms(&mut self, ms: f32) {
        self.config.stage_link.jitter_buffer_ms = ms.clamp(0.5, 50.0);
        self.stage_audio
            .set_target_delay_ms(self.config.stage_link.jitter_buffer_ms);
        self.save_config();
        self.write_ipc_status(true);
    }

    pub fn ws_guest_addr(&self) -> Option<SocketAddr> {
        self.ws_guest.as_ref().map(|w| w.local_addr())
    }

    pub fn ws_guest(&self) -> Option<&WsGuestServerHandle> {
        self.ws_guest.as_ref()
    }

    pub fn prolink_status(&self) -> ProlinkStatus {
        self.prolink.status()
    }

    pub fn prolink_addrs(&self) -> Option<(SocketAddr, SocketAddr, SocketAddr)> {
        Some((
            self.prolink.keepalive_addr()?,
            self.prolink.beat_addr()?,
            self.prolink.status_addr()?,
        ))
    }

    pub fn prolink_handle(&self) -> &ProlinkHandle {
        &self.prolink
    }

    pub fn set_prolink_enabled(&mut self, enabled: bool) {
        if self.config.stage_link.prolink_enabled == enabled {
            return;
        }
        self.config.stage_link.prolink_enabled = enabled;
        self.apply_stage_link_settings();
    }

    pub fn set_prolink_role(&mut self, role: ProlinkRole) {
        let role_str = match role {
            ProlinkRole::Follower => "Follower",
            ProlinkRole::Leader => "Leader",
            ProlinkRole::Auto => "Auto",
        };
        self.config.stage_link.prolink_role = role_str.to_string();
        self.prolink.set_role(role);
        self.save_config();
        self.write_ipc_status(true);
    }

    pub fn set_prolink_transport(
        &self,
        bpm: f64,
        playing: bool,
        pitch: f64,
        beat_within_bar: Option<u8>,
    ) {
        self.prolink
            .set_leader_transport(bpm, playing, pitch, beat_within_bar);
    }

    pub fn apply_stage_link_settings(&mut self) {
        self.save_config();
        self.stage_clock.stop();
        self.stage_audio.stop();
        if let Some(mut ws) = self.ws_guest.take() {
            ws.stop();
        }
        self.prolink.stop();
        self.stage_clock = start_stage_clock(&self.config, self.loopback_only);
        self.stage_audio = start_stage_audio(&self.config, self.loopback_only);
        self.ws_guest = start_ws_guest(&self.config, self.loopback_only);
        self.prolink = start_prolink(&self.config, self.loopback_only);
        self.write_ipc_status(true);
    }

    pub fn connectivity_snapshot(&self) -> LiveConnectivitySnapshot {
        self.connectivity.snapshot()
    }

    pub fn bridge_summary_short(&self) -> String {
        let snap = self.connectivity.snapshot();
        bridge_summary_short(&self.config.bridge, &snap)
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

    /// Returns all saved trusted peers (online and offline) sorted by friendly name.
    pub fn saved_trusted_peers(&self) -> Vec<TrustedPeerRecord> {
        self.config.trusted_peers.clone()
    }

    /// Returns saved trusted peers that are not currently online.
    pub fn offline_trusted_peers(&self) -> Vec<TrustedPeerRecord> {
        let online_ids: HashSet<String> =
            self.online_peers().into_iter().map(|p| p.device_id).collect();
        self.config
            .trusted_peers
            .iter()
            .filter(|p| !online_ids.contains(&p.device_id))
            .cloned()
            .collect()
    }

    /// Confirms the 4–6 digit pairing code on a pending incoming transfer prompt.
    pub fn confirm_prompt_pairing(&mut self, index: usize, code: &str) -> Result<(), String> {
        let Some(prompt) = self.pending_prompts.get_mut(index) else {
            return Err("Transfer prompt no longer pending".to_string());
        };
        let candidate = if code.trim().is_empty() {
            prompt.pairing_code_input.trim().to_string()
        } else {
            code.trim().to_string()
        };
        match verify_pairing_code_input(&candidate, &prompt.expected_code) {
            Ok(()) => {
                prompt.pairing_code_input = candidate;
                prompt.pairing_confirmed = true;
                prompt.pairing_error = None;
                Ok(())
            }
            Err(err) => {
                prompt.pairing_confirmed = false;
                prompt.pairing_error = Some(err.clone());
                Err(err)
            }
        }
    }

    /// One-click confirmation when the sender already supplied a matching code in the handshake.
    pub fn confirm_prompt_received_match(&mut self, index: usize) -> Result<(), String> {
        let Some(prompt) = self.pending_prompts.get(index) else {
            return Err("Transfer prompt no longer pending".to_string());
        };
        let Some(received) = prompt.received_pairing_code.clone() else {
            return Err("Sender did not supply a pairing code".to_string());
        };
        self.confirm_prompt_pairing(index, &received)
    }

    /// Confirms the 4–6 digit pairing code on a pending outbound-pull offer.
    pub fn confirm_pull_offer_pairing(&mut self, index: usize, code: &str) -> Result<(), String> {
        let Some(offer) = self.pending_pull_offers.get_mut(index) else {
            return Err("Pull offer no longer pending".to_string());
        };
        let candidate = if code.trim().is_empty() {
            offer.pairing_code_input.trim().to_string()
        } else {
            code.trim().to_string()
        };
        match verify_pairing_code_input(&candidate, &offer.expected_code) {
            Ok(()) => {
                offer.pairing_code_input = candidate;
                offer.pairing_confirmed = true;
                offer.pairing_error = None;
                Ok(())
            }
            Err(err) => {
                offer.pairing_confirmed = false;
                offer.pairing_error = Some(err.clone());
                Err(err)
            }
        }
    }

    /// Validates pairing confirmation and destination folder before accepting a pending push prompt.
    pub fn accept_prompt(&mut self, index: usize) -> Result<(), String> {
        if index >= self.pending_prompts.len() {
            return Err("Prompt index out of range".to_string());
        }

        let library_db = self.config.library_db_path.clone();
        let require_code = self.config.require_pairing_code_for_untrusted;
        let is_trusted = self
            .config
            .trusted_device_ids
            .contains(&self.pending_prompts[index].request.manifest.sender_device_id);

        let dest_dir = {
            let prompt = &mut self.pending_prompts[index];
            let raw_dest = prompt.chosen_dest_dir.trim();
            let candidate = if raw_dest.is_empty() {
                self.config.default_dest_dir.clone()
            } else {
                PathBuf::from(raw_dest)
            };
            match validate_incoming_dest_dir(&candidate, Some(&library_db)) {
                Ok(valid) => {
                    prompt.dest_error = None;
                    valid
                }
                Err(err) => {
                    prompt.dest_error = Some(err.clone());
                    self.last_error = Some(err.clone());
                    return Err(err);
                }
            }
        };

        if !is_trusted && require_code {
            let prompt = &mut self.pending_prompts[index];
            if !prompt.pairing_confirmed {
                if !prompt.pairing_code_input.trim().is_empty() {
                    if let Err(err) =
                        verify_pairing_code_input(&prompt.pairing_code_input, &prompt.expected_code)
                    {
                        prompt.pairing_error = Some(err.clone());
                        self.last_error = Some(err.clone());
                        return Err(err);
                    }
                    prompt.pairing_confirmed = true;
                    prompt.pairing_error = None;
                } else {
                    let err =
                        "Confirm or enter the matching 4–6 digit pairing code before accepting"
                            .to_string();
                    prompt.pairing_error = Some(err.clone());
                    self.last_error = Some(err.clone());
                    return Err(err);
                }
            }
        }

        let prompt = self.pending_prompts.remove(index);
        if prompt.trust_sender {
            self.trust_peer(
                &prompt.request.manifest.sender_device_id,
                &prompt.request.manifest.sender_name,
                &prompt.request.sender_addr,
                self.config.auto_accept_trusted,
            );
        }
        if prompt.set_as_default_dest {
            self.set_default_dest_dir(dest_dir.clone());
        }

        prompt.request.accept(dest_dir, prompt.trust_sender);
        self.last_error = None;
        self.write_ipc_status(true);
        Ok(())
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
        self.write_ipc_status(true);
    }

    /// Validates pairing confirmation and destination folder, then pulls the sender offer outbound.
    pub fn accept_pull_offer(&mut self, index: usize) -> Result<(), String> {
        if index >= self.pending_pull_offers.len() {
            return Err("Pull offer index out of range".to_string());
        }

        let library_db = self.config.library_db_path.clone();
        let require_code = self.config.require_pairing_code_for_untrusted;
        let is_trusted = self
            .config
            .trusted_device_ids
            .contains(&self.pending_pull_offers[index].notice.sender_device_id);

        let dest_dir = {
            let offer = &mut self.pending_pull_offers[index];
            let raw_dest = offer.chosen_dest_dir.trim();
            let candidate = if raw_dest.is_empty() {
                self.config.default_dest_dir.clone()
            } else {
                PathBuf::from(raw_dest)
            };
            match validate_incoming_dest_dir(&candidate, Some(&library_db)) {
                Ok(valid) => {
                    offer.dest_error = None;
                    valid
                }
                Err(err) => {
                    offer.dest_error = Some(err.clone());
                    self.last_error = Some(err.clone());
                    return Err(err);
                }
            }
        };

        if !is_trusted && require_code {
            let offer = &mut self.pending_pull_offers[index];
            if !offer.pairing_confirmed {
                if !offer.pairing_code_input.trim().is_empty() {
                    if let Err(err) =
                        verify_pairing_code_input(&offer.pairing_code_input, &offer.expected_code)
                    {
                        offer.pairing_error = Some(err.clone());
                        self.last_error = Some(err.clone());
                        return Err(err);
                    }
                    offer.pairing_confirmed = true;
                    offer.pairing_error = None;
                } else {
                    let err =
                        "Confirm or enter the matching 4–6 digit pairing code before pulling"
                            .to_string();
                    offer.pairing_error = Some(err.clone());
                    self.last_error = Some(err.clone());
                    return Err(err);
                }
            }
        }

        let offer = self.pending_pull_offers.remove(index);
        if offer.trust_sender {
            self.trust_peer(
                &offer.notice.sender_device_id,
                &offer.notice.sender_name,
                &offer.notice.sender_addr,
                self.config.auto_accept_trusted,
            );
        }
        if offer.set_as_default_dest {
            self.set_default_dest_dir(dest_dir.clone());
        }

        let sender_code = offer.sender_pairing_code_input.trim().to_string();
        let code = if !sender_code.is_empty() {
            Some(sender_code)
        } else {
            offer.received_pairing_code.or_else(|| {
                let c = offer.pairing_code_input.trim().to_string();
                if c.is_empty() {
                    None
                } else {
                    Some(c)
                }
            })
        };
        self.spawn_outbound_pull(offer.notice, dest_dir, code);
        self.last_error = None;
        self.write_ipc_status(true);
        Ok(())
    }

    pub fn decline_pull_offer(&mut self, index: usize, reason: &str) {
        if index >= self.pending_pull_offers.len() {
            return;
        }
        let offer = self.pending_pull_offers.remove(index);
        self.upsert_activity(TransferActivity {
            transfer_id: offer.notice.offer_id.clone(),
            sender_name: offer.notice.sender_name.clone(),
            status: TransferStatus::Declined {
                reason: reason.to_string(),
            },
            updated_ms: default_now_ms(),
        });
        self.write_ipc_status(true);
    }

    fn spawn_outbound_pull(
        &mut self,
        notice: PullOfferNotice,
        dest_dir: PathBuf,
        pairing_code: Option<String>,
    ) {
        let transfer_id = notice.offer_id.clone();
        let sender_name = notice.sender_name.clone();
        let total_files = notice.total_tracks;
        let lib_db = self.config.library_db_path.clone();
        let sess_db = self.config.session_db_path.clone();
        let tx = self.pull_tx.clone();

        self.upsert_activity(TransferActivity {
            transfer_id: transfer_id.clone(),
            sender_name: sender_name.clone(),
            status: TransferStatus::Receiving {
                completed_files: 0,
                total_files,
                last_file: "Connecting to sender offer...".to_string(),
            },
            updated_ms: default_now_ms(),
        });

        std::thread::spawn(move || {
            let _ = tx.send(PullWorkerEvent::Started {
                transfer_id: transfer_id.clone(),
                sender_name: sender_name.clone(),
                total_files,
            });
            let addr_str = format!("{}:{}", notice.sender_addr, notice.sender_port);
            let Ok(sender_addr) = addr_str.parse::<SocketAddr>() else {
                let _ = tx.send(PullWorkerEvent::Failed {
                    transfer_id,
                    sender_name,
                    error: format!("Invalid sender offer address '{addr_str}'"),
                });
                return;
            };

            let res = pull_from_sender_offer(
                sender_addr,
                &notice.offer_id,
                PullOfferOptions {
                    dest_dir: dest_dir.clone(),
                    library_db_path: Some(lib_db),
                    session_db_path: Some(sess_db),
                    pairing_code,
                    range_chunk_bytes: Some(262_144),
                },
                &mut |phase| {
                    if let TransferPhase::Transferring {
                        completed_files,
                        total_files,
                        current_file,
                        ..
                    } = phase
                    {
                        let _ = tx.send(PullWorkerEvent::Progress {
                            transfer_id: transfer_id.clone(),
                            completed_files,
                            total_files,
                            current_file,
                        });
                    }
                },
            );

            match res {
                Ok(summary) => {
                    let _ = tx.send(PullWorkerEvent::Completed {
                        transfer_id,
                        sender_name,
                        summary,
                        dest_dir,
                    });
                }
                Err(e) => {
                    let _ = tx.send(PullWorkerEvent::Failed {
                        transfer_id,
                        sender_name,
                        error: e.to_string(),
                    });
                }
            }
        });
    }

    pub fn register_pull_offer(
        &self,
        manifest: SyncManifest,
        source_files: &HashMap<String, PathBuf>,
    ) -> Result<String, String> {
        let Some(server) = &self.server else {
            return Err("Sync server not running".to_string());
        };
        server
            .register_offer(manifest, source_files)
            .map_err(|e| e.to_string())
    }

    pub fn remove_pull_offer(&self, offer_id: &str) -> bool {
        self.server
            .as_ref()
            .map(|s| s.remove_offer(offer_id))
            .unwrap_or(false)
    }

    pub fn send_pull_offer_to_peer(
        &self,
        peer_addr: SocketAddr,
        notice: &PullOfferNotice,
    ) -> Result<(), String> {
        send_pull_offer_notice(peer_addr, notice).map_err(|e| e.to_string())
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
        self.write_ipc_status(true);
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
        self.write_ipc_status(true);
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
        self.write_ipc_status(true);
    }

    pub fn probe_connectivity_now(&self) {
        self.connectivity.probe_now(!self.disable_live_probes);
    }

    /// Triggers an asynchronous live `/v1/health` reachability test against a discovered peer.
    pub fn probe_peer_async(&mut self, peer: &PeerDevice) {
        if self.peer_probing.contains(&peer.device_id) {
            return;
        }
        self.peer_probing.insert(peer.device_id.clone());
        let id = peer.device_id.clone();
        let addr = peer.addr.clone();
        let port = peer.sync_port;
        let udp_seen = peer.online;
        let tx = self.probe_tx.clone();
        std::thread::spawn(move || {
            let res = probe_peer_connection(&addr, port, udp_seen, Duration::from_millis(800));
            let _ = tx.send((id, res));
        });
    }

    /// Runs a synchronous live `/v1/health` reachability probe against a peer in `registry`.
    pub fn probe_peer_sync(&mut self, device_id: &str) -> Option<PeerReachability> {
        let peer = self.registry.get(device_id)?;
        let res = probe_peer_connection(
            &peer.addr,
            peer.sync_port,
            peer.online,
            Duration::from_millis(800),
        );
        self.peer_probes.insert(device_id.to_string(), res.clone());
        Some(res)
    }

    /// Launches local network, UDP/TCP port, and read-only Windows Firewall diagnostics in the
    /// background so the UI never blocks.
    pub fn run_diagnostics_async(&mut self) {
        if self.diagnostics_running {
            return;
        }
        self.diagnostics_running = true;
        let disc_cfg_port = self.config.discovery_port;
        let disc_bound_port = self.discovery_addr().map(|a| a.port()).unwrap_or(0);
        let disc_fallback = self.discovery_port_fallback;
        let tcp_cfg_port = self.config.transfer_port;
        let tcp_bound_port = self.sync_addr().map(|a| a.port()).unwrap_or(0);
        let run_fw = !self.disable_live_probes;
        let tx = self.diag_tx.clone();
        std::thread::spawn(move || {
            let report = collect_diagnostics(
                disc_cfg_port,
                disc_bound_port,
                disc_fallback,
                tcp_cfg_port,
                tcp_bound_port,
                run_fw,
            );
            let _ = tx.send(report);
        });
    }

    /// Runs local network & reachability diagnostics synchronously (used in tests and CLI checks).
    pub fn run_diagnostics_sync(&mut self, run_firewall_query: bool) -> NetworkDiagnosticsReport {
        let report = collect_diagnostics(
            self.config.discovery_port,
            self.discovery_addr().map(|a| a.port()).unwrap_or(0),
            self.discovery_port_fallback,
            self.config.transfer_port,
            self.sync_addr().map(|a| a.port()).unwrap_or(0),
            run_firewall_query,
        );
        self.last_diagnostics = Some(report.clone());
        report
    }

    pub fn trust_peer(
        &mut self,
        device_id: &str,
        friendly_name: &str,
        last_seen_ip: &str,
        auto_accept: bool,
    ) {
        let id = device_id.trim().to_string();
        if id.is_empty() {
            return;
        }
        let now = default_now_ms();
        self.config.trusted_device_ids.insert(id.clone());
        if let Some(rec) = self
            .config
            .trusted_peers
            .iter_mut()
            .find(|p| p.device_id == id)
        {
            if !friendly_name.trim().is_empty() {
                rec.friendly_name = friendly_name.to_string();
            }
            if !last_seen_ip.trim().is_empty() {
                rec.last_seen_ip = last_seen_ip.to_string();
            }
            rec.auto_accept = auto_accept;
        } else {
            self.config.trusted_peers.push(TrustedPeerRecord {
                device_id: id.clone(),
                friendly_name: if friendly_name.trim().is_empty() {
                    id.clone()
                } else {
                    friendly_name.to_string()
                },
                paired_at_epoch_ms: now,
                last_seen_ip: last_seen_ip.to_string(),
                auto_accept,
            });
        }
        self.config.normalize();
        self.registry.set_trusted(&id, true);
        if let Some(s) = &self.server {
            s.set_trusted_device(&id, true);
        }
        self.save_config();
        self.write_ipc_status(true);
    }

    pub fn revoke_trust(&mut self, device_id: &str) {
        self.config.trusted_device_ids.remove(device_id);
        self.config
            .trusted_peers
            .retain(|p| p.device_id != device_id);
        self.registry.set_trusted(device_id, false);
        if let Some(s) = &self.server {
            s.set_trusted_device(device_id, false);
        }
        self.save_config();
        self.write_ipc_status(true);
    }

    pub fn set_peer_auto_accept(&mut self, device_id: &str, auto_accept: bool) {
        if let Some(rec) = self
            .config
            .trusted_peers
            .iter_mut()
            .find(|p| p.device_id == device_id)
        {
            rec.auto_accept = auto_accept;
            self.save_config();
            self.write_ipc_status(true);
        }
    }

    pub fn toggle_trust(&mut self, device_id: &str) {
        if self.config.trusted_device_ids.contains(device_id) {
            self.revoke_trust(device_id);
        } else {
            let (name, ip) = self
                .registry
                .get(device_id)
                .map(|p| (p.name, p.addr))
                .unwrap_or_else(|| (device_id.to_string(), String::new()));
            self.trust_peer(device_id, &name, &ip, self.config.auto_accept_trusted);
        }
    }

    pub fn toggle_auto_accept_trusted(&mut self) {
        let next = !self.config.auto_accept_trusted;
        self.config.auto_accept_trusted = next;
        for rec in &mut self.config.trusted_peers {
            rec.auto_accept = next;
        }
        self.save_config();
        self.write_ipc_status(true);
    }

    pub fn set_require_pairing_code_for_untrusted(&mut self, require: bool) {
        self.config.require_pairing_code_for_untrusted = require;
        self.sync_pairing_policy();
        self.save_config();
        self.write_ipc_status(true);
    }

    pub fn regenerate_pairing_code(&mut self) -> String {
        let code = generate_pairing_code();
        self.config.local_pairing_code = code.clone();
        self.sync_pairing_policy();
        self.save_config();
        self.write_ipc_status(true);
        code
    }

    pub fn sync_pairing_policy(&self) {
        if let Some(server) = &self.server {
            server.set_pairing_policy(build_pairing_policy(&self.config));
        }
    }

    pub fn save_config(&mut self) {
        if let Err(e) = self.config.save(&self.config_path) {
            self.last_error = Some(e);
        } else {
            self.last_error = None;
        }
    }

    pub fn build_ipc_status(&self, online: bool) -> CombineLinkIpcStatus {
        let online_peers = self.online_peers();
        let snap = self.connectivity.snapshot();
        let bus_st = self.bridge_bus.status();
        let mut trusted_ids: Vec<String> = self.config.trusted_device_ids.iter().cloned().collect();
        trusted_ids.sort();
        let recent_transfers = self
            .activities
            .iter()
            .take(5)
            .map(|a| IpcTransferSummary {
                transfer_id: a.transfer_id.clone(),
                sender_name: a.sender_name.clone(),
                state: a.state_label().to_string(),
                banner: a.banner_text(),
                updated_ms: a.updated_ms,
            })
            .collect();

        let prolink_st = self.prolink.status();
        CombineLinkIpcStatus {
            version: 1,
            online,
            updated_at_ms: default_now_ms(),
            pid: std::process::id(),
            device_id: self.config.device_id.clone(),
            device_name: self.config.device_name.clone(),
            sync_port: self
                .sync_addr()
                .map(|a| a.port())
                .unwrap_or(self.config.transfer_port),
            discovery_port: self
                .discovery_addr()
                .map(|a| a.port())
                .unwrap_or(self.config.discovery_port),
            discovery_port_fallback: self.discovery_port_fallback,
            require_pairing_code_for_untrusted: self.config.require_pairing_code_for_untrusted,
            online_peers_count: online_peers.len(),
            online_peers,
            trusted_device_ids: trusted_ids,
            pending_prompts_count: self.pending_prompts.len(),
            pending_pull_offers_count: self.pending_pull_offers.len(),
            active_transfer: self.active_transfer_banner(),
            recent_transfers,
            bridge_state: bridge_summary_short(&self.config.bridge, &snap),
            library_track_count: snap.library_track_count,
            crate_running: snap.crate_running,
            decks_running: snap.decks_running,
            engine_pipe_connected: snap.engine_pipe_connected,
            combine_assist_connected: snap.combine_assist_connected,
            dlive_connected: bus_st.dlive_connected,
            current_scene: bus_st.current_scene,
            talk_light: bus_st.talk_light,
            pilot_tone: bus_st.pilot_tone.short_label().to_string(),
            stage_clock_running: self.stage_clock.status().running,
            stage_clock_bpm: self.stage_clock.status().bpm,
            stage_clock_peers: self.stage_clock.status().peer_count,
            stage_clock_drift_ppm: self.stage_clock.status().drift_ppm,
            stage_clock_jitter_us: self.stage_clock.status().jitter_us,
            stage_preflight_status: self
                .last_stage_preflight
                .as_ref()
                .map(|p| p.overall_status.clone())
                .unwrap_or_else(|| "Standby".to_string()),
            stage_audio_running: self.stage_audio.local_addr().is_some(),
            stage_audio_buffer_ms: self.stage_audio.stats().buffer_fill_ms,
            guest_ws_listening: self.ws_guest.as_ref().map(|w| w.state().listening).unwrap_or(false),
            guest_ws_port: self.ws_guest.as_ref().map(|w| w.state().port).unwrap_or(0),
            guest_ws_clients: self
                .ws_guest
                .as_ref()
                .map(|w| w.state().connected_clients)
                .unwrap_or(0),
            prolink_running: prolink_st.running,
            prolink_locked: prolink_st.locked,
            prolink_bpm: prolink_st.locked_bpm,
            prolink_peers: prolink_st.peers.len(),
            pending_conflicts_count: self.pending_conflicts.len(),
            default_dest_dir: self.config.default_dest_dir.clone(),
        }
    }

    pub fn write_ipc_status(&mut self, online: bool) {
        let status = self.build_ipc_status(online);
        // Compare ignoring updated_at_ms so we don't spam disk writes unnecessarily when idle.
        let changed = match &self.last_ipc_payload {
            Some(prev) => {
                let mut prev_cmp = prev.clone();
                prev_cmp.updated_at_ms = status.updated_at_ms;
                prev_cmp != status
            }
            None => true,
        };
        if !changed && self.last_ipc_write.elapsed() < Duration::from_secs(5) {
            return;
        }
        let path = self.ipc_status_path();
        if write_ipc_status_file(&path, &status).is_ok() {
            self.last_ipc_payload = Some(status);
            self.last_ipc_write = Instant::now();
        }
    }

    pub fn shutdown(&mut self) {
        self.write_ipc_status(false);
        self.stage_clock.stop();
        self.stage_audio.stop();
        if let Some(mut ws) = self.ws_guest.take() {
            ws.stop();
        }
        self.prolink.stop();
        self.bridge_bus.stop();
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

fn start_stage_clock(config: &CombineLinkConfig, loopback_only: bool) -> StageClockHandle {
    let bind_ip = if loopback_only {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    };
    let port = if loopback_only {
        0
    } else {
        config.stage_link.clock_port
    };
    let clk_cfg = StageClockConfig {
        enabled: config.stage_link.clock_enabled,
        bind_addr: SocketAddr::new(bind_ip, port),
        targets: Vec::new(),
        multicast_enabled: !loopback_only,
        device_id: config.device_id.clone(),
        role: parse_audiolink_role(&config.stage_link.clock_role),
        session_id: 1,
        bpm: config.stage_link.clock_bpm,
        quantum: 4.0,
        playing: false,
        beacon_interval: Duration::from_millis(25),
    };
    StageClockHandle::start(clk_cfg.clone()).unwrap_or_else(|_| StageClockHandle::disabled(&clk_cfg))
}

fn start_stage_audio(config: &CombineLinkConfig, loopback_only: bool) -> StageAudioStreamHandle {
    let bind_ip = if loopback_only {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    };
    let port = if loopback_only {
        0
    } else {
        config.stage_link.stage_audio_port
    };
    let aud_cfg = StageAudioConfig {
        enabled: config.stage_link.stage_audio_enabled,
        bind_addr: SocketAddr::new(bind_ip, port),
        sample_rate: 48_000,
        channels: 2,
        target_delay_ms: config.stage_link.jitter_buffer_ms,
        stream_id: 1,
    };
    StageAudioStreamHandle::start(aud_cfg.clone())
        .unwrap_or_else(|_| StageAudioStreamHandle::disabled(&aud_cfg))
}

fn start_ws_guest(config: &CombineLinkConfig, loopback_only: bool) -> Option<WsGuestServerHandle> {
    if !config.stage_link.guest_ws_enabled {
        return None;
    }
    let bind_ip = if loopback_only {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    };
    let port = if loopback_only {
        0
    } else {
        config.stage_link.guest_ws_port
    };
    WsGuestServerHandle::start(WsGuestServerConfig {
        bind_addr: SocketAddr::new(bind_ip, port),
        device_name: config.device_name.clone(),
        request_token: (!config.stage_link.ws_request_token.trim().is_empty())
            .then(|| config.stage_link.ws_request_token.clone()),
        curate_token: (!config.stage_link.ws_curate_token.trim().is_empty())
            .then(|| config.stage_link.ws_curate_token.clone()),
        ..WsGuestServerConfig::default()
    })
    .ok()
}

fn start_prolink(config: &CombineLinkConfig, loopback_only: bool) -> ProlinkHandle {
    let bind_ip = if loopback_only {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    };
    let (ka_port, beat_port, status_port) = if loopback_only {
        (0, 0, 0)
    } else {
        (
            config.stage_link.prolink_keepalive_port,
            config.stage_link.prolink_beat_port,
            config.stage_link.prolink_status_port,
        )
    };
    let prolink_role = match config.stage_link.prolink_role.trim().to_ascii_lowercase().as_str() {
        "leader" => ProlinkRole::Leader,
        "auto" => ProlinkRole::Auto,
        _ => ProlinkRole::Follower,
    };
    let pl_cfg = ProlinkConfig {
        enabled: config.stage_link.prolink_enabled,
        bind_ip,
        keepalive_port: ka_port,
        beat_port,
        status_port,
        device_name: config.device_name.clone(),
        role: prolink_role,
        initial_bpm: config.stage_link.clock_bpm,
        ..ProlinkConfig::default()
    };
    ProlinkHandle::start(pl_cfg.clone()).unwrap_or_else(|_| ProlinkHandle::disabled(&pl_cfg))
}

fn summarize_audio_preview(
    uid_hex: &str,
    label: &str,
    preview: &RemoteTrackPreview,
) -> RemoteTrackPreviewState {
    let b = &preview.bytes;
    let wav_info = if b.len() >= 36 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" && &b[12..16] == b"fmt " {
        let channels = u16::from_le_bytes([b[22], b[23]]);
        let sample_rate = u32::from_le_bytes([b[24], b[25], b[26], b[27]]);
        let bits = u16::from_le_bytes([b[34], b[35]]);
        Some(format!("{sample_rate} Hz · {channels}ch · {bits}-bit WAV"))
    } else if b.len() >= 4 && &b[0..4] == b"fLaC" {
        Some("FLAC lossless stream".to_string())
    } else if b.len() >= 3 && (&b[0..3] == b"ID3" || (b[0] == 0xFF && (b[1] & 0xE0) == 0xE0)) {
        Some("MP3 audio stream".to_string())
    } else {
        None
    };

    let summary = match wav_info {
        Some(fmt) => format!(
            "Pre-listen ready: {fmt} ({} / {} buffered)",
            format_bytes(b.len() as u64),
            format_bytes(preview.total_bytes)
        ),
        None => format!(
            "Pre-listen ready: {} ({} / {} buffered)",
            preview.content_type,
            format_bytes(b.len() as u64),
            format_bytes(preview.total_bytes)
        ),
    };

    RemoteTrackPreviewState {
        uid_hex: uid_hex.to_string(),
        label: label.to_string(),
        content_type: preview.content_type.clone(),
        total_bytes: preview.total_bytes,
        buffered_bytes: b.len(),
        summary,
    }
}

fn build_pairing_policy(config: &CombineLinkConfig) -> PairingPolicy {
    let code = config.local_pairing_code.trim();
    PairingPolicy {
        require_pairing_code_for_untrusted: config.require_pairing_code_for_untrusted,
        expected_pairing_code: if code.is_empty() || code == "000000" {
            None
        } else {
            Some(code.to_string())
        },
        local_device_id: Some(config.device_id.clone()),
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
    use crate::connectivity::{compute_snapshot, read_ipc_status_file};
    use combine_sync::{
        send_manifest_and_files, sha256_file, SyncError, SyncManifest, SyncScope, SyncTrackEntry,
    };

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
    fn config_roundtrip_and_legacy_migration_on_scratch_path() {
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
            trusted_peers: Vec::new(),
            auto_accept_trusted: true,
            local_pairing_code: "482913".into(),
            require_pairing_code_for_untrusted: true,
            advertised_apps: vec!["DECKS".into()],
            bridge: BridgeSettings {
                clock_role: "Master".into(),
                combine_assist_endpoint: "127.0.0.1:47435".into(),
                ..BridgeSettings::default()
            },
            bridge_bus: BridgeBusConfig::default(),
            stage_link: StageLinkSettings::default(),
        };
        cfg.trusted_device_ids.insert("dev-mini".into());
        cfg.save(&cfg_path).unwrap();

        let loaded = CombineLinkConfig::load_or_default(&cfg_path);
        assert!(loaded.trusted_device_ids.contains("dev-mini"));
        assert_eq!(loaded.trusted_peers.len(), 1);
        assert_eq!(loaded.trusted_peers[0].device_id, "dev-mini");
        assert!(loaded.trusted_peers[0].auto_accept);
        assert_eq!(loaded.local_pairing_code, "482913");

        // Also test loading an old JSON file missing trusted_peers / local_pairing_code
        let legacy_json = serde_json::json!({
            "device_id": "dev-legacy",
            "device_name": "LEGACY",
            "trusted_device_ids": ["dev-old-peer"],
            "auto_accept_trusted": false
        });
        let legacy_path = root.join("legacy.json");
        std::fs::write(&legacy_path, serde_json::to_vec_pretty(&legacy_json).unwrap()).unwrap();
        let migrated = CombineLinkConfig::load_or_default(&legacy_path);
        assert!(migrated.trusted_device_ids.contains("dev-old-peer"));
        assert_eq!(migrated.trusted_peers.len(), 1);
        assert_eq!(migrated.trusted_peers[0].device_id, "dev-old-peer");
        assert!(!migrated.trusted_peers[0].auto_accept);
        assert_eq!(migrated.local_pairing_code.len(), 6);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn validate_dest_dir_rejects_serato_and_root_conflicts_and_accepts_writable_folder() {
        let root = scratch_dir("dest-val");
        let serato_dir = root.join("_Serato_").join("Subcrates");
        assert!(validate_incoming_dest_dir(&serato_dir, None).is_err());

        let db_file = root.join("library.db");
        std::fs::write(&db_file, b"").unwrap();
        assert!(validate_incoming_dest_dir(&db_file, Some(&db_file)).is_err());

        let ok_dir = root.join("Incoming");
        let validated = validate_incoming_dest_dir(&ok_dir, Some(&db_file)).unwrap();
        assert_eq!(validated, ok_dir);
        assert!(ok_dir.is_dir());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn daemon_receives_prompt_verifies_pairing_accepts_and_imports_to_scratch_db() {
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
            local_pairing_code: "654321".into(),
            require_pairing_code_for_untrusted: true,
            ..CombineLinkConfig::default()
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

        // Accepting without confirming pairing code must fail cleanly instead of silently accepting
        assert!(daemon.accept_prompt(0).is_err());
        assert_eq!(daemon.pending_prompts.len(), 1);
        // Wrong pairing code must report mismatch
        assert!(daemon.confirm_prompt_pairing(0, "111111").is_err());
        assert!(daemon.pending_prompts[0].pairing_error.is_some());

        // Matching confirmation succeeds
        daemon.confirm_prompt_pairing(0, "654321").unwrap();
        daemon.pending_prompts[0].trust_sender = true;
        daemon.accept_prompt(0).unwrap();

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

        // Verify IPC status file was written cleanly
        let ipc = read_ipc_status_file(&daemon.ipc_status_path()).unwrap();
        assert!(ipc.online);
        assert!(ipc.trusted_device_ids.contains(&"dev-mini".to_string()));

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
            require_pairing_code_for_untrusted: false,
            ..CombineLinkConfig::default()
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
            ..CombineLinkConfig::default()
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
