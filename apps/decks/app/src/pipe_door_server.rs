//! Stage 2 Local Door named-pipe server (`\\.\pipe\combine-engine`, JSON-RPC 2.0).
//!
//! Runs on dedicated background threads, never blocking the audio or UI threads.
//! Enforces `combine_api::pipe_door` scope policy (`Observe` refuses `Do` with `-32001`).

use combine_api::console::Scope;
use combine_api::pipe_door::{is_method_allowed, DoorErrorCode, DoorMethod, DEFAULT_PIPE_NAME, ENV_PIPE_NAME};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

struct SnapshotHub {
    state: Mutex<(u64, String)>,
    cv: Condvar,
}

impl SnapshotHub {
    fn new() -> Self {
        Self {
            state: Mutex::new((0, String::new())),
            cv: Condvar::new(),
        }
    }

    fn publish(&self, json: &str) {
        if let Ok(mut g) = self.state.lock() {
            g.0 = g.0.wrapping_add(1);
            g.1.clear();
            g.1.push_str(json);
            self.cv.notify_all();
        }
    }

    fn latest(&self) -> (u64, String) {
        self.state
            .lock()
            .map(|g| g.clone())
            .unwrap_or((0, String::new()))
    }

    fn wait_next(&self, last_seq: u64, timeout: std::time::Duration) -> (u64, String) {
        if let Ok(g) = self.state.lock() {
            if g.0 != last_seq && !g.1.is_empty() {
                return g.clone();
            }
            if let Ok((g2, _)) = self.cv.wait_timeout(g, timeout) {
                return g2.clone();
            }
        }
        (last_seq, String::new())
    }
}

static HUB: OnceLock<Arc<SnapshotHub>> = OnceLock::new();
static STARTED: OnceLock<()> = OnceLock::new();

fn hub() -> &'static Arc<SnapshotHub> {
    HUB.get_or_init(|| Arc::new(SnapshotHub::new()))
}

/// Publish the latest serialized telemetry JSON to all connected `Watch` / `Ask` clients.
pub fn publish_snapshot(json: &str) {
    hub().publish(json);
}

/// Start the background named-pipe listener once (no-op on subsequent calls).
pub fn start_once() {
    STARTED.get_or_init(|| {
        let pipe_name = std::env::var(ENV_PIPE_NAME)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_PIPE_NAME.to_string());
        let h = Arc::clone(hub());
        std::thread::Builder::new()
            .name("combine-pipe-door".into())
            .spawn(move || {
                #[cfg(windows)]
                win_pipe::serve_loop(&pipe_name, h);
                #[cfg(not(windows))]
                let _ = (pipe_name, h);
            })
            .ok();
    });
}

fn extract_json_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let pos = line.find(&pat)?;
    let rest = line[pos + pat.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if let Some(s) = rest.strip_prefix('"') {
        let end = s.find('"')?;
        Some(&s[..end])
    } else {
        let end = rest.find([',', '}', ' ']).unwrap_or(rest.len());
        Some(rest[..end].trim())
    }
}

fn handle_rpc_line(line: &str, hub: &SnapshotHub, watching: &mut bool) -> Option<String> {
    let id = extract_json_field(line, "id").unwrap_or("null");
    let method_str = extract_json_field(line, "method")?;
    let Some(method) = DoorMethod::parse(method_str) else {
        return Some(format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{},\"message\":\"{}\"}}}}\n",
            DoorErrorCode::MethodNotFound.code(),
            DoorErrorCode::MethodNotFound.message()
        ));
    };

    if let Err(err) = is_method_allowed(Scope::Observe, method, false) {
        return Some(format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{},\"message\":\"{}\"}}}}\n",
            err.code(),
            err.message()
        ));
    }

    match method {
        DoorMethod::Hello => Some(format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"app\":\"decks\",\"version\":\"{}\",\"api_version\":{},\"scope\":\"observe\"}}}}\n",
            env!("CARGO_PKG_VERSION"),
            combine_api::API_VERSION
        )),
        DoorMethod::Manifest => Some(format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"api_version\":{},\"stable\":true,\"methods\":[\"Hello\",\"Manifest\",\"Ask\",\"Watch\",\"Unwatch\"]}}}}\n",
            combine_api::API_VERSION
        )),
        DoorMethod::Ask => {
            let (_, snap) = hub.latest();
            let payload = if snap.is_empty() { "null" } else { snap.as_str() };
            Some(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{payload}}}\n"))
        }
        DoorMethod::Watch => {
            *watching = true;
            Some(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"watching\":true}}}}\n"))
        }
        DoorMethod::Unwatch => {
            *watching = false;
            Some(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"watching\":false}}}}\n"))
        }
        DoorMethod::Do => unreachable!("Scope::Observe refuses Do above"),
    }
}

#[cfg(windows)]
mod win_pipe {
    use super::{handle_rpc_line, SnapshotHub};
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::time::Duration;

    type Handle = *mut c_void;
    const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const ERROR_PIPE_CONNECTED: u32 = 535;

    unsafe extern "system" {
        fn CreateNamedPipeW(
            lpName: *const u16,
            dwOpenMode: u32,
            dwPipeMode: u32,
            nMaxInstances: u32,
            nOutBufferSize: u32,
            nInBufferSize: u32,
            nDefaultTimeOut: u32,
            lpSecurityAttributes: *mut c_void,
        ) -> Handle;
        fn ConnectNamedPipe(hNamedPipe: Handle, lpOverlapped: *mut c_void) -> i32;
        fn ReadFile(
            hFile: Handle,
            lpBuffer: *mut u8,
            nNumberOfBytesToRead: u32,
            lpNumberOfBytesRead: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn WriteFile(
            hFile: Handle,
            lpBuffer: *const u8,
            nNumberOfBytesToWrite: u32,
            lpNumberOfBytesWritten: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn FlushFileBuffers(hFile: Handle) -> i32;
        fn DisconnectNamedPipe(hNamedPipe: Handle) -> i32;
        fn CloseHandle(hObject: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    struct PipeHandle(Handle);
    unsafe impl Send for PipeHandle {}
    impl Drop for PipeHandle {
        fn drop(&mut self) {
            unsafe {
                DisconnectNamedPipe(self.0);
                CloseHandle(self.0);
            }
        }
    }

    fn write_all(h: Handle, bytes: &[u8]) -> bool {
        let mut off = 0;
        while off < bytes.len() {
            let mut written = 0u32;
            let ok = unsafe {
                WriteFile(
                    h,
                    bytes[off..].as_ptr(),
                    (bytes.len() - off) as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || written == 0 {
                return false;
            }
            off += written as usize;
        }
        unsafe {
            FlushFileBuffers(h);
        }
        true
    }

    pub fn serve_loop(pipe_name: &str, hub: Arc<SnapshotHub>) {
        let wide: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
        loop {
            let h = unsafe {
                CreateNamedPipeW(
                    wide.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    65536,
                    65536,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if h == INVALID_HANDLE_VALUE {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            let connected = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) } != 0
                || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
            if !connected {
                unsafe {
                    CloseHandle(h);
                }
                continue;
            }

            let wrapped = PipeHandle(h);
            let h_clone = Arc::clone(&hub);
            std::thread::Builder::new()
                .name("combine-pipe-client".into())
                .spawn(move || serve_client(wrapped, h_clone))
                .ok();
        }
    }

    fn serve_client(pipe: PipeHandle, hub: Arc<SnapshotHub>) {
        let mut buf = [0u8; 4096];
        let mut acc = String::new();
        let mut watching = false;
        let mut last_seq = 0u64;

        loop {
            let mut read = 0u32;
            let ok = unsafe {
                ReadFile(
                    pipe.0,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut read,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || read == 0 {
                break;
            }
            acc.push_str(&String::from_utf8_lossy(&buf[..read as usize]));
            while let Some(nl) = acc.find('\n') {
                let line = acc[..nl].trim().to_string();
                acc.drain(..=nl);
                if line.is_empty() {
                    continue;
                }
                if let Some(resp) = handle_rpc_line(&line, &hub, &mut watching) {
                    if !write_all(pipe.0, resp.as_bytes()) {
                        return;
                    }
                }
                if watching {
                    let (seq, snap) = hub.wait_next(last_seq, Duration::from_millis(33));
                    if seq != last_seq && !snap.is_empty() {
                        last_seq = seq;
                        let notif = format!("{{\"jsonrpc\":\"2.0\",\"method\":\"snapshot\",\"params\":{snap}}}\n");
                        if !write_all(pipe.0, notif.as_bytes()) {
                            return;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_hello_ask_and_refuses_do_with_not_permitted() {
        let h = SnapshotHub::new();
        h.publish(r#"{"api_version":1,"master_bpm":124.0}"#);
        let mut watching = false;

        let hello = handle_rpc_line(r#"{"jsonrpc":"2.0","id":1,"method":"Hello"}"#, &h, &mut watching).unwrap();
        assert!(hello.contains("\"scope\":\"observe\""));

        let ask = handle_rpc_line(r#"{"jsonrpc":"2.0","id":2,"method":"Ask"}"#, &h, &mut watching).unwrap();
        assert!(ask.contains("\"master_bpm\":124.0"));

        let denied = handle_rpc_line(r#"{"jsonrpc":"2.0","id":3,"method":"Do"}"#, &h, &mut watching).unwrap();
        assert!(denied.contains("-32001"));
        assert!(denied.contains("NotPermitted"));
    }
}
