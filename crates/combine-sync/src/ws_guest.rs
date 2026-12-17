//! Pure-std RFC 6455 WebSocket Guest/Request/Curate Server & HTTP QR Companion Page (`V3-005`/`HV-170`).
//!
//! Honors [`combine_api::ws_door::{GuestScope, GuestRequest, WebSocketDoorState}`]:
//! - `Guest`: read-only now-playing, play history, and request queue snapshots.
//! - `Request`: can enqueue track requests (`enqueue`).
//! - `Curate`: can reorder and moderate (`approve` / `reject` / `played` / `remove`) queued requests.

use crate::hash::sha256_bytes;
use crate::protocol::{now_ms, SyncError};
use crate::security::{
    constant_time_eq, is_private_lan_or_loopback, sanitize_text_field, validate_http_origin,
    SlidingRateLimiter,
};
use combine_api::ws_door::{GuestRequest, GuestScope, WebSocketDoorState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::{BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Default TCP port for the Guest/Request/Curate WebSocket + HTTP QR Companion server.
pub const DEFAULT_WS_GUEST_PORT: u16 = 47450;
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_WS_FRAME_BYTES: usize = 64 * 1024;
const MAX_WS_CMD_BYTES: usize = 8192;
const MAX_HISTORY_ITEMS: usize = 32;
const MAX_QUEUE_ITEMS: usize = 200;
const MAX_WS_CLIENTS: usize = 64;
const HTTP_BURST_LIMIT: usize = 60;
const WS_CMD_BURST_LIMIT: usize = 40;
const WS_ENQUEUE_LIMIT: usize = 10;

/// Currently playing track summary broadcast to Companion clients.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NowPlayingTrack {
    pub deck: String,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key: String,
    pub uid_hex: String,
    pub started_at_ms: i64,
}

/// Moderation state of a queued guest request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestRequestStatus {
    #[default]
    Pending,
    Approved,
    Rejected,
    Played,
}

/// Rich queue item corresponding to a [`combine_api::ws_door::GuestRequest`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuestQueueEntry {
    pub request_id: u64,
    pub scope: String,
    pub fingerprint_hi: u64,
    pub fingerprint_lo: u64,
    pub title: String,
    pub artist: String,
    pub requester_name: String,
    pub note: String,
    pub status: GuestRequestStatus,
    pub submitted_at_ms: i64,
}

impl GuestQueueEntry {
    /// Converts into the pure `combine-api` boundary [`GuestRequest`].
    pub fn to_api_request(&self) -> GuestRequest {
        GuestRequest {
            request_id: self.request_id,
            scope: GuestScope::parse(&self.scope).unwrap_or(GuestScope::Request),
            fingerprint_hi: self.fingerprint_hi,
            fingerprint_lo: self.fingerprint_lo,
        }
    }
}

/// JSON snapshot of the Companion door state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionSnapshot {
    pub device_name: String,
    pub listening: bool,
    pub port: u16,
    pub connected_clients: u16,
    pub now_playing: Option<NowPlayingTrack>,
    pub history: Vec<NowPlayingTrack>,
    pub queue: Vec<GuestQueueEntry>,
}

/// Configuration for [`WsGuestServerHandle`].
#[derive(Clone, Debug)]
pub struct WsGuestServerConfig {
    pub bind_addr: SocketAddr,
    pub device_name: String,
    pub companion_host_override: Option<String>,
    pub default_qr_scope: GuestScope,
    pub request_token: Option<String>,
    pub curate_token: Option<String>,
}

impl Default for WsGuestServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), DEFAULT_WS_GUEST_PORT),
            device_name: "Combine Booth".to_string(),
            companion_host_override: None,
            default_qr_scope: GuestScope::Request,
            request_token: None,
            curate_token: None,
        }
    }
}

struct WsDoorInner {
    device_name: String,
    companion_host_override: Option<String>,
    default_qr_scope: GuestScope,
    request_token: Option<String>,
    curate_token: Option<String>,
    port: u16,
    listening: bool,
    now_playing: Option<NowPlayingTrack>,
    history: VecDeque<NowPlayingTrack>,
    queue: Vec<GuestQueueEntry>,
    next_request_id: u64,
    clients: Vec<(u64, GuestScope, Sender<String>)>,
    next_client_id: u64,
    http_limiter: SlidingRateLimiter,
    cmd_limiter: SlidingRateLimiter,
    enqueue_limiter: SlidingRateLimiter,
}

impl WsDoorInner {
    fn door_state(&self) -> WebSocketDoorState {
        WebSocketDoorState {
            listening: self.listening,
            port: self.port,
            connected_clients: self.clients.len().min(u16::MAX as usize) as u16,
        }
    }

    fn snapshot(&self) -> CompanionSnapshot {
        let st = self.door_state();
        CompanionSnapshot {
            device_name: self.device_name.clone(),
            listening: st.listening,
            port: st.port,
            connected_clients: st.connected_clients,
            now_playing: self.now_playing.clone(),
            history: self.history.iter().cloned().collect(),
            queue: self.queue.clone(),
        }
    }

    fn broadcast_update(&mut self) {
        let msg = serde_json::json!({
            "type": "state_update",
            "snapshot": self.snapshot(),
        })
        .to_string();
        self.clients.retain(|(_, _, tx)| tx.send(msg.clone()).is_ok());
    }

    fn companion_url(&self, host_header: Option<&str>, scope: GuestScope) -> String {
        let host = self
            .companion_host_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| {
                host_header
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| format!("127.0.0.1:{}", self.port));
        let mut url = format!("http://{host}/?scope={}", scope.as_str());
        match scope {
            GuestScope::Request => {
                if let Some(ref tok) = self.request_token {
                    if !tok.trim().is_empty() {
                        url.push_str(&format!("&token={}", percent_encode_simple(tok)));
                    }
                }
            }
            GuestScope::Curate => {
                if let Some(ref tok) = self.curate_token {
                    if !tok.trim().is_empty() {
                        url.push_str(&format!("&token={}", percent_encode_simple(tok)));
                    }
                }
            }
            GuestScope::Guest => {}
        }
        url
    }
}

/// Running pure-std RFC 6455 WebSocket + HTTP QR Companion server.
pub struct WsGuestServerHandle {
    local_addr: SocketAddr,
    stop_flag: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    inner: Arc<Mutex<WsDoorInner>>,
}

impl WsGuestServerHandle {
    pub fn start(config: WsGuestServerConfig) -> Result<Self, SyncError> {
        let listener = TcpListener::bind(config.bind_addr)?;
        listener.set_nonblocking(true)?;
        let local_addr = listener.local_addr()?;
        let stop_flag = Arc::new(AtomicBool::new(false));

        let inner = Arc::new(Mutex::new(WsDoorInner {
            device_name: config.device_name,
            companion_host_override: config.companion_host_override,
            default_qr_scope: config.default_qr_scope,
            request_token: config.request_token,
            curate_token: config.curate_token,
            port: local_addr.port(),
            listening: true,
            now_playing: None,
            history: VecDeque::with_capacity(MAX_HISTORY_ITEMS),
            queue: Vec::new(),
            next_request_id: 1,
            clients: Vec::new(),
            next_client_id: 1,
            http_limiter: SlidingRateLimiter::new(HTTP_BURST_LIMIT, Duration::from_secs(10)),
            cmd_limiter: SlidingRateLimiter::new(WS_CMD_BURST_LIMIT, Duration::from_secs(5)),
            enqueue_limiter: SlidingRateLimiter::new(WS_ENQUEUE_LIMIT, Duration::from_secs(10)),
        }));

        let thread_stop = Arc::clone(&stop_flag);
        let thread_inner = Arc::clone(&inner);
        let accept_thread = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer_addr)) => {
                        let c_inner = Arc::clone(&thread_inner);
                        let c_stop = Arc::clone(&thread_stop);
                        std::thread::spawn(move || {
                            let _ = handle_http_or_ws_connection(stream, peer_addr, c_inner, c_stop);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(40));
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            stop_flag,
            accept_thread: Some(accept_thread),
            inner,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns the pure `combine-api` [`WebSocketDoorState`].
    pub fn state(&self) -> WebSocketDoorState {
        self.inner.lock().unwrap().door_state()
    }

    /// Returns a full snapshot including now-playing, history, and request queue.
    pub fn snapshot(&self) -> CompanionSnapshot {
        self.inner.lock().unwrap().snapshot()
    }

    /// Returns queued requests mapped to [`combine_api::ws_door::GuestRequest`].
    pub fn pending_guest_requests(&self) -> Vec<GuestRequest> {
        self.inner
            .lock()
            .unwrap()
            .queue
            .iter()
            .filter(|q| q.status != GuestRequestStatus::Rejected)
            .map(GuestQueueEntry::to_api_request)
            .collect()
    }

    /// Returns the Companion URL for QR sharing.
    pub fn companion_url(&self, scope: GuestScope) -> String {
        self.inner.lock().unwrap().companion_url(None, scope)
    }

    /// Updates the now-playing track, pushing any previous track onto the history list,
    /// and notifies all connected WebSocket clients.
    pub fn set_now_playing(&self, mut track: NowPlayingTrack) {
        if track.started_at_ms == 0 {
            track.started_at_ms = now_ms();
        }
        let mut g = self.inner.lock().unwrap();
        if let Some(prev) = g.now_playing.take() {
            if g.history.len() >= MAX_HISTORY_ITEMS {
                g.history.pop_back();
            }
            g.history.push_front(prev);
        }
        g.now_playing = Some(track);
        g.broadcast_update();
    }

    /// Programmatically enqueues a request (e.g. from host tests or UI) and broadcasts to WS clients.
    pub fn enqueue_request(
        &self,
        scope: GuestScope,
        title: impl Into<String>,
        artist: impl Into<String>,
        requester_name: impl Into<String>,
        note: impl Into<String>,
        uid_hex: Option<&str>,
    ) -> Result<GuestQueueEntry, String> {
        let mut g = self.inner.lock().unwrap();
        enqueue_in_inner(
            &mut g,
            scope,
            title.into(),
            artist.into(),
            requester_name.into(),
            note.into(),
            uid_hex,
            None,
            None,
        )
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        {
            let mut g = self.inner.lock().unwrap();
            g.listening = false;
            g.clients.clear();
        }
        let _ = TcpStream::connect_timeout(&self.local_addr, Duration::from_millis(40));
        if let Some(h) = self.accept_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for WsGuestServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[allow(clippy::too_many_arguments)]
fn enqueue_in_inner(
    g: &mut WsDoorInner,
    scope: GuestScope,
    title: String,
    artist: String,
    requester_name: String,
    note: String,
    uid_hex: Option<&str>,
    fp_hi: Option<u64>,
    fp_lo: Option<u64>,
) -> Result<GuestQueueEntry, String> {
    if !scope.can_request() {
        return Err(format!("Scope '{}' is read-only and cannot enqueue requests", scope.as_str()));
    }
    if g.queue.len() >= MAX_QUEUE_ITEMS {
        return Err("Request queue is full".to_string());
    }
    let title_t = sanitize_text_field(&title, 160);
    let artist_t = sanitize_text_field(&artist, 160);
    if title_t.is_empty() && artist_t.is_empty() && fp_hi.is_none() {
        return Err("Request must provide a track title, artist, or fingerprint".to_string());
    }
    let valid_uid = uid_hex
        .map(str::trim)
        .filter(|u| u.len() == 32 && u.bytes().all(|b| b.is_ascii_hexdigit()));
    let (hi, lo) = match (fp_hi, fp_lo) {
        (Some(h), Some(l)) => (h, l),
        _ => derive_fingerprint(&title_t, &artist_t, valid_uid),
    };
    let req_id = g.next_request_id;
    g.next_request_id += 1;
    let req_name_clean = sanitize_text_field(&requester_name, 64);
    let note_clean = sanitize_text_field(&note, 240);
    let entry = GuestQueueEntry {
        request_id: req_id,
        scope: scope.as_str().to_string(),
        fingerprint_hi: hi,
        fingerprint_lo: lo,
        title: title_t,
        artist: artist_t,
        requester_name: if req_name_clean.is_empty() {
            "Guest".to_string()
        } else {
            req_name_clean
        },
        note: note_clean,
        status: GuestRequestStatus::Pending,
        submitted_at_ms: now_ms(),
    };
    g.queue.push(entry.clone());
    g.broadcast_update();
    Ok(entry)
}

fn derive_fingerprint(title: &str, artist: &str, uid_hex: Option<&str>) -> (u64, u64) {
    if let Some(u) = uid_hex.map(str::trim).filter(|s| s.len() == 32) {
        if let (Ok(hi), Ok(lo)) = (u64::from_str_radix(&u[..16], 16), u64::from_str_radix(&u[16..], 16)) {
            return (hi, lo);
        }
    }
    let digest = sha256_bytes(format!("{}\0{}", artist.to_ascii_lowercase(), title.to_ascii_lowercase()).as_bytes());
    let hi = u64::from_str_radix(&digest[..16], 16).unwrap_or(0);
    let lo = u64::from_str_radix(&digest[16..32], 16).unwrap_or(0);
    (hi, lo)
}

fn handle_http_or_ws_connection(
    mut stream: TcpStream,
    peer_addr: SocketAddr,
    inner: Arc<Mutex<WsDoorInner>>,
    stop: Arc<AtomicBool>,
) -> Result<(), SyncError> {
    if !is_private_lan_or_loopback(peer_addr.ip()) {
        let _ = write_http_text(&mut stream, 403, "text/plain", b"Private LAN or loopback required");
        return Ok(());
    }
    let peer_key = peer_addr.ip().to_string();
    {
        let mut g = inner.lock().unwrap();
        if !g.http_limiter.allow(&peer_key, Instant::now()) {
            drop(g);
            let _ = write_http_text(&mut stream, 429, "text/plain", b"Rate limit exceeded");
            return Ok(());
        }
    }

    stream.set_nonblocking(false)?;
    let _ = stream.set_nodelay(true);
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;

    let mut reader = BufReader::new(stream.try_clone()?);
    let Some((method, target, headers)) = read_http_head(&mut reader)? else {
        return Ok(());
    };

    if let Err(msg) = validate_http_origin(&headers) {
        write_http_text(&mut stream, 403, "text/plain", msg.as_bytes())?;
        return Ok(());
    }

    let (path, query_str) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let params = parse_query(query_str);
    let host_hdr = headers.get("host").map(String::as_str);

    let is_ws_upgrade = headers
        .get("upgrade")
        .map(|v| v.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false);

    if method == "GET" && path == "/ws" && is_ws_upgrade {
        let Some(ws_key) = headers.get("sec-websocket-key").map(String::as_str) else {
            write_http_text(&mut stream, 400, "text/plain", b"Missing Sec-WebSocket-Key")?;
            return Ok(());
        };
        let requested_scope = params
            .get("scope")
            .or_else(|| headers.get("x-guest-scope"))
            .and_then(|s| GuestScope::parse(s))
            .unwrap_or(GuestScope::Guest);
        let provided_token = params
            .get("token")
            .map(String::as_str)
            .or_else(|| headers.get("x-guest-token").map(String::as_str));

        {
            let g = inner.lock().unwrap();
            if g.clients.len() >= MAX_WS_CLIENTS {
                drop(g);
                write_http_text(&mut stream, 429, "text/plain", b"Too many WebSocket clients")?;
                return Ok(());
            }
            if requested_scope == GuestScope::Curate {
                let Some(expected) = g.curate_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                    drop(g);
                    write_http_text(&mut stream, 403, "text/plain", b"Curate token not configured")?;
                    return Ok(());
                };
                let ok = provided_token
                    .map(|p| constant_time_eq(p.as_bytes(), expected.as_bytes()))
                    .unwrap_or(false);
                if !ok {
                    drop(g);
                    write_http_text(&mut stream, 403, "text/plain", b"Invalid curate token")?;
                    return Ok(());
                }
            } else if requested_scope == GuestScope::Request {
                let expected_opt = g.request_token.as_deref().map(str::trim).filter(|s| !s.is_empty());
                if let Some(expected) = expected_opt {
                    let ok = provided_token
                        .map(|p| constant_time_eq(p.as_bytes(), expected.as_bytes()))
                        .unwrap_or(false);
                    if !ok {
                        drop(g);
                        write_http_text(&mut stream, 403, "text/plain", b"Invalid request token")?;
                        return Ok(());
                    }
                } else if !peer_addr.ip().is_loopback() {
                    drop(g);
                    write_http_text(&mut stream, 403, "text/plain", b"Request token required on LAN")?;
                    return Ok(());
                }
            }
        }

        let accept = compute_ws_accept_key(ws_key);
        let resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        stream.write_all(resp.as_bytes())?;
        stream.flush()?;

        run_ws_session(stream, peer_key, requested_scope, inner, stop)?;
        return Ok(());
    }

    if method == "GET" && (path == "/" || path == "/companion") {
        let scope = params
            .get("scope")
            .and_then(|s| GuestScope::parse(s))
            .unwrap_or_else(|| inner.lock().unwrap().default_qr_scope);
        let snap = inner.lock().unwrap().snapshot();
        let url = inner.lock().unwrap().companion_url(host_hdr, scope);
        let qr_svg = render_qr_svg(&url, 4);
        let html = render_companion_html(&snap, scope, &url, &qr_svg);
        write_http_text(&mut stream, 200, "text/html; charset=utf-8", html.as_bytes())?;
        return Ok(());
    }

    if method == "GET" && path == "/qr.svg" {
        let scope = params
            .get("scope")
            .and_then(|s| GuestScope::parse(s))
            .unwrap_or_else(|| inner.lock().unwrap().default_qr_scope);
        let url = inner.lock().unwrap().companion_url(host_hdr, scope);
        let svg = render_qr_svg(&url, 5);
        write_http_text(&mut stream, 200, "image/svg+xml; charset=utf-8", svg.as_bytes())?;
        return Ok(());
    }

    if method == "GET" && path == "/api/state" {
        let snap = inner.lock().unwrap().snapshot();
        let body = serde_json::to_vec(&snap).map_err(|e| SyncError::Protocol(e.to_string()))?;
        write_http_text(&mut stream, 200, "application/json", &body)?;
        return Ok(());
    }

    write_http_text(&mut stream, 404, "text/plain", b"Not Found")?;
    Ok(())
}

fn run_ws_session(
    mut stream: TcpStream,
    peer_key: String,
    scope: GuestScope,
    inner: Arc<Mutex<WsDoorInner>>,
    stop: Arc<AtomicBool>,
) -> Result<(), SyncError> {
    let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
    let (client_id, initial_msg) = {
        let mut g = inner.lock().unwrap();
        let id = g.next_client_id;
        g.next_client_id += 1;
        g.clients.push((id, scope, tx));
        let msg = serde_json::json!({
            "type": "snapshot",
            "scope": scope.as_str(),
            "snapshot": g.snapshot(),
        })
        .to_string();
        (id, msg)
    };

    if write_ws_frame(&mut stream, WsOpcode::Text, initial_msg.as_bytes(), None).is_err() {
        remove_client(&inner, client_id);
        return Ok(());
    }

    let _ = stream.set_read_timeout(Some(Duration::from_millis(40)));
    let mut writer_stream = stream.try_clone()?;

    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = write_ws_frame(&mut writer_stream, WsOpcode::Close, &[], None);
            break;
        }

        while let Ok(out_msg) = rx.try_recv() {
            if write_ws_frame(&mut writer_stream, WsOpcode::Text, out_msg.as_bytes(), None).is_err() {
                remove_client(&inner, client_id);
                return Ok(());
            }
        }

        match read_ws_frame(&mut stream, true) {
            Ok(Some(frame)) => match frame.opcode {
                WsOpcode::Close => {
                    let _ = write_ws_frame(&mut writer_stream, WsOpcode::Close, &[], None);
                    break;
                }
                WsOpcode::Ping => {
                    let _ = write_ws_frame(&mut writer_stream, WsOpcode::Pong, &frame.payload, None);
                }
                WsOpcode::Pong => {}
                WsOpcode::Text => {
                    let reply = if frame.payload.len() > MAX_WS_CMD_BYTES {
                        Some(
                            serde_json::json!({
                                "type": "error",
                                "code": "payload_too_large",
                                "message": "Command payload exceeds maximum size",
                            })
                            .to_string(),
                        )
                    } else {
                        let text = String::from_utf8_lossy(&frame.payload);
                        process_ws_command(&text, &peer_key, scope, &inner)
                    };
                    if let Some(reply_str) = reply {
                        if write_ws_frame(&mut writer_stream, WsOpcode::Text, reply_str.as_bytes(), None)
                            .is_err()
                        {
                            break;
                        }
                    }
                }
                WsOpcode::Binary | WsOpcode::Continuation => {
                    let err = serde_json::json!({
                        "type": "error",
                        "code": "unsupported_frame",
                        "message": "Expected UTF-8 JSON text command frame",
                    })
                    .to_string();
                    let _ = write_ws_frame(&mut writer_stream, WsOpcode::Text, err.as_bytes(), None);
                }
            },
            Ok(None) => break,
            Err(WsReadError::Timeout) => {}
            Err(WsReadError::Fatal(_)) => break,
        }
    }

    remove_client(&inner, client_id);
    Ok(())
}

fn remove_client(inner: &Arc<Mutex<WsDoorInner>>, client_id: u64) {
    let mut g = inner.lock().unwrap();
    g.clients.retain(|(id, _, _)| *id != client_id);
}

#[derive(Deserialize)]
struct WsInboundCmd {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    requester_name: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    uid_hex: Option<String>,
    #[serde(default)]
    fingerprint_hi: Option<u64>,
    #[serde(default)]
    fingerprint_lo: Option<u64>,
    #[serde(default)]
    request_id: Option<u64>,
    #[serde(default)]
    new_index: Option<usize>,
    #[serde(default)]
    decision: Option<String>,
    #[serde(default)]
    deck: Option<String>,
    #[serde(default)]
    bpm: Option<f64>,
    #[serde(default)]
    key: Option<String>,
}

fn process_ws_command(
    raw: &str,
    peer_key: &str,
    scope: GuestScope,
    inner: &Arc<Mutex<WsDoorInner>>,
) -> Option<String> {
    if raw.len() > MAX_WS_CMD_BYTES {
        return Some(
            serde_json::json!({
                "type": "error",
                "code": "payload_too_large",
                "message": "Command payload exceeds maximum size",
            })
            .to_string(),
        );
    }
    {
        let mut g = inner.lock().unwrap();
        if !g.cmd_limiter.allow(peer_key, Instant::now()) {
            return Some(
                serde_json::json!({
                    "type": "error",
                    "code": "rate_limited",
                    "message": "Rate limit exceeded; please slow down",
                })
                .to_string(),
            );
        }
    }
    let Ok(cmd) = serde_json::from_str::<WsInboundCmd>(raw.trim()) else {
        return Some(
            serde_json::json!({
                "type": "error",
                "code": "bad_json",
                "message": "Invalid JSON command",
            })
            .to_string(),
        );
    };

    match cmd.kind.as_str() {
        "ping" => Some(serde_json::json!({ "type": "pong", "ts": now_ms() }).to_string()),
        "get_state" => {
            let g = inner.lock().unwrap();
            Some(
                serde_json::json!({
                    "type": "snapshot",
                    "scope": scope.as_str(),
                    "snapshot": g.snapshot(),
                })
                .to_string(),
            )
        }
        "enqueue" => {
            if !scope.can_request() {
                return Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "forbidden",
                        "message": format!("Scope '{}' is read-only", scope.as_str()),
                    })
                    .to_string(),
                );
            }
            let mut g = inner.lock().unwrap();
            if !g.enqueue_limiter.allow(peer_key, Instant::now()) {
                return Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "rate_limited",
                        "message": "Guest request rate limit exceeded; please wait",
                    })
                    .to_string(),
                );
            }
            match enqueue_in_inner(
                &mut g,
                scope,
                cmd.title,
                cmd.artist,
                cmd.requester_name,
                cmd.note,
                cmd.uid_hex.as_deref(),
                cmd.fingerprint_hi,
                cmd.fingerprint_lo,
            ) {
                Ok(entry) => Some(
                    serde_json::json!({
                        "type": "ack",
                        "op": "enqueue",
                        "request_id": entry.request_id,
                        "entry": entry,
                    })
                    .to_string(),
                ),
                Err(msg) => {
                    let code = if msg.contains("full") {
                        "queue_full"
                    } else {
                        "invalid_request"
                    };
                    Some(
                        serde_json::json!({
                            "type": "error",
                            "code": code,
                            "message": msg,
                        })
                        .to_string(),
                    )
                }
            }
        }
        "reorder" => {
            if !scope.can_curate() {
                return Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "forbidden",
                        "message": format!("Scope '{}' cannot reorder queue", scope.as_str()),
                    })
                    .to_string(),
                );
            }
            let Some(req_id) = cmd.request_id else {
                return Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "invalid_request",
                        "message": "Missing request_id",
                    })
                    .to_string(),
                );
            };
            let new_idx = cmd.new_index.unwrap_or(0);
            let mut g = inner.lock().unwrap();
            if let Some(pos) = g.queue.iter().position(|q| q.request_id == req_id) {
                let item = g.queue.remove(pos);
                let target = new_idx.min(g.queue.len());
                g.queue.insert(target, item);
                g.broadcast_update();
                Some(
                    serde_json::json!({
                        "type": "ack",
                        "op": "reorder",
                        "request_id": req_id,
                        "new_index": target,
                    })
                    .to_string(),
                )
            } else {
                Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "not_found",
                        "message": format!("Request {req_id} not found"),
                    })
                    .to_string(),
                )
            }
        }
        "moderate" => {
            if !scope.can_curate() {
                return Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "forbidden",
                        "message": format!("Scope '{}' cannot moderate queue", scope.as_str()),
                    })
                    .to_string(),
                );
            }
            let Some(req_id) = cmd.request_id else {
                return Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "invalid_request",
                        "message": "Missing request_id",
                    })
                    .to_string(),
                );
            };
            let decision = cmd.decision.as_deref().unwrap_or("approve");
            let mut g = inner.lock().unwrap();
            if decision.eq_ignore_ascii_case("remove") {
                let before = g.queue.len();
                g.queue.retain(|q| q.request_id != req_id);
                if g.queue.len() == before {
                    return Some(
                        serde_json::json!({
                            "type": "error",
                            "code": "not_found",
                            "message": format!("Request {req_id} not found"),
                        })
                        .to_string(),
                    );
                }
                g.broadcast_update();
                return Some(
                    serde_json::json!({
                        "type": "ack",
                        "op": "moderate",
                        "request_id": req_id,
                        "decision": "remove",
                    })
                    .to_string(),
                );
            }

            let status = match decision.to_ascii_lowercase().as_str() {
                "approve" | "approved" => GuestRequestStatus::Approved,
                "reject" | "rejected" => GuestRequestStatus::Rejected,
                "played" => GuestRequestStatus::Played,
                _ => {
                    return Some(
                        serde_json::json!({
                            "type": "error",
                            "code": "invalid_request",
                            "message": format!("Unknown moderation decision '{decision}'"),
                        })
                        .to_string(),
                    )
                }
            };
            if let Some(item) = g.queue.iter_mut().find(|q| q.request_id == req_id) {
                item.status = status;
                g.broadcast_update();
                Some(
                    serde_json::json!({
                        "type": "ack",
                        "op": "moderate",
                        "request_id": req_id,
                        "decision": decision,
                    })
                    .to_string(),
                )
            } else {
                Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "not_found",
                        "message": format!("Request {req_id} not found"),
                    })
                    .to_string(),
                )
            }
        }
        "set_now_playing" => {
            if !scope.can_curate() {
                return Some(
                    serde_json::json!({
                        "type": "error",
                        "code": "forbidden",
                        "message": format!("Scope '{}' cannot update now-playing", scope.as_str()),
                    })
                    .to_string(),
                );
            }
            let mut g = inner.lock().unwrap();
            if let Some(prev) = g.now_playing.take() {
                if g.history.len() >= MAX_HISTORY_ITEMS {
                    g.history.pop_back();
                }
                g.history.push_front(prev);
            }
            g.now_playing = Some(NowPlayingTrack {
                deck: sanitize_text_field(cmd.deck.as_deref().unwrap_or("A"), 16),
                title: sanitize_text_field(&cmd.title, 160),
                artist: sanitize_text_field(&cmd.artist, 160),
                bpm: cmd.bpm.filter(|b| b.is_finite() && (20.0..=300.0).contains(b)),
                key: sanitize_text_field(cmd.key.as_deref().unwrap_or(""), 16),
                uid_hex: cmd
                    .uid_hex
                    .filter(|u| u.len() == 32 && u.bytes().all(|b| b.is_ascii_hexdigit()))
                    .unwrap_or_default(),
                started_at_ms: now_ms(),
            });
            g.broadcast_update();
            Some(
                serde_json::json!({
                    "type": "ack",
                    "op": "set_now_playing",
                })
                .to_string(),
            )
        }
        other => Some(
            serde_json::json!({
                "type": "error",
                "code": "unknown_command",
                "message": format!("Unknown command '{other}'"),
            })
            .to_string(),
        ),
    }
}

// ---------------------------------------------------------------------------
// RFC 6455 framing + pure-std SHA-1 & Base64
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WsOpcode {
    Continuation = 0x0,
    Text = 0x1,
    Binary = 0x2,
    Close = 0x8,
    Ping = 0x9,
    Pong = 0xA,
}

impl WsOpcode {
    fn from_u8(b: u8) -> Option<Self> {
        match b & 0x0F {
            0x0 => Some(Self::Continuation),
            0x1 => Some(Self::Text),
            0x2 => Some(Self::Binary),
            0x8 => Some(Self::Close),
            0x9 => Some(Self::Ping),
            0xA => Some(Self::Pong),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WsFrame {
    pub fin: bool,
    pub opcode: WsOpcode,
    pub payload: Vec<u8>,
}

#[derive(Debug)]
enum WsReadError {
    Timeout,
    Fatal(String),
}

fn read_ws_frame(stream: &mut TcpStream, expect_masked: bool) -> Result<Option<WsFrame>, WsReadError> {
    let mut header = [0u8; 2];
    match stream.read_exact(&mut header) {
        Ok(()) => {}
        Err(e)
            if e.kind() == std::io::ErrorKind::WouldBlock
                || e.kind() == std::io::ErrorKind::TimedOut =>
        {
            return Err(WsReadError::Timeout);
        }
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(WsReadError::Fatal(e.to_string())),
    }

    let fin = (header[0] & 0x80) != 0;
    let opcode = WsOpcode::from_u8(header[0])
        .ok_or_else(|| WsReadError::Fatal("unsupported WS opcode".to_string()))?;
    let masked = (header[1] & 0x80) != 0;
    if expect_masked && !masked {
        return Err(WsReadError::Fatal("client WS frame must be masked".to_string()));
    }

    let len_code = (header[1] & 0x7F) as usize;
    let payload_len: usize = match len_code {
        0..=125 => len_code,
        126 => {
            let mut ext = [0u8; 2];
            stream
                .read_exact(&mut ext)
                .map_err(|e| WsReadError::Fatal(e.to_string()))?;
            u16::from_be_bytes(ext) as usize
        }
        _ => {
            let mut ext = [0u8; 8];
            stream
                .read_exact(&mut ext)
                .map_err(|e| WsReadError::Fatal(e.to_string()))?;
            let n = u64::from_be_bytes(ext);
            usize::try_from(n).map_err(|_| WsReadError::Fatal("frame too large".to_string()))?
        }
    };

    if payload_len > MAX_WS_FRAME_BYTES {
        return Err(WsReadError::Fatal("WS frame exceeds MAX_WS_FRAME_BYTES".to_string()));
    }

    let mask_key = if masked {
        let mut key = [0u8; 4];
        stream
            .read_exact(&mut key)
            .map_err(|e| WsReadError::Fatal(e.to_string()))?;
        Some(key)
    } else {
        None
    };

    let mut payload = vec![0u8; payload_len];
    if payload_len > 0 {
        stream
            .read_exact(&mut payload)
            .map_err(|e| WsReadError::Fatal(e.to_string()))?;
        if let Some(key) = mask_key {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= key[i & 3];
            }
        }
    }

    Ok(Some(WsFrame {
        fin,
        opcode,
        payload,
    }))
}

fn write_ws_frame(
    stream: &mut TcpStream,
    opcode: WsOpcode,
    payload: &[u8],
    mask_key: Option<[u8; 4]>,
) -> std::io::Result<()> {
    let mut header = Vec::with_capacity(14);
    header.push(0x80 | (opcode as u8));
    let mask_bit = if mask_key.is_some() { 0x80 } else { 0x00 };
    let len = payload.len();
    if len <= 125 {
        header.push(mask_bit | (len as u8));
    } else if len <= 65_535 {
        header.push(mask_bit | 126);
        header.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        header.push(mask_bit | 127);
        header.extend_from_slice(&(len as u64).to_be_bytes());
    }
    if let Some(key) = mask_key {
        header.extend_from_slice(&key);
        stream.write_all(&header)?;
        let mut masked = payload.to_vec();
        for (i, b) in masked.iter_mut().enumerate() {
            *b ^= key[i & 3];
        }
        stream.write_all(&masked)?;
    } else {
        stream.write_all(&header)?;
        stream.write_all(payload)?;
    }
    stream.flush()
}

/// Computes RFC 6455 `Sec-WebSocket-Accept` from `Sec-WebSocket-Key`.
pub fn compute_ws_accept_key(client_key: &str) -> String {
    let mut combined = String::with_capacity(client_key.trim().len() + WS_GUID.len());
    combined.push_str(client_key.trim());
    combined.push_str(WS_GUID);
    let digest = sha1_digest(combined.as_bytes());
    base64_encode(&digest)
}

/// Pure-std RFC 3174 / FIPS 180-4 SHA-1 (used exclusively for RFC 6455 handshake).
fn sha1_digest(input: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (input.len() as u64) * 8;
    let mut msg = Vec::with_capacity(input.len() + 72);
    msg.extend_from_slice(input);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Pure-std QR Code (Version 2..5 Byte-mode EC-L) SVG & Companion HTML
// ---------------------------------------------------------------------------

/// Renders a crisp, scannable QR Code SVG for `data` (Version 2..6 EC-L Byte-mode).
pub fn render_qr_svg(data: &str, module_px: usize) -> String {
    let bytes = data.as_bytes();
    let matrix = encode_qr_matrix(bytes);
    let n = matrix.len();
    let quiet = 2;
    let total = (n + quiet * 2) * module_px;
    let mut svg = String::with_capacity(total * 4);
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" width=\"{total}\" height=\"{total}\" shape-rendering=\"crispEdges\">"
    ));
    svg.push_str(&format!(
        "<rect width=\"{total}\" height=\"{total}\" fill=\"#FFFFFF\"/>"
    ));
    for (r, row) in matrix.iter().enumerate() {
        for (c, &dark) in row.iter().enumerate() {
            if dark {
                let x = (c + quiet) * module_px;
                let y = (r + quiet) * module_px;
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{module_px}\" height=\"{module_px}\" fill=\"#0F172A\"/>"
                ));
            }
        }
    }
    svg.push_str("</svg>");
    svg
}

/// Minimal pure-std QR matrix encoder (Versions 2, 3, 4, 6 EC-Level L, Byte mode).
fn encode_qr_matrix(data: &[u8]) -> Vec<Vec<bool>> {
    // (version, size, total_data_codewords, ec_codewords_per_block, align_center)
    let (version, size, data_cw, ec_cw, align_pos): (u8, usize, usize, usize, Option<usize>) =
        if data.len() <= 32 {
            (2, 25, 34, 10, Some(18))
        } else if data.len() <= 53 {
            (3, 29, 55, 15, Some(22))
        } else if data.len() <= 78 {
            (4, 33, 80, 20, Some(26))
        } else {
            (6, 41, 136, 18, Some(34))
        };

    let mut bits = Vec::with_capacity(data_cw * 8);
    // Mode indicator: Byte = 0100 (4 bits)
    push_bits(&mut bits, 0b0100, 4);
    let max_bytes = (data_cw.saturating_sub(2)).min(data.len());
    push_bits(&mut bits, max_bytes as u32, 8);
    for &b in &data[..max_bytes] {
        push_bits(&mut bits, b as u32, 8);
    }
    let rem = (data_cw * 8).saturating_sub(bits.len());
    push_bits(&mut bits, 0, rem.min(4));
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut codewords = Vec::with_capacity(data_cw);
    for chunk in bits.chunks(8) {
        let mut v = 0u8;
        for (i, &bit) in chunk.iter().enumerate() {
            if bit {
                v |= 1 << (7 - i);
            }
        }
        codewords.push(v);
    }
    let pad_bytes = [0xECu8, 0x11u8];
    let mut pad_idx = 0;
    while codewords.len() < data_cw {
        codewords.push(pad_bytes[pad_idx & 1]);
        pad_idx += 1;
    }

    // Version 6 EC-L uses 2 blocks of 68 data + 18 EC each; Versions 2..4 use 1 block.
    let final_bytes = if version == 6 {
        let b1 = &codewords[..68];
        let b2 = &codewords[68..136];
        let ec1 = rs_remainder(b1, ec_cw);
        let ec2 = rs_remainder(b2, ec_cw);
        let mut out = Vec::with_capacity(data_cw + ec_cw * 2);
        for i in 0..68 {
            out.push(b1[i]);
            out.push(b2[i]);
        }
        for i in 0..ec_cw {
            out.push(ec1[i]);
            out.push(ec2[i]);
        }
        out
    } else {
        let ec = rs_remainder(&codewords, ec_cw);
        let mut out = codewords;
        out.extend_from_slice(&ec);
        out
    };

    let mut grid = vec![vec![false; size]; size];
    let mut reserved = vec![vec![false; size]; size];

    place_finder(&mut grid, &mut reserved, 0, 0);
    place_finder(&mut grid, &mut reserved, 0, size - 7);
    place_finder(&mut grid, &mut reserved, size - 7, 0);

    // Timing patterns
    for i in 8..(size - 8) {
        let dark = (i % 2) == 0;
        grid[6][i] = dark;
        reserved[6][i] = true;
        grid[i][6] = dark;
        reserved[i][6] = true;
    }

    // Dark module
    grid[size - 8][8] = true;
    reserved[size - 8][8] = true;

    // Alignment pattern
    if let Some(pos) = align_pos {
        for dr in -2isize..=2 {
            for dc in -2isize..=2 {
                let r = (pos as isize + dr) as usize;
                let c = (pos as isize + dc) as usize;
                let dark = dr.abs().max(dc.abs()) != 1;
                grid[r][c] = dark;
                reserved[r][c] = true;
            }
        }
    }

    // Reserve format info areas
    for i in 0..9 {
        if i != 6 {
            reserved[8][i] = true;
            reserved[i][8] = true;
        }
    }
    for i in (size - 8)..size {
        reserved[8][i] = true;
        reserved[i][8] = true;
    }

    // Data bit placement (mask 0: (r + c) % 2 == 0)
    let mut bit_idx = 0usize;
    let total_bits = final_bytes.len() * 8;
    let mut col = (size as isize) - 1;
    let mut going_up = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..size {
            let r = if going_up { size - 1 - step } else { step };
            for offset in [0isize, -1isize] {
                let c = (col + offset) as usize;
                if !reserved[r][c] {
                    let bit = if bit_idx < total_bits {
                        let byte = final_bytes[bit_idx / 8];
                        ((byte >> (7 - (bit_idx % 8))) & 1) != 0
                    } else {
                        false
                    };
                    bit_idx += 1;
                    let mask = ((r + c) % 2) == 0;
                    grid[r][c] = bit ^ mask;
                }
            }
        }
        going_up = !going_up;
        col -= 2;
    }

    // Format info: EC-L (01) + Mask 0 (000) -> 15-bit BCH + XOR 0x5412 = 0x77C4
    let fmt: u16 = 0x77C4;
    for i in 0..6 {
        let bit = ((fmt >> (14 - i)) & 1) != 0;
        grid[8][i] = bit;
        grid[size - 1 - i][8] = bit;
    }
    grid[8][7] = ((fmt >> 8) & 1) != 0;
    grid[size - 7][8] = ((fmt >> 8) & 1) != 0;
    grid[8][8] = ((fmt >> 7) & 1) != 0;
    grid[8][size - 8] = ((fmt >> 7) & 1) != 0;
    grid[7][8] = ((fmt >> 6) & 1) != 0;
    grid[8][size - 7] = ((fmt >> 6) & 1) != 0;
    for i in 0..6 {
        let bit = ((fmt >> (5 - i)) & 1) != 0;
        grid[5 - i][8] = bit;
        grid[8][size - 6 + i] = bit;
    }

    grid
}

fn push_bits(out: &mut Vec<bool>, val: u32, count: usize) {
    for i in (0..count).rev() {
        out.push(((val >> i) & 1) != 0);
    }
}

fn place_finder(grid: &mut [Vec<bool>], reserved: &mut [Vec<bool>], top: usize, left: usize) {
    let n = grid.len();
    for dr in -1isize..=7 {
        for dc in -1isize..=7 {
            let r = top as isize + dr;
            let c = left as isize + dc;
            if r < 0 || c < 0 || r >= n as isize || c >= n as isize {
                continue;
            }
            let ru = r as usize;
            let cu = c as usize;
            reserved[ru][cu] = true;
            let in_box = (0..=6).contains(&dr) && (0..=6).contains(&dc);
            let dark = in_box
                && (dr == 0
                    || dr == 6
                    || dc == 0
                    || dc == 6
                    || ((2..=4).contains(&dr) && (2..=4).contains(&dc)));
            grid[ru][cu] = dark;
        }
    }
}

fn rs_remainder(data: &[u8], ec_count: usize) -> Vec<u8> {
    let mut gen = vec![1u8];
    for i in 0..ec_count {
        let root = gf_pow2(i);
        let mut next = vec![0u8; gen.len() + 1];
        for (idx, &coeff) in gen.iter().enumerate() {
            next[idx] ^= coeff;
            next[idx + 1] ^= gf_mul(coeff, root);
        }
        gen = next;
    }
    let mut rem = vec![0u8; ec_count];
    for &b in data {
        let factor = b ^ rem[0];
        rem.rotate_left(1);
        rem[ec_count - 1] = 0;
        for j in 0..ec_count {
            rem[j] ^= gf_mul(gen[j + 1], factor);
        }
    }
    rem
}

fn gf_pow2(exp: usize) -> u8 {
    let mut v = 1u16;
    for _ in 0..exp {
        v <<= 1;
        if (v & 0x100) != 0 {
            v ^= 0x11D;
        }
    }
    v as u8
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    while b != 0 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    res
}

fn render_companion_html(
    snap: &CompanionSnapshot,
    scope: GuestScope,
    companion_url: &str,
    qr_svg: &str,
) -> String {
    let device_esc = html_escape(&snap.device_name);
    let url_esc = html_escape(companion_url);
    let scope_str = scope.as_str();
    let now_txt = snap
        .now_playing
        .as_ref()
        .map(|t| format!("{} — {}", html_escape(&t.artist), html_escape(&t.title)))
        .unwrap_or_else(|| "Standby — waiting for deck".to_string());
    let can_request = if scope.can_request() { "true" } else { "false" };
    let can_curate = if scope.can_curate() { "true" } else { "false" };

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>{device_esc} · Combine Companion ({scope_str})</title>
<style>
body{{margin:0;font-family:system-ui,-apple-system,sans-serif;background:#0f172a;color:#f1f5f9;padding:16px;max-width:640px;margin:auto}}
.card{{background:#1e293b;border:1px solid #334155;border-radius:10px;padding:14px;margin-bottom:12px}}
.badge{{display:inline-block;background:#0d9488;color:#042f2e;font-weight:700;padding:2px 8px;border-radius:999px;font-size:12px}}
input,button{{padding:8px 10px;border-radius:6px;border:1px solid #475569;background:#0f172a;color:#f1f5f9;font-size:14px}}
button{{background:#2ec4b6;color:#042f2e;font-weight:600;border:none;cursor:pointer}}
.row{{display:flex;gap:8px;flex-wrap:wrap;margin-top:8px}}
.qr{{background:#fff;padding:6px;border-radius:8px;display:inline-block}}
</style>
</head>
<body>
<div class="card">
  <div style="display:flex;justify-content:space-between;align-items:center">
    <strong>{device_esc}</strong>
    <span class="badge">scope: {scope_str}</span>
  </div>
  <h2 id="np" style="margin:10px 0 4px 0">{now_txt}</h2>
  <div id="ws-status" style="font-size:12px;color:#94a3b8">Connecting WebSocket...</div>
</div>
<div class="card" id="req-card" style="display:none">
  <strong>Request a Track</strong>
  <div class="row">
    <input id="req-artist" placeholder="Artist"/>
    <input id="req-title" placeholder="Track title"/>
    <input id="req-name" placeholder="Your name"/>
    <button onclick="sendReq()">Send Request</button>
  </div>
</div>
<div class="card">
  <strong>Request Queue</strong>
  <ul id="queue-list" style="padding-left:18px"></ul>
</div>
<div class="card">
  <strong>Recently Played</strong>
  <ul id="hist-list" style="padding-left:18px"></ul>
</div>
<div class="card">
  <strong>Share QR Companion</strong>
  <div style="margin:8px 0;font-size:12px;color:#94a3b8">{url_esc}</div>
  <div class="qr">{qr_svg}</div>
</div>
<script>
const SCOPE="{scope_str}", CAN_REQ={can_request}, CAN_CUR={can_curate};
if (CAN_REQ) document.getElementById("req-card").style.display="block";
const qs = new URLSearchParams(location.search);
const proto = location.protocol === "https:" ? "wss:" : "ws:";
const wsUrl = proto + "//" + location.host + "/ws?scope=" + encodeURIComponent(qs.get("scope") || SCOPE) + (qs.get("token") ? "&token=" + encodeURIComponent(qs.get("token")) : "");
const ws = new WebSocket(wsUrl);
ws.onopen = () => document.getElementById("ws-status").textContent = "Live connected (" + SCOPE + ")";
ws.onclose = () => document.getElementById("ws-status").textContent = "Disconnected";
ws.onmessage = (ev) => {{
  const msg = JSON.parse(ev.data);
  if (msg.snapshot) render(msg.snapshot);
}};
function render(s) {{
  document.getElementById("np").textContent = s.now_playing ? (s.now_playing.artist + " — " + s.now_playing.title) : "Standby";
  const ql = document.getElementById("queue-list"); ql.innerHTML = "";
  (s.queue || []).forEach((q, idx) => {{
    const li = document.createElement("li");
    li.textContent = q.artist + " — " + q.title + " [" + q.status + "] ";
    if (CAN_CUR) {{
      const up = document.createElement("button"); up.textContent="Up"; up.onclick=()=>ws.send(JSON.stringify({{type:"reorder",request_id:q.request_id,new_index:Math.max(0,idx-1)}}));
      const ok = document.createElement("button"); ok.textContent="Approve"; ok.onclick=()=>ws.send(JSON.stringify({{type:"moderate",request_id:q.request_id,decision:"approve"}}));
      li.appendChild(up); li.appendChild(document.createTextNode(" ")); li.appendChild(ok);
    }}
    ql.appendChild(li);
  }});
  const hl = document.getElementById("hist-list"); hl.innerHTML = "";
  (s.history || []).forEach(h => {{ const li = document.createElement("li"); li.textContent = h.artist + " — " + h.title; hl.appendChild(li); }});
}}
function sendReq() {{
  ws.send(JSON.stringify({{type:"enqueue",artist:document.getElementById("req-artist").value,title:document.getElementById("req-title").value,requester_name:document.getElementById("req-name").value}}));
}}
</script>
</body>
</html>"#
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn percent_encode_simple(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn parse_query(qs: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(k.to_ascii_lowercase(), percent_decode_simple(v));
    }
    map
}

fn percent_decode_simple(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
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

fn read_http_head(
    reader: &mut BufReader<TcpStream>,
) -> Result<Option<(String, String, HashMap<String, String>)>, SyncError> {
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    loop {
        match reader.read(&mut b) {
            Ok(0) => {
                if head.is_empty() {
                    return Ok(None);
                }
                return Err(SyncError::Protocol("unexpected EOF in HTTP head".into()));
            }
            Ok(_) => {
                head.push(b[0]);
                if head.ends_with(b"\r\n\r\n") {
                    break;
                }
                if head.len() > 32 * 1024 {
                    return Err(SyncError::Protocol("HTTP head too large".into()));
                }
            }
            Err(e) => return Err(SyncError::Io(e.to_string())),
        }
    }
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("").to_string();
    if method.is_empty() || target.is_empty() {
        return Err(SyncError::Protocol("malformed HTTP request line".into()));
    }
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok(Some((method, target, headers)))
}

fn write_http_text(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<(), SyncError> {
    let status_text = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {status_text}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}

/// Minimal RFC 6455 TCP client for loopback verification & headless integrations.
pub struct WsLoopbackClient {
    stream: TcpStream,
    mask_seed: u32,
}

impl WsLoopbackClient {
    /// Performs an HTTP/1.1 `101 Switching Protocols` RFC 6455 handshake on `addr` and `path`.
    pub fn connect(addr: SocketAddr, path: &str) -> Result<Self, SyncError> {
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;

        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let expected_accept = compute_ws_accept_key(key);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(req.as_bytes())?;
        stream.flush()?;

        let mut head = Vec::new();
        let mut b = [0u8; 1];
        loop {
            let n = stream.read(&mut b)?;
            if n == 0 {
                return Err(SyncError::Protocol("EOF during WS handshake".into()));
            }
            head.push(b[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let head_str = String::from_utf8_lossy(&head);
        let first_line = head_str.lines().next().unwrap_or("");
        if !first_line.contains("101") {
            return Err(SyncError::Protocol(format!("WS handshake failed: {first_line}")));
        }
        let accept_ok = head_str.lines().any(|l| {
            l.split_once(':')
                .map(|(k, v)| {
                    k.trim().eq_ignore_ascii_case("sec-websocket-accept")
                        && v.trim() == expected_accept
                })
                .unwrap_or(false)
        });
        if !accept_ok {
            return Err(SyncError::Protocol("Invalid Sec-WebSocket-Accept".into()));
        }

        Ok(Self {
            stream,
            mask_seed: 0xA55A_1234,
        })
    }

    pub fn send_text(&mut self, text: &str) -> Result<(), SyncError> {
        self.mask_seed = self.mask_seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let mask = self.mask_seed.to_be_bytes();
        write_ws_frame(&mut self.stream, WsOpcode::Text, text.as_bytes(), Some(mask))
            .map_err(SyncError::from)
    }

    pub fn send_ping(&mut self, payload: &[u8]) -> Result<(), SyncError> {
        self.mask_seed = self.mask_seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let mask = self.mask_seed.to_be_bytes();
        write_ws_frame(&mut self.stream, WsOpcode::Ping, payload, Some(mask))
            .map_err(SyncError::from)
    }

    pub fn recv_frame(&mut self) -> Result<WsFrame, SyncError> {
        match read_ws_frame(&mut self.stream, false) {
            Ok(Some(f)) => Ok(f),
            Ok(None) => Err(SyncError::Protocol("WS connection closed".into())),
            Err(WsReadError::Timeout) => Err(SyncError::Timeout("WS frame read timed out".into())),
            Err(WsReadError::Fatal(e)) => Err(SyncError::Protocol(e)),
        }
    }

    pub fn recv_text(&mut self) -> Result<String, SyncError> {
        loop {
            let f = self.recv_frame()?;
            match f.opcode {
                WsOpcode::Text => return Ok(String::from_utf8_lossy(&f.payload).to_string()),
                WsOpcode::Ping => {
                    self.mask_seed = self.mask_seed.wrapping_mul(1664525).wrapping_add(1);
                    let _ = write_ws_frame(
                        &mut self.stream,
                        WsOpcode::Pong,
                        &f.payload,
                        Some(self.mask_seed.to_be_bytes()),
                    );
                }
                WsOpcode::Pong => continue,
                WsOpcode::Close => return Err(SyncError::Protocol("WS peer closed".into())),
                _ => continue,
            }
        }
    }

    pub fn close(mut self) {
        let _ = write_ws_frame(&mut self.stream, WsOpcode::Close, &[], Some([1, 2, 3, 4]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6455_accept_key_matches_standard_vector() {
        // RFC 6455 Section 1.3 official example vector.
        assert_eq!(
            compute_ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn qr_svg_contains_valid_svg_and_finder_rects() {
        let svg = render_qr_svg("http://192.168.1.50:47450/?scope=request", 4);
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("viewBox=\"0 0 "));
        assert!(svg.contains("<rect "));
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn tcp_loopback_ws_guest_request_curate_and_http_qr_companion() {
        let mut server = WsGuestServerHandle::start(WsGuestServerConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            device_name: "Booth-A".to_string(),
            companion_host_override: None,
            default_qr_scope: GuestScope::Request,
            request_token: None,
            curate_token: Some("secret-curate".to_string()),
        })
        .unwrap();
        let addr = server.local_addr();

        server.set_now_playing(NowPlayingTrack {
            deck: "A".to_string(),
            title: "Midnight Groove".to_string(),
            artist: "DJ Alpha".to_string(),
            bpm: Some(124.0),
            key: "8A".to_string(),
            uid_hex: "00112233445566778899aabbccddeeff".to_string(),
            started_at_ms: 1_700_000_000_000,
        });

        // 1. HTTP Companion page & QR SVG endpoint
        let mut http_s = TcpStream::connect(addr).unwrap();
        http_s
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut html = String::new();
        http_s.read_to_string(&mut html).unwrap();
        assert!(html.contains("200 OK"));
        assert!(html.contains("Booth-A"));
        assert!(html.contains("Midnight Groove"));
        assert!(html.contains("<svg "));

        let mut qr_s = TcpStream::connect(addr).unwrap();
        qr_s.write_all(b"GET /qr.svg?scope=request HTTP/1.1\r\nHost: 192.168.1.40:47450\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut svg_resp = String::new();
        qr_s.read_to_string(&mut svg_resp).unwrap();
        assert!(svg_resp.contains("image/svg+xml"));
        assert!(svg_resp.contains("<svg "));

        // 2. Curate scope requires valid token
        assert!(WsLoopbackClient::connect(addr, "/ws?scope=curate&token=wrong").is_err());

        // 3. Connect Guest (read-only), Request, and Curate clients over real RFC 6455 loopback
        let mut guest = WsLoopbackClient::connect(addr, "/ws?scope=guest").unwrap();
        let snap_guest: serde_json::Value = serde_json::from_str(&guest.recv_text().unwrap()).unwrap();
        assert_eq!(snap_guest["type"], "snapshot");
        assert_eq!(snap_guest["scope"], "guest");
        assert_eq!(snap_guest["snapshot"]["now_playing"]["title"], "Midnight Groove");

        let mut requester = WsLoopbackClient::connect(addr, "/ws?scope=request").unwrap();
        let _snap_req: serde_json::Value = serde_json::from_str(&requester.recv_text().unwrap()).unwrap();

        let mut curator =
            WsLoopbackClient::connect(addr, "/ws?scope=curate&token=secret-curate").unwrap();
        let _snap_cur: serde_json::Value = serde_json::from_str(&curator.recv_text().unwrap()).unwrap();

        let st = server.state();
        assert!(st.listening);
        assert_eq!(st.port, addr.port());
        assert_eq!(st.connected_clients, 3);

        // Ping / Pong test
        requester.send_ping(b"hi").unwrap();
        let pong = requester.recv_frame().unwrap();
        assert_eq!(pong.opcode, WsOpcode::Pong);
        assert_eq!(pong.payload, b"hi");

        // Guest CANNOT enqueue
        guest
            .send_text(r#"{"type":"enqueue","title":"Unauthorized","artist":"Nope"}"#)
            .unwrap();
        let g_err: serde_json::Value = serde_json::from_str(&guest.recv_text().unwrap()).unwrap();
        assert_eq!(g_err["type"], "error");
        assert_eq!(g_err["code"], "forbidden");

        // Request CAN enqueue two tracks, CANNOT reorder
        requester
            .send_text(r#"{"type":"enqueue","title":"Solaris","artist":"Boreal","requester_name":"Sam"}"#)
            .unwrap();
        let ack1: serde_json::Value = serde_json::from_str(&requester.recv_text().unwrap()).unwrap();
        // Either state_update or ack arrives first depending on thread scheduling; drain until ack.
        let req1_id = if ack1["type"] == "ack" {
            ack1["request_id"].as_u64().unwrap()
        } else {
            let ack1b: serde_json::Value =
                serde_json::from_str(&requester.recv_text().unwrap()).unwrap();
            assert_eq!(ack1b["type"], "ack");
            ack1b["request_id"].as_u64().unwrap()
        };

        requester
            .send_text(r#"{"type":"enqueue","title":"Horizon","artist":"Vega"}"#)
            .unwrap();
        let mut req2_id = 0u64;
        for _ in 0..3 {
            let v: serde_json::Value = serde_json::from_str(&requester.recv_text().unwrap()).unwrap();
            if v["type"] == "ack" {
                req2_id = v["request_id"].as_u64().unwrap();
                break;
            }
        }
        assert!(req2_id > req1_id);

        requester
            .send_text(&format!(r#"{{"type":"reorder","request_id":{req2_id},"new_index":0}}"#))
            .unwrap();
        let mut req_forbid = false;
        for _ in 0..3 {
            let v: serde_json::Value = serde_json::from_str(&requester.recv_text().unwrap()).unwrap();
            if v["type"] == "error" && v["code"] == "forbidden" {
                req_forbid = true;
                break;
            }
        }
        assert!(req_forbid, "Request scope must be denied reorder");

        // Curate CAN reorder req2 to index 0 and approve it
        curator
            .send_text(&format!(r#"{{"type":"reorder","request_id":{req2_id},"new_index":0}}"#))
            .unwrap();
        curator
            .send_text(&format!(
                r#"{{"type":"moderate","request_id":{req2_id},"decision":"approve"}}"#
            ))
            .unwrap();

        // Wait briefly for curator commands to apply and verify via server snapshot + Guest broadcast
        let mut reordered_ok = false;
        for _ in 0..25 {
            let snap = server.snapshot();
            if snap.queue.len() == 2
                && snap.queue[0].request_id == req2_id
                && snap.queue[0].status == GuestRequestStatus::Approved
            {
                reordered_ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(reordered_ok, "Curate reorder + approve must apply to queue");

        // Verify combine_api::ws_door::GuestRequest bridge
        let api_reqs = server.pending_guest_requests();
        assert_eq!(api_reqs.len(), 2);
        assert_eq!(api_reqs[0].request_id, req2_id);
        assert_eq!(api_reqs[0].scope, GuestScope::Request);

        // Guest receives live state_update broadcast reflecting approved reordered item
        let mut guest_saw_approved = false;
        for _ in 0..8 {
            let msg: serde_json::Value = serde_json::from_str(&guest.recv_text().unwrap()).unwrap();
            if msg["type"] == "state_update"
                && msg["snapshot"]["queue"][0]["request_id"] == req2_id
                && msg["snapshot"]["queue"][0]["status"] == "approved"
            {
                guest_saw_approved = true;
                break;
            }
        }
        assert!(guest_saw_approved, "Guest client must receive live broadcast updates");

        guest.close();
        requester.close();
        curator.close();
        server.stop();
        assert!(!server.state().listening);
    }
}
