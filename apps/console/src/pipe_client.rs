//! Stage 2/3 Client for the Combine Engine local door (`\\.\pipe\combine-engine`).
//!
//! Uses `Scope::Observe` (`Hello` + `Watch`) for read-only telemetry and supports
//! explicit `Scope::Control` `Do` (`MasterControlCmd`) when FOH Control is enabled
//! and `gig_mode` is inactive.

use combine_api::console::Scope;
use combine_api::pipe_door::{
    is_method_allowed, DoorMethod, MasterControlCmd, DEFAULT_PIPE_NAME, ENV_PIPE_NAME,
};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

static NEXT_RPC_ID: AtomicU64 = AtomicU64::new(10);

pub struct PipeClient {
    latest_json: Arc<Mutex<Option<String>>>,
    last_snapshot_json: Arc<Mutex<Option<String>>>,
    last_control_reply: Arc<Mutex<Option<String>>>,
    cmd_tx: Mutex<Option<mpsc::Sender<String>>>,
    _demo_rx: Option<Mutex<mpsc::Receiver<String>>>,
    connected: Arc<std::sync::atomic::AtomicBool>,
}

impl PipeClient {
    pub fn start(demo: bool) -> Self {
        let latest_json = Arc::new(Mutex::new(None));
        let last_snapshot_json = Arc::new(Mutex::new(None));
        let last_control_reply = Arc::new(Mutex::new(None));
        let connected = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<String>();

        let _demo_rx = if !demo {
            let pipe_name = std::env::var(ENV_PIPE_NAME)
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_PIPE_NAME.to_string());
            let lj = Arc::clone(&latest_json);
            let lsn = Arc::clone(&last_snapshot_json);
            let lr = Arc::clone(&last_control_reply);
            let conn = Arc::clone(&connected);
            std::thread::Builder::new()
                .name("console-pipe-client".into())
                .spawn(move || client_loop(&pipe_name, lj, lsn, lr, conn, rx))
                .ok();
            None
        } else {
            Some(Mutex::new(rx))
        };
        Self {
            latest_json,
            last_snapshot_json,
            last_control_reply,
            cmd_tx: Mutex::new(Some(tx)),
            _demo_rx,
            connected,
        }
    }

    pub fn take_latest_json(&self) -> Option<String> {
        self.latest_json.lock().ok().and_then(|mut g| g.take())
    }

    /// Returns the most recently received `TelemetrySnapshot` from the named-pipe door
    /// without consuming the pending `take_latest_json` delta.
    pub fn latest_snapshot(&self) -> Option<crate::telemetry::TelemetrySnapshot> {
        let raw = self.last_snapshot_json.lock().ok()?.clone()?;
        serde_json::from_str(&raw).ok()
    }

    /// Feeds a JSON-RPC `snapshot` notification (or raw params JSON) into the pipe cache for tests.
    #[cfg(test)]
    pub fn ingest_test_notification(&self, line_or_params: &str) -> bool {
        let params = extract_snapshot_params(line_or_params)
            .unwrap_or_else(|| line_or_params.trim().to_string());
        if serde_json::from_str::<crate::telemetry::TelemetrySnapshot>(&params).is_err() {
            return false;
        }
        if let Ok(mut g) = self.last_snapshot_json.lock() {
            *g = Some(params.clone());
        }
        if let Ok(mut g) = self.latest_json.lock() {
            *g = Some(params);
        }
        true
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn last_control_reply(&self) -> Option<String> {
        self.last_control_reply.lock().ok().and_then(|g| g.clone())
    }

    /// Sends a `MasterControlCmd` `Do` request over `\\.\pipe\combine-engine` if allowed by
    /// `Scope::Control` and not blocked by `gig_mode`.
    pub fn send_master_control(
        &self,
        cmd: MasterControlCmd,
        gig_mode: bool,
    ) -> Result<(), String> {
        if let Err(err) = is_method_allowed(Scope::Control, DoorMethod::Do, gig_mode) {
            return Err(err.message().to_string());
        }
        let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
        let json = format_master_control_rpc(id, cmd);
        let guard = self
            .cmd_tx
            .lock()
            .map_err(|_| "Command queue unavailable".to_string())?;
        let Some(tx) = guard.as_ref() else {
            return Err("Pipe command channel closed".to_string());
        };
        tx.send(json)
            .map_err(|_| "Pipe client worker stopped".to_string())
    }
}

pub fn format_master_control_rpc(id: u64, cmd: MasterControlCmd) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"Do\",\"params\":{{\"scope\":\"control\",\"target\":\"master_bus\",\"eq_hi\":{:.3},\"eq_mid\":{:.3},\"eq_lo\":{:.3},\"comp_thresh_db\":{:.2},\"limiter_ceiling_db\":{:.2}}}}}\n",
        cmd.eq_hi, cmd.eq_mid, cmd.eq_lo, cmd.comp_thresh_db, cmd.limiter_ceiling_db
    )
}

fn client_loop(
    pipe_name: &str,
    latest_json: Arc<Mutex<Option<String>>>,
    last_snapshot_json: Arc<Mutex<Option<String>>>,
    last_control_reply: Arc<Mutex<Option<String>>>,
    connected: Arc<std::sync::atomic::AtomicBool>,
    mut cmd_rx: mpsc::Receiver<String>,
) {
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(pipe_name) {
            Ok(mut stream) => {
                let Ok(write_stream) = stream.try_clone() else {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                };
                connected.store(true, Ordering::Relaxed);
                let _ = stream.write_all(
                    b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\",\"params\":{\"scope\":\"observe+control\"}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"Watch\"}\n",
                );
                let _ = stream.flush();

                let writer_alive = Arc::new(std::sync::atomic::AtomicBool::new(true));
                let w_alive = Arc::clone(&writer_alive);
                let mut w_handle_stream = write_stream;
                let rx_moved = cmd_rx;
                let writer_handle = std::thread::Builder::new()
                    .name("console-pipe-tx".into())
                    .spawn(move || -> mpsc::Receiver<String> {
                        while w_alive.load(Ordering::Relaxed) {
                            match rx_moved.recv_timeout(Duration::from_millis(150)) {
                                Ok(msg) => {
                                    if w_handle_stream.write_all(msg.as_bytes()).is_err()
                                        || w_handle_stream.flush().is_err()
                                    {
                                        break;
                                    }
                                }
                                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            }
                        }
                        rx_moved
                    });

                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if let Some(params_json) = extract_snapshot_params(&line) {
                                if let Ok(mut g) = last_snapshot_json.lock() {
                                    *g = Some(params_json.clone());
                                }
                                if let Ok(mut g) = latest_json.lock() {
                                    *g = Some(params_json);
                                }
                            } else if let Some(msg) = extract_control_reply(&line) {
                                if let Ok(mut g) = last_control_reply.lock() {
                                    *g = Some(msg);
                                }
                            }
                        }
                    }
                }
                writer_alive.store(false, Ordering::Relaxed);
                connected.store(false, Ordering::Relaxed);
                match writer_handle {
                    Ok(h) => match h.join() {
                        Ok(rx_back) => cmd_rx = rx_back,
                        Err(_) => return,
                    },
                    Err(_) => return,
                }
                while cmd_rx.try_recv().is_ok() {}
            }
            Err(_) => {
                connected.store(false, Ordering::Relaxed);
                while cmd_rx.try_recv().is_ok() {}
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

/// Extract the `"params":{...}` payload from a JSON-RPC `snapshot` notification.
pub fn extract_snapshot_params(line: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    if val.get("method")?.as_str()? != "snapshot" {
        return None;
    }
    let params = val.get("params")?;
    serde_json::to_string(params).ok()
}

fn extract_control_reply(line: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let id = val.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
    if id < 10 {
        return None;
    }
    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Door rejected control command");
        return Some(format!("Engine rejected (#{id}): {msg}"));
    }
    if val.get("result").is_some() {
        return Some(format!("Applied to engine (#{id})"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_snapshot_notification_params() {
        let line = r#"{"jsonrpc":"2.0","method":"snapshot","params":{"api_version":1,"master_bpm":126.0}}"#;
        let out = extract_snapshot_params(line).unwrap();
        assert!(out.contains("\"master_bpm\":126.0"));
    }

    #[test]
    fn master_control_rpc_formats_all_fields_and_blocks_in_gig_mode() {
        let cmd = MasterControlCmd {
            eq_hi: 1.15,
            eq_mid: 0.95,
            eq_lo: 1.05,
            comp_thresh_db: -8.5,
            limiter_ceiling_db: -0.3,
        };
        let rpc = format_master_control_rpc(12, cmd);
        let parsed: serde_json::Value = serde_json::from_str(&rpc).unwrap();
        assert_eq!(parsed["method"], "Do");
        assert_eq!(parsed["params"]["target"], "master_bus");
        assert!((parsed["params"]["eq_hi"].as_f64().unwrap() - 1.15).abs() < 1e-3);
        assert!((parsed["params"]["comp_thresh_db"].as_f64().unwrap() + 8.5).abs() < 1e-2);

        let client = PipeClient::start(true);
        let blocked = client.send_master_control(cmd, true);
        assert!(blocked.is_err());
        assert!(blocked.unwrap_err().contains("GigModeBlocked"));

        let allowed = client.send_master_control(cmd, false);
        assert!(allowed.is_ok());
    }
}
