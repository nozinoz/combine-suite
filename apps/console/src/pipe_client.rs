//! Stage 2 `ObserveClient` for the Combine Engine local door (`\\.\pipe\combine-engine`).
//!
//! Strictly watch-only: only sends `Hello` and `Watch` (never `Do`).

use combine_api::pipe_door::{DEFAULT_PIPE_NAME, ENV_PIPE_NAME};
use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct PipeClient {
    latest_json: Arc<Mutex<Option<String>>>,
}

impl PipeClient {
    pub fn start(demo: bool) -> Self {
        let latest_json = Arc::new(Mutex::new(None));
        if !demo {
            let pipe_name = std::env::var(ENV_PIPE_NAME)
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_PIPE_NAME.to_string());
            let lj = Arc::clone(&latest_json);
            std::thread::Builder::new()
                .name("console-pipe-client".into())
                .spawn(move || client_loop(&pipe_name, lj))
                .ok();
        }
        Self { latest_json }
    }

    pub fn take_latest_json(&self) -> Option<String> {
        self.latest_json.lock().ok().and_then(|mut g| g.take())
    }
}

fn client_loop(pipe_name: &str, latest_json: Arc<Mutex<Option<String>>>) {
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(pipe_name) {
            Ok(mut stream) => {
                let _ = stream.write_all(
                    b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"Watch\"}\n",
                );
                let _ = stream.flush();
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if let Some(params_json) = extract_snapshot_params(&line) {
                                if let Ok(mut g) = latest_json.lock() {
                                    *g = Some(params_json);
                                }
                            }
                        }
                    }
                }
            }
            Err(_) => {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_snapshot_notification_params() {
        let line = r#"{"jsonrpc":"2.0","method":"snapshot","params":{"api_version":1,"master_bpm":126.0}}"#;
        let out = extract_snapshot_params(line).unwrap();
        assert!(out.contains("\"master_bpm\":126.0"));
    }
}
