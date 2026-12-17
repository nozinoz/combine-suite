//! Headless Engine Service Core (`V2-061`).
//!
//! Dispatches JSON-RPC 2.0 `DoorMethod` (`Hello`, `Manifest`, `Ask`, `Watch`, `Unwatch`, `Do`)
//! over abstract cross-platform transports/streams, enforcing `Scope` & `GigModeBlocked`
//! completely decoupled from any GUI thread.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use combine_api::API_VERSION;
use combine_api::console::{ConsoleDeckState, ConsoleSnapshot, ExtendedConsoleSnapshot, Scope};
use combine_api::pipe_door::{
    DoorErrorCode, DoorMethod, MasterControlCmd, is_method_allowed,
};

use crate::json_lite::JsonValue;
use crate::master_bus::MasterBus;

/// Error returned by abstract [`DoorTransport`] implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoorIoError {
    Closed,
    WouldBlock,
    Io(String),
}

impl From<io::Error> for DoorIoError {
    fn from(err: io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => Self::WouldBlock,
            io::ErrorKind::UnexpectedEof
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted => Self::Closed,
            _ => Self::Io(err.to_string()),
        }
    }
}

/// Abstract newline-delimited JSON-RPC 2.0 transport decoupled from OS pipes or GUI loops.
pub trait DoorTransport {
    /// Read one complete JSON-RPC line/frame, or `Ok(None)` if no frame is currently ready.
    fn recv_line(&mut self) -> Result<Option<String>, DoorIoError>;

    /// Write one complete JSON-RPC line/frame (newline appended if missing).
    fn send_line(&mut self, line: &str) -> Result<(), DoorIoError>;
}

/// Cross-platform `BufRead + Write` stream adapter implementing [`DoorTransport`].
pub struct StreamDoorChannel<R: BufRead, W: Write> {
    reader: R,
    writer: W,
    buf: String,
}

impl<R: BufRead, W: Write> StreamDoorChannel<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            buf: String::new(),
        }
    }
}

impl<R: BufRead, W: Write> DoorTransport for StreamDoorChannel<R, W> {
    fn recv_line(&mut self) -> Result<Option<String>, DoorIoError> {
        self.buf.clear();
        match self.reader.read_line(&mut self.buf) {
            Ok(0) => Err(DoorIoError::Closed),
            Ok(_) => {
                let trimmed = self.buf.trim();
                if trimmed.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(trimmed.to_string()))
                }
            }
            Err(e) => Err(DoorIoError::from(e)),
        }
    }

    fn send_line(&mut self, line: &str) -> Result<(), DoorIoError> {
        self.writer
            .write_all(line.as_bytes())
            .map_err(DoorIoError::from)?;
        if !line.ends_with('\n') {
            self.writer.write_all(b"\n").map_err(DoorIoError::from)?;
        }
        self.writer.flush().map_err(DoorIoError::from)?;
        Ok(())
    }
}

/// In-memory bidirectional loopback transport for deterministic unit/integration tests.
#[derive(Debug)]
pub struct LoopbackDoorChannel {
    inbound: Arc<Mutex<VecDeque<String>>>,
    outbound: Arc<Mutex<VecDeque<String>>>,
    closed: Arc<AtomicBool>,
}

/// Client handle paired with a [`LoopbackDoorChannel`].
#[derive(Debug, Clone)]
pub struct LoopbackClientEndpoint {
    to_server: Arc<Mutex<VecDeque<String>>>,
    from_server: Arc<Mutex<VecDeque<String>>>,
    closed: Arc<AtomicBool>,
}

impl LoopbackDoorChannel {
    pub fn pair() -> (Self, LoopbackClientEndpoint) {
        let c2s = Arc::new(Mutex::new(VecDeque::new()));
        let s2c = Arc::new(Mutex::new(VecDeque::new()));
        let closed = Arc::new(AtomicBool::new(false));
        let server = Self {
            inbound: Arc::clone(&c2s),
            outbound: Arc::clone(&s2c),
            closed: Arc::clone(&closed),
        };
        let client = LoopbackClientEndpoint {
            to_server: c2s,
            from_server: s2c,
            closed,
        };
        (server, client)
    }
}

impl LoopbackClientEndpoint {
    pub fn send(&self, line: &str) {
        if let Ok(mut q) = self.to_server.lock() {
            q.push_back(line.trim().to_string());
        }
    }

    pub fn recv(&self) -> Option<String> {
        self.from_server.lock().ok().and_then(|mut q| q.pop_front())
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

impl DoorTransport for LoopbackDoorChannel {
    fn recv_line(&mut self) -> Result<Option<String>, DoorIoError> {
        if let Ok(mut q) = self.inbound.lock()
            && let Some(line) = q.pop_front()
        {
            return Ok(Some(line));
        }
        if self.closed.load(Ordering::Relaxed) {
            Err(DoorIoError::Closed)
        } else {
            Ok(None)
        }
    }

    fn send_line(&mut self, line: &str) -> Result<(), DoorIoError> {
        if self.closed.load(Ordering::Relaxed) {
            return Err(DoorIoError::Closed);
        }
        if let Ok(mut q) = self.outbound.lock() {
            q.push_back(line.trim().to_string());
        }
        Ok(())
    }
}

/// Control actions dispatched from [`DoorMethod::Do`] into the headless engine state.
#[derive(Debug, Clone, PartialEq)]
pub enum DoorAction {
    MasterControl(MasterControlCmd),
    DeckFader { deck: usize, value: f32 },
    DeckCue { deck: usize, active: bool },
    PlayToggle { deck: usize },
    SetMasterBpm { bpm: f32 },
    SetActiveDecks { count: u8 },
}

/// Headless engine state served by [`EngineService`] without any UI dependencies.
pub struct EngineServiceState {
    pub epoch: u32,
    pub master_bpm: f32,
    pub gig_mode: bool,
    pub active_decks: u8,
    pub decks: [ConsoleDeckState; 8],
    pub deck_faders: [f32; 8],
    pub link_enabled: bool,
    pub link_peers: u32,
    pub audiolink_channels: u8,
    pub master_bus: MasterBus,
    pub overload_count: u64,
    pub overloaded: bool,
    pub busy_ratio: f32,
    pub applied_actions: Vec<DoorAction>,
}

impl std::fmt::Debug for EngineServiceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineServiceState")
            .field("epoch", &self.epoch)
            .field("master_bpm", &self.master_bpm)
            .field("gig_mode", &self.gig_mode)
            .field("active_decks", &self.active_decks)
            .field("overloaded", &self.overloaded)
            .finish()
    }
}

impl Default for EngineServiceState {
    fn default() -> Self {
        Self::new(124.0)
    }
}

impl EngineServiceState {
    pub fn new(master_bpm: f32) -> Self {
        Self {
            epoch: 1,
            master_bpm,
            gig_mode: false,
            active_decks: 4,
            decks: [ConsoleDeckState::default(); 8],
            deck_faders: [1.0; 8],
            link_enabled: false,
            link_peers: 0,
            audiolink_channels: 2,
            master_bus: MasterBus::new(),
            overloaded: false,
            overload_count: 0,
            busy_ratio: 0.0,
            applied_actions: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> ConsoleSnapshot {
        ConsoleSnapshot {
            epoch: self.epoch,
            master_bpm: self.master_bpm,
            gig_mode: self.gig_mode,
            overload: combine_api::console::OverloadMeter {
                overloaded: self.overloaded,
                overload_count: self.overload_count,
                busy_ratio: self.busy_ratio,
            },
            decks: [self.decks[0], self.decks[1], self.decks[2], self.decks[3]],
        }
    }

    pub fn extended_snapshot(&self) -> ExtendedConsoleSnapshot {
        ExtendedConsoleSnapshot {
            base: self.snapshot(),
            active_decks: self.active_decks.clamp(4, 8),
            extra_decks: [self.decks[4], self.decks[5], self.decks[6], self.decks[7]],
            link_enabled: self.link_enabled,
            link_peers: self.link_peers,
            lufs_momentary: self.master_bus.lufs_momentary,
            lufs_integrated: self.master_bus.lufs_integrated,
            audiolink_channels: self.audiolink_channels,
        }
    }

    pub fn apply_action(&mut self, action: DoorAction) -> Result<(), DoorErrorCode> {
        match action {
            DoorAction::MasterControl(cmd) => {
                self.master_bus.apply_control(cmd);
            }
            DoorAction::DeckFader { deck, value } => {
                if deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.deck_faders[deck] = value.clamp(0.0, 1.0);
            }
            DoorAction::DeckCue { deck, active } => {
                if deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.decks[deck].cue_active = active;
            }
            DoorAction::PlayToggle { deck } => {
                if deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.decks[deck].playing = !self.decks[deck].playing;
            }
            DoorAction::SetMasterBpm { bpm } => {
                if !bpm.is_finite() || !(20.0..=300.0).contains(&bpm) {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.master_bpm = bpm;
            }
            DoorAction::SetActiveDecks { count } => {
                if !(4..=8).contains(&count) {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.active_decks = count;
            }
        }
        self.epoch = self.epoch.saturating_add(1);
        self.applied_actions.push(action);
        Ok(())
    }
}

/// Per-connection JSON-RPC 2.0 session router enforcing `Scope` & `GigModeBlocked`.
#[derive(Debug, Clone)]
pub struct EngineDoorRouter {
    pub max_scope: Scope,
    pub session_scope: Scope,
    pub watching: bool,
    pub client_name: Option<String>,
    pub watch_topics: Vec<String>,
}

impl Default for EngineDoorRouter {
    fn default() -> Self {
        Self::new(Scope::Admin)
    }
}

impl EngineDoorRouter {
    /// Create a router whose session starts in `Scope::Observe` and can negotiate up to `max_scope`.
    pub fn new(max_scope: Scope) -> Self {
        Self {
            max_scope,
            session_scope: Scope::Observe,
            watching: false,
            client_name: None,
            watch_topics: Vec::new(),
        }
    }

    /// Dispatch a single JSON-RPC 2.0 request string against `state`.
    pub fn handle_request(
        &mut self,
        raw_line: &str,
        state: &mut EngineServiceState,
    ) -> Option<String> {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let Ok(val) = JsonValue::parse(trimmed) else {
            return Some(rpc_error(None, DoorErrorCode::InvalidRequest, None));
        };
        let Some(obj) = val.as_object() else {
            return Some(rpc_error(None, DoorErrorCode::InvalidRequest, None));
        };

        let id = obj.get("id").cloned();
        if obj.get("jsonrpc").and_then(JsonValue::as_str) != Some("2.0") {
            return Some(rpc_error(id, DoorErrorCode::InvalidRequest, None));
        }

        let Some(method_str) = obj.get("method").and_then(JsonValue::as_str) else {
            return Some(rpc_error(id, DoorErrorCode::InvalidRequest, None));
        };

        let Some(method) = DoorMethod::parse(method_str) else {
            return Some(rpc_error(id, DoorErrorCode::MethodNotFound, None));
        };

        let params = obj.get("params");

        // Determine effective scope for this call.
        // For `Hello`, the requested scope is negotiated first (capped by `max_scope`).
        // For `Do`, if params explicitly request a lower scope (e.g. `"observe"`), honour the stricter check.
        let requested_scope = params
            .and_then(|p| p.get("scope"))
            .and_then(JsonValue::as_str)
            .and_then(parse_scope);

        if method == DoorMethod::Hello {
            let negotiated = match requested_scope {
                Some(s) => min_scope(s, self.max_scope),
                None => self.session_scope,
            };
            self.session_scope = negotiated;
            if let Some(name) = params
                .and_then(|p| p.get("client"))
                .and_then(JsonValue::as_str)
            {
                self.client_name = Some(name.to_string());
            }
        }

        let effective_scope = match method {
            DoorMethod::Do => match requested_scope {
                Some(s) => min_scope(s, self.session_scope),
                None => self.session_scope,
            },
            _ => self.session_scope,
        };

        if let Err(err_code) = is_method_allowed(effective_scope, method, state.gig_mode) {
            return Some(rpc_error(id, err_code, None));
        }

        let result = match method {
            DoorMethod::Hello => Ok(build_hello_result(self.session_scope, state)),
            DoorMethod::Manifest => Ok(build_manifest_result(state)),
            DoorMethod::Ask => handle_ask(params, state),
            DoorMethod::Watch => {
                self.watching = true;
                if let Some(topics) = params
                    .and_then(|p| p.get("topics"))
                    .and_then(JsonValue::as_array)
                {
                    self.watch_topics = topics
                        .iter()
                        .filter_map(JsonValue::as_str)
                        .map(str::to_string)
                        .collect();
                }
                let mut res = BTreeMap::new();
                res.insert("watching".into(), JsonValue::Bool(true));
                res.insert("epoch".into(), JsonValue::Int(state.epoch as i64));
                Ok(JsonValue::Object(res))
            }
            DoorMethod::Unwatch => {
                self.watching = false;
                self.watch_topics.clear();
                let mut res = BTreeMap::new();
                res.insert("watching".into(), JsonValue::Bool(false));
                Ok(JsonValue::Object(res))
            }
            DoorMethod::Do => handle_do(params, state),
        };

        match result {
            Ok(res_val) => id.map(|req_id| rpc_ok(req_id, res_val)),
            Err(code) => Some(rpc_error(id, code, None)),
        }
    }

    /// Format a `snapshot` JSON-RPC 2.0 notification if this router currently has `Watch` enabled.
    pub fn snapshot_notification(&self, state: &EngineServiceState) -> Option<String> {
        if !self.watching {
            return None;
        }
        let mut root = BTreeMap::new();
        root.insert("jsonrpc".into(), JsonValue::String("2.0".into()));
        root.insert("method".into(), JsonValue::String("snapshot".into()));
        root.insert("params".into(), snapshot_to_json(&state.extended_snapshot()));
        Some(JsonValue::Object(root).to_json_string())
    }
}

/// Headless engine door service hosting [`EngineServiceState`] decoupled from any GUI thread.
#[derive(Debug)]
pub struct EngineService {
    pub state: EngineServiceState,
}

impl Default for EngineService {
    fn default() -> Self {
        Self::new(124.0)
    }
}

impl EngineService {
    pub fn new(master_bpm: f32) -> Self {
        Self {
            state: EngineServiceState::new(master_bpm),
        }
    }

    /// Pump all immediately available requests on `transport` using `router`.
    /// Returns the number of requests processed.
    pub fn pump_transport(
        &mut self,
        router: &mut EngineDoorRouter,
        transport: &mut impl DoorTransport,
    ) -> Result<usize, DoorIoError> {
        let mut count = 0usize;
        loop {
            match transport.recv_line() {
                Ok(Some(line)) => {
                    if let Some(reply) = router.handle_request(&line, &mut self.state) {
                        transport.send_line(&reply)?;
                    }
                    count += 1;
                }
                Ok(None) | Err(DoorIoError::WouldBlock) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(count)
    }

    /// Push a `snapshot` notification on `transport` if `router.watching` is true.
    pub fn push_watch_snapshot(
        &self,
        router: &EngineDoorRouter,
        transport: &mut impl DoorTransport,
    ) -> Result<bool, DoorIoError> {
        if let Some(notif) = router.snapshot_notification(&self.state) {
            transport.send_line(&notif)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Serve a synchronous cross-platform `BufRead + Write` stream until EOF/close.
    pub fn serve_stream<R: BufRead, W: Write>(
        &mut self,
        reader: R,
        writer: W,
        max_scope: Scope,
    ) -> Result<usize, DoorIoError> {
        let mut transport = StreamDoorChannel::new(reader, writer);
        let mut router = EngineDoorRouter::new(max_scope);
        let mut handled = 0usize;
        loop {
            match transport.recv_line() {
                Ok(Some(line)) => {
                    let was_watching = router.watching;
                    if let Some(reply) = router.handle_request(&line, &mut self.state) {
                        transport.send_line(&reply)?;
                    }
                    if !was_watching && router.watching {
                        let _ = self.push_watch_snapshot(&router, &mut transport);
                    }
                    handled += 1;
                }
                Ok(None) => continue,
                Err(DoorIoError::Closed) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(handled)
    }
}

/// Cross-platform headless TCP JSON-RPC door server running on a dedicated non-UI thread.
pub struct TcpDoorServer {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    state: Arc<Mutex<EngineServiceState>>,
    handle: Option<JoinHandle<()>>,
}

impl TcpDoorServer {
    /// Bind a TCP listener (e.g. `"127.0.0.1:0"`) and start the headless service loop.
    pub fn spawn(
        bind_addr: &str,
        state: EngineServiceState,
        max_scope: Scope,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let shared_state = Arc::new(Mutex::new(state));

        let sd = Arc::clone(&shutdown);
        let st = Arc::clone(&shared_state);
        let handle = thread::Builder::new()
            .name("combine-engine-door".to_string())
            .spawn(move || {
                while !sd.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _peer)) => {
                            let st_conn = Arc::clone(&st);
                            let sd_conn = Arc::clone(&sd);
                            let _ = thread::Builder::new()
                                .name("combine-engine-door-conn".to_string())
                                .spawn(move || serve_tcp_client(stream, st_conn, sd_conn, max_scope));
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            })?;

        Ok(Self {
            addr,
            shutdown,
            state: shared_state,
            handle: Some(handle),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn state(&self) -> &Arc<Mutex<EngineServiceState>> {
        &self.state
    }

    pub fn shutdown(mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for TcpDoorServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn serve_tcp_client(
    stream: TcpStream,
    state: Arc<Mutex<EngineServiceState>>,
    shutdown: Arc<AtomicBool>,
    max_scope: Scope,
) {
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let mut transport = StreamDoorChannel::new(BufReader::new(stream), writer);
    let mut router = EngineDoorRouter::new(max_scope);

    while !shutdown.load(Ordering::Relaxed) {
        match transport.recv_line() {
            Ok(Some(line)) => {
                let was_watching = router.watching;
                let (reply, watch_snap) = {
                    let Ok(mut guard) = state.lock() else {
                        break;
                    };
                    let rep = router.handle_request(&line, &mut guard);
                    let snap = if !was_watching && router.watching {
                        router.snapshot_notification(&guard)
                    } else {
                        None
                    };
                    (rep, snap)
                };
                if let Some(rep) = reply
                    && transport.send_line(&rep).is_err()
                {
                    break;
                }
                if let Some(snap) = watch_snap
                    && transport.send_line(&snap).is_err()
                {
                    break;
                }
            }
            Ok(None) | Err(DoorIoError::WouldBlock) => continue,
            Err(_) => break,
        }
    }
}

fn parse_scope(s: &str) -> Option<Scope> {
    match s.trim().to_ascii_lowercase().as_str() {
        "observe" | "read" => Some(Scope::Observe),
        "control" | "observe+control" => Some(Scope::Control),
        "admin" | "observe+control+admin" => Some(Scope::Admin),
        _ => None,
    }
}

fn scope_rank(scope: Scope) -> u8 {
    match scope {
        Scope::Observe => 0,
        Scope::Control => 1,
        Scope::Admin => 2,
    }
}

fn min_scope(a: Scope, b: Scope) -> Scope {
    if scope_rank(a) <= scope_rank(b) {
        a
    } else {
        b
    }
}

fn scope_str(scope: Scope) -> &'static str {
    match scope {
        Scope::Observe => "observe",
        Scope::Control => "control",
        Scope::Admin => "admin",
    }
}

fn build_hello_result(scope: Scope, state: &EngineServiceState) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("api_version".into(), JsonValue::Int(API_VERSION as i64));
    m.insert("service".into(), JsonValue::String("combine-engine".into()));
    m.insert("scope".into(), JsonValue::String(scope_str(scope).into()));
    m.insert("gig_mode".into(), JsonValue::Bool(state.gig_mode));
    m.insert("epoch".into(), JsonValue::Int(state.epoch as i64));
    JsonValue::Object(m)
}

fn build_manifest_result(state: &EngineServiceState) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("api_version".into(), JsonValue::Int(API_VERSION as i64));
    m.insert("service".into(), JsonValue::String("combine-engine".into()));
    m.insert("max_decks".into(), JsonValue::Int(8));
    m.insert("active_decks".into(), JsonValue::Int(state.active_decks as i64));
    m.insert(
        "methods".into(),
        JsonValue::Array(
            [
                DoorMethod::Hello,
                DoorMethod::Manifest,
                DoorMethod::Ask,
                DoorMethod::Watch,
                DoorMethod::Unwatch,
                DoorMethod::Do,
            ]
            .into_iter()
            .map(|dm| JsonValue::String(dm.as_str().into()))
            .collect(),
        ),
    );
    m.insert(
        "deck_kinds".into(),
        JsonValue::Array(
            ["Track", "LiveInput", "StemRemix", "Synth"]
                .into_iter()
                .map(|k| JsonValue::String(k.into()))
                .collect(),
        ),
    );
    m.insert(
        "targets".into(),
        JsonValue::Array(
            ["master_bus", "deck_fader", "deck_cue", "play_toggle", "master_bpm", "active_decks"]
                .into_iter()
                .map(|t| JsonValue::String(t.into()))
                .collect(),
        ),
    );
    JsonValue::Object(m)
}

fn handle_ask(params: Option<&JsonValue>, state: &EngineServiceState) -> Result<JsonValue, DoorErrorCode> {
    let target = params
        .and_then(|p| p.get("target"))
        .and_then(JsonValue::as_str)
        .unwrap_or("snapshot");
    match target {
        "snapshot" | "extended_snapshot" => Ok(snapshot_to_json(&state.extended_snapshot())),
        "master_bus" => {
            let mut m = BTreeMap::new();
            m.insert("eq_low".into(), JsonValue::Float(state.master_bus.eq_low as f64));
            m.insert("eq_mid".into(), JsonValue::Float(state.master_bus.eq_mid as f64));
            m.insert("eq_high".into(), JsonValue::Float(state.master_bus.eq_high as f64));
            m.insert("comp_threshold".into(), JsonValue::Float(state.master_bus.comp_threshold as f64));
            m.insert("limiter_ceiling".into(), JsonValue::Float(state.master_bus.limiter_ceiling as f64));
            m.insert("lufs_momentary".into(), JsonValue::Float(state.master_bus.lufs_momentary as f64));
            m.insert("lufs_integrated".into(), JsonValue::Float(state.master_bus.lufs_integrated as f64));
            Ok(JsonValue::Object(m))
        }
        "gig_mode" => {
            let mut m = BTreeMap::new();
            m.insert("gig_mode".into(), JsonValue::Bool(state.gig_mode));
            Ok(JsonValue::Object(m))
        }
        _ => Err(DoorErrorCode::InvalidRequest),
    }
}

fn handle_do(params: Option<&JsonValue>, state: &mut EngineServiceState) -> Result<JsonValue, DoorErrorCode> {
    let Some(p) = params else {
        return Err(DoorErrorCode::InvalidRequest);
    };
    let target = p
        .get("target")
        .and_then(JsonValue::as_str)
        .ok_or(DoorErrorCode::InvalidRequest)?;

    let action = match target {
        "master_bus" => {
            let eq_hi = p.get("eq_hi").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32;
            let eq_mid = p.get("eq_mid").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32;
            let eq_lo = p.get("eq_lo").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32;
            let comp_thresh_db = p
                .get("comp_thresh_db")
                .and_then(JsonValue::as_f64)
                .unwrap_or(-6.0) as f32;
            let limiter_ceiling_db = p
                .get("limiter_ceiling_db")
                .and_then(JsonValue::as_f64)
                .unwrap_or(-0.3) as f32;
            DoorAction::MasterControl(MasterControlCmd {
                eq_hi,
                eq_mid,
                eq_lo,
                comp_thresh_db,
                limiter_ceiling_db,
            })
        }
        "deck_fader" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let value = p.get("value").and_then(JsonValue::as_f64).ok_or(DoorErrorCode::InvalidRequest)? as f32;
            DoorAction::DeckFader { deck, value }
        }
        "deck_cue" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let active = p.get("active").and_then(JsonValue::as_bool).ok_or(DoorErrorCode::InvalidRequest)?;
            DoorAction::DeckCue { deck, active }
        }
        "play_toggle" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            DoorAction::PlayToggle { deck }
        }
        "master_bpm" => {
            let bpm = p.get("bpm").and_then(JsonValue::as_f64).ok_or(DoorErrorCode::InvalidRequest)? as f32;
            DoorAction::SetMasterBpm { bpm }
        }
        "active_decks" => {
            let count = p.get("count").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as u8;
            DoorAction::SetActiveDecks { count }
        }
        _ => return Err(DoorErrorCode::InvalidRequest),
    };

    state.apply_action(action)?;
    let mut res = BTreeMap::new();
    res.insert("applied".into(), JsonValue::Bool(true));
    res.insert("epoch".into(), JsonValue::Int(state.epoch as i64));
    Ok(JsonValue::Object(res))
}

fn deck_state_json(id: &str, d: &ConsoleDeckState) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("id".into(), JsonValue::String(id.into()));
    m.insert("playing".into(), JsonValue::Bool(d.playing));
    m.insert("bpm".into(), JsonValue::Float(d.bpm as f64));
    m.insert("level_peak".into(), JsonValue::Float(d.level_peak as f64));
    m.insert("cue_active".into(), JsonValue::Bool(d.cue_active));
    JsonValue::Object(m)
}

fn snapshot_to_json(snap: &ExtendedConsoleSnapshot) -> JsonValue {
    let mut overload = BTreeMap::new();
    overload.insert("overloaded".into(), JsonValue::Bool(snap.base.overload.overloaded));
    overload.insert(
        "overload_count".into(),
        JsonValue::Int(snap.base.overload.overload_count as i64),
    );
    overload.insert(
        "busy_ratio".into(),
        JsonValue::Float(snap.base.overload.busy_ratio as f64),
    );

    let names = ["A", "B", "C", "D", "E", "F", "G", "H"];
    let mut decks_arr = Vec::with_capacity(snap.active_decks as usize);
    for i in 0..(snap.active_decks as usize).min(8) {
        let ds = if i < 4 {
            &snap.base.decks[i]
        } else {
            &snap.extra_decks[i - 4]
        };
        decks_arr.push(deck_state_json(names[i], ds));
    }

    let mut m = BTreeMap::new();
    m.insert("api_version".into(), JsonValue::Int(API_VERSION as i64));
    m.insert("epoch".into(), JsonValue::Int(snap.base.epoch as i64));
    m.insert("master_bpm".into(), JsonValue::Float(snap.base.master_bpm as f64));
    m.insert("gig_mode".into(), JsonValue::Bool(snap.base.gig_mode));
    m.insert("active_decks".into(), JsonValue::Int(snap.active_decks as i64));
    m.insert("overload".into(), JsonValue::Object(overload));
    m.insert("decks".into(), JsonValue::Array(decks_arr));
    m.insert("link_enabled".into(), JsonValue::Bool(snap.link_enabled));
    m.insert("link_peers".into(), JsonValue::Int(snap.link_peers as i64));
    m.insert("lufs_momentary".into(), JsonValue::Float(snap.lufs_momentary as f64));
    m.insert("lufs_integrated".into(), JsonValue::Float(snap.lufs_integrated as f64));
    m.insert(
        "audiolink_channels".into(),
        JsonValue::Int(snap.audiolink_channels as i64),
    );
    JsonValue::Object(m)
}

fn rpc_ok(id: JsonValue, result: JsonValue) -> String {
    let mut m = BTreeMap::new();
    m.insert("jsonrpc".into(), JsonValue::String("2.0".into()));
    m.insert("id".into(), id);
    m.insert("result".into(), result);
    JsonValue::Object(m).to_json_string()
}

fn rpc_error(id: Option<JsonValue>, code: DoorErrorCode, custom_msg: Option<&str>) -> String {
    let mut err = BTreeMap::new();
    err.insert("code".into(), JsonValue::Int(code.code() as i64));
    err.insert(
        "message".into(),
        JsonValue::String(custom_msg.unwrap_or(code.message()).into()),
    );
    let mut m = BTreeMap::new();
    m.insert("jsonrpc".into(), JsonValue::String("2.0".into()));
    m.insert("id".into(), id.unwrap_or(JsonValue::Null));
    m.insert("error".into(), JsonValue::Object(err));
    JsonValue::Object(m).to_json_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn door_router_handles_all_methods_and_enforces_scope_and_gig_mode() {
        let mut svc = EngineService::new(126.0);
        let mut router = EngineDoorRouter::new(Scope::Admin);

        // Hello negotiates Observe by default.
        let r1 = router
            .handle_request(r#"{"jsonrpc":"2.0","id":1,"method":"Hello","params":{"scope":"observe"}}"#, &mut svc.state)
            .unwrap();
        let v1 = JsonValue::parse(&r1).unwrap();
        assert_eq!(v1.get("result").unwrap().get("scope").unwrap().as_str(), Some("observe"));

        // Observe allows Manifest, Ask, Watch, Unwatch, and blocks Do with NotPermitted (-32001).
        let r_man = router
            .handle_request(r#"{"jsonrpc":"2.0","id":2,"method":"Manifest"}"#, &mut svc.state)
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_man).unwrap().get("result").unwrap().get("max_decks").unwrap().as_i64(),
            Some(8)
        );

        let r_ask = router
            .handle_request(r#"{"jsonrpc":"2.0","id":3,"method":"Ask","params":{"target":"snapshot"}}"#, &mut svc.state)
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_ask).unwrap().get("result").unwrap().get("master_bpm").unwrap().as_f64(),
            Some(126.0)
        );

        let r_do_obs = router
            .handle_request(
                r#"{"jsonrpc":"2.0","id":4,"method":"Do","params":{"target":"master_bpm","bpm":128.0}}"#,
                &mut svc.state,
            )
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_do_obs).unwrap().get("error").unwrap().get("code").unwrap().as_i64(),
            Some(DoorErrorCode::NotPermitted.code() as i64)
        );

        // Upgrade session to Control via Hello.
        let r_up = router
            .handle_request(r#"{"jsonrpc":"2.0","id":5,"method":"Hello","params":{"scope":"observe+control"}}"#, &mut svc.state)
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_up).unwrap().get("result").unwrap().get("scope").unwrap().as_str(),
            Some("control")
        );

        // Control succeeds when gig_mode is false.
        let r_ctrl = router
            .handle_request(
                r#"{"jsonrpc":"2.0","id":6,"method":"Do","params":{"target":"master_bus","eq_hi":1.25,"eq_mid":0.95,"eq_lo":1.05,"comp_thresh_db":-10.0,"limiter_ceiling_db":-0.3}}"#,
                &mut svc.state,
            )
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_ctrl).unwrap().get("result").unwrap().get("applied").unwrap().as_bool(),
            Some(true)
        );
        assert!((svc.state.master_bus.eq_high - 1.25).abs() < 1e-5);

        // When gig_mode is active, Do returns GigModeBlocked (-32002).
        svc.state.gig_mode = true;
        let r_gig = router
            .handle_request(
                r#"{"jsonrpc":"2.0","id":7,"method":"Do","params":{"target":"master_bpm","bpm":130.0}}"#,
                &mut svc.state,
            )
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_gig).unwrap().get("error").unwrap().get("code").unwrap().as_i64(),
            Some(DoorErrorCode::GigModeBlocked.code() as i64)
        );

        // Watch & Unwatch toggle snapshot notifications.
        assert!(router.snapshot_notification(&svc.state).is_none());
        let r_w = router
            .handle_request(r#"{"jsonrpc":"2.0","id":8,"method":"Watch"}"#, &mut svc.state)
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_w).unwrap().get("result").unwrap().get("watching").unwrap().as_bool(),
            Some(true)
        );
        let notif = router.snapshot_notification(&svc.state).unwrap();
        assert_eq!(JsonValue::parse(&notif).unwrap().get("method").unwrap().as_str(), Some("snapshot"));

        let r_uw = router
            .handle_request(r#"{"jsonrpc":"2.0","id":9,"method":"Unwatch"}"#, &mut svc.state)
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_uw).unwrap().get("result").unwrap().get("watching").unwrap().as_bool(),
            Some(false)
        );
        assert!(router.snapshot_notification(&svc.state).is_none());

        // Unknown method returns MethodNotFound (-32601).
        let r_unk = router
            .handle_request(r#"{"jsonrpc":"2.0","id":10,"method":"Explode"}"#, &mut svc.state)
            .unwrap();
        assert_eq!(
            JsonValue::parse(&r_unk).unwrap().get("error").unwrap().get("code").unwrap().as_i64(),
            Some(DoorErrorCode::MethodNotFound.code() as i64)
        );
    }

    #[test]
    fn loopback_and_stream_transports_dispatch_headlessly() {
        let mut svc = EngineService::new(124.0);
        let mut router = EngineDoorRouter::new(Scope::Control);
        let (mut server, client) = LoopbackDoorChannel::pair();

        client.send(r#"{"jsonrpc":"2.0","id":1,"method":"Hello","params":{"scope":"control"}}"#);
        client.send(r#"{"jsonrpc":"2.0","id":2,"method":"Watch"}"#);
        client.send(r#"{"jsonrpc":"2.0","id":3,"method":"Do","params":{"target":"play_toggle","deck":0}}"#);

        let n = svc.pump_transport(&mut router, &mut server).unwrap();
        assert_eq!(n, 3);
        assert!(svc.push_watch_snapshot(&router, &mut server).unwrap());
        assert!(svc.state.decks[0].playing);

        let mut replies = Vec::new();
        while let Some(msg) = client.recv() {
            replies.push(msg);
        }
        assert_eq!(replies.len(), 4);
        assert!(replies[3].contains("\"method\":\"snapshot\""));

        // Also exercise synchronous cross-platform BufRead + Write stream serving.
        let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\",\"params\":{\"scope\":\"observe\"}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"Ask\"}\n";
        let mut output = Vec::new();
        let handled = svc
            .serve_stream(Cursor::new(&input[..]), &mut output, Scope::Observe)
            .unwrap();
        assert_eq!(handled, 2);
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn tcp_door_server_runs_headless_on_dedicated_thread() {
        let server = TcpDoorServer::spawn("127.0.0.1:0", EngineServiceState::new(125.0), Scope::Control)
            .expect("bind tcp door");
        let addr = server.local_addr();

        let stream = TcpStream::connect(addr).expect("connect");
        let mut writer = stream.try_clone().expect("clone");
        let mut reader = BufReader::new(stream);

        writer
            .write_all(
                b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"Hello\",\"params\":{\"scope\":\"observe+control\"}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"Watch\"}\n{\"jsonrpc\":\"2.0\",\"id\":10,\"method\":\"Do\",\"params\":{\"target\":\"master_bpm\",\"bpm\":132.0}}\n",
            )
            .unwrap();
        writer.flush().unwrap();

        let mut lines = Vec::new();
        for _ in 0..4 {
            let mut l = String::new();
            reader.read_line(&mut l).unwrap();
            lines.push(l);
        }
        assert!(lines.iter().any(|l| l.contains("\"method\":\"snapshot\"")));
        assert!(lines.iter().any(|l| l.contains("\"id\":10") && l.contains("\"applied\":true")));

        let bpm = server.state().lock().unwrap().master_bpm;
        assert!((bpm - 132.0).abs() < 1e-5);
        server.shutdown();
    }
}
