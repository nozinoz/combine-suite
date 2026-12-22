use crate::bridge_bus::TalkLightState;
use combine_sync::{count_library_tracks, read_ipc_refresh_signal, PeerDevice};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Persistent configuration for Combine Link's Audio, MIDI, Telemetry/Clock, and Combine Assist bridges.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BridgeSettings {
    pub audio_streams_enabled: bool,
    pub midi_bridge_enabled: bool,
    pub telemetry_clock_enabled: bool,
    pub combine_assist_enabled: bool,
    pub combine_assist_endpoint: String,
    pub engine_pipe_name: String,
    /// `"Master"`, `"Dj"`, or `"Watch"`.
    pub clock_role: String,
}

impl Default for BridgeSettings {
    fn default() -> Self {
        Self {
            audio_streams_enabled: true,
            midi_bridge_enabled: true,
            telemetry_clock_enabled: true,
            combine_assist_enabled: true,
            combine_assist_endpoint: "127.0.0.1:47430".to_string(),
            engine_pipe_name: r"\\.\pipe\combine-engine".to_string(),
            clock_role: "Watch".to_string(),
        }
    }
}

/// Honest, non-fabricated runtime status of local IPC & LAN bridges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveConnectivitySnapshot {
    pub library_track_count: Option<u64>,
    pub library_status: String,
    pub local_apps_status: String,
    pub crate_running: bool,
    pub decks_running: bool,
    pub ipc_sync_status: String,
    pub engine_pipe_connected: bool,
    pub engine_pipe_status: String,
    pub combine_assist_connected: bool,
    pub combine_assist_status: String,
    pub audio_status: String,
    pub midi_status: String,
}

impl Default for LiveConnectivitySnapshot {
    fn default() -> Self {
        Self {
            library_track_count: None,
            library_status: "Checking library...".to_string(),
            local_apps_status: "Standby — no local Crate/DECKS process detected".to_string(),
            crate_running: false,
            decks_running: false,
            ipc_sync_status: "No Crate/DECKS IPC activity yet".to_string(),
            engine_pipe_connected: false,
            engine_pipe_status: "Standby — no engine pipe".to_string(),
            combine_assist_connected: false,
            combine_assist_status: "Standby — endpoint offline".to_string(),
            audio_status: "Standby — 0 LAN peers online".to_string(),
            midi_status: "Standby — 0 LAN peers online".to_string(),
        }
    }
}

/// Background non-blocking probe worker for local pipes, SQLite library count, and endpoints.
pub struct ConnectivityMonitor {
    settings: Arc<Mutex<BridgeSettings>>,
    library_db_path: Arc<Mutex<PathBuf>>,
    snapshot: Arc<Mutex<LiveConnectivitySnapshot>>,
    online_peer_count: Arc<AtomicU64>,
    track_count_out: Arc<AtomicU64>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl ConnectivityMonitor {
    pub fn start(
        settings: BridgeSettings,
        library_db_path: PathBuf,
        track_count_out: Arc<AtomicU64>,
        disable_live_probes: bool,
    ) -> Self {
        let settings_arc = Arc::new(Mutex::new(settings));
        let db_arc = Arc::new(Mutex::new(library_db_path));
        let snapshot = Arc::new(Mutex::new(LiveConnectivitySnapshot::default()));
        let online_peer_count = Arc::new(AtomicU64::new(0));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let worker = if disable_live_probes {
            let s = settings_arc.lock().unwrap().clone();
            let db = db_arc.lock().unwrap().clone();
            let snap = compute_snapshot(&s, &db, 0, false);
            *snapshot.lock().unwrap() = snap;
            None
        } else {
            let s_ref = Arc::clone(&settings_arc);
            let db_ref = Arc::clone(&db_arc);
            let snap_ref = Arc::clone(&snapshot);
            let peers_ref = Arc::clone(&online_peer_count);
            let tc_ref = Arc::clone(&track_count_out);
            let stop_ref = Arc::clone(&stop_flag);
            Some(std::thread::spawn(move || {
                let mut cache = LibraryCountCache::default();
                while !stop_ref.load(Ordering::Relaxed) {
                    let s = s_ref.lock().unwrap().clone();
                    let db = db_ref.lock().unwrap().clone();
                    let peers = peers_ref.load(Ordering::Relaxed);
                    let snap = compute_snapshot_with_cache(&s, &db, peers, true, Some(&mut cache));
                    if let Some(count) = snap.library_track_count {
                        tc_ref.store(count, Ordering::Relaxed);
                    }
                    *snap_ref.lock().unwrap() = snap;
                    for _ in 0..20 {
                        if stop_ref.load(Ordering::Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            }))
        };

        Self {
            settings: settings_arc,
            library_db_path: db_arc,
            snapshot,
            online_peer_count,
            track_count_out,
            stop_flag,
            worker,
        }
    }

    pub fn update_inputs(&self, settings: &BridgeSettings, library_db_path: &Path, online_peers: usize) {
        *self.settings.lock().unwrap() = settings.clone();
        *self.library_db_path.lock().unwrap() = library_db_path.to_path_buf();
        self.online_peer_count
            .store(online_peers as u64, Ordering::Relaxed);
        // Refresh derived audio/MIDI labels immediately so peer count changes show right away.
        let mut snap = self.snapshot.lock().unwrap();
        snap.audio_status = format_bridge_peer_status(settings.audio_streams_enabled, online_peers as u64);
        snap.midi_status = format_bridge_peer_status(settings.midi_bridge_enabled, online_peers as u64);
        let _ = self.track_count_out.load(Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> LiveConnectivitySnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    pub fn probe_now(&self, run_network_probes: bool) {
        let s = self.settings.lock().unwrap().clone();
        let db = self.library_db_path.lock().unwrap().clone();
        let peers = self.online_peer_count.load(Ordering::Relaxed);
        let snap = compute_snapshot(&s, &db, peers, run_network_probes);
        if let Some(count) = snap.library_track_count {
            self.track_count_out.store(count, Ordering::Relaxed);
        }
        *self.snapshot.lock().unwrap() = snap;
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for ConnectivityMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn format_bridge_peer_status(enabled: bool, online_peers: u64) -> String {
    if !enabled {
        "Disabled".to_string()
    } else if online_peers == 0 {
        "Standby — 0 LAN peers online".to_string()
    } else if online_peers == 1 {
        "Ready — 1 LAN peer online (standby)".to_string()
    } else {
        format!("Ready — {online_peers} LAN peers online (standby)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LibraryFileStamp {
    db_len: u64,
    db_mtime: Option<SystemTime>,
    wal_len: u64,
    wal_mtime: Option<SystemTime>,
}

#[derive(Default)]
struct LibraryCountCache {
    path: Option<PathBuf>,
    stamp: Option<LibraryFileStamp>,
    count: Option<u64>,
}

fn read_library_stamp(db_path: &Path) -> Option<LibraryFileStamp> {
    let db_meta = std::fs::metadata(db_path).ok()?;
    if !db_meta.is_file() {
        return None;
    }
    let mut wal_os = db_path.as_os_str().to_os_string();
    wal_os.push("-wal");
    let wal_meta = std::fs::metadata(PathBuf::from(wal_os)).ok();
    Some(LibraryFileStamp {
        db_len: db_meta.len(),
        db_mtime: db_meta.modified().ok(),
        wal_len: wal_meta.as_ref().map(|m| m.len()).unwrap_or(0),
        wal_mtime: wal_meta.and_then(|m| m.modified().ok()),
    })
}

pub(crate) fn compute_snapshot(
    settings: &BridgeSettings,
    library_db_path: &Path,
    online_peers: u64,
    run_network_probes: bool,
) -> LiveConnectivitySnapshot {
    compute_snapshot_with_cache(settings, library_db_path, online_peers, run_network_probes, None)
}

fn compute_snapshot_with_cache(
    settings: &BridgeSettings,
    library_db_path: &Path,
    online_peers: u64,
    run_network_probes: bool,
    cache: Option<&mut LibraryCountCache>,
) -> LiveConnectivitySnapshot {
    let library_track_count = match cache {
        Some(c) => {
            let stamp = read_library_stamp(library_db_path);
            let same_path = c.path.as_deref() == Some(library_db_path);
            if same_path && c.stamp == stamp && stamp.is_some() {
                c.count
            } else {
                let fresh = if stamp.is_some() {
                    count_library_tracks(library_db_path)
                } else {
                    None
                };
                c.path = Some(library_db_path.to_path_buf());
                c.stamp = stamp;
                c.count = fresh;
                fresh
            }
        }
        None => count_library_tracks(library_db_path),
    };
    let library_status = match library_track_count {
        Some(n) => format!("Crate DB ready ({n} tracks)"),
        None => "No Crate DB at configured path".to_string(),
    };

    let (crate_running, decks_running, local_apps_status) = if run_network_probes {
        detect_local_combine_apps(library_db_path)
    } else {
        (
            false,
            false,
            "Standby — live process probes disabled".to_string(),
        )
    };

    let ipc_sync_status = inspect_sync_ipc(library_db_path);

    let (engine_pipe_connected, engine_pipe_status) = if !settings.telemetry_clock_enabled {
        (false, "Disabled".to_string())
    } else if run_network_probes && probe_engine_pipe(&settings.engine_pipe_name) {
        (
            true,
            format!("Connected ({}, role: {})", settings.engine_pipe_name, settings.clock_role),
        )
    } else {
        (
            false,
            format!(
                "Standby — engine offline ({}, role: {})",
                settings.engine_pipe_name, settings.clock_role
            ),
        )
    };

    let (combine_assist_connected, combine_assist_status) = if !settings.combine_assist_enabled {
        (false, "Disabled".to_string())
    } else if run_network_probes && probe_tcp_endpoint(&settings.combine_assist_endpoint) {
        (
            true,
            format!("Connected ({})", settings.combine_assist_endpoint),
        )
    } else {
        (
            false,
            format!("Standby — endpoint offline ({})", settings.combine_assist_endpoint),
        )
    };

    LiveConnectivitySnapshot {
        library_track_count,
        library_status,
        local_apps_status,
        crate_running,
        decks_running,
        ipc_sync_status,
        engine_pipe_connected,
        engine_pipe_status,
        combine_assist_connected,
        combine_assist_status,
        audio_status: format_bridge_peer_status(settings.audio_streams_enabled, online_peers),
        midi_status: format_bridge_peer_status(settings.midi_bridge_enabled, online_peers),
    }
}

fn detect_local_combine_apps(library_db_path: &Path) -> (bool, bool, String) {
    let (crate_proc, decks_proc) = query_running_combine_processes();
    let wal_active = library_db_path
        .with_file_name("library.db-wal")
        .metadata()
        .map(|m| m.len() > 0)
        .unwrap_or(false);

    let mut active = Vec::new();
    if crate_proc {
        active.push("Crate");
    }
    if decks_proc {
        active.push("DECKS");
    }

    let status = if !active.is_empty() {
        format!("Running locally: {}", active.join(" + "))
    } else if wal_active {
        "Local SQLite WAL active (app attached)".to_string()
    } else {
        "Standby — Crate/DECKS closed (background sync ready)".to_string()
    };
    (crate_proc, decks_proc, status)
}

#[cfg(windows)]
fn query_running_combine_processes() -> (bool, bool) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Ok(output) = Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return (false, false);
    };
    if !output.status.success() {
        return (false, false);
    }
    let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    let crate_running = text.contains("\"crate.exe\"") || text.contains("\"combine-crate.exe\"");
    let decks_running = text.contains("\"decks.exe\"") || text.contains("\"harvesta_pro.exe\"");
    (crate_running, decks_running)
}

#[cfg(not(windows))]
fn query_running_combine_processes() -> (bool, bool) {
    (false, false)
}

fn inspect_sync_ipc(library_db_path: &Path) -> String {
    let Some(lib_dir) = library_db_path.parent() else {
        return "No library directory".to_string();
    };
    if let Some(sig) = read_ipc_refresh_signal(lib_dir) {
        let total = sig.created + sig.existing;
        return format!(
            "IPC signal ready — {} tracks imported from {} (rev {})",
            total, sig.sender_name, sig.db_rev
        );
    }
    let sync_dir = lib_dir.join("sync");
    let decks_acks = sync_dir.join("decks-acks.jsonl");
    let crate_deltas = sync_dir.join("crate-deltas.jsonl");

    if crate_deltas.is_file() || decks_acks.is_file() {
        return "Crate <-> DECKS sync dir active".to_string();
    }
    "Standby — no sync IPC files yet".to_string()
}

fn probe_engine_pipe(pipe_name: &str) -> bool {
    if pipe_name.trim().is_empty() {
        return false;
    }
    let Ok(mut stream) = OpenOptions::new().read(true).write(true).open(pipe_name) else {
        return false;
    };
    let _ = stream.write_all(
        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\",\"params\":{\"scope\":\"observe\"}}\n",
    );
    let _ = stream.flush();
    true
}

fn probe_tcp_endpoint(endpoint: &str) -> bool {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(addrs) = trimmed.to_socket_addrs() else {
        return false;
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok() {
            return true;
        }
    }
    false
}

/// Compact transfer item written into `<data_dir>/combine-link-status.json` for Crate / DECKS IPC.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IpcTransferSummary {
    pub transfer_id: String,
    pub sender_name: String,
    pub state: String,
    pub banner: String,
    pub updated_ms: i64,
}

/// Live local IPC status snapshot written atomically to `<data_dir>/combine-link-status.json`
/// so Crate and DECKS can inspect Combine Link reachability & transfers even when minimized.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CombineLinkIpcStatus {
    pub version: u32,
    pub online: bool,
    pub updated_at_ms: i64,
    pub pid: u32,
    pub device_id: String,
    pub device_name: String,
    pub sync_port: u16,
    pub discovery_port: u16,
    pub discovery_port_fallback: bool,
    pub require_pairing_code_for_untrusted: bool,
    pub online_peers_count: usize,
    pub online_peers: Vec<PeerDevice>,
    pub trusted_device_ids: Vec<String>,
    pub pending_prompts_count: usize,
    pub pending_pull_offers_count: usize,
    pub active_transfer: Option<String>,
    pub recent_transfers: Vec<IpcTransferSummary>,
    pub bridge_state: String,
    pub library_track_count: Option<u64>,
    pub crate_running: bool,
    pub decks_running: bool,
    pub engine_pipe_connected: bool,
    pub combine_assist_connected: bool,
    pub dlive_connected: bool,
    pub current_scene: Option<u16>,
    pub talk_light: TalkLightState,
    pub pilot_tone: String,
    pub stage_clock_running: bool,
    pub stage_clock_bpm: f64,
    pub stage_clock_peers: usize,
    pub stage_clock_drift_ppm: f64,
    pub stage_clock_jitter_us: f64,
    pub stage_preflight_status: String,
    pub stage_audio_running: bool,
    pub stage_audio_buffer_ms: f32,
    pub guest_ws_listening: bool,
    pub guest_ws_port: u16,
    pub guest_ws_clients: u16,
    pub prolink_running: bool,
    pub prolink_locked: bool,
    pub prolink_bpm: f64,
    pub prolink_peers: usize,
    pub pending_conflicts_count: usize,
    pub default_dest_dir: PathBuf,
}

pub fn bridge_summary_short(settings: &BridgeSettings, snap: &LiveConnectivitySnapshot) -> String {
    let mut active = Vec::new();
    if settings.combine_assist_enabled && snap.combine_assist_connected {
        active.push("Assist");
    }
    if settings.telemetry_clock_enabled && snap.engine_pipe_connected {
        active.push("Engine");
    }
    if !active.is_empty() {
        return format!("Bridge: {}", active.join("+"));
    }
    if settings.audio_streams_enabled || settings.midi_bridge_enabled {
        if snap.crate_running || snap.decks_running {
            return "Bridge: Suite ready".to_string();
        }
        return "Bridge: Standby".to_string();
    }
    "Bridge: Off".to_string()
}

pub fn write_ipc_status_file(path: &Path, status: &CombineLinkIpcStatus) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(status).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn read_ipc_status_file(path: &Path) -> Option<CombineLinkIpcStatus> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<CombineLinkIpcStatus>(&raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_status_file_roundtrips_atomically() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("combine-link-ipc-test-{nanos}"));
        std::fs::create_dir_all(&root).unwrap();
        let status_path = root.join("combine-link-status.json");

        let status = CombineLinkIpcStatus {
            version: 1,
            online: true,
            updated_at_ms: 1_700_000_000_000,
            pid: std::process::id(),
            device_id: "dev-test".into(),
            device_name: "YOGA".into(),
            sync_port: 47422,
            discovery_port: 47421,
            discovery_port_fallback: false,
            require_pairing_code_for_untrusted: true,
            online_peers_count: 1,
            online_peers: Vec::new(),
            trusted_device_ids: vec!["dev-mini".into()],
            pending_prompts_count: 0,
            pending_pull_offers_count: 0,
            active_transfer: None,
            recent_transfers: Vec::new(),
            bridge_state: "Bridge: Standby".into(),
            library_track_count: Some(42),
            crate_running: true,
            decks_running: false,
            engine_pipe_connected: false,
            combine_assist_connected: false,
            dlive_connected: true,
            current_scene: Some(14),
            talk_light: TalkLightState::TalkbackAmber,
            pilot_tone: "ArmedHealthy".into(),
            stage_clock_running: false,
            stage_clock_bpm: 124.0,
            stage_clock_peers: 0,
            stage_clock_drift_ppm: 0.0,
            stage_clock_jitter_us: 0.0,
            stage_preflight_status: "Standby".into(),
            stage_audio_running: false,
            stage_audio_buffer_ms: 0.0,
            guest_ws_listening: false,
            guest_ws_port: 0,
            guest_ws_clients: 0,
            prolink_running: false,
            prolink_locked: false,
            prolink_bpm: 0.0,
            prolink_peers: 0,
            pending_conflicts_count: 0,
            default_dest_dir: root.join("Incoming"),
        };
        write_ipc_status_file(&status_path, &status).unwrap();
        let loaded = read_ipc_status_file(&status_path).unwrap();
        assert_eq!(loaded, status);

        let _ = std::fs::remove_dir_all(&root);
    }
}
