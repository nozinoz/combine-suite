//! Watch-only telemetry contract (`Scope::Observe`) for Combine Console.
//! Reads DECKS v1.5.0 telemetry JSON (`console-telemetry.json`) and overload flight dumps
//! (`flight-*.json`), never mutating any audio or DECKS state.

use combine_api::console::{
    ConsoleDeckState, ConsoleSnapshot, ExtendedConsoleSnapshot, OverloadMeter, Scope,
};
use combine_api::ws_door::{GuestRequest, GuestScope, WebSocketDoorState};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Combine Console strictly holds `Scope::Observe` (zero control/admin commands).
pub const CONSOLE_SCOPE: Scope = Scope::Observe;

/// Age thresholds for connection health classification.
pub const STALE_AFTER_MS: u64 = 2_500;
pub const OFFLINE_AFTER_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealthStatus {
    Live,
    Stale,
    Offline,
    Demo,
}

impl HealthStatus {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "LIVE",
            Self::Stale => "STALE",
            Self::Offline => "OFFLINE",
            Self::Demo => "DEMO",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverloadTelemetry {
    pub overloaded: bool,
    pub overload_count: u64,
    pub busy_ratio: f32,
}

impl Default for OverloadTelemetry {
    fn default() -> Self {
        Self {
            overloaded: false,
            overload_count: 0,
            busy_ratio: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeckTelemetry {
    pub id: String,
    pub deck_type: String,
    pub artist: String,
    pub title: String,
    #[serde(default, alias = "key")]
    pub key_text: String,
    pub playing: bool,
    pub bpm: f32,
    pub level_peak: f32,
    pub cue_active: bool,
    pub key_lock: bool,
    pub sync: bool,
    pub fader: f32,
    pub filter: f32,
    pub eq_hi: f32,
    pub eq_mid: f32,
    pub eq_lo: f32,
    pub stems_on: bool,
    /// Optional per-stem `[Drums, Bass, Other, Vocals]` (`[D][B][O][V]`) active state flags.
    pub stems_dbov: Option<[bool; 4]>,
    /// Optional normalized `[0.0..=1.0]` spectrum peaks emitted for this deck.
    pub spectrum_peaks: Vec<f32>,
    pub route: String,
}

impl Default for DeckTelemetry {
    fn default() -> Self {
        Self {
            id: "A".to_string(),
            deck_type: "Track".to_string(),
            artist: String::new(),
            title: String::new(),
            key_text: String::new(),
            playing: false,
            bpm: 0.0,
            level_peak: 0.0,
            cue_active: false,
            key_lock: false,
            sync: false,
            fader: 1.0,
            filter: 0.5,
            eq_hi: 0.5,
            eq_mid: 0.5,
            eq_lo: 0.5,
            stems_on: false,
            stems_dbov: None,
            spectrum_peaks: Vec::new(),
            route: "Main".to_string(),
        }
    }
}

impl DeckTelemetry {
    /// Extracts `(artist, title)` cleanly, splitting `"Artist - Title"` when `artist` is omitted.
    pub fn parsed_artist_title(&self) -> (String, String) {
        let raw_artist = self.artist.trim();
        let raw_title = self.title.trim();
        if !raw_artist.is_empty() {
            return (raw_artist.to_string(), raw_title.to_string());
        }
        if let Some((a, t)) = raw_title.split_once(" - ") {
            let a = a.trim();
            let t = t.trim();
            if !a.is_empty() && !t.is_empty() {
                return (a.to_string(), t.to_string());
            }
        }
        (String::new(), raw_title.to_string())
    }

    /// Returns `[Drums, Bass, Other, Vocals]` (`[D][B][O][V]`) active stem flags.
    pub fn stem_dbov_states(&self) -> [bool; 4] {
        if let Some(flags) = self.stems_dbov {
            flags
        } else {
            [self.stems_on; 4]
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WsDoorTelemetry {
    pub listening: bool,
    pub port: u16,
    pub connected_clients: u16,
}

impl Default for WsDoorTelemetry {
    fn default() -> Self {
        Self {
            listening: false,
            port: 8787,
            connected_clients: 0,
        }
    }
}

impl WsDoorTelemetry {
    pub fn to_api_state(&self) -> WebSocketDoorState {
        WebSocketDoorState {
            listening: self.listening,
            port: self.port,
            connected_clients: self.connected_clients,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuestRequestMonitorItem {
    pub request_id: u64,
    pub scope: String,
    pub requester: String,
    pub track_label: String,
    pub bpm: f32,
    pub key_text: String,
    pub fingerprint_hi: u64,
    pub fingerprint_lo: u64,
    pub status: String,
}

impl Default for GuestRequestMonitorItem {
    fn default() -> Self {
        Self {
            request_id: 0,
            scope: "Request".into(),
            requester: "Guest".into(),
            track_label: String::new(),
            bpm: 0.0,
            key_text: String::new(),
            fingerprint_hi: 0,
            fingerprint_lo: 0,
            status: "Queued".into(),
        }
    }
}

impl GuestRequestMonitorItem {
    pub fn to_api_request(&self) -> GuestRequest {
        let scope = match self.scope.to_ascii_lowercase().as_str() {
            "curate" => GuestScope::Curate,
            "guest" => GuestScope::Guest,
            _ => GuestScope::Request,
        };
        GuestRequest {
            request_id: self.request_id,
            scope,
            fingerprint_hi: self.fingerprint_hi,
            fingerprint_lo: self.fingerprint_lo,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetrySnapshot {
    pub api_version: u32,
    pub timestamp_ms: u64,
    pub epoch: u32,
    pub master_bpm: f32,
    pub clock_source: String,
    pub gig_mode: bool,
    pub recording: bool,
    pub recording_secs: u64,
    pub audio_device: String,
    pub sample_rate: u32,
    pub buffer_frames: u32,
    pub mixing_mode: String,
    pub master_level: f32,
    pub limiter_gr_db: f32,
    pub overload: OverloadTelemetry,
    pub busy_history: Vec<f32>,
    pub xruns: u64,
    pub late_callbacks: u64,
    pub link_enabled: bool,
    pub link_peers: u32,
    pub lufs: Option<f32>,
    pub decks: Vec<DeckTelemetry>,
    pub audiolink_channels: Vec<DeckTelemetry>,
    /// Optional master/mix spectrum peaks `[0.0..=1.0]` from DECKS / pipe telemetry.
    pub spectrum_peaks: Vec<f32>,
    pub ws_door: WsDoorTelemetry,
    pub guest_requests: Vec<GuestRequestMonitorItem>,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            api_version: combine_api::API_VERSION,
            timestamp_ms: 0,
            epoch: 0,
            master_bpm: 0.0,
            clock_source: "Master".to_string(),
            gig_mode: false,
            recording: false,
            recording_secs: 0,
            audio_device: "No device".to_string(),
            sample_rate: 48_000,
            buffer_frames: 512,
            mixing_mode: "Internal".to_string(),
            master_level: 0.0,
            limiter_gr_db: 0.0,
            overload: OverloadTelemetry::default(),
            busy_history: Vec::new(),
            xruns: 0,
            late_callbacks: 0,
            link_enabled: false,
            link_peers: 0,
            lufs: None,
            decks: ["A", "B", "C", "D"]
                .into_iter()
                .map(|id| DeckTelemetry {
                    id: id.to_string(),
                    ..Default::default()
                })
                .collect(),
            audiolink_channels: Vec::new(),
            spectrum_peaks: Vec::new(),
            ws_door: WsDoorTelemetry::default(),
            guest_requests: Vec::new(),
        }
    }
}

impl TelemetrySnapshot {
    /// Picks the primary on-air deck (highest-level playing deck routed to Main with a title,
    /// falling back to any playing deck or Deck A).
    pub fn active_now_playing_deck(&self) -> Option<&DeckTelemetry> {
        self.decks
            .iter()
            .filter(|d| d.playing && !d.title.trim().is_empty())
            .max_by(|a, b| {
                let a_main = !a.route.eq_ignore_ascii_case("cue");
                let b_main = !b.route.eq_ignore_ascii_case("cue");
                a_main
                    .cmp(&b_main)
                    .then_with(|| (a.level_peak * a.fader).total_cmp(&(b.level_peak * b.fader)))
            })
            .or_else(|| self.decks.iter().find(|d| d.playing))
            .or_else(|| self.decks.first())
    }

    /// Aggregates `[Drums, Bass, Other, Vocals]` (`[D][B][O][V]`) active stem flags across playing decks.
    pub fn composite_stem_dbov(&self) -> [bool; 4] {
        let mut out = [false; 4];
        let mut found_playing = false;
        for d in self.decks.iter().filter(|d| d.playing) {
            found_playing = true;
            let flags = d.stem_dbov_states();
            for i in 0..4 {
                out[i] |= flags[i];
            }
        }
        if !found_playing {
            if let Some(d) = self.active_now_playing_deck() {
                return d.stem_dbov_states();
            }
        }
        out
    }

    /// Resamples snapshot-level or active-deck spectrum peaks into 32 normalized `[0.03..=1.0]` bars.
    pub fn composite_spectrum_peaks(&self) -> [f32; 32] {
        let mut out = [0.0f32; 32];
        let mut has_data = false;

        if !self.spectrum_peaks.is_empty() {
            resample_peaks_into(&self.spectrum_peaks, &mut out, 1.0);
            has_data = true;
        } else {
            for d in self.decks.iter().filter(|d| d.playing && !d.spectrum_peaks.is_empty()) {
                let weight = (d.level_peak * d.fader).clamp(0.15, 1.0);
                let mut tmp = [0.0f32; 32];
                resample_peaks_into(&d.spectrum_peaks, &mut tmp, weight);
                for i in 0..32 {
                    out[i] = out[i].max(tmp[i]);
                }
                has_data = true;
            }
        }

        if !has_data {
            // Synthesize a responsive 3-band EQ contour from playing decks when raw FFT peaks aren't sent.
            for d in self.decks.iter().filter(|d| d.playing) {
                let drive = (d.level_peak * d.fader).clamp(0.05, 1.0);
                for (i, slot) in out.iter_mut().enumerate() {
                    let frac = i as f32 / 31.0;
                    let eq_weight = if frac < 0.3 {
                        0.4 + d.eq_lo * 1.1
                    } else if frac < 0.72 {
                        0.4 + d.eq_mid * 1.1
                    } else {
                        0.4 + d.eq_hi * 1.1
                    };
                    let val = (drive * eq_weight * (1.0 - frac * 0.25)).clamp(0.03, 1.0);
                    *slot = slot.max(val);
                }
                has_data = true;
            }
        }

        if has_data {
            for slot in &mut out {
                *slot = slot.clamp(0.03, 1.0);
            }
        } else {
            out.fill(0.03);
        }
        out
    }
    /// Returns visible deck strips for 4-deck (`A`–`D`) or 8-deck (`A`–`H`) view, plus `AudioLink` channels.
    pub fn visible_strips(&self, show_8_decks: bool) -> Vec<DeckTelemetry> {
        let target_decks = if show_8_decks { 8 } else { 4 };
        let labels = ["A", "B", "C", "D", "E", "F", "G", "H"];
        let mut out = Vec::new();
        for (idx, label) in labels.iter().take(target_decks).enumerate() {
            if let Some(d) = self.decks.get(idx) {
                out.push(d.clone());
            } else {
                out.push(DeckTelemetry {
                    id: (*label).to_string(),
                    ..Default::default()
                });
            }
        }
        for (idx, ch) in self.audiolink_channels.iter().take(8).enumerate() {
            let mut item = ch.clone();
            if item.deck_type.trim().is_empty() || item.deck_type == "Track" {
                item.deck_type = "AudioLink".to_string();
            }
            if item.id.trim().is_empty() {
                item.id = format!("AL{}", idx + 1);
            }
            out.push(item);
        }
        out
    }

    /// Returns all active deck strips (`A`–`H`, padded to at least 4) followed by any `AudioLink` channels.
    #[cfg(test)]
    pub fn all_strips(&self) -> Vec<DeckTelemetry> {
        let mut out = Vec::new();
        if self.decks.is_empty() {
            for id in ["A", "B", "C", "D"] {
                out.push(DeckTelemetry {
                    id: id.to_string(),
                    ..Default::default()
                });
            }
        } else {
            out.extend(self.decks.iter().take(8).cloned());
            if out.len() < 4 {
                for idx in out.len()..4 {
                    out.push(DeckTelemetry {
                        id: ["A", "B", "C", "D"][idx].to_string(),
                        ..Default::default()
                    });
                }
            }
        }
        for (idx, ch) in self.audiolink_channels.iter().take(8).enumerate() {
            let mut item = ch.clone();
            if item.deck_type.trim().is_empty() || item.deck_type == "Track" {
                item.deck_type = "AudioLink".to_string();
            }
            if item.id.trim().is_empty() {
                item.id = format!("AL{}", idx + 1);
            }
            out.push(item);
        }
        out
    }

    /// Converts into the shared `combine_api::console::ExtendedConsoleSnapshot` contract (4–8 decks `A`–`H`).
    pub fn to_extended_api_snapshot(&self) -> ExtendedConsoleSnapshot {
        let mut extra_decks = [ConsoleDeckState::default(); 4];
        for (i, slot) in extra_decks.iter_mut().enumerate() {
            if let Some(d) = self.decks.get(4 + i) {
                *slot = ConsoleDeckState {
                    playing: d.playing,
                    bpm: d.bpm,
                    level_peak: d.level_peak,
                    cue_active: d.cue_active,
                };
            }
        }
        let lufs_val = self.lufs.unwrap_or(-14.0);
        ExtendedConsoleSnapshot {
            base: self.to_api_snapshot(),
            active_decks: (self.decks.len().clamp(4, 8)) as u8,
            extra_decks,
            link_enabled: self.link_enabled,
            link_peers: self.link_peers,
            lufs_momentary: lufs_val,
            lufs_integrated: lufs_val,
            audiolink_channels: self.audiolink_channels.len().min(255) as u8,
        }
    }

    /// Converts into the shared `combine_api::console::ConsoleSnapshot` contract.
    pub fn to_api_snapshot(&self) -> ConsoleSnapshot {
        let mut decks = [ConsoleDeckState::default(); 4];
        for (i, slot) in decks.iter_mut().enumerate() {
            if let Some(d) = self.decks.get(i) {
                *slot = ConsoleDeckState {
                    playing: d.playing,
                    bpm: d.bpm,
                    level_peak: d.level_peak,
                    cue_active: d.cue_active,
                };
            }
        }
        ConsoleSnapshot {
            epoch: self.epoch,
            master_bpm: self.master_bpm,
            gig_mode: self.gig_mode,
            overload: OverloadMeter {
                overloaded: self.overload.overloaded,
                overload_count: self.overload.overload_count,
                busy_ratio: self.overload.busy_ratio,
            },
            decks,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlightDumpSummary {
    pub file_name: String,
    pub path: PathBuf,
    pub modified_ms: u64,
    pub size_bytes: u64,
    pub trigger: String,
    pub timestamp_ms: u64,
    pub busy_ratio: f32,
    pub xruns: u64,
    pub late_callbacks: u64,
    pub raw_pretty: String,
}

pub fn combine_data_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Combine");
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return PathBuf::from(home).join(".combine");
    }
    std::env::temp_dir().join("Combine")
}

pub fn telemetry_path() -> PathBuf {
    if let Ok(p) = std::env::var("COMBINE_TELEMETRY_PATH") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    combine_data_dir().join("console-telemetry.json")
}

pub fn flight_dumps_dir() -> PathBuf {
    if let Ok(p) = std::env::var("COMBINE_FLIGHT_DUMPS_DIR") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    combine_data_dir().join("flight-dumps")
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn file_mtime_ms(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

/// Classifies connection health from snapshot timestamp / file mtime age.
pub fn classify_health(
    now_ms: u64,
    has_snapshot: bool,
    sample_ts_ms: u64,
    mtime_ms: Option<u64>,
    demo: bool,
) -> (HealthStatus, u64) {
    if demo {
        return (HealthStatus::Demo, 0);
    }
    if !has_snapshot {
        return (HealthStatus::Offline, 0);
    }
    let ref_ts = if sample_ts_ms > 0 {
        sample_ts_ms
    } else {
        mtime_ms.unwrap_or(0)
    };
    if ref_ts == 0 {
        return (HealthStatus::Offline, 0);
    }
    let age_ms = now_ms.saturating_sub(ref_ts);
    let status = if age_ms <= STALE_AFTER_MS {
        HealthStatus::Live
    } else if age_ms <= OFFLINE_AFTER_MS {
        HealthStatus::Stale
    } else {
        HealthStatus::Offline
    };
    (status, age_ms)
}

pub fn load_flight_dumps(dir: &Path) -> Vec<FlightDumpSummary> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<(u64, PathBuf, String, u64)> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !lower.starts_with("flight-") || !(lower.ends_with(".json") || lower.ends_with(".jsonl"))
        {
            continue;
        }
        let Ok(md) = entry.metadata() else { continue };
        let mod_ms = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        entries.push((mod_ms, path, name, md.len()));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.cmp(&a.2)));

    let mut out = Vec::new();
    for (mod_ms, path, file_name, size_bytes) in entries.into_iter().take(50) {
        let raw = fs::read_to_string(&path).unwrap_or_default();
        out.push(parse_flight_dump_summary(
            file_name,
            path,
            mod_ms,
            size_bytes,
            &raw,
        ));
    }
    out
}

pub fn parse_flight_dump_summary(
    file_name: String,
    path: PathBuf,
    modified_ms: u64,
    size_bytes: u64,
    raw: &str,
) -> FlightDumpSummary {
    let mut trigger = "Overload".to_string();
    let mut timestamp_ms = modified_ms;
    let mut busy_ratio = 0.0_f32;
    let mut xruns = 0_u64;
    let mut late_callbacks = 0_u64;
    let mut raw_pretty = raw.to_string();

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(t) = val.get("trigger").and_then(|v| v.as_str()) {
            trigger = t.to_string();
        }
        if let Some(ts) = val.get("timestamp_ms").and_then(|v| v.as_u64()) {
            timestamp_ms = ts;
        }
        if let Some(b) = val
            .get("overload")
            .and_then(|o| o.get("busy_ratio"))
            .or_else(|| val.get("busy_ratio"))
            .and_then(|v| v.as_f64())
        {
            busy_ratio = b as f32;
        }
        if let Some(x) = val.get("xruns").and_then(|v| v.as_u64()) {
            xruns = x;
        }
        if let Some(l) = val.get("late_callbacks").and_then(|v| v.as_u64()) {
            late_callbacks = l;
        }
        if let Ok(pretty) = serde_json::to_string_pretty(&val) {
            raw_pretty = pretty;
        }
    }

    FlightDumpSummary {
        file_name,
        path,
        modified_ms,
        size_bytes,
        trigger,
        timestamp_ms,
        busy_ratio,
        xruns,
        late_callbacks,
        raw_pretty,
    }
}

pub struct TelemetryStore {
    pub telemetry_file: PathBuf,
    pub dumps_dir: PathBuf,
    pub demo: bool,
    pub snapshot: Option<TelemetrySnapshot>,
    pub mtime_ms: Option<u64>,
    pub status: HealthStatus,
    pub age_ms: u64,
    pub parse_warning: Option<String>,
    pub dumps: Vec<FlightDumpSummary>,
    pub selected_dump: Option<usize>,
    pub pipe: crate::pipe_client::PipeClient,
}

impl TelemetryStore {
    pub fn new(demo: bool) -> Self {
        Self::with_paths(telemetry_path(), flight_dumps_dir(), demo)
    }

    pub fn with_paths(telemetry_file: PathBuf, dumps_dir: PathBuf, demo: bool) -> Self {
        let mut store = Self {
            telemetry_file,
            dumps_dir,
            demo,
            snapshot: None,
            mtime_ms: None,
            status: if demo {
                HealthStatus::Demo
            } else {
                HealthStatus::Offline
            },
            age_ms: 0,
            parse_warning: None,
            dumps: Vec::new(),
            selected_dump: None,
            pipe: crate::pipe_client::PipeClient::start(demo),
        };
        store.poll_at(now_epoch_ms());
        store
    }

    pub fn poll(&mut self) {
        self.poll_at(now_epoch_ms());
    }

    /// Reads telemetry and flight dumps at `now_ms` without ever panicking or mutating source files.
    pub fn poll_at(&mut self, now_ms: u64) {
        if self.demo {
            self.snapshot = Some(demo_snapshot(now_ms));
            self.dumps = demo_flight_dumps(now_ms);
            if self.selected_dump.is_none() && !self.dumps.is_empty() {
                self.selected_dump = Some(0);
            }
            self.status = HealthStatus::Demo;
            self.age_ms = 0;
            self.parse_warning = None;
            return;
        }

        if let Some(pipe_json) = self.pipe.take_latest_json() {
            if let Ok(parsed) = serde_json::from_str::<TelemetrySnapshot>(&pipe_json) {
                self.snapshot = Some(parsed);
                self.status = HealthStatus::Live;
                self.age_ms = 0;
                self.parse_warning = None;
                self.dumps = load_flight_dumps(&self.dumps_dir);
                if self.selected_dump.is_none() && !self.dumps.is_empty() {
                    self.selected_dump = Some(0);
                }
                return;
            }
        }

        let mtime = file_mtime_ms(&self.telemetry_file);
        match fs::read_to_string(&self.telemetry_file) {
            Ok(raw) => match serde_json::from_str::<TelemetrySnapshot>(&raw) {
                Ok(parsed) => {
                    self.snapshot = Some(parsed);
                    self.mtime_ms = mtime;
                    self.parse_warning = None;
                }
                Err(e) => {
                    // Corrupt JSON resilience: keep last valid snapshot intact and surface banner
                    self.parse_warning = Some(format!(
                        "Malformed telemetry JSON in {} (showing last valid snapshot): {e}",
                        self.telemetry_file.display()
                    ));
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.parse_warning = None;
                self.mtime_ms = None;
                if self.snapshot.is_none() {
                    self.status = HealthStatus::Offline;
                }
            }
            Err(e) => {
                self.parse_warning = Some(format!("Telemetry read warning: {e}"));
            }
        }

        let sample_ts = self.snapshot.as_ref().map_or(0, |s| s.timestamp_ms);
        let (status, age_ms) = classify_health(
            now_ms,
            self.snapshot.is_some(),
            sample_ts,
            self.mtime_ms,
            false,
        );
        self.status = status;
        self.age_ms = age_ms;

        self.dumps = load_flight_dumps(&self.dumps_dir);
        if self.selected_dump.is_some_and(|i| i >= self.dumps.len()) {
            self.selected_dump = (!self.dumps.is_empty()).then_some(0);
        } else if self.selected_dump.is_none() && !self.dumps.is_empty() {
            self.selected_dump = Some(0);
        }
    }
}

pub fn demo_snapshot(now_ms: u64) -> TelemetrySnapshot {
    let mut busy_history = Vec::with_capacity(60);
    for i in 0..60 {
        let base = 0.24 + 0.08 * ((i as f32 * 0.31).sin() * 0.5 + 0.5);
        let spike = if i == 42 || i == 43 { 0.34 } else { 0.0 };
        busy_history.push((base + spike).clamp(0.05, 0.95));
    }
    TelemetrySnapshot {
        api_version: combine_api::API_VERSION,
        timestamp_ms: now_ms,
        epoch: 4,
        master_bpm: 126.00,
        clock_source: "Deck A".to_string(),
        gig_mode: true,
        recording: true,
        recording_secs: 2538, // 00:42:18
        audio_device: "Xone:DB2 ASIO".to_string(),
        sample_rate: 48_000,
        buffer_frames: 256,
        mixing_mode: "Internal".to_string(),
        master_level: 0.78,
        limiter_gr_db: -1.4,
        overload: OverloadTelemetry {
            overloaded: false,
            overload_count: 1,
            busy_ratio: 0.31,
        },
        busy_history,
        xruns: 0,
        late_callbacks: 1,
        link_enabled: true,
        link_peers: 2,
        lufs: Some(-9.8),
        audiolink_channels: Vec::new(),
        spectrum_peaks: (0..32)
            .map(|i| {
                let t = i as f32 / 31.0;
                (0.76 * (-((t - 0.14) / 0.18).powi(2)).exp()
                    + 0.42 * (-((t - 0.48) / 0.25).powi(2)).exp()
                    + 0.28 * (-((t - 0.78) / 0.18).powi(2)).exp())
                .clamp(0.06, 0.96)
            })
            .collect(),
        ws_door: WsDoorTelemetry {
            listening: true,
            port: 8787,
            connected_clients: 4,
        },
        guest_requests: vec![
            GuestRequestMonitorItem {
                request_id: 201,
                scope: "Request".into(),
                requester: "Booth VIP #2".into(),
                track_label: "Disclosure - Latch (Club Dub)".into(),
                bpm: 122.0,
                key_text: "8A".into(),
                fingerprint_hi: 0xA101_2233_4455_6677,
                fingerprint_lo: 0x8899_AABB_CCDD_EEFF,
                status: "Queued".into(),
            },
            GuestRequestMonitorItem {
                request_id: 202,
                scope: "Curate".into(),
                requester: "Guest DJ (AudioLink)".into(),
                track_label: "Bicep - Glue (Live Stem Mix)".into(),
                bpm: 130.0,
                key_text: "9A".into(),
                fingerprint_hi: 0xB202_1122_3344_5566,
                fingerprint_lo: 0x7788_99AA_BBCC_DDEE,
                status: "Approved".into(),
            },
            GuestRequestMonitorItem {
                request_id: 203,
                scope: "Guest".into(),
                requester: "Floor QR #14".into(),
                track_label: "Peggy Gou - (It Goes Like) Nanana".into(),
                bpm: 130.0,
                key_text: "10A".into(),
                fingerprint_hi: 0xC303_5566_7788_99AA,
                fingerprint_lo: 0xBBCC_DDEE_FF00_1122,
                status: "Queued".into(),
            },
        ],
        decks: vec![
            DeckTelemetry {
                id: "A".to_string(),
                deck_type: "Track".to_string(),
                artist: "Kerri Chandler".to_string(),
                title: "Atmosphere (Lost Dubs)".to_string(),
                key_text: "8A".to_string(),
                playing: true,
                bpm: 126.00,
                level_peak: 0.74,
                cue_active: false,
                key_lock: true,
                sync: false,
                fader: 0.92,
                filter: 0.50,
                eq_hi: 0.54,
                eq_mid: 0.50,
                eq_lo: 0.48,
                stems_on: false,
                stems_dbov: None,
                spectrum_peaks: (0..16)
                    .map(|i| (0.72 * (1.0 - i as f32 / 20.0)).clamp(0.08, 0.9))
                    .collect(),
                route: "Main".to_string(),
            },
            DeckTelemetry {
                id: "B".to_string(),
                deck_type: "Stems".to_string(),
                artist: "Fred again.. & Baby Keem".to_string(),
                title: "leavemealone".to_string(),
                key_text: "9A".to_string(),
                playing: true,
                bpm: 126.00,
                level_peak: 0.66,
                cue_active: true,
                key_lock: true,
                sync: true,
                fader: 0.80,
                filter: 0.62,
                eq_hi: 0.58,
                eq_mid: 0.45,
                eq_lo: 0.32,
                stems_on: true,
                stems_dbov: Some([true, true, false, true]),
                spectrum_peaks: (0..16)
                    .map(|i| (0.64 * (1.0 - i as f32 / 22.0)).clamp(0.08, 0.85))
                    .collect(),
                route: "Main".to_string(),
            },
            DeckTelemetry {
                id: "C".to_string(),
                deck_type: "Track".to_string(),
                title: "Daft Punk - Revolution 909 (Roger Sanchez)".to_string(),
                playing: false,
                bpm: 128.00,
                level_peak: 0.0,
                cue_active: true,
                key_lock: true,
                sync: false,
                fader: 0.0,
                filter: 0.50,
                eq_hi: 0.50,
                eq_mid: 0.50,
                eq_lo: 0.50,
                stems_on: false,
                route: "Cue".to_string(),
                ..Default::default()
            },
            DeckTelemetry {
                id: "D".to_string(),
                deck_type: "Live".to_string(),
                title: "External Mic / Aux Return".to_string(),
                playing: false,
                bpm: 0.0,
                level_peak: 0.09,
                cue_active: false,
                key_lock: false,
                sync: false,
                fader: 0.45,
                filter: 0.50,
                eq_hi: 0.50,
                eq_mid: 0.52,
                eq_lo: 0.40,
                stems_on: false,
                route: "Main".to_string(),
                ..Default::default()
            },
            DeckTelemetry {
                id: "E".to_string(),
                deck_type: "Synth".to_string(),
                title: "Combine : Synth · Acid FM Bass".to_string(),
                playing: true,
                bpm: 126.00,
                level_peak: 0.54,
                cue_active: false,
                key_lock: false,
                sync: true,
                fader: 0.72,
                filter: 0.44,
                eq_hi: 0.50,
                eq_mid: 0.55,
                eq_lo: 0.52,
                stems_on: false,
                route: "Main".to_string(),
                ..Default::default()
            },
            DeckTelemetry {
                id: "F".to_string(),
                deck_type: "Stems".to_string(),
                title: "Bicep - Glue (Vocal + Perc Stems)".to_string(),
                playing: true,
                bpm: 126.00,
                level_peak: 0.48,
                cue_active: true,
                key_lock: true,
                sync: true,
                fader: 0.64,
                filter: 0.58,
                eq_hi: 0.52,
                eq_mid: 0.48,
                eq_lo: 0.35,
                stems_on: true,
                stems_dbov: Some([true, false, true, true]),
                route: "Main".to_string(),
                ..Default::default()
            },
            DeckTelemetry {
                id: "G".to_string(),
                deck_type: "Remix".to_string(),
                title: "Loop Deck · 4-Bar Perc Riser".to_string(),
                playing: false,
                bpm: 126.00,
                level_peak: 0.0,
                cue_active: true,
                key_lock: false,
                sync: true,
                fader: 0.0,
                filter: 0.50,
                eq_hi: 0.50,
                eq_mid: 0.50,
                eq_lo: 0.50,
                stems_on: false,
                route: "Cue".to_string(),
                ..Default::default()
            },
            DeckTelemetry {
                id: "H".to_string(),
                deck_type: "AudioLink".to_string(),
                title: "Remote DJ Booth 2 (AudioLink)".to_string(),
                playing: true,
                bpm: 126.00,
                level_peak: 0.39,
                cue_active: false,
                key_lock: true,
                sync: true,
                fader: 0.58,
                filter: 0.50,
                eq_hi: 0.50,
                eq_mid: 0.50,
                eq_lo: 0.50,
                stems_on: false,
                route: "Main".to_string(),
                ..Default::default()
            },
        ],
    }
}

fn resample_peaks_into(src: &[f32], dst: &mut [f32; 32], weight: f32) {
    if src.is_empty() {
        return;
    }
    let n = src.len();
    for (i, slot) in dst.iter_mut().enumerate() {
        let lo = (i * n) / 32;
        let hi = (((i + 1) * n) / 32).max(lo + 1).min(n);
        let mut peak = 0.0f32;
        for &v in &src[lo..hi] {
            if v.is_finite() {
                peak = peak.max(v.clamp(0.0, 1.0));
            }
        }
        *slot = (peak * weight).clamp(0.0, 1.0);
    }
}

pub fn demo_flight_dumps(now_ms: u64) -> Vec<FlightDumpSummary> {
    let raw1 = serde_json::json!({
        "kind": "combine.flight",
        "trigger": "LateCallback",
        "timestamp_ms": now_ms.saturating_sub(95_000),
        "audio_device": "Xone:DB2 ASIO",
        "sample_rate": 48000,
        "buffer_frames": 256,
        "overload": {
            "overloaded": true,
            "overload_count": 1,
            "busy_ratio": 1.04
        },
        "xruns": 0,
        "late_callbacks": 1,
        "note": "Track load burst during stem cache warmup"
    });
    let pretty1 = serde_json::to_string_pretty(&raw1).unwrap_or_default();
    vec![FlightDumpSummary {
        file_name: "flight-demo-late-callback.json".to_string(),
        path: PathBuf::from("flight-demo-late-callback.json"),
        modified_ms: now_ms.saturating_sub(95_000),
        size_bytes: pretty1.len() as u64,
        trigger: "LateCallback".to_string(),
        timestamp_ms: now_ms.saturating_sub(95_000),
        busy_ratio: 1.04,
        xruns: 0,
        late_callbacks: 1,
        raw_pretty: pretty1,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_decks_v150_telemetry_json_and_maps_to_combine_api() {
        let json = r#"{
            "api_version": 1,
            "timestamp_ms": 1765000000000,
            "epoch": 7,
            "master_bpm": 124.5,
            "clock_source": "Deck B",
            "gig_mode": true,
            "recording": true,
            "recording_secs": 3661,
            "audio_device": "Pioneer CDJ ASIO",
            "sample_rate": 48000,
            "buffer_frames": 256,
            "mixing_mode": "Internal",
            "master_level": 0.82,
            "limiter_gr_db": -2.1,
            "overload": {
                "overloaded": false,
                "overload_count": 2,
                "busy_ratio": 0.42
            },
            "busy_history": [0.21, 0.35, 0.42],
            "xruns": 1,
            "late_callbacks": 2,
            "decks": [
                {
                    "id": "A",
                    "deck_type": "Track",
                    "title": "Artist - Track A",
                    "playing": true,
                    "bpm": 124.5,
                    "level_peak": 0.77,
                    "cue_active": false,
                    "key_lock": true,
                    "sync": true,
                    "fader": 0.95,
                    "filter": 0.5,
                    "eq_hi": 0.5,
                    "eq_mid": 0.5,
                    "eq_lo": 0.5,
                    "stems_on": false,
                    "route": "Main"
                },
                {
                    "id": "B",
                    "deck_type": "Stems",
                    "title": "Artist - Track B",
                    "playing": true,
                    "bpm": 124.5,
                    "level_peak": 0.61,
                    "cue_active": true,
                    "key_lock": true,
                    "sync": false,
                    "fader": 0.85,
                    "filter": 0.3,
                    "eq_hi": 0.6,
                    "eq_mid": 0.5,
                    "eq_lo": 0.4,
                    "stems_on": true,
                    "route": "Main"
                }
            ]
        }"#;
        let snap: TelemetrySnapshot = serde_json::from_str(json).unwrap();
        assert_eq!(snap.epoch, 7);
        assert_eq!(snap.master_bpm, 124.5);
        assert_eq!(snap.decks.len(), 2);
        assert!(snap.decks[1].stems_on);
        assert_eq!(snap.overload.overload_count, 2);

        let api_snap = snap.to_api_snapshot();
        assert_eq!(api_snap.epoch, 7);
        assert_eq!(api_snap.master_bpm, 124.5);
        assert!(api_snap.gig_mode);
        assert!(api_snap.decks[0].playing);
        assert!(api_snap.decks[1].cue_active);
        assert_eq!(CONSOLE_SCOPE, Scope::Observe);
    }

    #[test]
    fn health_status_transitions_live_stale_offline_and_demo() {
        let now = 1_000_000;
        assert_eq!(
            classify_health(now, true, now - 500, None, false),
            (HealthStatus::Live, 500)
        );
        assert_eq!(
            classify_health(now, true, now - 5_000, None, false),
            (HealthStatus::Stale, 5_000)
        );
        assert_eq!(
            classify_health(now, true, now - 15_000, None, false),
            (HealthStatus::Offline, 15_000)
        );
        assert_eq!(
            classify_health(now, false, 0, None, false),
            (HealthStatus::Offline, 0)
        );
        assert_eq!(
            classify_health(now, false, 0, None, true),
            (HealthStatus::Demo, 0)
        );
    }

    #[test]
    fn corrupt_json_preserves_last_valid_snapshot_and_sets_warning() {
        let dir = std::env::temp_dir().join(format!("console-corrupt-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let telem = dir.join("console-telemetry.json");
        let dumps = dir.join("flight-dumps");
        fs::create_dir_all(&dumps).unwrap();

        let now = 2_000_000_u64;
        let valid = demo_snapshot(now);
        fs::write(&telem, serde_json::to_string(&valid).unwrap()).unwrap();

        let mut store = TelemetryStore::with_paths(telem.clone(), dumps.clone(), false);
        store.poll_at(now + 100);
        assert_eq!(store.status, HealthStatus::Live);
        assert!(store.parse_warning.is_none());
        assert_eq!(
            store.snapshot.as_ref().unwrap().master_bpm,
            valid.master_bpm
        );

        // Overwrite with truncated/corrupt JSON (simulating bad writer or glitch)
        fs::write(&telem, "{ \"api_version\": 1, \"decks\": [BROKEN").unwrap();
        store.poll_at(now + 400);
        assert!(store.snapshot.is_some(), "last valid snapshot must be preserved");
        assert!(store.parse_warning.is_some(), "warning banner must be set");
        assert_eq!(
            store.snapshot.as_ref().unwrap().master_bpm,
            valid.master_bpm
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_flight_dumps_sorted_newest_first() {
        let dir = std::env::temp_dir().join(format!("console-dumps-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        fs::write(
            dir.join("flight-100.json"),
            r#"{"trigger":"Xrun","timestamp_ms":100,"overload":{"busy_ratio":0.98},"xruns":3,"late_callbacks":1}"#,
        )
        .unwrap();
        fs::write(
            dir.join("flight-200.json"),
            r#"{"trigger":"Gap","timestamp_ms":200,"overload":{"busy_ratio":1.12},"xruns":0,"late_callbacks":4}"#,
        )
        .unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();

        let dumps = load_flight_dumps(&dir);
        assert_eq!(dumps.len(), 2);
        assert_eq!(dumps[0].trigger, "Gap");
        assert_eq!(dumps[0].late_callbacks, 4);
        assert_eq!(dumps[1].trigger, "Xrun");
        assert_eq!(dumps[1].xruns, 3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_8_decks_link_lufs_and_audiolink_channels() {
        let json = r#"{
            "api_version": 1,
            "timestamp_ms": 1765000000000,
            "master_bpm": 128.0,
            "link_enabled": true,
            "link_peers": 3,
            "lufs": -8.4,
            "decks": [
                {"id":"A"},{"id":"B"},{"id":"C"},{"id":"D"},
                {"id":"E","deck_type":"Track","playing":true,"bpm":128.0},
                {"id":"F","deck_type":"Stems","stems_on":true},
                {"id":"G","deck_type":"Remix"},
                {"id":"H","deck_type":"AudioLink","title":"Remote Booth"}
            ],
            "audiolink_channels": [
                {"id":"AL1","deck_type":"AudioLink","title":"FOH Return","playing":true,"level_peak":0.44}
            ]
        }"#;
        let snap: TelemetrySnapshot = serde_json::from_str(json).unwrap();
        assert!(snap.link_enabled);
        assert_eq!(snap.link_peers, 3);
        assert_eq!(snap.lufs, Some(-8.4));
        let strips = snap.all_strips();
        assert_eq!(strips.len(), 9);
        assert_eq!(strips[4].id, "E");
        assert_eq!(strips[7].id, "H");
        assert_eq!(strips[8].id, "AL1");
        assert_eq!(strips[8].deck_type, "AudioLink");

        let ext = snap.to_extended_api_snapshot();
        assert_eq!(ext.active_decks, 8);
        assert!(ext.extra_decks[0].playing);
        assert_eq!(ext.audiolink_channels, 1);

        let demo = demo_snapshot(1_765_000_000_000);
        assert_eq!(demo.visible_strips(false).len(), 4);
        assert_eq!(demo.visible_strips(true).len(), 8);
        assert!(demo.ws_door.listening);
        assert_eq!(demo.ws_door.to_api_state().port, 8787);
        assert_eq!(demo.guest_requests.len(), 3);
        assert_eq!(demo.guest_requests[1].to_api_request().scope, GuestScope::Curate);
    }
}
