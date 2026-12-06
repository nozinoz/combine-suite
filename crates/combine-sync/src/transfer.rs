use crate::delta::{compute_missing, file_matches_track};
use crate::discovery::PeerRegistry;
use crate::hash::{atomic_write_verified, sanitize_rel_path};
use crate::protocol::{now_ms, DeltaReport, SyncError, SyncManifest, TransferPhase, PROTOCOL_VERSION};
use crate::sqlite_import::{import_manifest_to_library, write_ipc_refresh_signal, SqliteImportSummary};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Handshake payload sent by sender before streaming any files.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandshakeRequest {
    pub manifest: SyncManifest,
    pub pairing_code: Option<String>,
}

/// Receiver response after user accepts or declines the incoming transfer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandshakeResponse {
    pub accepted: bool,
    pub transfer_id: String,
    pub reason: Option<String>,
    pub missing_paths: Vec<String>,
    pub missing_artwork_paths: Vec<String>,
    pub delta: Option<DeltaReport>,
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

/// Running TCP/HTTP transfer receiver server.
pub struct SyncServerHandle {
    local_addr: SocketAddr,
    stop_flag: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    runtime_paths: Arc<Mutex<RuntimeServerPaths>>,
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

        let thread_stop = stop_flag.clone();
        let cfg = Arc::new(config);
        let paths_for_thread = runtime_paths.clone();

        let accept_thread = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer_addr)) => {
                        let cfg = cfg.clone();
                        let paths = paths_for_thread.clone();
                        let prompt_tx = prompt_tx.clone();
                        let event_tx = event_tx.clone();
                        let transfers = shared_transfers.clone();
                        let reg = registry.clone();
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
        let (fstatus, fresp) = http_stream_file(
            peer_addr,
            &put_path,
            &[
                ("X-Rel-Path", item.rel_path),
                ("X-Sha256", item.sha256),
                ("X-Size", &size_str),
                ("X-Is-Artwork", art_flag),
            ],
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
    let (cstatus, cresp) = http_request_bytes(
        peer_addr,
        "POST",
        &complete_path,
        &[("Content-Type", "application/json")],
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

fn handle_connection(
    mut stream: TcpStream,
    peer_addr: SocketAddr,
    cfg: &SyncServerConfig,
    runtime_paths: &Arc<Mutex<RuntimeServerPaths>>,
    prompt_tx: &Sender<IncomingTransferRequest>,
    event_tx: Option<&Sender<ServerTransferEvent>>,
    transfers: &Arc<Mutex<HashMap<String, ActiveTransfer>>>,
    registry: Option<&PeerRegistry>,
) -> Result<(), SyncError> {
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;

    let mut reader = BufReader::new(stream.try_clone()?);
    let Some((method, target, headers)) = read_http_head(&mut reader)? else {
        return Ok(());
    };

    if method == "GET" && target == "/v1/health" {
        let online_peers = registry
            .map(|r| r.online_peers(10_000, now_ms()).len())
            .unwrap_or(0);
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
        return Ok(());
    }

    if method == "GET" && target == "/v1/peers" {
        let peers = registry
            .map(|r| r.online_peers(10_000, now_ms()))
            .unwrap_or_default();
        write_http_json(&mut stream, 200, &peers)?;
        return Ok(());
    }

    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);

    if method == "POST" && target == "/v1/handshake" {
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body)?;
        let hs_req: HandshakeRequest = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => {
                write_http_json(&mut stream, 400, &serde_json::json!({ "error": e.to_string() }))?;
                return Ok(());
            }
        };

        let paths_snapshot = runtime_paths.lock().unwrap().clone();
        let delta_preview = compute_missing(
            &hs_req.manifest,
            &paths_snapshot.default_dest_dir,
            paths_snapshot.library_db_path.as_deref(),
        )?;

        let (resp_tx, resp_rx): (Sender<TransferDecision>, Receiver<TransferDecision>) = channel();
        let transfer_id = hs_req.manifest.transfer_id.clone();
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
                    transfer_id,
                    reason: Some("Receiver prompt handler unavailable".to_string()),
                    missing_paths: Vec::new(),
                    missing_artwork_paths: Vec::new(),
                    delta: None,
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
                        transfer_id,
                        reason: Some(reason),
                        missing_paths: Vec::new(),
                        missing_artwork_paths: Vec::new(),
                        delta: None,
                    },
                )?;
            }
            TransferDecision::Accept { dest_dir, .. } => {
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
                let mut expected_artwork = HashMap::new();
                let mut missing_artwork_paths = Vec::new();
                for t in &hs_req.manifest.tracks {
                    if let (Some(art_rel), Some(art_sha)) =
                        (&t.artwork_rel_path, &t.artwork_sha256)
                    {
                        if let Ok(sanitized) = sanitize_rel_path(art_rel) {
                            let target_art = dest_dir.join(sanitized);
                            let art_ok = file_matches_track(&target_art, t.artwork_bytes, art_sha)
                                .unwrap_or(false);
                            if !art_ok && !expected_artwork.contains_key(art_rel) {
                                missing_artwork_paths.push(art_rel.clone());
                                expected_artwork
                                    .insert(art_rel.clone(), (t.artwork_bytes, art_sha.clone()));
                            }
                        }
                    }
                }

                let missing_total_files = expected_tracks.len() + expected_artwork.len();
                let missing_bytes = delta.missing_bytes;

                transfers.lock().unwrap().insert(
                    transfer_id.clone(),
                    ActiveTransfer {
                        manifest: hs_req.manifest.clone(),
                        dest_dir: dest_dir.clone(),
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
                        transfer_id,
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
        let size = headers
            .get("x-size")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(content_length as u64);

        let (dest_dir, expected_size, expected_sha, total_files) = {
            let guard = transfers.lock().unwrap();
            let Some(active) = guard.get(&tid) else {
                write_http_json(&mut stream, 404, &serde_json::json!({ "error": "unknown transfer_id" }))?;
                return Ok(());
            };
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
                    &serde_json::json!({ "error": err.to_string() }),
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
        let mut drain = vec![0u8; content_length];
        if content_length > 0 {
            reader.read_exact(&mut drain)?;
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

fn read_http_head(
    reader: &mut BufReader<TcpStream>,
) -> Result<Option<(String, String, HashMap<String, String>)>, SyncError> {
    let mut head_bytes = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match reader.read(&mut byte) {
            Ok(0) => {
                if head_bytes.is_empty() {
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
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("").to_string();
    if method.is_empty() || target.is_empty() {
        return Err(SyncError::Protocol("malformed HTTP request line".into()));
    }

    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    Ok(Some((method, target, headers)))
}

fn write_http_json<T: Serialize>(
    stream: &mut TcpStream,
    status: u16,
    payload: &T,
) -> Result<(), SyncError> {
    let body = serde_json::to_vec(payload).map_err(|e| SyncError::Protocol(e.to_string()))?;
    let status_text = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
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

    read_http_response(&mut stream)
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
    let mut all = Vec::new();
    stream.read_to_end(&mut all)?;
    let Some(split_pos) = all.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(SyncError::Protocol("malformed HTTP response".into()));
    };
    let head = String::from_utf8_lossy(&all[..split_pos]);
    let status_line = head.lines().next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| SyncError::Protocol("missing HTTP status code".into()))?;
    let body = all[split_pos + 4..].to_vec();
    Ok((status, body))
}
