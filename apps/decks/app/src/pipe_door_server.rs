//! Stage 2 Local Door named-pipe server (`\\.\pipe\combine-engine`, JSON-RPC 2.0).
//!
//! Runs on dedicated background threads, never blocking the audio or UI threads.
//! Enforces `combine_api::pipe_door` scope policy (`Observe` refuses `Do` with `-32001`).

use combine_api::console::Scope;
use combine_api::pipe_door::{
    is_method_allowed, DoorErrorCode, DoorMethod, MasterControlCmd, DEFAULT_PIPE_NAME, ENV_PIPE_NAME,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

struct SnapshotHub {
    state: Mutex<(u64, String)>,
    cv: Condvar,
    gig_mode: AtomicBool,
    pending_master_control: Mutex<Option<MasterControlCmd>>,
    latest_master_control: Mutex<Option<MasterControlCmd>>,
    master_control_seq: AtomicU64,
}

impl SnapshotHub {
    fn new() -> Self {
        Self {
            state: Mutex::new((0, String::new())),
            cv: Condvar::new(),
            gig_mode: AtomicBool::new(false),
            pending_master_control: Mutex::new(None),
            latest_master_control: Mutex::new(None),
            master_control_seq: AtomicU64::new(0),
        }
    }

    fn publish(&self, json: &str) {
        if let Some(raw) = extract_json_field(json, "gig_mode") {
            match raw {
                "true" => self.set_gig_mode(true),
                "false" => self.set_gig_mode(false),
                _ => {}
            }
        }
        if let Ok(mut g) = self.state.lock() {
            g.0 = g.0.wrapping_add(1);
            g.1.clear();
            g.1.push_str(json);
            self.cv.notify_all();
        }
    }

    fn set_gig_mode(&self, v: bool) {
        self.gig_mode.store(v, Ordering::Release);
    }

    fn is_gig_mode(&self) -> bool {
        self.gig_mode.load(Ordering::Acquire)
    }

    fn queue_master_control(&self, cmd: MasterControlCmd) {
        if let Ok(mut g) = self.latest_master_control.lock() {
            *g = Some(cmd);
        }
        if let Ok(mut g) = self.pending_master_control.lock() {
            *g = Some(cmd);
        }
        self.master_control_seq.fetch_add(1, Ordering::Release);
    }

    fn take_pending_master_control(&self) -> Option<MasterControlCmd> {
        self.pending_master_control
            .lock()
            .ok()
            .and_then(|mut g| g.take())
    }

    fn latest_master_control(&self) -> Option<MasterControlCmd> {
        self.latest_master_control.lock().ok().and_then(|g| *g)
    }

    fn master_control_seq(&self) -> u64 {
        self.master_control_seq.load(Ordering::Acquire)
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

/// Publish the latest serialized telemetry JSON to all connected `Watch` / `Ask` clients,
/// updating `gig_mode` when `"gig_mode":true|false` is present in the snapshot.
pub fn publish_snapshot(json: &str) {
    hub().publish(json);
}

/// Set whether Gig Mode is currently active on the Stage 2 local door.
pub fn set_gig_mode(v: bool) {
    hub().set_gig_mode(v);
}

/// Return whether Gig Mode is currently active on the Stage 2 local door.
pub fn is_gig_mode() -> bool {
    hub().is_gig_mode()
}

/// Take the latest pending `MasterControlCmd` queued via `DoorMethod::Do`, if any.
pub fn take_pending_master_control() -> Option<MasterControlCmd> {
    hub().take_pending_master_control()
}

/// Return the most recently applied `MasterControlCmd` received via `DoorMethod::Do`.
pub fn latest_master_control() -> Option<MasterControlCmd> {
    hub().latest_master_control()
}

/// Monotonic sequence counter bumped whenever a `MasterControlCmd` is accepted via `Do`.
#[allow(dead_code)]
pub fn master_control_seq() -> u64 {
    hub().master_control_seq()
}

#[cfg(test)]
pub(crate) fn queue_master_control_for_test(cmd: MasterControlCmd) {
    hub().queue_master_control(cmd);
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
        let end = rest
            .find([',', '}', ']', ' ', '\t', '\r', '\n'])
            .unwrap_or(rest.len());
        Some(rest[..end].trim())
    }
}

fn extract_json_object<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let pos = line.find(&pat)?;
    let rest = line[pos + pat.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&rest[..=idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_f32_field(params: &str, key: &str, seen_any: &mut bool) -> Result<Option<f32>, ()> {
    let Some(raw) = extract_json_field(params, key) else {
        return Ok(None);
    };
    let val = raw.parse::<f32>().map_err(|_| ())?;
    if !val.is_finite() {
        return Err(());
    }
    *seen_any = true;
    Ok(Some(val))
}

fn parse_master_control_params(
    params: &str,
    prev: Option<MasterControlCmd>,
) -> Option<MasterControlCmd> {
    let base = prev.unwrap_or(MasterControlCmd {
        eq_hi: 1.0,
        eq_mid: 1.0,
        eq_lo: 1.0,
        comp_thresh_db: -6.0,
        limiter_ceiling_db: -0.3,
    });
    let mut seen_any = false;
    let eq_hi = parse_f32_field(params, "eq_hi", &mut seen_any).ok()?;
    let eq_mid = parse_f32_field(params, "eq_mid", &mut seen_any).ok()?;
    let eq_lo = parse_f32_field(params, "eq_lo", &mut seen_any).ok()?;
    let comp_thresh_db = parse_f32_field(params, "comp_thresh_db", &mut seen_any).ok()?;
    let limiter_ceiling_db = parse_f32_field(params, "limiter_ceiling_db", &mut seen_any).ok()?;
    if !seen_any {
        return None;
    }
    Some(MasterControlCmd {
        eq_hi: eq_hi.unwrap_or(base.eq_hi),
        eq_mid: eq_mid.unwrap_or(base.eq_mid),
        eq_lo: eq_lo.unwrap_or(base.eq_lo),
        comp_thresh_db: comp_thresh_db.unwrap_or(base.comp_thresh_db),
        limiter_ceiling_db: limiter_ceiling_db.unwrap_or(base.limiter_ceiling_db),
    })
}

fn rpc_error_with(id: &str, code: i32, message: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":\"{message}\"}}}}\n")
}

fn rpc_error(id: &str, err: DoorErrorCode) -> String {
    rpc_error_with(id, err.code(), err.message())
}

fn handle_rpc_line(
    line: &str,
    hub: &SnapshotHub,
    watching: &mut bool,
    conn_scope: &mut Scope,
) -> Option<String> {
    let id = extract_json_field(line, "id").unwrap_or("null");
    let method_str = extract_json_field(line, "method")?;
    let Some(method) = DoorMethod::parse(method_str) else {
        return Some(rpc_error(id, DoorErrorCode::MethodNotFound));
    };

    let mut requested_scope_label: Option<&'static str> = None;
    if method == DoorMethod::Hello {
        let params_src = extract_json_object(line, "params").unwrap_or(line);
        if let Some(scope_raw) = extract_json_field(params_src, "scope") {
            match scope_raw.trim().to_ascii_lowercase().as_str() {
                "observe+control" => {
                    *conn_scope = Scope::Control;
                    requested_scope_label = Some("observe+control");
                }
                "control" => {
                    *conn_scope = Scope::Control;
                    requested_scope_label = Some("control");
                }
                "admin" => {
                    *conn_scope = Scope::Admin;
                    requested_scope_label = Some("admin");
                }
                _ => {
                    *conn_scope = Scope::Observe;
                    requested_scope_label = Some("observe");
                }
            }
        }
    }

    if let Err(err) = is_method_allowed(*conn_scope, method, hub.is_gig_mode()) {
        return Some(rpc_error(id, err));
    }

    match method {
        DoorMethod::Hello => {
            let scope_str = requested_scope_label.unwrap_or(match *conn_scope {
                Scope::Observe => "observe",
                Scope::Control => "observe+control",
                Scope::Admin => "admin",
            });
            Some(format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"app\":\"decks\",\"version\":\"{}\",\"api_version\":{},\"scope\":\"{scope_str}\"}}}}\n",
                env!("CARGO_PKG_VERSION"),
                combine_api::API_VERSION
            ))
        }
        DoorMethod::Manifest => Some(format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"api_version\":{},\"stable\":true,\"methods\":[\"Hello\",\"Manifest\",\"Ask\",\"Watch\",\"Unwatch\",\"Do\"]}}}}\n",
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
        DoorMethod::Do => {
            let Some(params) = extract_json_object(line, "params") else {
                return Some(rpc_error(id, DoorErrorCode::InvalidRequest));
            };
            if let Some(target) = extract_json_field(params, "target")
                && target != "master_bus"
            {
                return Some(rpc_error(id, DoorErrorCode::InvalidRequest));
            }
            let Some(cmd) = parse_master_control_params(params, hub.latest_master_control()) else {
                return Some(rpc_error(id, DoorErrorCode::InvalidRequest));
            };
            hub.queue_master_control(cmd);
            Some(format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"applied\":true,\"target\":\"master_bus\"}}}}\n"
            ))
        }
    }
}

#[cfg(windows)]
mod win_pipe {
    use super::{handle_rpc_line, SnapshotHub};
    use combine_api::console::Scope;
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
        let mut conn_scope = Scope::Observe;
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
                if let Some(resp) = handle_rpc_line(&line, &hub, &mut watching, &mut conn_scope) {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompanionBusCmd {
    PlayPauseDeck(usize),
}

struct CompanionLinkState {
    pending_cmds: Mutex<Vec<CompanionBusCmd>>,
    out_queue: Mutex<Option<std::sync::mpsc::Sender<(bool, bool)>>>,
    last_sent: Mutex<Option<(bool, bool)>>,
}

static COMPANION_HUB: OnceLock<CompanionLinkState> = OnceLock::new();
static COMPANION_WORKER_STARTED: AtomicBool = AtomicBool::new(false);

fn companion_hub() -> &'static CompanionLinkState {
    COMPANION_HUB.get_or_init(|| CompanionLinkState {
        pending_cmds: Mutex::new(Vec::new()),
        out_queue: Mutex::new(None),
        last_sent: Mutex::new(None),
    })
}

pub fn parse_companion_pipe_line(line: &str) -> Option<CompanionBusCmd> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let op = extract_json_field(trimmed, "op")?.trim_matches('"');
    if op != "companion_action" {
        return None;
    }
    let action = extract_json_field(trimmed, "action")?.trim_matches('"');
    match action {
        "decks_play_pause_a" => Some(CompanionBusCmd::PlayPauseDeck(0)),
        "decks_play_pause_b" => Some(CompanionBusCmd::PlayPauseDeck(1)),
        _ => None,
    }
}

pub fn format_decks_state_json(deck_a_playing: bool, deck_b_playing: bool) -> String {
    format!(
        "{{\"op\":\"decks_state\",\"deck_a_playing\":{deck_a_playing},\"deck_b_playing\":{deck_b_playing}}}\n"
    )
}

#[cfg(windows)]
fn ensure_companion_worker_started() {
    if COMPANION_WORKER_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let pipe_name = std::env::var("COMBINE_LINK_MIDI_PIPE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("COMBINE_LINK_BRIDGE_PIPE")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| r"\\.\pipe\combine-link-midi".to_string());
    std::thread::Builder::new()
        .name("decks-companion-link".into())
        .spawn(move || run_companion_pipe_worker(&pipe_name))
        .ok();
}

#[cfg(windows)]
fn run_companion_pipe_worker(pipe_name: &str) {
    use std::fs::OpenOptions;
    use std::io::{Read, Write};
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(
            hNamedPipe: *mut std::ffi::c_void,
            lpBuffer: *mut u8,
            nBufferSize: u32,
            lpBytesRead: *mut u32,
            lpTotalBytesAvail: *mut u32,
            lpBytesLeftThisMessage: *mut u32,
        ) -> i32;
    }

    loop {
        let Ok(mut pipe) = OpenOptions::new().read(true).write(true).open(pipe_name) else {
            std::thread::sleep(std::time::Duration::from_millis(750));
            continue;
        };
        let (tx, rx) = std::sync::mpsc::channel::<(bool, bool)>();
        if let Ok(mut g) = companion_hub().out_queue.lock() {
            *g = Some(tx);
        }
        if let Ok(Some((a, b))) = companion_hub().last_sent.lock().map(|g| *g) {
            let _ = pipe.write_all(format_decks_state_json(a, b).as_bytes());
            let _ = pipe.flush();
        }
        let mut accum = String::new();
        let mut buf = [0u8; 2048];
        loop {
            while let Ok((a, b)) = rx.try_recv() {
                if pipe
                    .write_all(format_decks_state_json(a, b).as_bytes())
                    .and_then(|_| pipe.flush())
                    .is_err()
                {
                    break;
                }
            }
            let mut avail = 0u32;
            let peek_ok = unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut avail,
                    std::ptr::null_mut(),
                )
            };
            if peek_ok == 0 {
                break;
            }
            if avail > 0 {
                let to_read = (avail as usize).min(buf.len());
                match pipe.read(&mut buf[..to_read]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        accum.push_str(&String::from_utf8_lossy(&buf[..n]));
                        while let Some(nl) = accum.find('\n') {
                            let line: String = accum.drain(..=nl).collect();
                            if let Some(cmd) = parse_companion_pipe_line(&line) {
                                if let Ok(mut q) = companion_hub().pending_cmds.lock() {
                                    q.push(cmd);
                                }
                            }
                        }
                    }
                }
            } else {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        if let Ok(mut g) = companion_hub().out_queue.lock() {
            *g = None;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

/// Syncs Deck A/B playback state to `Combine Link` and returns any pending Companion actions.
pub fn sync_companion_link(deck_a_playing: bool, deck_b_playing: bool) -> Vec<CompanionBusCmd> {
    #[cfg(windows)]
    ensure_companion_worker_started();
    let hub = companion_hub();
    let changed = {
        let mut last = hub.last_sent.lock().unwrap();
        if *last != Some((deck_a_playing, deck_b_playing)) {
            *last = Some((deck_a_playing, deck_b_playing));
            true
        } else {
            false
        }
    };
    if changed {
        if let Ok(g) = hub.out_queue.lock() {
            if let Some(ref tx) = *g {
                let _ = tx.send((deck_a_playing, deck_b_playing));
            }
        }
    }
    hub.pending_cmds
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_hello_ask_and_refuses_do_with_not_permitted() {
        let h = SnapshotHub::new();
        h.publish(r#"{"api_version":1,"master_bpm":124.0}"#);
        let mut watching = false;
        let mut scope = Scope::Observe;

        let hello = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"Hello"}"#,
            &h,
            &mut watching,
            &mut scope,
        )
        .unwrap();
        assert!(hello.contains("\"scope\":\"observe\""));
        assert_eq!(scope, Scope::Observe);

        let ask = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"Ask"}"#,
            &h,
            &mut watching,
            &mut scope,
        )
        .unwrap();
        assert!(ask.contains("\"master_bpm\":124.0"));

        let denied = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"Do","params":{"target":"master_bus","eq_hi":1.2,"eq_mid":1.0,"eq_lo":0.8,"comp_thresh_db":-8.0,"limiter_ceiling_db":-0.3}}"#,
            &h,
            &mut watching,
            &mut scope,
        )
        .unwrap();
        assert!(denied.contains("-32001"));
        assert!(denied.contains("NotPermitted"));
        assert!(h.take_pending_master_control().is_none());
    }

    #[test]
    fn hello_observe_plus_control_upgrades_scope_and_applies_do_when_not_gig_mode() {
        let h = SnapshotHub::new();
        h.publish(r#"{"api_version":1,"master_bpm":126.0,"gig_mode":false}"#);
        assert!(!h.is_gig_mode());

        let mut watching = false;
        let mut scope = Scope::Observe;

        let hello = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"Hello","params":{"scope":"observe+control"}}"#,
            &h,
            &mut watching,
            &mut scope,
        )
        .unwrap();
        assert_eq!(scope, Scope::Control);
        assert!(hello.contains("\"scope\":\"observe+control\""));

        let reply = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":10,"method":"Do","params":{"scope":"control","target":"master_bus","eq_hi":1.150,"eq_mid":0.950,"eq_lo":1.050,"comp_thresh_db":-8.50,"limiter_ceiling_db":-0.30}}"#,
            &h,
            &mut watching,
            &mut scope,
        )
        .unwrap();
        assert!(reply.contains("\"applied\":true"), "{reply}");
        assert!(reply.contains("\"target\":\"master_bus\""), "{reply}");

        let cmd = h.take_pending_master_control().expect("pending cmd queued");
        assert!((cmd.eq_hi - 1.15).abs() < 1e-4);
        assert!((cmd.eq_mid - 0.95).abs() < 1e-4);
        assert!((cmd.eq_lo - 1.05).abs() < 1e-4);
        assert!((cmd.comp_thresh_db + 8.5).abs() < 1e-3);
        assert!((cmd.limiter_ceiling_db + 0.3).abs() < 1e-3);
        assert!(h.take_pending_master_control().is_none());
        assert_eq!(h.latest_master_control(), Some(cmd));
        assert_eq!(h.master_control_seq(), 1);
    }

    #[test]
    fn do_is_rejected_whenever_gig_mode_is_active() {
        let h = SnapshotHub::new();
        h.publish(r#"{"api_version":1,"master_bpm":128.0,"gig_mode":true}"#);
        assert!(h.is_gig_mode());

        // Observe-only connection in gig_mode still gets -32001 NotPermitted.
        let mut obs_watching = false;
        let mut obs_scope = Scope::Observe;
        let obs_denied = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"Do","params":{"eq_hi":1.2}}"#,
            &h,
            &mut obs_watching,
            &mut obs_scope,
        )
        .unwrap();
        assert!(obs_denied.contains("-32001"), "{obs_denied}");
        assert!(obs_denied.contains("NotPermitted"), "{obs_denied}");

        // Upgraded Control connection in gig_mode is blocked with GigModeBlocked (-32002).
        let mut ctrl_watching = false;
        let mut ctrl_scope = Scope::Observe;
        let _ = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"Hello","params":{"scope":"control"}}"#,
            &h,
            &mut ctrl_watching,
            &mut ctrl_scope,
        )
        .unwrap();
        assert_eq!(ctrl_scope, Scope::Control);

        let gig_denied = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":5,"method":"Do","params":{"target":"master_bus","eq_hi":1.2,"eq_mid":1.0,"eq_lo":1.0,"comp_thresh_db":-6.0,"limiter_ceiling_db":-0.3}}"#,
            &h,
            &mut ctrl_watching,
            &mut ctrl_scope,
        )
        .unwrap();
        assert!(gig_denied.contains("-32002"), "{gig_denied}");
        assert!(gig_denied.contains("GigModeBlocked"), "{gig_denied}");
        assert!(h.take_pending_master_control().is_none());

        // Clearing gig_mode allows Control Do again.
        h.set_gig_mode(false);
        assert!(!h.is_gig_mode());
        let ok_reply = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":6,"method":"Do","params":{"target":"master_bus","eq_hi":1.1,"eq_mid":1.0,"eq_lo":0.9,"comp_thresh_db":-10.0,"limiter_ceiling_db":-0.5}}"#,
            &h,
            &mut ctrl_watching,
            &mut ctrl_scope,
        )
        .unwrap();
        assert!(ok_reply.contains("\"applied\":true"), "{ok_reply}");
        assert!(h.take_pending_master_control().is_some());
    }

    #[test]
    fn companion_pipe_parser_handles_decks_play_pause_and_formats_state() {
        assert_eq!(
            parse_companion_pipe_line(
                r#"{"op":"companion_action","target":"decks","action":"decks_play_pause_a"}"#
            ),
            Some(CompanionBusCmd::PlayPauseDeck(0))
        );
        assert_eq!(
            parse_companion_pipe_line(
                r#"{"op":"companion_action","target":"decks","action":"decks_play_pause_b"}"#
            ),
            Some(CompanionBusCmd::PlayPauseDeck(1))
        );
        assert_eq!(
            parse_companion_pipe_line(
                r#"{"op":"companion_action","target":"console","action":"console_chase"}"#
            ),
            None
        );
        assert_eq!(
            format_decks_state_json(true, false),
            "{\"op\":\"decks_state\",\"deck_a_playing\":true,\"deck_b_playing\":false}\n"
        );
    }
}
