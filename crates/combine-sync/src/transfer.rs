use crate::delta::compute_missing;
use crate::discovery::{default_device_id, default_device_name, derive_pairing_code, PeerRegistry};
use crate::hash::{atomic_write_verified, sanitize_rel_path, sha256_bytes};
use crate::protocol::{
    now_ms, DeltaReport, LibraryBrowseResponse, LibraryPullOfferRequest, LibraryPullOfferResponse,
    SyncDelta, SyncDeltaExchangeResponse, SyncError, SyncManifest, SyncScope, TransferPhase,
    PROTOCOL_VERSION,
};
use crate::security::{
    constant_time_eq, is_private_lan_or_loopback, sanitize_network_error, validate_http_origin,
};
use crate::sqlite_import::{
    apply_sync_delta_to_library, browse_library_readonly, build_manifest_from_library,
    build_sync_delta_from_library, import_manifest_to_library, resolve_track_audio_path_readonly,
    write_ipc_refresh_signal, SqliteImportSummary,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

static TOKEN_NONCE: AtomicU64 = AtomicU64::new(1);

/// Maximum JSON manifest or handshake request/response payload size (32 MiB).
pub const MAX_MANIFEST_BYTES: usize = 32 * 1024 * 1024;
/// Maximum control request JSON body size (1 MiB).
pub const MAX_CONTROL_BODY_BYTES: usize = 1024 * 1024;
/// Maximum single streamed audio/artwork file size (16 GiB).
pub const MAX_TRANSFER_FILE_BYTES: u64 = 16 * 1024 * 1024 * 1024;

/// Handshake payload sent by sender before streaming any files.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandshakeRequest {
    pub manifest: SyncManifest,
    pub pairing_code: Option<String>,
}

/// Receiver response after user accepts, declines, or rejects the incoming transfer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HandshakeResponse {
    pub accepted: bool,
    pub status: Option<String>,
    pub transfer_id: String,
    pub transfer_token: Option<String>,
    pub reason: Option<String>,
    pub missing_paths: Vec<String>,
    pub missing_artwork_paths: Vec<String>,
    pub delta: Option<DeltaReport>,
}

/// Pairing verification & trust policy enforced by [`SyncServerHandle`] and [`OfferServerHandle`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PairingPolicy {
    pub require_pairing_code_for_untrusted: bool,
    pub expected_pairing_code: Option<String>,
    pub local_device_id: Option<String>,
}

/// Lightweight notice pushed to a receiver when its inbound transfer port is blocked or when
/// initiating a sender-hosted outbound-pull fallback.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PullOfferNotice {
    pub offer_id: String,
    pub sender_device_id: String,
    pub sender_name: String,
    pub sender_addr: String,
    pub sender_port: u16,
    pub scope: SyncScope,
    pub scope_label: String,
    pub total_tracks: usize,
    pub total_bytes: u64,
    pub pairing_code: Option<String>,
}

/// Receiver-side options for [`pull_from_sender_offer`].
#[derive(Clone, Debug, Default)]
pub struct PullOfferOptions {
    pub dest_dir: PathBuf,
    pub library_db_path: Option<PathBuf>,
    pub session_db_path: Option<PathBuf>,
    pub pairing_code: Option<String>,
    /// Optional chunk size in bytes for HTTP `Range` downloads; `None` streams each file in one GET.
    pub range_chunk_bytes: Option<u64>,
}

/// Summary returned after all missing files are verified and imported into SQLite.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferCompleteResponse {
    pub transfer_id: String,
    pub files_written: usize,
    pub imported_created: usize,
    pub imported_existing: usize,
    pub playlists_created: usize,
    pub gigs_recorded: usize,
    pub db_rev: i64,
}

/// User decision delivered to [`IncomingTransferRequest`] by the UI / daemon.
#[derive(Clone, Debug)]
pub enum TransferDecision {
    Accept {
        dest_dir: PathBuf,
        trust_sender: bool,
    },
    Decline {
        reason: String,
    },
}

/// Pending incoming transfer delivered to Combine Link UI/prompt handler.
pub struct IncomingTransferRequest {
    pub transfer_id: String,
    pub manifest: SyncManifest,
    pub delta_preview: DeltaReport,
    pub sender_addr: String,
    pub pairing_code: Option<String>,
    respond_tx: Sender<TransferDecision>,
}

impl IncomingTransferRequest {
    pub fn accept(self, dest_dir: PathBuf, trust_sender: bool) {
        let _ = self.respond_tx.send(TransferDecision::Accept {
            dest_dir,
            trust_sender,
        });
    }

    pub fn decline(self, reason: impl Into<String>) {
        let _ = self.respond_tx.send(TransferDecision::Decline {
            reason: reason.into(),
        });
    }
}

/// Lifecycle events emitted by the receiver server for UI progress bars & toasts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerTransferEvent {
    Accepted {
        transfer_id: String,
        sender_name: String,
        dest_dir: PathBuf,
        missing_files: usize,
        total_bytes: u64,
    },
    FileReceived {
        transfer_id: String,
        rel_path: String,
        bytes: u64,
        completed_files: usize,
        total_files: usize,
    },
    Completed {
        transfer_id: String,
        summary: TransferCompleteResponse,
        dest_dir: PathBuf,
        sender_name: String,
    },
    Failed {
        transfer_id: String,
        error: String,
    },
}

/// Configuration for [`SyncServerHandle`].
#[derive(Clone, Debug)]
pub struct SyncServerConfig {
    pub bind_addr: SocketAddr,
    pub default_dest_dir: PathBuf,
    pub library_db_path: Option<PathBuf>,
    pub session_db_path: Option<PathBuf>,
    pub accept_timeout: Duration,
}

#[derive(Clone)]
struct ActiveTransfer {
    manifest: SyncManifest,
    dest_dir: PathBuf,
    transfer_token: String,
    sender_ip: IpAddr,
    expected_tracks: HashMap<String, (u64, String)>,
    expected_artwork: HashMap<String, (u64, String)>,
    received_files: HashSet<String>,
}

#[derive(Clone)]
struct RuntimeServerPaths {
    default_dest_dir: PathBuf,
    library_db_path: Option<PathBuf>,
    session_db_path: Option<PathBuf>,
}

#[derive(Clone, Default)]
struct ServerTrustState {
    policy: PairingPolicy,
    trusted_device_ids: HashSet<String>,
}

#[derive(Clone)]
struct OfferFileEntry {
    local_path: PathBuf,
}

#[derive(Clone)]
struct HostedOffer {
    manifest: SyncManifest,
    files: Vec<OfferFileEntry>,
    track_art_map: HashMap<usize, usize>,
}

type OfferMap = Arc<Mutex<HashMap<String, HostedOffer>>>;
type OfferNoticeSink = Arc<Mutex<(Vec<PullOfferNotice>, Option<Sender<PullOfferNotice>>)>>;

/// Running TCP/HTTP transfer receiver server (also capable of hosting sender pull-offers).
pub struct SyncServerHandle {
    local_addr: SocketAddr,
    stop_flag: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    runtime_paths: Arc<Mutex<RuntimeServerPaths>>,
    trust_state: Arc<Mutex<ServerTrustState>>,
    registry: Option<PeerRegistry>,
    offers: OfferMap,
    offer_notices: OfferNoticeSink,
}

impl SyncServerHandle {
    pub fn start(
        config: SyncServerConfig,
        prompt_tx: Sender<IncomingTransferRequest>,
        event_tx: Option<Sender<ServerTransferEvent>>,
    ) -> Result<Self, SyncError> {
        Self::start_with_registry(config, prompt_tx, event_tx, None)
    }

    /// Starts the transfer server and optionally exposes `GET /v1/peers` backed by `registry`.
    pub fn start_with_registry(
        config: SyncServerConfig,
        prompt_tx: Sender<IncomingTransferRequest>,
        event_tx: Option<Sender<ServerTransferEvent>>,
        registry: Option<PeerRegistry>,
    ) -> Result<Self, SyncError> {
        let listener = TcpListener::bind(config.bind_addr)?;
        listener.set_nonblocking(true)?;
        let local_addr = listener.local_addr()?;
        let stop_flag = Arc::new(AtomicBool::new(false));

        let shared_transfers: Arc<Mutex<HashMap<String, ActiveTransfer>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let runtime_paths = Arc::new(Mutex::new(RuntimeServerPaths {
            default_dest_dir: config.default_dest_dir.clone(),
            library_db_path: config.library_db_path.clone(),
            session_db_path: config.session_db_path.clone(),
        }));
        let trust_state = Arc::new(Mutex::new(ServerTrustState::default()));
        if let Some(ref reg) = registry {
            let mut ts = trust_state.lock().unwrap();
            for id in reg.trusted_device_ids() {
                ts.trusted_device_ids.insert(id);
            }
        }
        let offers: OfferMap = Arc::new(Mutex::new(HashMap::new()));
        let offer_notices: OfferNoticeSink = Arc::new(Mutex::new((Vec::new(), None)));

        let thread_stop = stop_flag.clone();
        let cfg = Arc::new(config);
        let paths_for_thread = runtime_paths.clone();
        let trust_for_thread = trust_state.clone();
        let reg_for_thread = registry.clone();
        let offers_for_thread = offers.clone();
        let notices_for_thread = offer_notices.clone();

        let accept_thread = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer_addr)) => {
                        let cfg = cfg.clone();
                        let paths = paths_for_thread.clone();
                        let prompt_tx = prompt_tx.clone();
                        let event_tx = event_tx.clone();
                        let transfers = shared_transfers.clone();
                        let reg = reg_for_thread.clone();
                        let trust = trust_for_thread.clone();
                        let offers = offers_for_thread.clone();
                        let notices = notices_for_thread.clone();
                        std::thread::spawn(move || {
                            let _ = handle_connection(
                                stream,
                                peer_addr,
                                &cfg,
                                &paths,
                                &prompt_tx,
                                event_tx.as_ref(),
                                &transfers,
                                reg.as_ref(),
                                &trust,
                                &offers,
                                &notices,
                            );
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            stop_flag,
            accept_thread: Some(accept_thread),
            runtime_paths,
            trust_state,
            registry,
            offers,
            offer_notices,
        })
    }

    /// Updates the default incoming destination folder for subsequent handshakes.
    pub fn set_default_dest_dir(&self, dir: PathBuf) {
        self.runtime_paths.lock().unwrap().default_dest_dir = dir;
    }

    /// Updates the target Crate SQLite database paths for subsequent delta checks and imports.
    pub fn set_library_paths(
        &self,
        library_db_path: Option<PathBuf>,
        session_db_path: Option<PathBuf>,
    ) {
        let mut guard = self.runtime_paths.lock().unwrap();
        guard.library_db_path = library_db_path;
        guard.session_db_path = session_db_path;
    }

    /// Configures 6-digit pairing code enforcement on incoming handshakes and pull-offer notices.
    pub fn set_pairing_policy(&self, policy: PairingPolicy) {
        self.trust_state.lock().unwrap().policy = policy;
    }

    /// Convenience helper to require/expect a 6-digit pairing code for untrusted senders.
    pub fn set_require_pairing_code_for_untrusted(
        &self,
        require: bool,
        expected_pairing_code: Option<String>,
    ) {
        let mut guard = self.trust_state.lock().unwrap();
        guard.policy.require_pairing_code_for_untrusted = require;
        guard.policy.expected_pairing_code = expected_pairing_code;
    }

    /// Seeds persisted trusted device IDs at startup into both this server and its attached [`PeerRegistry`].
    pub fn seed_trusted_devices(&self, device_ids: impl IntoIterator<Item = String>) {
        let ids: Vec<String> = device_ids
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        {
            let mut guard = self.trust_state.lock().unwrap();
            for id in &ids {
                guard.trusted_device_ids.insert(id.clone());
            }
        }
        if let Some(ref reg) = self.registry {
            reg.seed_trusted(ids);
        }
    }

    /// Updates trust state for a single device ID on both the server and attached [`PeerRegistry`].
    pub fn set_trusted_device(&self, device_id: &str, trusted: bool) {
        {
            let mut guard = self.trust_state.lock().unwrap();
            if trusted {
                guard.trusted_device_ids.insert(device_id.to_string());
            } else {
                guard.trusted_device_ids.remove(device_id);
            }
        }
        if let Some(ref reg) = self.registry {
            let _ = reg.set_trusted(device_id, trusted);
        }
    }

    pub fn is_trusted_device(&self, device_id: &str) -> bool {
        is_sender_trusted(device_id, &self.trust_state, self.registry.as_ref())
    }

    pub fn trusted_device_ids(&self) -> Vec<String> {
        let mut set = self.trust_state.lock().unwrap().trusted_device_ids.clone();
        if let Some(ref reg) = self.registry {
            for id in reg.trusted_device_ids() {
                set.insert(id);
            }
        }
        let mut out: Vec<String> = set.into_iter().collect();
        out.sort();
        out
    }

    /// Registers a sender-hosted pull offer (`GET /v1/offer/<id>/manifest` + `/file?index=...`).
    pub fn register_offer(
        &self,
        manifest: SyncManifest,
        source_files: &HashMap<String, PathBuf>,
    ) -> Result<String, SyncError> {
        register_offer_in_map(&self.offers, manifest, source_files)
    }

    pub fn remove_offer(&self, offer_id: &str) -> bool {
        self.offers.lock().unwrap().remove(offer_id).is_some()
    }

    /// Attaches a channel to receive incoming `POST /v1/offer/notify` pull-offer notices.
    pub fn set_offer_notice_tx(&self, tx: Option<Sender<PullOfferNotice>>) {
        self.offer_notices.lock().unwrap().1 = tx;
    }

    /// Drains any buffered `POST /v1/offer/notify` pull-offer notices.
    pub fn take_offer_notices(&self) -> Vec<PullOfferNotice> {
        let mut guard = self.offer_notices.lock().unwrap();
        std::mem::take(&mut guard.0)
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.accept_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for SyncServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Lightweight standalone sender HTTP server for hosting pull offers when a receiver's inbound
/// TCP port is blocked (`GET /v1/offer/<id>/manifest` + `GET /v1/offer/<id>/file?index=...`).
pub struct OfferServerHandle {
    local_addr: SocketAddr,
    stop_flag: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    offers: OfferMap,
    trust_state: Arc<Mutex<ServerTrustState>>,
}

impl OfferServerHandle {
    pub fn start(bind_addr: SocketAddr) -> Result<Self, SyncError> {
        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let local_addr = listener.local_addr()?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let offers: OfferMap = Arc::new(Mutex::new(HashMap::new()));
        let trust_state = Arc::new(Mutex::new(ServerTrustState::default()));

        let thread_stop = stop_flag.clone();
        let offers_for_thread = offers.clone();
        let trust_for_thread = trust_state.clone();

        let accept_thread = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer_addr)) => {
                        let offers = offers_for_thread.clone();
                        let trust = trust_for_thread.clone();
                        std::thread::spawn(move || {
                            let _ = handle_offer_only_connection(stream, peer_addr, &offers, &trust);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            stop_flag,
            accept_thread: Some(accept_thread),
            offers,
            trust_state,
        })
    }

    pub fn register_offer(
        &self,
        manifest: SyncManifest,
        source_files: &HashMap<String, PathBuf>,
    ) -> Result<String, SyncError> {
        register_offer_in_map(&self.offers, manifest, source_files)
    }

    pub fn remove_offer(&self, offer_id: &str) -> bool {
        self.offers.lock().unwrap().remove(offer_id).is_some()
    }

    pub fn set_pairing_policy(&self, policy: PairingPolicy) {
        self.trust_state.lock().unwrap().policy = policy;
    }

    pub fn seed_trusted_devices(&self, device_ids: impl IntoIterator<Item = String>) {
        let mut guard = self.trust_state.lock().unwrap();
        for id in device_ids {
            let trimmed = id.trim().to_string();
            if !trimmed.is_empty() {
                guard.trusted_device_ids.insert(trimmed);
            }
        }
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.accept_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for OfferServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Sender entry point: connects to `peer_addr`, runs handshake (blocking until receiver accepts or
/// declines), streams only missing files from `source_files`, and triggers SQLite import.
pub fn send_manifest_and_files(
    peer_addr: SocketAddr,
    manifest: &SyncManifest,
    source_files: &HashMap<String, PathBuf>,
    pairing_code: Option<&str>,
    on_progress: &mut dyn FnMut(TransferPhase),
) -> Result<TransferCompleteResponse, SyncError> {
    on_progress(TransferPhase::WaitingForAcceptance);

    let req_body = serde_json::to_vec(&HandshakeRequest {
        manifest: manifest.clone(),
        pairing_code: pairing_code.map(str::to_string),
    })
    .map_err(|e| SyncError::Protocol(e.to_string()))?;

    let (status, resp_bytes) = http_request_bytes(
        peer_addr,
        "POST",
        "/v1/handshake",
        &[("Content-Type", "application/json")],
        &req_body,
        Duration::from_secs(300),
    )?;
    if status == 403 {
        if let Ok(hs) = serde_json::from_slice::<HandshakeResponse>(&resp_bytes) {
            let reason = hs
                .reason
                .unwrap_or_else(|| "Rejected by receiver pairing verification".to_string());
            on_progress(TransferPhase::Declined {
                reason: reason.clone(),
            });
            return Err(SyncError::Declined(reason));
        }
        let msg = String::from_utf8_lossy(&resp_bytes).to_string();
        on_progress(TransferPhase::Failed { error: msg.clone() });
        return Err(SyncError::Declined(msg));
    }
    if status != 200 {
        let msg = String::from_utf8_lossy(&resp_bytes).to_string();
        on_progress(TransferPhase::Failed { error: msg.clone() });
        return Err(SyncError::Protocol(format!("handshake HTTP {status}: {msg}")));
    }

    let hs: HandshakeResponse =
        serde_json::from_slice(&resp_bytes).map_err(|e| SyncError::Protocol(e.to_string()))?;

    if !hs.accepted {
        let reason = hs.reason.unwrap_or_else(|| "Declined by receiver".to_string());
        on_progress(TransferPhase::Declined {
            reason: reason.clone(),
        });
        return Err(SyncError::Declined(reason));
    }

    on_progress(TransferPhase::Negotiating);

    // Build ordered list of files to stream (missing tracks + missing artwork).
    let missing_track_set: HashSet<&str> = hs.missing_paths.iter().map(String::as_str).collect();
    let missing_art_set: HashSet<&str> = hs
        .missing_artwork_paths
        .iter()
        .map(String::as_str)
        .collect();

    struct UploadItem<'a> {
        rel_path: &'a str,
        sha256: &'a str,
        size: u64,
        is_artwork: bool,
    }

    let mut uploads = Vec::new();
    let mut queued_art = HashSet::new();
    for track in &manifest.tracks {
        if missing_track_set.contains(track.relative_path.as_str()) {
            uploads.push(UploadItem {
                rel_path: &track.relative_path,
                sha256: &track.sha256,
                size: track.size_bytes,
                is_artwork: false,
            });
        }
        if let (Some(art_rel), Some(art_sha)) = (&track.artwork_rel_path, &track.artwork_sha256) {
            if missing_art_set.contains(art_rel.as_str()) && queued_art.insert(art_rel.as_str()) {
                uploads.push(UploadItem {
                    rel_path: art_rel,
                    sha256: art_sha,
                    size: track.artwork_bytes,
                    is_artwork: true,
                });
            }
        }
    }

    let total_files = uploads.len();
    let total_bytes: u64 = uploads.iter().map(|u| u.size).sum();
    let mut sent_bytes = 0u64;

    for (idx, item) in uploads.iter().enumerate() {
        let local_path = source_files.get(item.rel_path).ok_or_else(|| {
            SyncError::Io(format!(
                "missing local source file for manifest path '{}'",
                item.rel_path
            ))
        })?;
        on_progress(TransferPhase::Transferring {
            completed_files: idx,
            total_files,
            sent_bytes,
            total_bytes,
            current_file: item.rel_path.to_string(),
        });

        let put_path = format!("/v1/transfer/{}/file", hs.transfer_id);
        let size_str = item.size.to_string();
        let art_flag = if item.is_artwork { "1" } else { "0" };
        let mut put_headers = vec![
            ("X-Rel-Path", item.rel_path),
            ("X-Sha256", item.sha256),
            ("X-Size", size_str.as_str()),
            ("X-Is-Artwork", art_flag),
            ("X-Device-Id", manifest.sender_device_id.as_str()),
        ];
        if let Some(ref tok) = hs.transfer_token {
            put_headers.push(("X-Transfer-Token", tok.as_str()));
        }
        if let Some(code) = pairing_code {
            put_headers.push(("X-Pairing-Code", code));
        }
        let (fstatus, fresp) = http_stream_file(
            peer_addr,
            &put_path,
            &put_headers,
            local_path,
            item.size,
        )?;
        if fstatus != 200 {
            let err = String::from_utf8_lossy(&fresp).to_string();
            on_progress(TransferPhase::Failed { error: err.clone() });
            return Err(SyncError::Protocol(format!(
                "file upload '{}' HTTP {fstatus}: {err}",
                item.rel_path
            )));
        }
        sent_bytes = sent_bytes.saturating_add(item.size);
    }

    on_progress(TransferPhase::ImportingDatabase);

    let complete_path = format!("/v1/transfer/{}/complete", hs.transfer_id);
    let mut complete_headers = vec![
        ("Content-Type", "application/json"),
        ("X-Device-Id", manifest.sender_device_id.as_str()),
    ];
    if let Some(ref tok) = hs.transfer_token {
        complete_headers.push(("X-Transfer-Token", tok.as_str()));
    }
    if let Some(code) = pairing_code {
        complete_headers.push(("X-Pairing-Code", code));
    }
    let (cstatus, cresp) = http_request_bytes(
        peer_addr,
        "POST",
        &complete_path,
        &complete_headers,
        b"{}",
        Duration::from_secs(120),
    )?;
    if cstatus != 200 {
        let err = String::from_utf8_lossy(&cresp).to_string();
        on_progress(TransferPhase::Failed { error: err.clone() });
        return Err(SyncError::Protocol(format!(
            "transfer complete HTTP {cstatus}: {err}"
        )));
    }

    let done: TransferCompleteResponse =
        serde_json::from_slice(&cresp).map_err(|e| SyncError::Protocol(e.to_string()))?;
    on_progress(TransferPhase::Completed {
        imported_created: done.imported_created,
        imported_existing: done.imported_existing,
        playlists_created: done.playlists_created,
    });
    Ok(done)
}

/// Pushes a lightweight pull-offer notice to a receiver so it can pull from the sender's hosted
/// offer (`GET /v1/offer/<id>/manifest` + `/file?index=...`).
pub fn send_pull_offer_notice(
    peer_addr: SocketAddr,
    notice: &PullOfferNotice,
) -> Result<(), SyncError> {
    let body = serde_json::to_vec(notice).map_err(|e| SyncError::Protocol(e.to_string()))?;
    let (status, resp) = http_request_bytes(
        peer_addr,
        "POST",
        "/v1/offer/notify",
        &[("Content-Type", "application/json")],
        &body,
        Duration::from_secs(30),
    )?;
    if status == 403 {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&resp) {
            let reason = v
                .get("reason")
                .and_then(|r| r.as_str())
                .unwrap_or("Rejected by receiver")
                .to_string();
            return Err(SyncError::Declined(reason));
        }
        return Err(SyncError::Declined(
            String::from_utf8_lossy(&resp).to_string(),
        ));
    }
    if status != 200 {
        return Err(SyncError::Protocol(format!(
            "offer notify HTTP {status}: {}",
            String::from_utf8_lossy(&resp)
        )));
    }
    Ok(())
}

/// Fetches a sender-hosted [`SyncManifest`] from `GET /v1/offer/<offer_id>/manifest`.
pub fn fetch_sender_offer_manifest(
    sender_addr: SocketAddr,
    offer_id: &str,
    pairing_code: Option<&str>,
) -> Result<SyncManifest, SyncError> {
    let path = format!("/v1/offer/{offer_id}/manifest");
    let mut headers = Vec::new();
    if let Some(code) = pairing_code {
        headers.push(("X-Pairing-Code", code));
    }
    let (status, body) = http_request_bytes(
        sender_addr,
        "GET",
        &path,
        &headers,
        &[],
        Duration::from_secs(60),
    )?;
    if status == 403 {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) {
            let reason = v
                .get("reason")
                .and_then(|r| r.as_str())
                .unwrap_or("Pairing verification failed")
                .to_string();
            return Err(SyncError::Declined(reason));
        }
        return Err(SyncError::Declined(
            String::from_utf8_lossy(&body).to_string(),
        ));
    }
    if status != 200 {
        return Err(SyncError::Protocol(format!(
            "offer manifest HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        )));
    }
    serde_json::from_slice(&body).map_err(|e| SyncError::Protocol(e.to_string()))
}

/// Receiver-initiated outbound pull fallback: downloads missing audio + artwork files from a
/// sender-hosted offer (`GET /v1/offer/<id>/manifest` + `GET /v1/offer/<id>/file?index=...`),
/// verifies SHA-256 atomically via `.tmp`, and imports into SQLite when `library_db_path` is set.
pub fn pull_from_sender_offer(
    sender_addr: SocketAddr,
    offer_id: &str,
    options: PullOfferOptions,
    on_progress: &mut dyn FnMut(TransferPhase),
) -> Result<TransferCompleteResponse, SyncError> {
    on_progress(TransferPhase::Negotiating);
    let manifest =
        fetch_sender_offer_manifest(sender_addr, offer_id, options.pairing_code.as_deref())?;

    let delta = compute_missing(
        &manifest,
        &options.dest_dir,
        options.library_db_path.as_deref(),
    )?;

    let missing_track_set: HashSet<&str> =
        delta.missing_tracks.iter().map(|t| t.relative_path.as_str()).collect();
    let missing_art_set: HashSet<&str> = delta
        .missing_artwork_paths
        .iter()
        .map(String::as_str)
        .collect();

    struct PullItem<'a> {
        offer_index: usize,
        rel_path: &'a str,
        sha256: &'a str,
        size: u64,
    }

    let mut pulls = Vec::new();
    for (idx, track) in manifest.tracks.iter().enumerate() {
        if missing_track_set.contains(track.relative_path.as_str()) {
            pulls.push(PullItem {
                offer_index: idx,
                rel_path: &track.relative_path,
                sha256: &track.sha256,
                size: track.size_bytes,
            });
        }
    }

    let mut queued_art = HashSet::new();
    let mut art_offer_idx = manifest.tracks.len();
    for track in &manifest.tracks {
        if let Some(art_rel) = &track.artwork_rel_path {
            if queued_art.insert(art_rel.as_str()) {
                if missing_art_set.contains(art_rel.as_str()) {
                    pulls.push(PullItem {
                        offer_index: art_offer_idx,
                        rel_path: art_rel,
                        sha256: track.artwork_sha256.as_deref().unwrap_or(""),
                        size: track.artwork_bytes,
                    });
                }
                art_offer_idx += 1;
            }
        }
    }

    let total_files = pulls.len();
    let total_bytes: u64 = pulls.iter().map(|p| p.size).sum();
    let mut downloaded_bytes = 0u64;

    for (idx, item) in pulls.iter().enumerate() {
        on_progress(TransferPhase::Transferring {
            completed_files: idx,
            total_files,
            sent_bytes: downloaded_bytes,
            total_bytes,
            current_file: item.rel_path.to_string(),
        });

        let clean_rel = sanitize_rel_path(item.rel_path)?;
        let dest_path = options.dest_dir.join(clean_rel);
        let file_path = format!("/v1/offer/{offer_id}/file?index={}", item.offer_index);

        let res = match options.range_chunk_bytes {
            Some(chunk_sz) if chunk_sz > 0 && item.size > 0 => {
                let mut range_reader = RangePullReader::new(
                    sender_addr,
                    file_path,
                    item.size,
                    chunk_sz,
                    options.pairing_code.clone(),
                );
                atomic_write_verified(&dest_path, item.size, item.sha256, &mut range_reader)
            }
            _ => pull_single_get_to_file(
                sender_addr,
                &file_path,
                &dest_path,
                item.size,
                item.sha256,
                options.pairing_code.as_deref(),
            ),
        };
        if let Err(err) = res {
            on_progress(TransferPhase::Failed {
                error: err.to_string(),
            });
            return Err(err);
        }
        downloaded_bytes = downloaded_bytes.saturating_add(item.size);
    }

    on_progress(TransferPhase::ImportingDatabase);

    let db_summary = if let Some(db_path) = &options.library_db_path {
        let sess_path = options
            .session_db_path
            .clone()
            .unwrap_or_else(|| db_path.with_file_name("session.db"));
        let s = import_manifest_to_library(db_path, &sess_path, &options.dest_dir, &manifest)?;
        if let Some(lib_dir) = db_path.parent() {
            let _ = write_ipc_refresh_signal(lib_dir, &s, &manifest);
        }
        s
    } else {
        SqliteImportSummary::default()
    };

    let done = TransferCompleteResponse {
        transfer_id: manifest.transfer_id.clone(),
        files_written: pulls.len(),
        imported_created: db_summary.created,
        imported_existing: db_summary.existing,
        playlists_created: db_summary.playlists_created,
        gigs_recorded: db_summary.gigs_recorded,
        db_rev: db_summary.db_rev,
    };
    on_progress(TransferPhase::Completed {
        imported_created: done.imported_created,
        imported_existing: done.imported_existing,
        playlists_created: done.playlists_created,
    });
    Ok(done)
}

fn register_offer_in_map(
    offers: &OfferMap,
    manifest: SyncManifest,
    source_files: &HashMap<String, PathBuf>,
) -> Result<String, SyncError> {
    let offer_id = if manifest.transfer_id.trim().is_empty() {
        format!("offer-{}", now_ms())
    } else {
        manifest.transfer_id.clone()
    };

    let mut files = Vec::with_capacity(manifest.tracks.len());
    for track in &manifest.tracks {
        let local_path = source_files.get(&track.relative_path).cloned().ok_or_else(|| {
            SyncError::Io(format!(
                "missing local source file for offer track '{}'",
                track.relative_path
            ))
        })?;
        files.push(OfferFileEntry { local_path });
    }

    let mut art_index_by_rel: HashMap<String, usize> = HashMap::new();
    let mut track_art_map: HashMap<usize, usize> = HashMap::new();
    for (idx, track) in manifest.tracks.iter().enumerate() {
        if let Some(art_rel) = &track.artwork_rel_path {
            let art_idx = if let Some(&existing_idx) = art_index_by_rel.get(art_rel) {
                existing_idx
            } else {
                let local_path = source_files.get(art_rel).cloned().ok_or_else(|| {
                    SyncError::Io(format!(
                        "missing local artwork file for offer path '{art_rel}'"
                    ))
                })?;
                let new_idx = files.len();
                files.push(OfferFileEntry { local_path });
                art_index_by_rel.insert(art_rel.clone(), new_idx);
                new_idx
            };
            track_art_map.insert(idx, art_idx);
        }
    }

    offers.lock().unwrap().insert(
        offer_id.clone(),
        HostedOffer {
            manifest,
            files,
            track_art_map,
        },
    );
    Ok(offer_id)
}

fn is_sender_trusted(
    sender_device_id: &str,
    trust_state: &Arc<Mutex<ServerTrustState>>,
    registry: Option<&PeerRegistry>,
) -> bool {
    if sender_device_id.trim().is_empty() {
        return false;
    }
    if trust_state
        .lock()
        .unwrap()
        .trusted_device_ids
        .contains(sender_device_id)
    {
        return true;
    }
    registry
        .map(|r| r.is_trusted(sender_device_id))
        .unwrap_or(false)
}

fn generate_transfer_token(transfer_id: &str, sender_ip: IpAddr) -> String {
    let seq = TOKEN_NONCE.fetch_add(1, Ordering::Relaxed);
    sha256_bytes(format!("combine-tx|{transfer_id}|{sender_ip}|{}|{seq}", now_ms()).as_bytes())
}

fn verify_pairing_for_sender(
    trust_state: &Arc<Mutex<ServerTrustState>>,
    registry: Option<&PeerRegistry>,
    sender_device_id: &str,
    provided_code: Option<&str>,
    peer_ip: IpAddr,
) -> Result<(), String> {
    if is_sender_trusted(sender_device_id, trust_state, registry) {
        return Ok(());
    }
    let policy = trust_state.lock().unwrap().policy.clone();
    let provided = provided_code
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let expected = policy
        .expected_pairing_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|exp| {
            if exp == "000000" {
                if let Some(ref local_id) = policy.local_device_id {
                    return derive_pairing_code(local_id, sender_device_id);
                }
            }
            exp.to_string()
        })
        .or_else(|| {
            policy
                .local_device_id
                .as_deref()
                .map(|local_id| derive_pairing_code(local_id, sender_device_id))
        });

    let must_validate = policy.require_pairing_code_for_untrusted || !peer_ip.is_loopback();
    if must_validate {
        let Some(code) = provided else {
            return Err("Pairing code required for untrusted device".to_string());
        };
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Pairing code must be 6 digits".to_string());
        }
        let Some(ref exp) = expected else {
            return Err("Pairing verification not configured".to_string());
        };
        if !constant_time_eq(code.as_bytes(), exp.as_bytes()) {
            return Err("Invalid pairing code".to_string());
        }
        return Ok(());
    }

    if let (Some(code), Some(ref exp)) = (provided, &expected) {
        if !constant_time_eq(code.as_bytes(), exp.as_bytes()) {
            return Err("Invalid pairing code".to_string());
        }
    }
    Ok(())
}

fn check_lan_and_origin(
    stream: &mut TcpStream,
    peer_addr: SocketAddr,
    headers: &HashMap<String, String>,
) -> Result<bool, SyncError> {
    if !is_private_lan_or_loopback(peer_addr.ip()) {
        write_http_json(
            stream,
            403,
            &serde_json::json!({ "status": "rejected", "error": "Private LAN or loopback source required" }),
        )?;
        return Ok(false);
    }
    if let Err(msg) = validate_http_origin(headers) {
        write_http_json(
            stream,
            403,
            &serde_json::json!({ "status": "rejected", "error": msg }),
        )?;
        return Ok(false);
    }
    Ok(true)
}

fn handle_offer_only_connection(
    mut stream: TcpStream,
    peer_addr: SocketAddr,
    offers: &OfferMap,
    trust_state: &Arc<Mutex<ServerTrustState>>,
) -> Result<(), SyncError> {
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;

    let mut reader = BufReader::new(stream.try_clone()?);
    let Some((method, target, headers)) = read_http_head(&mut reader)? else {
        return Ok(());
    };

    if !check_lan_and_origin(&mut stream, peer_addr, &headers)? {
        return Ok(());
    }

    if method == "GET" && target == "/v1/health" {
        write_http_json(
            &mut stream,
            200,
            &serde_json::json!({
                "status": "ok",
                "protocol_version": PROTOCOL_VERSION,
                "mode": "offer",
            }),
        )?;
        return Ok(());
    }

    if try_handle_offer_request(
        &mut stream,
        peer_addr,
        &method,
        &target,
        &headers,
        offers,
        trust_state,
        None,
    )? {
        return Ok(());
    }

    write_http_json(&mut stream, 404, &serde_json::json!({ "error": "not found" }))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    peer_addr: SocketAddr,
    cfg: &SyncServerConfig,
    runtime_paths: &Arc<Mutex<RuntimeServerPaths>>,
    prompt_tx: &Sender<IncomingTransferRequest>,
    event_tx: Option<&Sender<ServerTransferEvent>>,
    transfers: &Arc<Mutex<HashMap<String, ActiveTransfer>>>,
    registry: Option<&PeerRegistry>,
    trust_state: &Arc<Mutex<ServerTrustState>>,
    offers: &OfferMap,
    offer_notices: &OfferNoticeSink,
) -> Result<(), SyncError> {
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;

    let mut reader = BufReader::new(stream.try_clone()?);
    let Some((method, target, headers)) = read_http_head(&mut reader)? else {
        return Ok(());
    };

    if !check_lan_and_origin(&mut stream, peer_addr, &headers)? {
        return Ok(());
    }

    if method == "GET" && target == "/v1/health" {
        let online_peers = registry
            .map(|r| r.online_peers(10_000, now_ms()).len())
            .unwrap_or(0);
        if peer_addr.ip().is_loopback() {
            let default_dest_dir = runtime_paths
                .lock()
                .unwrap()
                .default_dest_dir
                .display()
                .to_string();
            write_http_json(
                &mut stream,
                200,
                &serde_json::json!({
                    "status": "ok",
                    "protocol_version": PROTOCOL_VERSION,
                    "online_peers": online_peers,
                    "default_dest_dir": default_dest_dir,
                }),
            )?;
        } else {
            write_http_json(
                &mut stream,
                200,
                &serde_json::json!({
                    "status": "ok",
                    "protocol_version": PROTOCOL_VERSION,
                    "online_peers": online_peers,
                }),
            )?;
        }
        return Ok(());
    }

    if method == "GET" && target == "/v1/peers" {
        if !peer_addr.ip().is_loopback() {
            let sender_id = headers.get("x-device-id").map(String::as_str).unwrap_or("");
            let pairing = headers.get("x-pairing-code").map(String::as_str);
            if let Err(reason) =
                verify_pairing_for_sender(trust_state, registry, sender_id, pairing, peer_addr.ip())
            {
                write_http_json(
                    &mut stream,
                    403,
                    &serde_json::json!({ "status": "rejected", "error": reason }),
                )?;
                return Ok(());
            }
        }
        let peers = registry
            .map(|r| r.online_peers(10_000, now_ms()))
            .unwrap_or_default();
        write_http_json(&mut stream, 200, &peers)?;
        return Ok(());
    }

    if method == "GET" && (target == "/v1/library/browse" || target.starts_with("/v1/library/browse?")) {
        let (_path, query_str) = target.split_once('?').unwrap_or((target.as_str(), ""));
        let params = parse_query_params(query_str);
        let sender_id = headers
            .get("x-device-id")
            .map(String::as_str)
            .or_else(|| params.get("device_id").map(String::as_str))
            .unwrap_or("");
        let pairing = headers
            .get("x-pairing-code")
            .map(String::as_str)
            .or_else(|| params.get("pairing_code").map(String::as_str));
        if let Err(reason) =
            verify_pairing_for_sender(trust_state, registry, sender_id, pairing, peer_addr.ip())
        {
            write_http_json(
                &mut stream,
                403,
                &LibraryBrowseResponse {
                    available: false,
                    device_name: default_device_name(),
                    error: Some(reason),
                    ..Default::default()
                },
            )?;
            return Ok(());
        }
        let paths_snapshot = runtime_paths.lock().unwrap().clone();
        let db_path = match paths_snapshot.library_db_path {
            Some(ref p) => p.clone(),
            None => {
                write_http_json(
                    &mut stream,
                    200,
                    &LibraryBrowseResponse {
                        available: false,
                        device_name: default_device_name(),
                        error: Some("No local Crate library configured on this peer".to_string()),
                        ..Default::default()
                    },
                )?;
                return Ok(());
            }
        };
        let q = params.get("q").map(|v| percent_decode(v));
        let playlist_id = params.get("playlist_id").and_then(|v| v.parse::<i64>().ok());
        let offset = params.get("offset").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let limit = params.get("limit").and_then(|v| v.parse::<usize>().ok()).unwrap_or(100);
        let dev_name = default_device_name();
        let mut catalog =
            browse_library_readonly(&db_path, &dev_name, q.as_deref(), playlist_id, offset, limit);
        if let Some(ref err) = catalog.error {
            catalog.error = Some(sanitize_network_error(err));
        }
        write_http_json(&mut stream, 200, &catalog)?;
        return Ok(());
    }

    if method == "GET"
        && (target.starts_with("/v1/library/preview?") || target.starts_with("/v1/library/stream?"))
    {
        let (_path, query_str) = target.split_once('?').unwrap_or((target.as_str(), ""));
        let params = parse_query_params(query_str);
        let sender_id = headers
            .get("x-device-id")
            .map(String::as_str)
            .or_else(|| params.get("device_id").map(String::as_str))
            .unwrap_or("");
        let pairing = headers
            .get("x-pairing-code")
            .map(String::as_str)
            .or_else(|| params.get("pairing_code").map(String::as_str));
        if let Err(reason) =
            verify_pairing_for_sender(trust_state, registry, sender_id, pairing, peer_addr.ip())
        {
            write_http_json(
                &mut stream,
                403,
                &serde_json::json!({ "status": "rejected", "error": reason }),
            )?;
            return Ok(());
        }
        let Some(uid_hex) = params.get("uid").map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            write_http_json(
                &mut stream,
                400,
                &serde_json::json!({ "error": "Missing track uid parameter" }),
            )?;
            return Ok(());
        };
        let paths_snapshot = runtime_paths.lock().unwrap().clone();
        let Some(db_path) = paths_snapshot.library_db_path else {
            write_http_json(
                &mut stream,
                404,
                &serde_json::json!({ "error": "Local library unavailable" }),
            )?;
            return Ok(());
        };
        match resolve_track_audio_path_readonly(&db_path, uid_hex) {
            Ok(Some((audio_path, mime))) => {
                stream_file_with_mime(
                    &mut stream,
                    &audio_path,
                    mime,
                    headers.get("range").map(String::as_str),
                )?;
            }
            Ok(None) => {
                write_http_json(
                    &mut stream,
                    404,
                    &serde_json::json!({ "error": "Track audio unavailable" }),
                )?;
            }
            Err(e) => {
                write_http_json(
                    &mut stream,
                    500,
                    &serde_json::json!({ "error": sanitize_network_error(&e.to_string()) }),
                )?;
            }
        }
        return Ok(());
    }

    if method == "POST" && target == "/v1/library/offer" {
        let body = match read_bounded_body(&mut reader, &headers, MAX_CONTROL_BODY_BYTES) {
            Ok(b) => b,
            Err((status, msg)) => {
                write_http_json(&mut stream, status, &serde_json::json!({ "error": msg }))?;
                return Ok(());
            }
        };
        let req: LibraryPullOfferRequest = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => {
                write_http_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": "Invalid JSON library offer request" }),
                )?;
                return Ok(());
            }
        };
        let sender_id = headers
            .get("x-device-id")
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(req.requester_device_id.as_str());
        if let Err(reason) = verify_pairing_for_sender(
            trust_state,
            registry,
            sender_id,
            headers.get("x-pairing-code").map(String::as_str),
            peer_addr.ip(),
        ) {
            write_http_json(
                &mut stream,
                403,
                &LibraryPullOfferResponse {
                    accepted: false,
                    reason: Some(reason),
                    ..Default::default()
                },
            )?;
            return Ok(());
        }
        let paths_snapshot = runtime_paths.lock().unwrap().clone();
        let Some(db_path) = paths_snapshot.library_db_path else {
            write_http_json(
                &mut stream,
                404,
                &LibraryPullOfferResponse {
                    accepted: false,
                    reason: Some("No local Crate library configured on this peer".to_string()),
                    ..Default::default()
                },
            )?;
            return Ok(());
        };
        let uid_filter = (!req.track_uids.is_empty()).then_some(req.track_uids.as_slice());
        let dev_name = default_device_name();
        let dev_id = default_device_id(&dev_name);
        match build_manifest_from_library(
            &db_path,
            &dev_id,
            &dev_name,
            "Combine Link",
            req.scope,
            &req.playlist_ids,
            &[],
            uid_filter,
        ) {
            Ok((manifest, source_files)) => {
                let track_count = manifest.tracks.len();
                let total_bytes = manifest.total_bytes;
                let offer_id = register_offer_in_map(offers, manifest, &source_files)?;
                write_http_json(
                    &mut stream,
                    200,
                    &LibraryPullOfferResponse {
                        accepted: true,
                        offer_id,
                        track_count,
                        total_bytes,
                        reason: None,
                    },
                )?;
            }
            Err(e) => {
                write_http_json(
                    &mut stream,
                    500,
                    &LibraryPullOfferResponse {
                        accepted: false,
                        reason: Some(sanitize_network_error(&e.to_string())),
                        ..Default::default()
                    },
                )?;
            }
        }
        return Ok(());
    }

    if method == "POST" && target == "/v1/sync/delta" {
        let body = match read_bounded_body(&mut reader, &headers, MAX_MANIFEST_BYTES) {
            Ok(b) => b,
            Err((status, msg)) => {
                write_http_json(&mut stream, status, &serde_json::json!({ "error": msg }))?;
                return Ok(());
            }
        };
        let incoming: SyncDelta = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => {
                write_http_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": "Invalid JSON sync delta payload" }),
                )?;
                return Ok(());
            }
        };
        if let Err(reason) = verify_pairing_for_sender(
            trust_state,
            registry,
            &incoming.sender_device_id,
            headers.get("x-pairing-code").map(String::as_str),
            peer_addr.ip(),
        ) {
            write_http_json(
                &mut stream,
                403,
                &SyncDeltaExchangeResponse {
                    accepted: false,
                    reason: Some(reason),
                    ..Default::default()
                },
            )?;
            return Ok(());
        }

        let paths_snapshot = runtime_paths.lock().unwrap().clone();
        let Some(db_path) = paths_snapshot.library_db_path else {
            write_http_json(
                &mut stream,
                404,
                &SyncDeltaExchangeResponse {
                    accepted: false,
                    reason: Some("No local Crate library configured on this peer".to_string()),
                    ..Default::default()
                },
            )?;
            return Ok(());
        };
        let sess_path = paths_snapshot
            .session_db_path
            .unwrap_or_else(|| db_path.with_file_name("session.db"));

        let dev_name = default_device_name();
        let dev_id = trust_state
            .lock()
            .unwrap()
            .policy
            .local_device_id
            .clone()
            .unwrap_or_else(|| default_device_id(&dev_name));

        // Build our local counter-delta BEFORE applying incoming edits so we return our
        // concurrent changes back to the initiator in the same round-trip.
        let counter_delta = build_sync_delta_from_library(
            &db_path,
            &dev_id,
            &dev_name,
            &dev_name,
            false,
            incoming.policy,
            0,
        )?;
        let report = apply_sync_delta_to_library(
            &db_path,
            &sess_path,
            &dev_id,
            &dev_name,
            &dev_name,
            &incoming,
        )?;
        write_http_json(
            &mut stream,
            200,
            &SyncDeltaExchangeResponse {
                accepted: true,
                reason: None,
                report,
                counter_delta: Some(counter_delta),
            },
        )?;
        return Ok(());
    }

    if try_handle_offer_request(
        &mut stream,
        peer_addr,
        &method,
        &target,
        &headers,
        offers,
        trust_state,
        registry,
    )? {
        return Ok(());
    }

    if method == "POST" && target == "/v1/offer/notify" {
        let body = match read_bounded_body(&mut reader, &headers, MAX_CONTROL_BODY_BYTES) {
            Ok(b) => b,
            Err((status, msg)) => {
                write_http_json(&mut stream, status, &serde_json::json!({ "error": msg }))?;
                return Ok(());
            }
        };
        let notice: PullOfferNotice = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => {
                write_http_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": "Invalid JSON pull offer notice" }),
                )?;
                return Ok(());
            }
        };
        if let Err(reason) = verify_pairing_for_sender(
            trust_state,
            registry,
            &notice.sender_device_id,
            notice.pairing_code.as_deref(),
            peer_addr.ip(),
        ) {
            write_http_json(
                &mut stream,
                403,
                &serde_json::json!({
                    "status": "rejected",
                    "accepted": false,
                    "offer_id": notice.offer_id,
                    "reason": reason,
                }),
            )?;
            return Ok(());
        }
        let offer_id = notice.offer_id.clone();
        {
            let mut guard = offer_notices.lock().unwrap();
            guard.0.push(notice.clone());
            if let Some(ref tx) = guard.1 {
                let _ = tx.send(notice);
            }
        }
        write_http_json(
            &mut stream,
            200,
            &serde_json::json!({
                "status": "accepted",
                "accepted": true,
                "offer_id": offer_id,
            }),
        )?;
        return Ok(());
    }

    if method == "POST" && target == "/v1/handshake" {
        let body = match read_bounded_body(&mut reader, &headers, MAX_MANIFEST_BYTES) {
            Ok(b) => b,
            Err((status, msg)) => {
                write_http_json(
                    &mut stream,
                    status,
                    &serde_json::json!({ "status": "rejected", "error": msg }),
                )?;
                return Ok(());
            }
        };
        let hs_req: HandshakeRequest = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => {
                write_http_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": "Invalid JSON handshake request" }),
                )?;
                return Ok(());
            }
        };

        let transfer_id = hs_req.manifest.transfer_id.clone();
        if let Err(reason) = verify_pairing_for_sender(
            trust_state,
            registry,
            &hs_req.manifest.sender_device_id,
            hs_req.pairing_code.as_deref(),
            peer_addr.ip(),
        ) {
            write_http_json(
                &mut stream,
                403,
                &HandshakeResponse {
                    accepted: false,
                    status: Some("rejected".to_string()),
                    transfer_id,
                    transfer_token: None,
                    reason: Some(reason),
                    missing_paths: Vec::new(),
                    missing_artwork_paths: Vec::new(),
                    delta: None,
                },
            )?;
            return Ok(());
        }

        let paths_snapshot = runtime_paths.lock().unwrap().clone();
        let delta_preview = compute_missing(
            &hs_req.manifest,
            &paths_snapshot.default_dest_dir,
            paths_snapshot.library_db_path.as_deref(),
        )?;

        let (resp_tx, resp_rx): (Sender<TransferDecision>, Receiver<TransferDecision>) = channel();
        let req = IncomingTransferRequest {
            transfer_id: transfer_id.clone(),
            manifest: hs_req.manifest.clone(),
            delta_preview,
            sender_addr: peer_addr.ip().to_string(),
            pairing_code: hs_req.pairing_code.clone(),
            respond_tx: resp_tx,
        };

        if prompt_tx.send(req).is_err() {
            write_http_json(
                &mut stream,
                200,
                &HandshakeResponse {
                    accepted: false,
                    status: Some("declined".to_string()),
                    transfer_id,
                    reason: Some("Receiver prompt handler unavailable".to_string()),
                    missing_paths: Vec::new(),
                    missing_artwork_paths: Vec::new(),
                    delta: None,
                    transfer_token: None,
                },
            )?;
            return Ok(());
        }

        let decision = match resp_rx.recv_timeout(cfg.accept_timeout) {
            Ok(d) => d,
            Err(_) => TransferDecision::Decline {
                reason: "Timed out waiting for receiver confirmation".to_string(),
            },
        };

        match decision {
            TransferDecision::Decline { reason } => {
                write_http_json(
                    &mut stream,
                    200,
                    &HandshakeResponse {
                        accepted: false,
                        status: Some("declined".to_string()),
                        transfer_id,
                        reason: Some(reason),
                        missing_paths: Vec::new(),
                        missing_artwork_paths: Vec::new(),
                        delta: None,
                        transfer_token: None,
                    },
                )?;
            }
            TransferDecision::Accept {
                dest_dir,
                trust_sender,
            } => {
                if trust_sender && !hs_req.manifest.sender_device_id.trim().is_empty() {
                    trust_state
                        .lock()
                        .unwrap()
                        .trusted_device_ids
                        .insert(hs_req.manifest.sender_device_id.clone());
                    if let Some(reg) = registry {
                        let _ = reg.set_trusted(&hs_req.manifest.sender_device_id, true);
                    }
                }

                let paths_snapshot = runtime_paths.lock().unwrap().clone();
                let delta = compute_missing(
                    &hs_req.manifest,
                    &dest_dir,
                    paths_snapshot.library_db_path.as_deref(),
                )?;
                let missing_paths = delta.missing_paths();

                let mut expected_tracks = HashMap::new();
                for t in &delta.missing_tracks {
                    expected_tracks.insert(
                        t.relative_path.clone(),
                        (t.size_bytes, t.sha256.clone()),
                    );
                }
                let missing_artwork_set: HashSet<&str> = delta
                    .missing_artwork_paths
                    .iter()
                    .map(String::as_str)
                    .collect();
                let mut expected_artwork = HashMap::new();
                let mut missing_artwork_paths = Vec::new();
                for t in &hs_req.manifest.tracks {
                    if let Some(art_rel) = &t.artwork_rel_path {
                        if missing_artwork_set.contains(art_rel.as_str())
                            && !expected_artwork.contains_key(art_rel)
                        {
                            missing_artwork_paths.push(art_rel.clone());
                            expected_artwork.insert(
                                art_rel.clone(),
                                (
                                    t.artwork_bytes,
                                    t.artwork_sha256.clone().unwrap_or_default(),
                                ),
                            );
                        }
                    }
                }

                let missing_total_files = expected_tracks.len() + expected_artwork.len();
                let missing_bytes = delta.missing_bytes;
                let transfer_token = generate_transfer_token(&transfer_id, peer_addr.ip());

                transfers.lock().unwrap().insert(
                    transfer_id.clone(),
                    ActiveTransfer {
                        manifest: hs_req.manifest.clone(),
                        dest_dir: dest_dir.clone(),
                        transfer_token: transfer_token.clone(),
                        sender_ip: peer_addr.ip(),
                        expected_tracks,
                        expected_artwork,
                        received_files: HashSet::new(),
                    },
                );

                if let Some(tx) = event_tx {
                    let _ = tx.send(ServerTransferEvent::Accepted {
                        transfer_id: transfer_id.clone(),
                        sender_name: hs_req.manifest.sender_name.clone(),
                        dest_dir,
                        missing_files: missing_total_files,
                        total_bytes: missing_bytes,
                    });
                }

                write_http_json(
                    &mut stream,
                    200,
                    &HandshakeResponse {
                        accepted: true,
                        status: Some("accepted".to_string()),
                        transfer_id,
                        transfer_token: Some(transfer_token),
                        reason: None,
                        missing_paths,
                        missing_artwork_paths,
                        delta: Some(delta),
                    },
                )?;
            }
        }
        return Ok(());
    }

    if method == "PUT" && target.starts_with("/v1/transfer/") && target.ends_with("/file") {
        let tid = target
            .trim_start_matches("/v1/transfer/")
            .trim_end_matches("/file")
            .to_string();

        let rel_path = headers
            .get("x-rel-path")
            .cloned()
            .ok_or_else(|| SyncError::Protocol("missing X-Rel-Path".into()))?;
        let header_sha = headers.get("x-sha256").cloned().unwrap_or_default();
        let provided_token = headers.get("x-transfer-token").map(String::as_str).unwrap_or("");

        let content_length_u64 = match headers.get("content-length") {
            Some(raw) => match raw.parse::<u64>() {
                Ok(n) if n <= MAX_TRANSFER_FILE_BYTES => Some(n),
                Ok(_) => {
                    write_http_json(
                        &mut stream,
                        413,
                        &serde_json::json!({ "error": "file exceeds MAX_TRANSFER_FILE_BYTES" }),
                    )?;
                    return Ok(());
                }
                Err(_) => {
                    write_http_json(
                        &mut stream,
                        400,
                        &serde_json::json!({ "error": "invalid Content-Length" }),
                    )?;
                    return Ok(());
                }
            },
            None => None,
        };
        let size = match headers.get("x-size") {
            Some(raw) => match raw.parse::<u64>() {
                Ok(n) if n <= MAX_TRANSFER_FILE_BYTES => n,
                Ok(_) => {
                    write_http_json(
                        &mut stream,
                        413,
                        &serde_json::json!({ "error": "X-Size exceeds MAX_TRANSFER_FILE_BYTES" }),
                    )?;
                    return Ok(());
                }
                Err(_) => {
                    write_http_json(
                        &mut stream,
                        400,
                        &serde_json::json!({ "error": "invalid X-Size" }),
                    )?;
                    return Ok(());
                }
            },
            None => content_length_u64.unwrap_or(0),
        };
        if let Some(cl) = content_length_u64 {
            if cl != size {
                write_http_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": "Content-Length mismatch with X-Size" }),
                )?;
                return Ok(());
            }
        }

        let (dest_dir, expected_size, expected_sha, total_files) = {
            let guard = transfers.lock().unwrap();
            let Some(active) = guard.get(&tid) else {
                write_http_json(&mut stream, 404, &serde_json::json!({ "error": "unknown transfer_id" }))?;
                return Ok(());
            };
            if active.sender_ip != peer_addr.ip()
                || !constant_time_eq(provided_token.as_bytes(), active.transfer_token.as_bytes())
            {
                write_http_json(
                    &mut stream,
                    403,
                    &serde_json::json!({ "status": "rejected", "error": "Invalid transfer session token" }),
                )?;
                return Ok(());
            }
            let expected = active
                .expected_tracks
                .get(&rel_path)
                .or_else(|| active.expected_artwork.get(&rel_path))
                .cloned();
            let Some((exp_sz, exp_sha)) = expected else {
                write_http_json(&mut stream, 400, &serde_json::json!({ "error": "unexpected file path" }))?;
                return Ok(());
            };
            let total = active.expected_tracks.len() + active.expected_artwork.len();
            (active.dest_dir.clone(), exp_sz, exp_sha, total)
        };

        if size != expected_size {
            write_http_json(
                &mut stream,
                400,
                &serde_json::json!({ "error": "size mismatch with manifest" }),
            )?;
            return Ok(());
        }
        if !expected_sha.is_empty() && !header_sha.is_empty() && !expected_sha.eq_ignore_ascii_case(&header_sha) {
            write_http_json(
                &mut stream,
                400,
                &serde_json::json!({ "error": "hash mismatch with manifest" }),
            )?;
            return Ok(());
        }

        let clean_rel = sanitize_rel_path(&rel_path)?;
        let dest_path = dest_dir.join(clean_rel);

        let mut limited = reader.take(expected_size);
        match atomic_write_verified(&dest_path, expected_size, &expected_sha, &mut limited) {
            Ok(()) => {
                let completed_files = {
                    let mut guard = transfers.lock().unwrap();
                    if let Some(active) = guard.get_mut(&tid) {
                        active.received_files.insert(rel_path.clone());
                        active.received_files.len()
                    } else {
                        0
                    }
                };
                if let Some(tx) = event_tx {
                    let _ = tx.send(ServerTransferEvent::FileReceived {
                        transfer_id: tid,
                        rel_path,
                        bytes: expected_size,
                        completed_files,
                        total_files,
                    });
                }
                write_http_json(&mut stream, 200, &serde_json::json!({ "ok": true }))?;
            }
            Err(err) => {
                if let Some(tx) = event_tx {
                    let _ = tx.send(ServerTransferEvent::Failed {
                        transfer_id: tid,
                        error: err.to_string(),
                    });
                }
                write_http_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": sanitize_network_error(&err.to_string()) }),
                )?;
            }
        }
        return Ok(());
    }

    if method == "POST" && target.starts_with("/v1/transfer/") && target.ends_with("/complete") {
        let tid = target
            .trim_start_matches("/v1/transfer/")
            .trim_end_matches("/complete")
            .to_string();
        if let Err((status, msg)) = read_bounded_body(&mut reader, &headers, MAX_CONTROL_BODY_BYTES) {
            write_http_json(&mut stream, status, &serde_json::json!({ "error": msg }))?;
            return Ok(());
        }

        let provided_token = headers.get("x-transfer-token").map(String::as_str).unwrap_or("");
        {
            let guard = transfers.lock().unwrap();
            if let Some(active) = guard.get(&tid) {
                if active.sender_ip != peer_addr.ip()
                    || !constant_time_eq(provided_token.as_bytes(), active.transfer_token.as_bytes())
                {
                    write_http_json(
                        &mut stream,
                        403,
                        &serde_json::json!({ "status": "rejected", "error": "Invalid transfer session token" }),
                    )?;
                    return Ok(());
                }
            }
        }

        let active = transfers.lock().unwrap().remove(&tid);
        let Some(active) = active else {
            write_http_json(&mut stream, 404, &serde_json::json!({ "error": "unknown transfer_id" }))?;
            return Ok(());
        };

        // Ensure every missing track & artwork arrived and verified.
        for rel in active
            .expected_tracks
            .keys()
            .chain(active.expected_artwork.keys())
        {
            if !active.received_files.contains(rel) {
                let err = format!("incomplete transfer: missing '{rel}'");
                if let Some(tx) = event_tx {
                    let _ = tx.send(ServerTransferEvent::Failed {
                        transfer_id: tid,
                        error: err.clone(),
                    });
                }
                write_http_json(&mut stream, 400, &serde_json::json!({ "error": err }))?;
                return Ok(());
            }
        }

        let paths_snapshot = runtime_paths.lock().unwrap().clone();
        let db_summary = if let Some(db_path) = &paths_snapshot.library_db_path {
            let sess_path = paths_snapshot
                .session_db_path
                .clone()
                .unwrap_or_else(|| db_path.with_file_name("session.db"));
            let s = import_manifest_to_library(db_path, &sess_path, &active.dest_dir, &active.manifest)?;
            if let Some(lib_dir) = db_path.parent() {
                let _ = write_ipc_refresh_signal(lib_dir, &s, &active.manifest);
            }
            s
        } else {
            SqliteImportSummary::default()
        };

        let resp = TransferCompleteResponse {
            transfer_id: tid.clone(),
            files_written: active.received_files.len(),
            imported_created: db_summary.created,
            imported_existing: db_summary.existing,
            playlists_created: db_summary.playlists_created,
            gigs_recorded: db_summary.gigs_recorded,
            db_rev: db_summary.db_rev,
        };

        if let Some(tx) = event_tx {
            let _ = tx.send(ServerTransferEvent::Completed {
                transfer_id: tid,
                summary: resp.clone(),
                dest_dir: active.dest_dir,
                sender_name: active.manifest.sender_name,
            });
        }

        write_http_json(&mut stream, 200, &resp)?;
        return Ok(());
    }

    write_http_json(&mut stream, 404, &serde_json::json!({ "error": "not found" }))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn try_handle_offer_request(
    stream: &mut TcpStream,
    peer_addr: SocketAddr,
    method: &str,
    target: &str,
    headers: &HashMap<String, String>,
    offers: &OfferMap,
    trust_state: &Arc<Mutex<ServerTrustState>>,
    registry: Option<&PeerRegistry>,
) -> Result<bool, SyncError> {
    if method != "GET" || !target.starts_with("/v1/offer/") {
        return Ok(false);
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let rest = path.trim_start_matches("/v1/offer/");

    if let Some(offer_id) = rest.strip_suffix("/manifest") {
        let sender_id = headers.get("x-device-id").map(String::as_str).unwrap_or("");
        if let Err(reason) = verify_pairing_for_sender(
            trust_state,
            registry,
            sender_id,
            headers.get("x-pairing-code").map(String::as_str),
            peer_addr.ip(),
        ) {
            write_http_json(
                stream,
                403,
                &serde_json::json!({
                    "status": "rejected",
                    "reason": reason,
                }),
            )?;
            return Ok(true);
        }

        let manifest = {
            let guard = offers.lock().unwrap();
            guard.get(offer_id).map(|o| o.manifest.clone())
        };
        match manifest {
            Some(m) => write_http_json(stream, 200, &m)?,
            None => write_http_json(stream, 404, &serde_json::json!({ "error": "unknown offer_id" }))?,
        }
        return Ok(true);
    }

    if let Some(offer_id) = rest.strip_suffix("/file") {
        let sender_id = headers.get("x-device-id").map(String::as_str).unwrap_or("");
        if let Err(reason) = verify_pairing_for_sender(
            trust_state,
            registry,
            sender_id,
            headers.get("x-pairing-code").map(String::as_str),
            peer_addr.ip(),
        ) {
            write_http_json(
                stream,
                403,
                &serde_json::json!({
                    "status": "rejected",
                    "reason": reason,
                }),
            )?;
            return Ok(true);
        }

        let params = parse_query_params(query);
        let Some(index) = params.get("index").and_then(|v| v.parse::<usize>().ok()) else {
            write_http_json(stream, 400, &serde_json::json!({ "error": "missing or invalid index" }))?;
            return Ok(true);
        };
        let want_art = params.get("art").map(|v| v == "1" || v == "true").unwrap_or(false)
            || params.get("kind").map(|v| v == "art").unwrap_or(false);

        let entry = {
            let guard = offers.lock().unwrap();
            let Some(offer) = guard.get(offer_id) else {
                write_http_json(stream, 404, &serde_json::json!({ "error": "unknown offer_id" }))?;
                return Ok(true);
            };
            if want_art {
                offer
                    .track_art_map
                    .get(&index)
                    .and_then(|&art_idx| offer.files.get(art_idx))
                    .cloned()
            } else {
                offer.files.get(index).cloned()
            }
        };

        let Some(file_entry) = entry else {
            write_http_json(stream, 404, &serde_json::json!({ "error": "file index not found" }))?;
            return Ok(true);
        };

        stream_file_with_mime(
            stream,
            &file_entry.local_path,
            "application/octet-stream",
            headers.get("range").map(String::as_str),
        )?;
        return Ok(true);
    }

    Ok(false)
}

fn stream_file_with_mime(
    stream: &mut TcpStream,
    file_path: &Path,
    content_type: &str,
    range_header: Option<&str>,
) -> Result<(), SyncError> {
    let mut file = File::open(file_path)?;
    let total_size = file.metadata()?.len();

    if let Some(range_val) = range_header {
        let Some((start, end)) = parse_http_range(range_val, total_size) else {
            let head = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_size}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes())?;
            stream.flush()?;
            return Ok(());
        };
        let len = end - start + 1;
        file.seek(SeekFrom::Start(start))?;
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total_size}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(head.as_bytes())?;
        copy_exact_chunks(&mut file, stream, len)?;
        stream.flush()?;
        return Ok(());
    }

    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nContent-Length: {total_size}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    copy_exact_chunks(&mut file, stream, total_size)?;
    stream.flush()?;
    Ok(())
}

fn copy_exact_chunks(src: &mut File, dst: &mut TcpStream, mut remaining: u64) -> Result<(), SyncError> {
    let mut buf = [0u8; 64 * 1024];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = src.read(&mut buf[..to_read])?;
        if n == 0 {
            return Err(SyncError::Io("unexpected EOF reading offer file".into()));
        }
        dst.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    Ok(())
}

fn parse_http_range(header: &str, total_size: u64) -> Option<(u64, u64)> {
    if total_size == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start_s, end_s) = spec.split_once('-')?;
    let start = start_s.trim().parse::<u64>().ok()?;
    if start >= total_size {
        return None;
    }
    let end = if end_s.trim().is_empty() {
        total_size - 1
    } else {
        end_s.trim().parse::<u64>().ok()?.min(total_size - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

fn parse_query_params(query: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        out.insert(k.to_string(), v.to_string());
    }
    out
}

fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(raw: &str) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Bounded audio preview slice returned by [`fetch_remote_track_preview`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteTrackPreview {
    pub uid_hex: String,
    pub content_type: String,
    pub total_bytes: u64,
    pub bytes: Vec<u8>,
}

/// Streams a bounded Look-and-Copy pre-listen audio chunk from a peer (`GET /v1/library/preview`).
pub fn fetch_remote_track_preview(
    addr: SocketAddr,
    requester_device_id: &str,
    pairing_code: Option<&str>,
    uid_hex: &str,
    max_bytes: usize,
) -> Result<RemoteTrackPreview, SyncError> {
    let clamped = max_bytes.clamp(1024, MAX_MANIFEST_BYTES);
    let range_hdr = format!("bytes=0-{}", clamped - 1);
    let path = format!("/v1/library/preview?uid={}", percent_encode(uid_hex));
    let mut headers = vec![
        ("X-Device-Id", requester_device_id),
        ("Range", range_hdr.as_str()),
    ];
    if let Some(code) = pairing_code.filter(|s| !s.trim().is_empty()) {
        headers.push(("X-Pairing-Code", code));
    }
    let (status, resp_headers, body) = http_request_bytes_with_headers(
        addr,
        "GET",
        &path,
        &headers,
        &[],
        Duration::from_secs(15),
    )?;
    if status == 403 {
        let reason = serde_json::from_slice::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_else(|| "Pairing required".to_string());
        return Err(SyncError::Declined(reason));
    }
    if status != 200 && status != 206 {
        return Err(SyncError::Protocol(format!(
            "preview HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        )));
    }
    let content_type = resp_headers
        .get("content-type")
        .cloned()
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let total_bytes = resp_headers
        .get("content-range")
        .and_then(|cr| cr.rsplit('/').next())
        .and_then(|tot| tot.parse::<u64>().ok())
        .unwrap_or(body.len() as u64);

    Ok(RemoteTrackPreview {
        uid_hex: uid_hex.to_string(),
        content_type,
        total_bytes,
        bytes: body,
    })
}

/// Fetches a paginated, read-only library catalog snapshot from a peer (`GET /v1/library/browse`).
pub fn fetch_remote_library(
    addr: SocketAddr,
    requester_device_id: &str,
    pairing_code: Option<&str>,
    query: Option<&str>,
    playlist_id: Option<i64>,
    offset: usize,
    limit: usize,
) -> Result<LibraryBrowseResponse, SyncError> {
    let mut qs = vec![format!("offset={offset}"), format!("limit={}", limit.clamp(1, 250))];
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        qs.push(format!("q={}", percent_encode(q)));
    }
    if let Some(pid) = playlist_id {
        qs.push(format!("playlist_id={pid}"));
    }
    let path = format!("/v1/library/browse?{}", qs.join("&"));
    let mut headers = vec![("X-Device-Id", requester_device_id)];
    if let Some(code) = pairing_code.filter(|s| !s.trim().is_empty()) {
        headers.push(("X-Pairing-Code", code));
    }
    let (status, body) =
        http_request_bytes(addr, "GET", &path, &headers, &[], Duration::from_secs(10))?;
    if status == 403 {
        let resp: LibraryBrowseResponse = serde_json::from_slice(&body).unwrap_or_default();
        return Err(SyncError::Declined(
            resp.error.unwrap_or_else(|| "Pairing required".to_string()),
        ));
    }
    if status != 200 {
        return Err(SyncError::Protocol(format!(
            "browse HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        )));
    }
    serde_json::from_slice(&body).map_err(|e| SyncError::Protocol(e.to_string()))
}

/// Requests a peer to stage a pull-offer manifest for selected tracks or playlists (`POST /v1/library/offer`).
pub fn request_remote_pull_offer(
    addr: SocketAddr,
    pairing_code: Option<&str>,
    req: &LibraryPullOfferRequest,
) -> Result<LibraryPullOfferResponse, SyncError> {
    let payload = serde_json::to_vec(req).map_err(|e| SyncError::Protocol(e.to_string()))?;
    let mut headers: Vec<(&str, &str)> = vec![
        ("Content-Type", "application/json"),
        ("X-Device-Id", req.requester_device_id.as_str()),
    ];
    if let Some(code) = pairing_code.filter(|s| !s.trim().is_empty()) {
        headers.push(("X-Pairing-Code", code));
    }
    let (status, body) = http_request_bytes(
        addr,
        "POST",
        "/v1/library/offer",
        &headers,
        &payload,
        Duration::from_secs(30),
    )?;
    if status == 403 {
        let resp: LibraryPullOfferResponse = serde_json::from_slice(&body).unwrap_or_default();
        return Err(SyncError::Declined(
            resp.reason.unwrap_or_else(|| "Pairing required".to_string()),
        ));
    }
    if status != 200 {
        return Err(SyncError::Protocol(format!(
            "library offer HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        )));
    }
    serde_json::from_slice(&body).map_err(|e| SyncError::Protocol(e.to_string()))
}

/// Performs a bidirectional timestamped `SyncDelta` exchange with a peer (`POST /v1/sync/delta`).
///
/// Sends `local_delta` to `peer_addr`, receives the peer's merge report and `counter_delta`,
/// and (when `local_db_path` is provided) automatically merges the peer's `counter_delta`
/// back into the local SQLite database.
pub fn exchange_sync_delta(
    peer_addr: SocketAddr,
    pairing_code: Option<&str>,
    local_delta: &SyncDelta,
    local_db_path: Option<&std::path::Path>,
    local_session_path: Option<&std::path::Path>,
) -> Result<(SyncDeltaExchangeResponse, Option<crate::protocol::SyncDeltaMergeReport>), SyncError> {
    let payload = serde_json::to_vec(local_delta).map_err(|e| SyncError::Protocol(e.to_string()))?;
    let mut headers: Vec<(&str, &str)> = vec![
        ("Content-Type", "application/json"),
        ("X-Device-Id", local_delta.sender_device_id.as_str()),
    ];
    if let Some(code) = pairing_code.filter(|s| !s.trim().is_empty()) {
        headers.push(("X-Pairing-Code", code));
    }
    let (status, body) = http_request_bytes(
        peer_addr,
        "POST",
        "/v1/sync/delta",
        &headers,
        &payload,
        Duration::from_secs(60),
    )?;
    if status == 403 {
        let resp: SyncDeltaExchangeResponse = serde_json::from_slice(&body).unwrap_or_default();
        return Err(SyncError::Declined(
            resp.reason.unwrap_or_else(|| "Pairing required".to_string()),
        ));
    }
    if status != 200 {
        return Err(SyncError::Protocol(format!(
            "sync delta HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        )));
    }
    let resp: SyncDeltaExchangeResponse =
        serde_json::from_slice(&body).map_err(|e| SyncError::Protocol(e.to_string()))?;

    let local_report = match (local_db_path, resp.counter_delta.as_ref()) {
        (Some(db_path), Some(counter)) => {
            let sess = local_session_path
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| db_path.with_file_name("session.db"));
            let r = apply_sync_delta_to_library(
                db_path,
                &sess,
                &local_delta.sender_device_id,
                &local_delta.sender_name,
                &local_delta.sender_user,
                counter,
            )?;
            Some(r)
        }
        _ => None,
    };

    Ok((resp, local_report))
}

fn read_bounded_body(
    reader: &mut BufReader<TcpStream>,
    headers: &HashMap<String, String>,
    max_bytes: usize,
) -> Result<Vec<u8>, (u16, String)> {
    let content_length = match headers.get("content-length") {
        Some(raw) => match raw.parse::<usize>() {
            Ok(n) => n,
            Err(_) => return Err((400, "invalid Content-Length".to_string())),
        },
        None => 0,
    };
    if content_length > max_bytes {
        return Err((
            413,
            format!("payload {content_length} bytes exceeds limit {max_bytes}"),
        ));
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|e| (400, format!("failed reading body: {e}")))?;
    }
    Ok(body)
}

struct RangePullReader {
    sender_addr: SocketAddr,
    path: String,
    total_size: u64,
    chunk_size: u64,
    pairing_code: Option<String>,
    offset: u64,
    buf: Vec<u8>,
    buf_pos: usize,
}

impl RangePullReader {
    fn new(
        sender_addr: SocketAddr,
        path: String,
        total_size: u64,
        chunk_size: u64,
        pairing_code: Option<String>,
    ) -> Self {
        Self {
            sender_addr,
            path,
            total_size,
            chunk_size,
            pairing_code,
            offset: 0,
            buf: Vec::new(),
            buf_pos: 0,
        }
    }

    fn fetch_next_chunk(&mut self) -> std::io::Result<()> {
        if self.offset >= self.total_size {
            self.buf.clear();
            self.buf_pos = 0;
            return Ok(());
        }
        let end = self
            .offset
            .saturating_add(self.chunk_size)
            .saturating_sub(1)
            .min(self.total_size - 1);
        let range_hdr = format!("bytes={}-{end}", self.offset);
        let expected_len = (end - self.offset + 1) as usize;

        let mut headers = vec![("Range", range_hdr.as_str())];
        if let Some(ref code) = self.pairing_code {
            headers.push(("X-Pairing-Code", code.as_str()));
        }

        let (status, bytes) = http_request_bytes(
            self.sender_addr,
            "GET",
            &self.path,
            &headers,
            &[],
            Duration::from_secs(120),
        )
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;

        if status != 206 && status != 200 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("range fetch HTTP {status}"),
            ));
        }
        if status == 200 && self.offset == 0 && bytes.len() as u64 == self.total_size {
            self.offset = self.total_size;
            self.buf = bytes;
            self.buf_pos = 0;
            return Ok(());
        }
        if bytes.len() != expected_len {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                format!(
                    "range chunk mismatch: expected {expected_len}, got {}",
                    bytes.len()
                ),
            ));
        }
        self.offset = end + 1;
        self.buf = bytes;
        self.buf_pos = 0;
        Ok(())
    }
}

impl Read for RangePullReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.buf_pos >= self.buf.len() {
            if self.offset >= self.total_size {
                return Ok(0);
            }
            self.fetch_next_chunk()?;
            if self.buf.is_empty() {
                return Ok(0);
            }
        }
        let avail = self.buf.len() - self.buf_pos;
        let n = avail.min(out.len());
        out[..n].copy_from_slice(&self.buf[self.buf_pos..self.buf_pos + n]);
        self.buf_pos += n;
        Ok(n)
    }
}

fn pull_single_get_to_file(
    sender_addr: SocketAddr,
    path: &str,
    dest_path: &std::path::Path,
    expected_size: u64,
    expected_sha256: &str,
    pairing_code: Option<&str>,
) -> Result<(), SyncError> {
    let mut stream = TcpStream::connect_timeout(&sender_addr, Duration::from_secs(10))?;
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;

    let mut req = format!("GET {path} HTTP/1.1\r\nHost: {sender_addr}\r\nConnection: close\r\n");
    if let Some(code) = pairing_code {
        req.push_str(&format!("X-Pairing-Code: {code}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::with_capacity(64 * 1024, stream);
    let (status, headers) = read_http_response_head(&mut reader)?;
    if status == 403 {
        let mut msg = Vec::new();
        let _ = reader.take(MAX_CONTROL_BODY_BYTES as u64).read_to_end(&mut msg);
        return Err(SyncError::Declined(
            String::from_utf8_lossy(&msg).to_string(),
        ));
    }
    if status != 200 && status != 206 {
        let mut msg = Vec::new();
        let _ = reader.take(MAX_CONTROL_BODY_BYTES as u64).read_to_end(&mut msg);
        return Err(SyncError::Protocol(format!(
            "offer file HTTP {status}: {}",
            String::from_utf8_lossy(&msg)
        )));
    }
    if let Some(cl_str) = headers.get("content-length") {
        let cl = cl_str
            .parse::<u64>()
            .map_err(|_| SyncError::Protocol("invalid response Content-Length".into()))?;
        if cl != expected_size {
            return Err(SyncError::SizeMismatch {
                path: dest_path.display().to_string(),
                expected: expected_size,
                actual: cl,
            });
        }
    }

    let mut limited = reader.take(expected_size);
    atomic_write_verified(dest_path, expected_size, expected_sha256, &mut limited)
}

fn read_http_head(
    reader: &mut BufReader<TcpStream>,
) -> Result<Option<(String, String, HashMap<String, String>)>, SyncError> {
    let Some((first_line, headers)) = read_http_head_lines(reader, true)? else {
        return Ok(None);
    };
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("").to_string();
    if method.is_empty() || target.is_empty() {
        return Err(SyncError::Protocol("malformed HTTP request line".into()));
    }
    Ok(Some((method, target, headers)))
}

fn read_http_response_head(
    reader: &mut BufReader<TcpStream>,
) -> Result<(u16, HashMap<String, String>), SyncError> {
    let (first_line, headers) = read_http_head_lines(reader, false)?
        .ok_or_else(|| SyncError::Protocol("empty HTTP response".into()))?;
    let status = first_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| SyncError::Protocol("missing HTTP status code".into()))?;
    Ok((status, headers))
}

fn read_http_head_lines(
    reader: &mut BufReader<TcpStream>,
    allow_clean_eof: bool,
) -> Result<Option<(String, HashMap<String, String>)>, SyncError> {
    let mut head_bytes = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match reader.read(&mut byte) {
            Ok(0) => {
                if head_bytes.is_empty() && allow_clean_eof {
                    return Ok(None);
                }
                return Err(SyncError::Protocol("unexpected EOF in HTTP headers".into()));
            }
            Ok(_) => {
                head_bytes.push(byte[0]);
                if head_bytes.ends_with(b"\r\n\r\n") {
                    break;
                }
                if head_bytes.len() > 64 * 1024 {
                    return Err(SyncError::Protocol("HTTP headers too large".into()));
                }
            }
            Err(e) => return Err(SyncError::Io(e.to_string())),
        }
    }

    let head_str = String::from_utf8_lossy(&head_bytes);
    let mut lines = head_str.split("\r\n");
    let first_line = lines.next().unwrap_or("").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok(Some((first_line, headers)))
}

fn write_http_json<T: Serialize>(
    stream: &mut TcpStream,
    status: u16,
    payload: &T,
) -> Result<(), SyncError> {
    let body = serde_json::to_vec(payload).map_err(|e| SyncError::Protocol(e.to_string()))?;
    let status_text = match status {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        416 => "Range Not Satisfiable",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {status_text}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()?;
    Ok(())
}

fn http_request_bytes(
    addr: SocketAddr,
    method: &str,
    path: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
    timeout: Duration,
) -> Result<(u16, Vec<u8>), SyncError> {
    let (status, _headers, resp_body) =
        http_request_bytes_with_headers(addr, method, path, extra_headers, body, timeout)?;
    Ok((status, resp_body))
}

fn http_request_bytes_with_headers(
    addr: SocketAddr,
    method: &str,
    path: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
    timeout: Duration,
) -> Result<(u16, HashMap<String, String>, Vec<u8>), SyncError> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;

    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");

    stream.write_all(req.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;

    read_http_response_with_headers(&mut stream)
}

fn http_stream_file(
    addr: SocketAddr,
    path: &str,
    extra_headers: &[(&str, &str)],
    file_path: &PathBuf,
    expected_size: u64,
) -> Result<(u16, Vec<u8>), SyncError> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10))?;
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    stream.set_write_timeout(Some(Duration::from_secs(120)))?;

    let mut req = format!(
        "PUT {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {expected_size}\r\nConnection: close\r\n"
    );
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;

    let file = File::open(file_path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut buf = [0u8; 64 * 1024];
    let mut sent = 0u64;
    while sent < expected_size {
        let to_read = ((expected_size - sent) as usize).min(buf.len());
        let n = reader.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        sent += n as u64;
    }
    if sent != expected_size {
        return Err(SyncError::SizeMismatch {
            path: file_path.display().to_string(),
            expected: expected_size,
            actual: sent,
        });
    }
    stream.flush()?;

    read_http_response(&mut stream)
}

fn read_http_response(stream: &mut TcpStream) -> Result<(u16, Vec<u8>), SyncError> {
    let (status, _headers, body) = read_http_response_with_headers(stream)?;
    Ok((status, body))
}

fn read_http_response_with_headers(
    stream: &mut TcpStream,
) -> Result<(u16, HashMap<String, String>, Vec<u8>), SyncError> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let (status, headers) = read_http_response_head(&mut reader)?;

    if let Some(cl_str) = headers.get("content-length") {
        let cl = cl_str
            .parse::<usize>()
            .map_err(|_| SyncError::Protocol("invalid response Content-Length".into()))?;
        if cl > MAX_MANIFEST_BYTES {
            return Err(SyncError::Protocol(format!(
                "response body {cl} bytes exceeds MAX_MANIFEST_BYTES"
            )));
        }
        let mut body = vec![0u8; cl];
        if cl > 0 {
            reader.read_exact(&mut body)?;
        }
        return Ok((status, headers, body));
    }

    let mut body = Vec::new();
    let limit = MAX_MANIFEST_BYTES as u64;
    let n = reader.take(limit + 1).read_to_end(&mut body)?;
    if n > MAX_MANIFEST_BYTES {
        return Err(SyncError::Protocol(
            "response body exceeds MAX_MANIFEST_BYTES".into(),
        ));
    }
    Ok((status, headers, body))
}
