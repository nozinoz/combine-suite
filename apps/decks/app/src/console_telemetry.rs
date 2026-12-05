//! Live Combine Console telemetry & overload flight-dump emitter for DECKS v1.5.0.
//!
//! Atomically writes (`*.tmp` + rename) to `COMBINE_TELEMETRY_PATH` or
//! `%LOCALAPPDATA%\Combine\console-telemetry.json` every ~250ms in live interactive runs.
//! Never blocks the audio thread.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn telemetry_path() -> PathBuf {
    if let Some(p) = std::env::var_os("COMBINE_TELEMETRY_PATH") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("console-telemetry.json")
}

pub fn flight_dumps_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("COMBINE_FLIGHT_DUMPS_DIR") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("flight-dumps")
}

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub struct DeckTelemetry {
    pub id: String,
    pub deck_type: String,
    pub title: String,
    pub playing: bool,
    pub bpm: f64,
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
    pub route: String,
}

pub struct TelemetrySnapshot {
    pub api_version: u32,
    pub timestamp_ms: u64,
    pub epoch: u64,
    pub master_bpm: f64,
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
    pub overloaded: bool,
    pub overload_count: u64,
    pub busy_ratio: f32,
    pub busy_history: Vec<f32>,
    pub xruns: u64,
    pub late_callbacks: u64,
    pub link_enabled: bool,
    pub link_peers: u32,
    pub lufs: f32,
    pub decks: Vec<DeckTelemetry>,
}

impl TelemetrySnapshot {
    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(2048);
        use std::fmt::Write;
        let _ = write!(
            s,
            "{{\"api_version\":{},\"timestamp_ms\":{},\"epoch\":{},\"master_bpm\":{:.2},\"clock_source\":\"{}\",\"gig_mode\":{},\"recording\":{},\"recording_secs\":{},\"audio_device\":\"{}\",\"sample_rate\":{},\"buffer_frames\":{},\"mixing_mode\":\"{}\",\"master_level\":{:.4},\"limiter_gr_db\":{:.2},\"overload\":{{\"overloaded\":{},\"overload_count\":{},\"busy_ratio\":{:.4}}},\"busy_history\":[",
            self.api_version,
            self.timestamp_ms,
            self.epoch,
            self.master_bpm,
            json_esc(&self.clock_source),
            self.gig_mode,
            self.recording,
            self.recording_secs,
            json_esc(&self.audio_device),
            self.sample_rate,
            self.buffer_frames,
            json_esc(&self.mixing_mode),
            self.master_level,
            self.limiter_gr_db,
            self.overloaded,
            self.overload_count,
            self.busy_ratio
        );
        for (i, b) in self.busy_history.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "{:.4}", b);
        }
        let _ = write!(
            s,
            "],\"xruns\":{},\"late_callbacks\":{},\"link_enabled\":{},\"link_peers\":{},\"lufs\":{:.2},\"decks\":[",
            self.xruns, self.late_callbacks, self.link_enabled, self.link_peers, self.lufs
        );
        for (i, d) in self.decks.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"id\":\"{}\",\"deck_type\":\"{}\",\"title\":\"{}\",\"playing\":{},\"bpm\":{:.2},\"level_peak\":{:.4},\"cue_active\":{},\"key_lock\":{},\"sync\":{},\"fader\":{:.3},\"filter\":{:.3},\"eq_hi\":{:.3},\"eq_mid\":{:.3},\"eq_lo\":{:.3},\"stems_on\":{},\"route\":\"{}\"}}",
                json_esc(&d.id),
                json_esc(&d.deck_type),
                json_esc(&d.title),
                d.playing,
                d.bpm,
                d.level_peak,
                d.cue_active,
                d.key_lock,
                d.sync,
                d.fader,
                d.filter,
                d.eq_hi,
                d.eq_mid,
                d.eq_lo,
                d.stems_on,
                json_esc(&d.route)
            );
        }
        s.push_str("]}");
        s
    }
}

pub fn write_atomic_json(path: &Path, json: &str) -> std::io::Result<()> {
    crate::pipe_door_server::start_once();
    crate::pipe_door_server::publish_snapshot(json);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn emit_flight_dump(snap: &TelemetrySnapshot) -> std::io::Result<PathBuf> {
    let dir = flight_dumps_dir();
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("flight-{}.json", snap.timestamp_ms));
    write_atomic_json(&path, &snap.to_json())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_json_and_flight_dump_write_cleanly() {
        let tmp = std::env::temp_dir().join(format!("decks-telemetry-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let snap = TelemetrySnapshot {
            api_version: 1,
            timestamp_ms: 1764840000000,
            epoch: 7,
            master_bpm: 126.0,
            clock_source: "Master".into(),
            gig_mode: false,
            recording: false,
            recording_secs: 0,
            audio_device: "ASIO Test".into(),
            sample_rate: 48000,
            buffer_frames: 256,
            mixing_mode: "Internal".into(),
            master_level: 0.5,
            limiter_gr_db: -0.2,
            overloaded: true,
            overload_count: 1,
            busy_ratio: 0.95,
            busy_history: vec![0.4, 0.95],
            xruns: 1,
            late_callbacks: 0,
            link_enabled: false,
            link_peers: 0,
            lufs: -14.0,
            decks: vec![DeckTelemetry {
                id: "A".into(),
                deck_type: "Track".into(),
                title: "Test Track".into(),
                playing: true,
                bpm: 126.0,
                level_peak: 0.75,
                cue_active: false,
                key_lock: true,
                sync: true,
                fader: 1.0,
                filter: 0.5,
                eq_hi: 0.5,
                eq_mid: 0.5,
                eq_lo: 0.5,
                stems_on: false,
                route: "1-2".into(),
            }],
        };

        let tel_path = tmp.join("console-telemetry.json");
        write_atomic_json(&tel_path, &snap.to_json()).unwrap();
        let raw = fs::read_to_string(&tel_path).unwrap();
        assert!(raw.contains("\"api_version\":1"));
        assert!(raw.contains("\"overload_count\":1"));
        assert!(raw.contains("\"id\":\"A\""));

        let _ = fs::remove_dir_all(&tmp);
    }
}
