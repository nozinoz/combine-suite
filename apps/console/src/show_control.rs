//! Show Automation (`ShowProject`), LTC/MTC Timecode Tool, and dLive MIDI-over-TCP Bridge
//! with console-language MIDI Monitor & optional Combine Link IPC hook (Item #10).

use crate::foh_io::{encode_f32_to_i24_le, finalize_wav_writer, open_wav_writer_24_channels};
use crate::telemetry::now_epoch_ms;
use combine_engine::console_protocols::{
    decode_console_packets, encode_console_packet, format_protocol_event, ConsoleProtocol,
};
use combine_engine::dlive_midi::{
    encode_dlive_message, format_console_event, DliveMessage, DliveMidiParser, DliveTarget,
    DLIVE_MIDI_TCP_PORT,
};
use combine_engine::show_automation::{
    AutomationBreakpoint, AutomationLane, AutomationTarget, ConsoleState, CueChapter, CueEvent,
    CueKind, InterpolationCurve, ShowProject, SnapMode,
};
use combine_engine::timecode::{
    LtcDecoder, LtcEncoder, LtcTelemetry, MtcQuarterFrameDecoder, Timecode, TimecodeRate,
};
use combine_wave::{color_for_mode, decode_file, overview, peaks, Timeline, WaveColorMode};
use serde_json::Value;
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub const DEFAULT_DLIVE_IP: &str = "192.168.1.70";
pub const DEFAULT_COMBINE_LINK_MIDI_PIPE: &str = r"\\.\pipe\combine-link-midi";
pub const ENV_COMBINE_LINK_MIDI_PIPE: &str = "COMBINE_LINK_MIDI_PIPE";
pub const LEGACY_ENV_COMBINE_LINK_MIDI_PIPE: &str = "COMBINE_LINK_BRIDGE_PIPE";
const MAX_MIDI_LOG_ENTRIES: usize = 256;

pub fn resolve_combine_link_pipe() -> String {
    std::env::var(ENV_COMBINE_LINK_MIDI_PIPE)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var(LEGACY_ENV_COMBINE_LINK_MIDI_PIPE)
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| DEFAULT_COMBINE_LINK_MIDI_PIPE.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiDirection {
    Tx,
    Rx,
    System,
}

impl MidiDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::System => "SYS",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiLogEntry {
    pub timestamp_ms: u64,
    pub direction: MidiDirection,
    pub text: String,
    pub raw_hex: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DliveBridgeConfig {
    pub protocol: ConsoleProtocol,
    pub ip: String,
    pub port: u16,
    pub base_channel: u8,
    pub auto_reconnect: bool,
    pub verbose_logging: bool,
    pub combine_link_pipe: String,
}

impl Default for DliveBridgeConfig {
    fn default() -> Self {
        Self {
            protocol: ConsoleProtocol::DliveTcpMidi,
            ip: DEFAULT_DLIVE_IP.to_string(),
            port: DLIVE_MIDI_TCP_PORT,
            base_channel: 0,
            auto_reconnect: true,
            verbose_logging: false,
            combine_link_pipe: resolve_combine_link_pipe(),
        }
    }
}

impl DliveBridgeConfig {
    pub fn endpoint(&self) -> String {
        format!("{}:{}", self.ip.trim(), self.port)
    }

    pub fn set_protocol(&mut self, protocol: ConsoleProtocol) {
        if self.protocol == protocol {
            return;
        }
        if self.port == self.protocol.default_port() {
            self.port = protocol.default_port();
        }
        self.protocol = protocol;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BridgeTransportMode {
    #[default]
    Stopped,
    CombineLinkPipe,
    DirectTcp,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DliveBridgeStatus {
    pub protocol: ConsoleProtocol,
    pub running: bool,
    pub connected: bool,
    pub transport: BridgeTransportMode,
    pub endpoint: String,
    pub status_words: String,
    pub tx_count: u64,
    pub rx_count: u64,
    pub combine_link_available: bool,
    pub tlt_active: bool,
    pub ptt_active: bool,
    pub ptt_failover: bool,
    pub companion_connected: bool,
    pub last_companion_key: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug)]
enum BridgeTxItem {
    Dlive {
        msg: DliveMessage,
        raw: Vec<u8>,
    },
    CompanionPress {
        page: u8,
        row: u8,
        column: u8,
        key: String,
    },
    ConsoleState {
        chase: bool,
    },
}

/// Decoded inbound message from `Combine Link` (`\\.\pipe\combine-link-midi`).
#[derive(Clone, Debug, PartialEq)]
pub enum LinkPipeRxEvent {
    DliveMidi(Vec<u8>),
    TltState(bool),
    PttState { active: bool, failover: bool },
    Badges {
        tlt: Option<bool>,
        ptt: Option<bool>,
        ptt_failover: Option<bool>,
        companion_connected: Option<bool>,
        last_key: Option<String>,
    },
    CompanionEvent(String),
    CompanionAction(String),
}

/// Shared client for `\\.\pipe\combine-link-midi` (`COMBINE_LINK_MIDI_PIPE` override).
///
/// Sends line-delimited JSON commands (`{"op":"dlive_tx",...}` / `{"op":"companion_press",...}`)
/// and ingests decoded dLive RX events + TLT/PTT/Companion live badges without blocking TX.
pub struct LinkMidiPipeClient {
    pipe: File,
    rx_accum: String,
}

impl LinkMidiPipeClient {
    pub fn connect(pipe_name: &str) -> Result<Self, String> {
        let name = pipe_name.trim();
        if name.is_empty() {
            return Err("Empty Combine Link pipe name".to_string());
        }
        let pipe = OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
            .map_err(|e| format!("Open pipe {name} failed: {e}"))?;
        Ok(Self {
            pipe,
            rx_accum: String::with_capacity(1024),
        })
    }

    pub fn send_dlive_tx(
        &mut self,
        msg: &DliveMessage,
        raw_bytes: &[u8],
        base_channel: u8,
    ) -> Result<(), String> {
        let line = format_dlive_tx_json(msg, raw_bytes, base_channel);
        self.pipe
            .write_all(line.as_bytes())
            .and_then(|_| self.pipe.flush())
            .map_err(|e| format!("Combine Link TX write failed: {e}"))
    }

    pub fn send_companion_press(
        &mut self,
        page: u8,
        row: u8,
        column: u8,
        key_label: &str,
    ) -> Result<(), String> {
        let line = format_companion_press_json(page, row, column, key_label);
        self.pipe
            .write_all(line.as_bytes())
            .and_then(|_| self.pipe.flush())
            .map_err(|e| format!("Combine Link Companion TX failed: {e}"))
    }

    pub fn send_console_state(
        &mut self,
        chase: bool,
    ) -> Result<(), String> {
        let line = serde_json::json!({
            "op": "console_state",
            "source": "combine-console",
            "chase": chase,
        });
        let s = format!("{line}\n");
        self.pipe
            .write_all(s.as_bytes())
            .and_then(|_| self.pipe.flush())
            .map_err(|e| format!("Combine Link Console state TX failed: {e}"))
    }

    /// Non-blocking read of complete JSON lines currently buffered in the pipe.
    pub fn poll_rx_events(&mut self) -> Result<Vec<LinkPipeRxEvent>, String> {
        let avail = peek_pipe_available(&self.pipe)?;
        if avail > 0 {
            let to_read = (avail as usize).min(16_384);
            let mut buf = vec![0u8; to_read];
            let n = self
                .pipe
                .read(&mut buf)
                .map_err(|e| format!("Combine Link RX read failed: {e}"))?;
            if n == 0 {
                return Err("Combine Link pipe closed by server".to_string());
            }
            self.rx_accum.push_str(&String::from_utf8_lossy(&buf[..n]));
        }

        let mut events = Vec::new();
        while let Some(pos) = self.rx_accum.find('\n') {
            let line: String = self.rx_accum.drain(..=pos).collect();
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if let Some(ev) = parse_link_pipe_rx_line(trimmed) {
                    events.push(ev);
                }
            }
        }
        Ok(events)
    }
}

pub fn format_dlive_tx_json(msg: &DliveMessage, raw_bytes: &[u8], base_channel: u8) -> String {
    let hex: String = raw_bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    let val = serde_json::json!({
        "op": "dlive_tx",
        "source": "combine-console",
        "channel": base_channel,
        "midi_bytes": raw_bytes,
        "midi_hex": hex,
        "event": format_console_event(msg),
    });
    format!("{val}\n")
}

pub fn format_companion_press_json(page: u8, row: u8, column: u8, key_label: &str) -> String {
    let val = serde_json::json!({
        "op": "companion_press",
        "source": "combine-console",
        "page": page,
        "row": row,
        "column": column,
        "key": key_label,
    });
    format!("{val}\n")
}

pub fn parse_link_pipe_rx_line(line: &str) -> Option<LinkPipeRxEvent> {
    let val: Value = serde_json::from_str(line.trim()).ok()?;
    let op = val
        .get("op")
        .or_else(|| val.get("kind"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    match op {
        "dlive_rx" | "midi_rx" | "dlive_tx" => {
            if let Some(bytes) = extract_midi_bytes_from_json(&val) {
                return Some(LinkPipeRxEvent::DliveMidi(bytes));
            }
            None
        }
        "tlt_state" | "tlt" => {
            let active = val.get("active").or_else(|| val.get("tlt")).and_then(|v| v.as_bool())?;
            Some(LinkPipeRxEvent::TltState(active))
        }
        "ptt_state" | "ptt" => {
            let active = val
                .get("active")
                .or_else(|| val.get("pilot_ok"))
                .or_else(|| val.get("ptt"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let failover = val
                .get("failover")
                .or_else(|| val.get("triggered"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            Some(LinkPipeRxEvent::PttState { active, failover })
        }
        "badges" | "status" => Some(LinkPipeRxEvent::Badges {
            tlt: val.get("tlt").or_else(|| val.get("tlt_active")).and_then(|v| v.as_bool()),
            ptt: val.get("ptt").or_else(|| val.get("ptt_active")).and_then(|v| v.as_bool()),
            ptt_failover: val.get("ptt_failover").and_then(|v| v.as_bool()),
            companion_connected: val.get("companion_connected").and_then(|v| v.as_bool()),
            last_key: val.get("last_key").and_then(|v| v.as_str()).map(|s| s.to_string()),
        }),
        "companion_press" | "companion_state" => {
            let key = val
                .get("key")
                .or_else(|| val.get("label"))
                .or_else(|| val.get("action"))
                .and_then(|v| v.as_str())
                .unwrap_or("Key")
                .to_string();
            Some(LinkPipeRxEvent::CompanionEvent(key))
        }
        "companion_action" => {
            let action = val.get("action").and_then(|v| v.as_str())?.to_string();
            if action.starts_with("console_") {
                Some(LinkPipeRxEvent::CompanionAction(action))
            } else {
                Some(LinkPipeRxEvent::CompanionEvent(action))
            }
        }
        _ => {
            if let Some(bytes) = extract_midi_bytes_from_json(&val) {
                return Some(LinkPipeRxEvent::DliveMidi(bytes));
            }
            if val.get("tlt").is_some() || val.get("ptt").is_some() {
                return Some(LinkPipeRxEvent::Badges {
                    tlt: val.get("tlt").and_then(|v| v.as_bool()),
                    ptt: val.get("ptt").and_then(|v| v.as_bool()),
                    ptt_failover: val.get("ptt_failover").and_then(|v| v.as_bool()),
                    companion_connected: val.get("companion_connected").and_then(|v| v.as_bool()),
                    last_key: val.get("last_key").and_then(|v| v.as_str()).map(|s| s.to_string()),
                });
            }
            None
        }
    }
}

fn extract_midi_bytes_from_json(val: &Value) -> Option<Vec<u8>> {
    if let Some(arr) = val
        .get("midi_bytes")
        .or_else(|| val.get("bytes"))
        .and_then(|v| v.as_array())
    {
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            let b = item.as_u64()?;
            if b > 255 {
                return None;
            }
            out.push(b as u8);
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    if let Some(hex) = val
        .get("midi_hex")
        .or_else(|| val.get("hex"))
        .and_then(|v| v.as_str())
    {
        let mut out = Vec::new();
        for tok in hex.split_whitespace() {
            if let Ok(b) = u8::from_str_radix(tok.trim(), 16) {
                out.push(b);
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    None
}

#[cfg(windows)]
fn peek_pipe_available(file: &File) -> Result<u32, String> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    unsafe extern "system" {
        fn PeekNamedPipe(
            h_named_pipe: *mut c_void,
            lp_buffer: *mut c_void,
            n_buffer_size: u32,
            lp_bytes_read: *mut u32,
            lp_total_bytes_avail: *mut u32,
            lp_bytes_left_this_message: *mut u32,
        ) -> i32;
    }

    let mut avail: u32 = 0;
    let ok = unsafe {
        PeekNamedPipe(
            file.as_raw_handle(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut avail,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(format!(
            "Combine Link pipe disconnected ({})",
            std::io::Error::last_os_error()
        ));
    }
    Ok(avail)
}

#[cfg(not(windows))]
fn peek_pipe_available(_file: &File) -> Result<u32, String> {
    Ok(0)
}

/// Non-blocking dLive MIDI-over-TCP / Combine Link pipe client + console-language MIDI monitor ring log.
pub struct DliveTcpBridge {
    pub config: DliveBridgeConfig,
    status: Arc<Mutex<DliveBridgeStatus>>,
    log: Arc<Mutex<VecDeque<MidiLogEntry>>>,
    live_console: Arc<Mutex<ConsoleState>>,
    companion_actions: Arc<Mutex<VecDeque<String>>>,
    tx_bytes: Arc<AtomicU64>,
    rx_bytes: Arc<AtomicU64>,
    tx_queue: Mutex<Option<Sender<BridgeTxItem>>>,
    stop_flag: Option<Arc<AtomicBool>>,
    join: Option<JoinHandle<()>>,
}

impl DliveTcpBridge {
    pub fn new(live_console: Arc<Mutex<ConsoleState>>) -> Self {
        let cfg = DliveBridgeConfig::default();
        let proto = cfg.protocol;
        let endpoint = cfg.endpoint();
        Self {
            config: cfg,
            status: Arc::new(Mutex::new(DliveBridgeStatus {
                protocol: proto,
                endpoint,
                status_words: "Standby — bridge stopped".to_string(),
                ..Default::default()
            })),
            log: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_MIDI_LOG_ENTRIES))),
            live_console,
            companion_actions: Arc::new(Mutex::new(VecDeque::new())),
            tx_bytes: Arc::new(AtomicU64::new(0)),
            rx_bytes: Arc::new(AtomicU64::new(0)),
            tx_queue: Mutex::new(None),
            stop_flag: None,
            join: None,
        }
    }

    pub fn status(&self) -> DliveBridgeStatus {
        let mut st = self.status.lock().map(|g| g.clone()).unwrap_or_default();
        st.tx_count = self.tx_bytes.load(Ordering::Relaxed);
        st.rx_count = self.rx_bytes.load(Ordering::Relaxed);
        st
    }

    pub fn log_entries(&self) -> Vec<MidiLogEntry> {
        self.log
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_log(&self) {
        if let Ok(mut g) = self.log.lock() {
            g.clear();
        }
    }

    pub fn push_log(&self, direction: MidiDirection, text: impl Into<String>, raw: &[u8]) {
        push_midi_log(&self.log, direction, text.into(), raw);
    }

    pub fn set_local_ptt_active(&self, active: bool) {
        if let Ok(mut g) = self.status.lock() {
            if !g.combine_link_available {
                g.ptt_active = active;
            }
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.stop();

        let endpoint = self.config.endpoint();
        let (tx, rx) = mpsc::channel::<BridgeTxItem>();
        *self.tx_queue.lock().unwrap() = Some(tx);

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let cfg = self.config.clone();
        let status = Arc::clone(&self.status);
        let log = Arc::clone(&self.log);
        let live_console = Arc::clone(&self.live_console);
        let companion_actions = Arc::clone(&self.companion_actions);
        let tx_count = Arc::clone(&self.tx_bytes);
        let rx_count = Arc::clone(&self.rx_bytes);

        {
            let mut g = status.lock().unwrap();
            g.protocol = cfg.protocol;
            g.running = true;
            g.connected = false;
            g.transport = BridgeTransportMode::Stopped;
            g.endpoint = endpoint.clone();
            g.status_words = format!(
                "Connecting {} ({endpoint})…",
                cfg.protocol.short_label()
            );
            g.last_error = None;
        }

        let join = std::thread::Builder::new()
            .name("console-dlive-midi-bridge".into())
            .spawn(move || {
                run_dlive_bridge_loop(
                    cfg,
                    rx,
                    stop_clone,
                    status,
                    log,
                    live_console,
                    companion_actions,
                    tx_count,
                    rx_count,
                );
            })
            .map_err(|e| format!("Failed to spawn dLive MIDI bridge thread: {e}"))?;

        self.stop_flag = Some(stop);
        self.join = Some(join);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Release);
        }
        *self.tx_queue.lock().unwrap() = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        if let Ok(mut g) = self.status.lock() {
            g.running = false;
            g.connected = false;
            g.transport = BridgeTransportMode::Stopped;
            g.status_words = "Standby — bridge stopped".to_string();
        }
    }

    /// Encodes and dispatches a [`DliveMessage`] in the configured console protocol, logging in console language.
    pub fn send_message(&self, msg: &DliveMessage) -> Result<(), String> {
        let bytes = encode_console_packet(self.config.protocol, msg, self.config.base_channel)?;
        let text = format_protocol_event(self.config.protocol, msg);
        push_midi_log(&self.log, MidiDirection::Tx, text, &bytes);

        if let Ok(mut console) = self.live_console.lock() {
            console.apply_message(msg);
        }
        self.tx_bytes.fetch_add(1, Ordering::Relaxed);

        if let Ok(guard) = self.tx_queue.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(BridgeTxItem::Dlive {
                    msg: msg.clone(),
                    raw: bytes,
                });
            }
        }
        Ok(())
    }

    pub fn drain_companion_actions(&self) -> Vec<String> {
        self.companion_actions
            .lock()
            .map(|mut g| g.drain(..).collect())
            .unwrap_or_default()
    }

    pub fn send_console_state(&self, chase: bool) {
        if let Ok(guard) = self.tx_queue.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(BridgeTxItem::ConsoleState { chase });
            }
        }
    }

    /// Dispatches a Stream Deck / Bitfocus Companion key press through `LinkMidiPipeClient`.
    pub fn send_companion_press(
        &self,
        page: u8,
        row: u8,
        column: u8,
        key_label: &str,
    ) -> Result<(), String> {
        push_midi_log(
            &self.log,
            MidiDirection::Tx,
            format!("Companion press: {key_label} (P{page} R{row}C{column})"),
            &[],
        );
        self.tx_bytes.fetch_add(1, Ordering::Relaxed);
        if let Ok(guard) = self.tx_queue.lock() {
            if let Some(ref tx) = *guard {
                tx.send(BridgeTxItem::CompanionPress {
                    page,
                    row,
                    column,
                    key: key_label.to_string(),
                })
                .map_err(|_| "Bridge TX queue closed".to_string())?;
            }
        }
        Ok(())
    }
}

impl Drop for DliveTcpBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

fn push_midi_log(
    log: &Arc<Mutex<VecDeque<MidiLogEntry>>>,
    direction: MidiDirection,
    text: String,
    raw: &[u8],
) {
    let raw_hex = raw
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    if let Ok(mut g) = log.lock() {
        if g.len() >= MAX_MIDI_LOG_ENTRIES {
            g.pop_front();
        }
        g.push_back(MidiLogEntry {
            timestamp_ms: now_epoch_ms(),
            direction,
            text,
            raw_hex,
        });
    }
}

/// Optional local IPC probe for `Combine Link` shared MIDI bridge pipe (`\\.\pipe\combine-link-midi`).
#[allow(dead_code)]
pub fn probe_combine_link_pipe(pipe_name: &str) -> bool {
    if pipe_name.trim().is_empty() {
        return false;
    }
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(pipe_name)
        .is_ok()
}

fn apply_rx_protocol_bytes(
    protocol: ConsoleProtocol,
    base_channel: u8,
    slice: &[u8],
    parser: &mut DliveMidiParser,
    live_console: &Arc<Mutex<ConsoleState>>,
    log: &Arc<Mutex<VecDeque<MidiLogEntry>>>,
    rx_count: &Arc<AtomicU64>,
) {
    let events = match protocol {
        ConsoleProtocol::DliveTcpMidi => parser.feed(slice),
        _ => decode_console_packets(protocol, slice, base_channel),
    };
    for ev in events {
        rx_count.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut c) = live_console.lock() {
            c.apply_message(&ev);
        }
        push_midi_log(
            log,
            MidiDirection::Rx,
            format_protocol_event(protocol, &ev),
            slice,
        );
    }
}

fn apply_rx_midi_bytes(
    slice: &[u8],
    parser: &mut DliveMidiParser,
    live_console: &Arc<Mutex<ConsoleState>>,
    log: &Arc<Mutex<VecDeque<MidiLogEntry>>>,
    rx_count: &Arc<AtomicU64>,
) {
    apply_rx_protocol_bytes(
        ConsoleProtocol::DliveTcpMidi,
        0,
        slice,
        parser,
        live_console,
        log,
        rx_count,
    );
}

fn handle_link_pipe_event(
    ev: LinkPipeRxEvent,
    parser: &mut DliveMidiParser,
    status: &Arc<Mutex<DliveBridgeStatus>>,
    live_console: &Arc<Mutex<ConsoleState>>,
    companion_actions: &Arc<Mutex<VecDeque<String>>>,
    log: &Arc<Mutex<VecDeque<MidiLogEntry>>>,
    rx_count: &Arc<AtomicU64>,
) {
    match ev {
        LinkPipeRxEvent::DliveMidi(bytes) => {
            apply_rx_midi_bytes(&bytes, parser, live_console, log, rx_count);
        }
        LinkPipeRxEvent::TltState(active) => {
            if let Ok(mut g) = status.lock() {
                if g.tlt_active != active {
                    g.tlt_active = active;
                    push_midi_log(
                        log,
                        MidiDirection::System,
                        format!("TLT (Talk Light Trigger): {}", if active { "ON" } else { "OFF" }),
                        &[],
                    );
                }
            }
        }
        LinkPipeRxEvent::PttState { active, failover } => {
            if let Ok(mut g) = status.lock() {
                let changed = g.ptt_active != active || g.ptt_failover != failover;
                g.ptt_active = active;
                g.ptt_failover = failover;
                if changed {
                    let msg = if failover {
                        "PTT (Pilot Tone): FAILOVER TRIGGERED"
                    } else if active {
                        "PTT (Pilot Tone): OK"
                    } else {
                        "PTT (Pilot Tone): IDLE"
                    };
                    push_midi_log(log, MidiDirection::System, msg.to_string(), &[]);
                }
            }
        }
        LinkPipeRxEvent::Badges {
            tlt,
            ptt,
            ptt_failover,
            companion_connected,
            last_key,
        } => {
            if let Ok(mut g) = status.lock() {
                if let Some(v) = tlt {
                    g.tlt_active = v;
                }
                if let Some(v) = ptt {
                    g.ptt_active = v;
                }
                if let Some(v) = ptt_failover {
                    g.ptt_failover = v;
                }
                if let Some(v) = companion_connected {
                    g.companion_connected = v;
                }
                if let Some(k) = last_key {
                    g.last_companion_key = Some(k);
                }
            }
        }
        LinkPipeRxEvent::CompanionEvent(label) => {
            rx_count.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut g) = status.lock() {
                g.companion_connected = true;
                g.last_companion_key = Some(label.clone());
            }
            push_midi_log(log, MidiDirection::Rx, format!("Companion: {label}"), &[]);
        }
        LinkPipeRxEvent::CompanionAction(action) => {
            rx_count.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut g) = status.lock() {
                g.companion_connected = true;
                g.last_companion_key = Some(action.clone());
            }
            if let Ok(mut q) = companion_actions.lock() {
                q.push_back(action.clone());
            }
            push_midi_log(log, MidiDirection::Rx, format!("Companion action: {action}"), &[]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_dlive_bridge_loop(
    cfg: DliveBridgeConfig,
    rx: mpsc::Receiver<BridgeTxItem>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<DliveBridgeStatus>>,
    log: Arc<Mutex<VecDeque<MidiLogEntry>>>,
    live_console: Arc<Mutex<ConsoleState>>,
    companion_actions: Arc<Mutex<VecDeque<String>>>,
    _tx_count: Arc<AtomicU64>,
    rx_count: Arc<AtomicU64>,
) {
    let endpoint = cfg.endpoint();
    let mut parser = DliveMidiParser::new(cfg.base_channel);

    while !stop.load(Ordering::Acquire) {
        // 1. Prefer Combine Link shared MIDI pipe (`\\.\pipe\combine-link-midi`) when open.
        if let Ok(mut client) = LinkMidiPipeClient::connect(&cfg.combine_link_pipe) {
            parser.reset();
            if let Ok(mut g) = status.lock() {
                g.connected = true;
                g.combine_link_available = true;
                g.transport = BridgeTransportMode::CombineLinkPipe;
                g.status_words = format!("Connected via Combine Link ({})", cfg.combine_link_pipe);
                g.last_error = None;
            }
            push_midi_log(
                &log,
                MidiDirection::System,
                format!("Connected via Combine Link ({})", cfg.combine_link_pipe),
                &[],
            );

            while !stop.load(Ordering::Acquire) {
                let mut did_work = false;
                while let Ok(item) = rx.try_recv() {
                    did_work = true;
                    let res = match item {
                        BridgeTxItem::Dlive { msg, raw } => {
                            client.send_dlive_tx(&msg, &raw, cfg.base_channel)
                        }
                        BridgeTxItem::CompanionPress {
                            page,
                            row,
                            column,
                            key,
                        } => client.send_companion_press(page, row, column, &key),
                        BridgeTxItem::ConsoleState { chase } => client.send_console_state(chase),
                    };
                    if let Err(e) = res {
                        if let Ok(mut g) = status.lock() {
                            g.connected = false;
                            g.combine_link_available = false;
                            g.last_error = Some(e.clone());
                            g.status_words = format!("Combine Link disconnected ({e})");
                        }
                        break;
                    }
                }

                match client.poll_rx_events() {
                    Ok(events) => {
                        if !events.is_empty() {
                            did_work = true;
                        }
                        for ev in events {
                            handle_link_pipe_event(
                                ev,
                                &mut parser,
                                &status,
                                &live_console,
                                &companion_actions,
                                &log,
                                &rx_count,
                            );
                        }
                    }
                    Err(e) => {
                        if let Ok(mut g) = status.lock() {
                            g.connected = false;
                            g.combine_link_available = false;
                            g.last_error = Some(e.clone());
                            g.status_words = format!("Combine Link disconnected ({e})");
                        }
                        break;
                    }
                }

                if !did_work {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            if !cfg.auto_reconnect {
                break;
            }
            continue;
        }

        // 2. UDP OSC direct path (Behringer X32 / Midas M32).
        if cfg.protocol.is_udp() {
            if let Ok(mut g) = status.lock() {
                g.combine_link_available = false;
            }
            match UdpSocket::bind("0.0.0.0:0").and_then(|sock| {
                sock.connect(&endpoint)?;
                sock.set_read_timeout(Some(Duration::from_millis(25)))?;
                Ok(sock)
            }) {
                Ok(sock) => {
                    if let Ok(mut g) = status.lock() {
                        g.connected = true;
                        g.transport = BridgeTransportMode::DirectTcp;
                        g.status_words =
                            format!("UDP OSC ready -> {} ({endpoint})", cfg.protocol.short_label());
                        g.last_error = None;
                    }
                    push_midi_log(
                        &log,
                        MidiDirection::System,
                        format!("{} UDP OSC active ({endpoint})", cfg.protocol.short_label()),
                        &[],
                    );
                    let mut read_buf = [0u8; 2048];
                    while !stop.load(Ordering::Acquire) {
                        while let Ok(item) = rx.try_recv() {
                            if let BridgeTxItem::Dlive { raw, .. } = item {
                                let _ = sock.send(&raw);
                            }
                        }
                        if let Ok(n) = sock.recv(&mut read_buf) {
                            apply_rx_protocol_bytes(
                                cfg.protocol,
                                cfg.base_channel,
                                &read_buf[..n],
                                &mut parser,
                                &live_console,
                                &log,
                                &rx_count,
                            );
                        }
                    }
                }
                Err(e) => {
                    if let Ok(mut g) = status.lock() {
                        g.connected = false;
                        g.transport = BridgeTransportMode::Stopped;
                        g.last_error = Some(format!("OSC UDP bind/connect failed: {e}"));
                        g.status_words = format!("OSC UDP unavailable: {e}");
                    }
                    if !cfg.auto_reconnect {
                        break;
                    }
                    for _ in 0..10 {
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
            continue;
        }

        // 3. Fallback seamlessly to direct TCP (`192.168.1.70:51325` dLive or A&H SQ).
        if let Ok(mut g) = status.lock() {
            g.combine_link_available = false;
        }

        let addr_res: Result<SocketAddr, _> = endpoint.parse();
        let stream_res = match addr_res {
            Ok(addr) => TcpStream::connect_timeout(&addr, Duration::from_millis(450)),
            Err(_) => TcpStream::connect(&endpoint),
        };

        match stream_res {
            Ok(mut stream) => {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                let _ = stream.set_nodelay(true);
                parser.reset();

                if let Ok(mut g) = status.lock() {
                    g.connected = true;
                    g.transport = BridgeTransportMode::DirectTcp;
                    g.status_words =
                        format!("Connected ({}) at {endpoint}", cfg.protocol.short_label());
                    g.last_error = None;
                }
                push_midi_log(
                    &log,
                    MidiDirection::System,
                    format!("Connected {} ({endpoint})", cfg.protocol.label()),
                    &[],
                );

                let mut read_buf = [0u8; 1024];
                while !stop.load(Ordering::Acquire) {
                    let mut write_failed = false;
                    while let Ok(item) = rx.try_recv() {
                        if let BridgeTxItem::Dlive { raw, .. } = item {
                            if let Err(e) = stream.write_all(&raw) {
                                if let Ok(mut g) = status.lock() {
                                    g.last_error = Some(format!("TCP write error: {e}"));
                                    g.connected = false;
                                    g.transport = BridgeTransportMode::Stopped;
                                    g.status_words = format!("Disconnected ({e})");
                                }
                                write_failed = true;
                                break;
                            }
                        }
                    }
                    if write_failed {
                        break;
                    }

                    match stream.read(&mut read_buf) {
                        Ok(0) => {
                            if let Ok(mut g) = status.lock() {
                                g.connected = false;
                                g.transport = BridgeTransportMode::Stopped;
                                g.status_words = "Console closed connection".to_string();
                            }
                            break;
                        }
                        Ok(n) => {
                            apply_rx_protocol_bytes(
                                cfg.protocol,
                                cfg.base_channel,
                                &read_buf[..n],
                                &mut parser,
                                &live_console,
                                &log,
                                &rx_count,
                            );
                        }
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut => {}
                        Err(e) => {
                            if let Ok(mut g) = status.lock() {
                                g.connected = false;
                                g.transport = BridgeTransportMode::Stopped;
                                g.last_error = Some(format!("TCP read error: {e}"));
                                g.status_words = format!("Disconnected ({e})");
                            }
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.connected = false;
                    g.transport = BridgeTransportMode::Stopped;
                    g.last_error = Some(format!("Cannot reach {endpoint}: {e}"));
                    g.status_words = if cfg.auto_reconnect {
                        format!("Waiting for Combine Link or {endpoint} (auto-reconnect)")
                    } else {
                        format!("Connection failed: {e}")
                    };
                }
                if !cfg.auto_reconnect {
                    break;
                }
                while rx.try_recv().is_ok() {}
                for _ in 0..10 {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimecodeToolMode {
    Read,
    Generate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimecodeInputSource {
    LtcAudio,
    MtcMidi,
}

/// Active playback / insert bus selected by the hardware-less Pilot-Tone Failover Switcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FailoverSource {
    #[default]
    Main,
    Backup,
}

impl FailoverSource {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Main => "MAIN",
            Self::Backup => "BACKUP",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PilotToneFailoverConfig {
    pub enabled: bool,
    pub holdoff_ms: u64,
    pub main_scene: u16,
    pub backup_scene: u16,
    pub primary_input_ch: u8,
    pub backup_input_ch: u8,
    pub auto_switch_inputs: bool,
}

impl Default for PilotToneFailoverConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            holdoff_ms: 250,
            main_scene: 14,
            backup_scene: 99,
            primary_input_ch: 1,
            backup_input_ch: 2,
            auto_switch_inputs: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PilotToneFailoverState {
    pub armed: bool,
    pub had_tone_lock: bool,
    pub tone_present: bool,
    pub dropout_started_ms: Option<u64>,
    pub failover_triggered: bool,
    pub active_source: FailoverSource,
    pub failover_count: u64,
    pub last_event: String,
}

/// Software Pilot-Tone hardware-less failover switcher (`Main` -> `Backup` scene + input routing).
#[derive(Clone, Debug)]
pub struct PilotToneFailoverSwitcher {
    pub config: PilotToneFailoverConfig,
    pub state: PilotToneFailoverState,
}

impl Default for PilotToneFailoverSwitcher {
    fn default() -> Self {
        Self {
            config: PilotToneFailoverConfig::default(),
            state: PilotToneFailoverState {
                armed: true,
                last_event: "Standby — waiting for pilot tone".to_string(),
                ..Default::default()
            },
        }
    }
}

impl PilotToneFailoverSwitcher {
    pub fn evaluate(&mut self, tone_present: bool, now_ms: u64) -> Option<Vec<DliveMessage>> {
        self.state.tone_present = tone_present;
        if tone_present {
            self.state.had_tone_lock = true;
            self.state.dropout_started_ms = None;
            if self.state.active_source == FailoverSource::Main {
                self.state.last_event = "Pilot tone locked (MAIN healthy)".to_string();
            }
            return None;
        }

        if !self.config.enabled || !self.state.armed || !self.state.had_tone_lock {
            return None;
        }
        if self.state.failover_triggered {
            return None;
        }

        let started = *self.state.dropout_started_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(started) < self.config.holdoff_ms {
            return None;
        }

        Some(self.trigger_backup_switch("Pilot tone dropout exceeded holdoff"))
    }

    pub fn trigger_backup_switch(&mut self, reason: &str) -> Vec<DliveMessage> {
        self.state.failover_triggered = true;
        self.state.active_source = FailoverSource::Backup;
        self.state.failover_count = self.state.failover_count.saturating_add(1);
        self.state.last_event = format!(
            "FAILOVER -> BACKUP (Sc {:03}): {reason}",
            self.config.backup_scene
        );
        let mut cmds = vec![DliveMessage::SceneRecall {
            scene_number: self.config.backup_scene,
        }];
        if self.config.auto_switch_inputs {
            cmds.push(DliveMessage::Mute {
                target: DliveTarget::Input(self.config.primary_input_ch),
                muted: true,
            });
            cmds.push(DliveMessage::Mute {
                target: DliveTarget::Input(self.config.backup_input_ch),
                muted: false,
            });
        }
        cmds
    }

    pub fn reset_to_main(&mut self) -> Vec<DliveMessage> {
        self.state.failover_triggered = false;
        self.state.dropout_started_ms = None;
        self.state.active_source = FailoverSource::Main;
        self.state.last_event = format!("Restored to MAIN (Sc {:03})", self.config.main_scene);
        let mut cmds = vec![DliveMessage::SceneRecall {
            scene_number: self.config.main_scene,
        }];
        if self.config.auto_switch_inputs {
            cmds.push(DliveMessage::Mute {
                target: DliveTarget::Input(self.config.primary_input_ch),
                muted: false,
            });
            cmds.push(DliveMessage::Mute {
                target: DliveTarget::Input(self.config.backup_input_ch),
                muted: true,
            });
        }
        cmds
    }
}

/// Performer strip entry shown in the Stage Link Performer Strip Monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct StageLinkPerformerStrip {
    pub id: String,
    pub name: String,
    pub role: String,
    pub bpm: f64,
    pub phase: f64,
    pub drift_ppm: f64,
    pub jitter_us: f64,
    pub peak_level: f32,
    pub playing: bool,
    pub online: bool,
}

/// Non-blocking Stage Link performer strip monitor (`CLNK` UDP beacon listener + telemetry merge).
/// Zero sockets are opened when `enabled` is false.
pub struct StageLinkMonitor {
    pub enabled: bool,
    pub listen_addr: String,
    pub performers: Vec<StageLinkPerformerStrip>,
    pub packets_rx: u64,
    pub last_error: Option<String>,
    pub socket: Option<UdpSocket>,
    beacon_performers: Vec<StageLinkPerformerStrip>,
    pub demo_seeded: bool,
}

impl Default for StageLinkMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl StageLinkMonitor {
    pub fn new() -> Self {
        Self {
            enabled: false,
            listen_addr: "127.0.0.1:20808".to_string(),
            performers: Vec::new(),
            packets_rx: 0,
            last_error: None,
            socket: None,
            beacon_performers: Vec::new(),
            demo_seeded: false,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.socket = None;
            return;
        }
        if self.socket.is_none() {
            match UdpSocket::bind(&self.listen_addr) {
                Ok(s) => {
                    let _ = s.set_nonblocking(true);
                    self.socket = Some(s);
                    self.last_error = None;
                }
                Err(e) => {
                    self.last_error = Some(format!("Stage Link bind failed: {e}"));
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.socket.as_ref().and_then(|s| s.local_addr().ok())
    }

    /// Decodes a 72-byte `CLNK` Stage Link beat-clock beacon matching `combine-sync::stage_link`.
    pub fn decode_clnk_beacon(buf: &[u8]) -> Option<StageLinkPerformerStrip> {
        if buf.len() < 72 || &buf[0..4] != b"CLNK" || buf[4] != 1 {
            return None;
        }
        let role = match buf[5] {
            0 => "Master",
            1 => "DJ",
            _ => "Watch",
        };
        let playing = (buf[6] & 1) != 0;
        let device_hash = u64::from_le_bytes(buf[16..24].try_into().ok()?);
        let bpm = f64::from_le_bytes(buf[40..48].try_into().ok()?);
        let phase = f64::from_le_bytes(buf[56..64].try_into().ok()?);
        if !bpm.is_finite() || !phase.is_finite() {
            return None;
        }
        let id = format!("SL-{:04X}", (device_hash & 0xFFFF) as u16);
        Some(StageLinkPerformerStrip {
            id: id.clone(),
            name: format!("Node {id}"),
            role: role.to_string(),
            bpm,
            phase,
            drift_ppm: 0.0,
            jitter_us: 0.0,
            peak_level: if playing { 0.65 } else { 0.0 },
            playing,
            online: true,
        })
    }

    pub fn poll(&mut self, snap: &crate::telemetry::TelemetrySnapshot) {
        if self.enabled {
            if self.socket.is_none() {
                self.set_enabled(true);
            }
            if let Some(ref sock) = self.socket {
                let mut buf = [0u8; 256];
                for _ in 0..16 {
                    match sock.recv_from(&mut buf) {
                        Ok((n, _addr)) => {
                            if let Some(strip) = Self::decode_clnk_beacon(&buf[..n]) {
                                self.packets_rx = self.packets_rx.saturating_add(1);
                                if let Some(existing) =
                                    self.beacon_performers.iter_mut().find(|p| p.id == strip.id)
                                {
                                    *existing = strip;
                                } else {
                                    self.beacon_performers.push(strip);
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
        } else {
            self.socket = None;
        }

        if !self.beacon_performers.is_empty() {
            self.performers = self.beacon_performers.clone();
            return;
        }
        if self.demo_seeded && !self.performers.is_empty() {
            return;
        }

        // Merge live AudioLink/Stage Link strips from TelemetrySnapshot when no UDP override is active.
        if !snap.audiolink_channels.is_empty() || snap.link_enabled {
            let mut merged = Vec::new();
            for (idx, ch) in snap.audiolink_channels.iter().enumerate() {
                merged.push(StageLinkPerformerStrip {
                    id: ch.id.clone(),
                    name: if ch.title.trim().is_empty() {
                        format!("Performer {}", idx + 1)
                    } else {
                        ch.title.clone()
                    },
                    role: if idx == 0 { "Master" } else { "DJ" }.to_string(),
                    bpm: if ch.bpm > 0.0 {
                        ch.bpm as f64
                    } else {
                        snap.master_bpm as f64
                    },
                    phase: ((idx as f64) * 0.5) % 4.0,
                    drift_ppm: 0.4 * (idx as f64),
                    jitter_us: 120.0 + 35.0 * (idx as f64),
                    peak_level: ch.level_peak,
                    playing: ch.playing,
                    online: true,
                });
            }
            for d in snap
                .decks
                .iter()
                .filter(|d| d.deck_type.eq_ignore_ascii_case("audiolink"))
            {
                if !merged.iter().any(|m| m.id == d.id) {
                    merged.push(StageLinkPerformerStrip {
                        id: d.id.clone(),
                        name: d.title.clone(),
                        role: "DJ".to_string(),
                        bpm: d.bpm as f64,
                        phase: 1.25,
                        drift_ppm: 0.8,
                        jitter_us: 145.0,
                        peak_level: d.level_peak,
                        playing: d.playing,
                        online: true,
                    });
                }
            }
            if !merged.is_empty() {
                self.performers = merged;
            }
        }
    }
}

/// Complete Show Automation, Timecode Tool, and dLive Bridge coordinator.
pub struct ShowControlEngine {
    pub project: ShowProject,
    pub live_console: Arc<Mutex<ConsoleState>>,
    pub bridge: DliveTcpBridge,

    pub chase_enabled: bool,
    pub playhead_frame: u64,
    pub playing: bool,
    pub selected_cue_idx: Option<usize>,
    pub selected_lane_idx: usize,

    pub tc_mode: TimecodeToolMode,
    pub tc_source: TimecodeInputSource,
    pub generator_tc: Timecode,
    pub ltc_encoder: LtcEncoder,
    pub ltc_decoder: LtcDecoder,
    #[allow(dead_code)]
    pub mtc_decoder: MtcQuarterFrameDecoder,
    pub last_mtc_tc: Option<Timecode>,
    pub ltc_render_note: Option<String>,

    pub ref_audio_name: Option<String>,
    pub ref_duration_secs: f64,
    pub ref_wave_peaks: Vec<(f32, f32)>,
    pub ref_wave_colors: Vec<[u8; 3]>,

    pub pilot_failover: PilotToneFailoverSwitcher,
    pub stage_link: StageLinkMonitor,
}

impl Default for ShowControlEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ShowControlEngine {
    pub fn new() -> Self {
        let live_console = Arc::new(Mutex::new(ConsoleState::default()));
        let bridge = DliveTcpBridge::new(Arc::clone(&live_console));
        let start_tc = Timecode::new(1, 0, 0, 0, TimecodeRate::Fps25).unwrap();
        Self {
            project: ShowProject::new("Untitled Show", TimecodeRate::Fps25),
            live_console,
            bridge,
            chase_enabled: true,
            playhead_frame: 0,
            playing: false,
            selected_cue_idx: None,
            selected_lane_idx: 0,
            tc_mode: TimecodeToolMode::Read,
            tc_source: TimecodeInputSource::LtcAudio,
            generator_tc: start_tc,
            ltc_encoder: LtcEncoder::new(48_000, start_tc),
            ltc_decoder: LtcDecoder::new(48_000),
            mtc_decoder: MtcQuarterFrameDecoder::new(),
            last_mtc_tc: None,
            ltc_render_note: None,
            ref_audio_name: None,
            ref_duration_secs: 240.0,
            ref_wave_peaks: Vec::new(),
            ref_wave_colors: Vec::new(),
            pilot_failover: PilotToneFailoverSwitcher::default(),
            stage_link: StageLinkMonitor::new(),
        }
    }

    /// Evaluates Pilot Tone state and dispatches hardware-less failover scene/mutes over the bridge.
    pub fn evaluate_pilot_tone(&mut self, tone_present: bool, now_ms: u64) -> Vec<DliveMessage> {
        self.bridge.set_local_ptt_active(tone_present);
        if let Some(cmds) = self.pilot_failover.evaluate(tone_present, now_ms) {
            for cmd in &cmds {
                let _ = self.bridge.send_message(cmd);
            }
            self.bridge.push_log(
                MidiDirection::System,
                self.pilot_failover.state.last_event.clone(),
                &[],
            );
            return cmds;
        }
        Vec::new()
    }

    /// Triggers an immediate Pilot-Tone failover test to the backup scene/channel.
    pub fn simulate_pilot_dropout(&mut self) -> Vec<DliveMessage> {
        let cmds = self
            .pilot_failover
            .trigger_backup_switch("Manual test dropout");
        for cmd in &cmds {
            let _ = self.bridge.send_message(cmd);
        }
        self.bridge.push_log(
            MidiDirection::System,
            self.pilot_failover.state.last_event.clone(),
            &[],
        );
        cmds
    }

    /// Restores Pilot-Tone failover state back to the Main playback scene/channel.
    pub fn reset_pilot_to_main(&mut self) -> Vec<DliveMessage> {
        let cmds = self.pilot_failover.reset_to_main();
        for cmd in &cmds {
            let _ = self.bridge.send_message(cmd);
        }
        self.bridge.push_log(
            MidiDirection::System,
            self.pilot_failover.state.last_event.clone(),
            &[],
        );
        cmds
    }

    pub fn set_timecode_rate(&mut self, rate: TimecodeRate) {
        self.project.rate = rate;
        let tc = Timecode::from_total_frames(self.playhead_frame, rate);
        self.generator_tc = tc;
        self.ltc_encoder = LtcEncoder::new(48_000, tc);
    }

    pub fn current_timecode(&self) -> Timecode {
        match self.tc_mode {
            TimecodeToolMode::Generate => self.generator_tc,
            TimecodeToolMode::Read => match self.tc_source {
                TimecodeInputSource::LtcAudio => self
                    .ltc_decoder
                    .telemetry()
                    .current_tc
                    .unwrap_or_else(|| Timecode::from_total_frames(self.playhead_frame, self.project.rate)),
                TimecodeInputSource::MtcMidi => self
                    .last_mtc_tc
                    .unwrap_or_else(|| Timecode::from_total_frames(self.playhead_frame, self.project.rate)),
            },
        }
    }

    pub fn ltc_telemetry(&self) -> LtcTelemetry {
        self.ltc_decoder.telemetry()
    }

    pub fn desired_state_at_playhead(&self) -> ConsoleState {
        self.project.chase_state_at(self.playhead_frame)
    }

    pub fn is_console_conformed(&self) -> bool {
        let cur = self
            .live_console
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        self.project.conform_console(self.playhead_frame, &cur).is_empty()
    }

    /// Computes minimal diff at `playhead_frame` and dispatches over dLive TCP bridge.
    pub fn conform_console(&mut self) -> Vec<DliveMessage> {
        let cur = self
            .live_console
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let cmds = self.project.conform_console(self.playhead_frame, &cur);
        for cmd in &cmds {
            let _ = self.bridge.send_message(cmd);
        }
        cmds
    }

    /// Returns `(cue_idx, cue)` for the next enabled cue strictly after `playhead_frame`.
    pub fn next_cue(&self) -> Option<(usize, &CueEvent)> {
        self.project
            .cues
            .iter()
            .enumerate()
            .filter(|(_, c)| c.enabled && c.frame > self.playhead_frame)
            .min_by_key(|(_, c)| c.frame)
    }

    /// Advances playback to the next upcoming enabled cue, selects it, and dispatches Chase MIDI/automation.
    pub fn trigger_next_cue(&mut self) -> Option<Vec<DliveMessage>> {
        let (idx, frame) = self.next_cue().map(|(i, c)| (i, c.frame))?;
        self.selected_cue_idx = Some(idx);
        Some(self.step_to_frame(frame))
    }

    /// Advances playback to `next_frame`, emitting minimal automation & action events when Chase is active.
    pub fn step_to_frame(&mut self, next_frame: u64) -> Vec<DliveMessage> {
        let prev = self.playhead_frame;
        self.playhead_frame = next_frame;
        self.generator_tc = Timecode::from_total_frames(next_frame, self.project.rate);
        if !self.chase_enabled {
            return Vec::new();
        }
        let cur = self
            .live_console
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let cmds = self.project.step_playback(prev, next_frame, &cur);
        for cmd in &cmds {
            let _ = self.bridge.send_message(cmd);
        }
        cmds
    }

    /// FOH Panic: unlocks ShowMode::Edit, disarms lanes, stops playback, and sends safe recovery MIDI.
    pub fn trigger_panic(&mut self) -> Vec<DliveMessage> {
        self.playing = false;
        let cur = self
            .live_console
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let cmds = self.project.panic(&cur);
        for cmd in &cmds {
            let _ = self.bridge.send_message(cmd);
        }
        self.bridge.push_log(
            MidiDirection::System,
            "PANIC: Show Mode unlocked -> Edit; automation lanes disarmed",
            &[],
        );
        cmds
    }

    /// Executes any queued Suite Companion actions arriving from Combine Link (`console_chase`, `console_conform`, `console_panic`).
    pub fn poll_link_companion_actions(&mut self) {
        for action in self.bridge.drain_companion_actions() {
            match action.as_str() {
                "console_chase" => {
                    self.chase_enabled = !self.chase_enabled;
                    self.bridge.send_console_state(self.chase_enabled);
                }
                "console_conform" => {
                    let _ = self.conform_console();
                }
                "console_panic" => {
                    let _ = self.trigger_panic();
                    self.chase_enabled = false;
                    self.bridge.send_console_state(false);
                }
                _ => {}
            }
        }
    }

    /// Drains incoming LTC audio from `ConsoleAudioEngine` and steps Show Control timeline in Chase mode.
    pub fn tick_live_ltc_chase(&mut self, audio: &mut crate::audio_io::ConsoleAudioEngine) -> Option<Timecode> {
        let tc = audio.poll_ltc_into(&mut self.ltc_decoder)?;
        if self.tc_mode == TimecodeToolMode::Read && self.tc_source == TimecodeInputSource::LtcAudio {
            self.step_to_frame(tc.to_total_frames());
        }
        Some(tc)
    }

    /// Feeds incoming mono LTC audio samples; if locked & Chase active, follows incoming timecode.
    #[allow(dead_code)]
    pub fn feed_ltc_audio(&mut self, samples: &[f32]) -> Option<Timecode> {
        let tc = self.ltc_decoder.process_samples(samples)?;
        if self.tc_mode == TimecodeToolMode::Read && self.tc_source == TimecodeInputSource::LtcAudio
        {
            let f = tc.to_total_frames();
            self.step_to_frame(f);
        }
        Some(tc)
    }

    /// Feeds incoming 2-byte MTC quarter-frame `[0xF1, data]` message.
    #[allow(dead_code)]
    pub fn feed_mtc_quarter_frame(&mut self, msg: [u8; 2]) -> Option<Timecode> {
        let tc = self.mtc_decoder.push_message(msg)?;
        self.last_mtc_tc = Some(tc);
        if self.tc_mode == TimecodeToolMode::Read && self.tc_source == TimecodeInputSource::MtcMidi
        {
            let f = tc.to_total_frames();
            self.step_to_frame(f);
        }
        Some(tc)
    }

    /// Renders `num_frames` of clean SMPTE LTC into a 24-bit mono WAV file.
    pub fn render_ltc_to_wav(
        path: &Path,
        sample_rate: u32,
        start_tc: Timecode,
        num_frames: usize,
    ) -> Result<usize, String> {
        let sr = sample_rate.max(8_000);
        let mut enc = LtcEncoder::new(sr, start_tc);
        let mut audio = Vec::new();
        enc.encode_frames(num_frames.max(1), &mut audio);

        let mut writer = open_wav_writer_24_channels(path, sr, 1)?;
        let mut bytes = Vec::with_capacity(audio.len() * 3);
        for &s in &audio {
            bytes.extend_from_slice(&encode_f32_to_i24_le(s));
        }
        writer
            .write_all(&bytes)
            .map_err(|e| format!("Write LTC WAV failed: {e}"))?;
        finalize_wav_writer(writer, bytes.len() as u64)?;
        Ok(audio.len())
    }

    /// Loads a reference audio file via `combine-wave` for the Show Control timeline lane.
    #[allow(dead_code)]
    pub fn load_reference_audio(&mut self, path: &Path) -> Result<(), String> {
        let dec = decode_file(path, Timeline::Gapless)?;
        self.ref_duration_secs = (dec.data.len() / 2) as f64 / dec.sr.max(1) as f64;
        let ov = overview(dec.sr, &dec.data);
        self.ref_wave_peaks = peaks(&ov, 240);
        self.ref_wave_colors = (0..self.ref_wave_peaks.len())
            .map(|c| {
                let idx = (c * ov.len()) / self.ref_wave_peaks.len().max(1);
                let col = ov.get(idx).copied().unwrap_or([0.2, 0.2, 0.2, 0.0, 0.0, 0.0]);
                color_for_mode(WaveColorMode::Spectrum, col[0], col[1], col[2])
            })
            .collect();
        self.ref_audio_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());
        Ok(())
    }

    /// Populates realistic demo show, cues, lanes, waveform, and console-language MIDI monitor log.
    pub fn populate_demo_show(&mut self) {
        let mut proj = ShowProject::new("Arena Tour 2026", TimecodeRate::Fps25);
        proj.snap = SnapMode::Frame;
        let _ = proj.try_add_chapter(CueChapter {
            id: 1,
            name: "Intro / Walk-in".into(),
            start_frame: 0,
            color_rgb: [76, 154, 255],
        });
        let _ = proj.try_add_chapter(CueChapter {
            id: 2,
            name: "Act 1 - Opener".into(),
            start_frame: 1_500, // 01:00
            color_rgb: [92, 201, 138],
        });
        let _ = proj.try_add_chapter(CueChapter {
            id: 3,
            name: "Peak / Chorus".into(),
            start_frame: 3_000, // 02:00
            color_rgb: [245, 158, 11],
        });
        let _ = proj.try_add_chapter(CueChapter {
            id: 4,
            name: "Encore".into(),
            start_frame: 4_500, // 03:00
            color_rgb: [155, 123, 255],
        });

        let _ = proj.try_add_cue(CueEvent {
            id: 1,
            frame: 0,
            name: "Scene 001 Walk-In".into(),
            kind: CueKind::Scene { scene_number: 1 },
            enabled: true,
        });
        let _ = proj.try_add_cue(CueEvent {
            id: 2,
            frame: 1_500,
            name: "Scene 014 Band Live".into(),
            kind: CueKind::Scene { scene_number: 14 },
            enabled: true,
        });
        let _ = proj.try_add_cue(CueEvent {
            id: 3,
            frame: 1_550,
            name: "CH 12 Lead Vox Unmute".into(),
            kind: CueKind::Mute {
                target: DliveTarget::Input(12),
                muted: false,
            },
            enabled: true,
        });
        let _ = proj.try_add_cue(CueEvent {
            id: 4,
            frame: 2_850,
            name: "FX 1 Throw +4 dB".into(),
            kind: CueKind::Action {
                label: "FX Throw".into(),
                message: Some(DliveMessage::AuxSend {
                    source: DliveTarget::Input(12),
                    dest: DliveTarget::FxSend(1),
                    level_db: -3.5,
                }),
            },
            enabled: true,
        });
        let _ = proj.try_add_cue(CueEvent {
            id: 5,
            frame: 4_500,
            name: "Scene 022 Encore".into(),
            kind: CueKind::Scene { scene_number: 22 },
            enabled: true,
        });

        let mut l1 = AutomationLane::new(
            1,
            "CH 12 Lead Vox Fader",
            AutomationTarget::Fader(DliveTarget::Input(12)),
        );
        l1.upsert_breakpoint(AutomationBreakpoint {
            frame: 0,
            value: -24.0,
            curve: InterpolationCurve::Step,
        });
        l1.upsert_breakpoint(AutomationBreakpoint {
            frame: 1_500,
            value: -4.5,
            curve: InterpolationCurve::Smooth,
        });
        l1.upsert_breakpoint(AutomationBreakpoint {
            frame: 3_000,
            value: 0.0,
            curve: InterpolationCurve::Linear,
        });
        l1.upsert_breakpoint(AutomationBreakpoint {
            frame: 4_500,
            value: -2.0,
            curve: InterpolationCurve::Linear,
        });
        let _ = proj.try_add_lane(l1);

        let mut l2 = AutomationLane::new(
            2,
            "DCA 1 Drums Fader",
            AutomationTarget::Fader(DliveTarget::Dca(1)),
        );
        l2.upsert_breakpoint(AutomationBreakpoint {
            frame: 0,
            value: -18.0,
            curve: InterpolationCurve::Linear,
        });
        l2.upsert_breakpoint(AutomationBreakpoint {
            frame: 1_500,
            value: -1.5,
            curve: InterpolationCurve::Linear,
        });
        l2.upsert_breakpoint(AutomationBreakpoint {
            frame: 3_000,
            value: 0.0,
            curve: InterpolationCurve::Linear,
        });
        let _ = proj.try_add_lane(l2);

        let mut l3 = AutomationLane::new(
            3,
            "CH 5 Kick HPF",
            AutomationTarget::HpfFreq(DliveTarget::Input(5)),
        );
        l3.upsert_breakpoint(AutomationBreakpoint {
            frame: 0,
            value: 45.0,
            curve: InterpolationCurve::Step,
        });
        l3.upsert_breakpoint(AutomationBreakpoint {
            frame: 3_000,
            value: 35.0,
            curve: InterpolationCurve::Linear,
        });
        let _ = proj.try_add_lane(l3);

        self.project = proj;
        self.playhead_frame = 1_808; // 00:01:12:08 @ 25 fps
        self.selected_cue_idx = Some(1);
        self.generator_tc = Timecode::from_total_frames(self.playhead_frame, TimecodeRate::Fps25);
        self.ref_audio_name = Some("Show Mix.wav".to_string());
        self.ref_duration_secs = 240.0;

        // Synthetic reference waveform via combine-wave::overview + peaks
        let mut stereo = Vec::with_capacity(48_000 * 2);
        for i in 0..48_000 {
            let t = i as f32 / 48_000.0;
            let burst = if t < 0.25 { 0.18 } else if t < 0.65 { 0.72 } else { 0.52 };
            let s = (2.0 * std::f32::consts::PI * (110.0 + 300.0 * t) * t).sin() * burst;
            stereo.push(s);
            stereo.push(s);
        }
        let ov = overview(48_000, &stereo);
        self.ref_wave_peaks = peaks(&ov, 240);
        self.ref_wave_colors = (0..self.ref_wave_peaks.len())
            .map(|c| {
                let idx = (c * ov.len()) / self.ref_wave_peaks.len().max(1);
                let col = ov.get(idx).copied().unwrap_or([0.2, 0.3, 0.5, 0.0, 0.0, 0.0]);
                color_for_mode(WaveColorMode::Spectrum, col[0], col[1], col[2])
            })
            .collect();

        // Sync live_console with chase state at playhead so status shows "Chase on - console matches".
        let desired = self.project.chase_state_at(self.playhead_frame);
        if let Ok(mut g) = self.live_console.lock() {
            *g = desired;
        }

        // Seed LTC telemetry via short synthetic LTC buffer.
        let mut enc = LtcEncoder::new(48_000, self.generator_tc);
        let mut ltc_audio = Vec::new();
        enc.encode_frames(5, &mut ltc_audio);
        self.ltc_decoder.process_samples(&ltc_audio);

        // Seed console-language MIDI monitor examples.
        let demo_msgs = [
            DliveMessage::SceneRecall { scene_number: 14 },
            DliveMessage::Fader {
                target: DliveTarget::Input(12),
                level_db: -4.5,
            },
            DliveMessage::Mute {
                target: DliveTarget::Input(12),
                muted: false,
            },
            DliveMessage::Fader {
                target: DliveTarget::Dca(1),
                level_db: -1.5,
            },
        ];
        for msg in &demo_msgs {
            if let Ok(raw) = encode_dlive_message(msg, 0) {
                self.bridge
                    .push_log(MidiDirection::Tx, format_console_event(msg), &raw);
            }
        }

        // Seed Pilot-Tone hardware-less failover switcher & Stage Link performer monitor for demo mode.
        self.pilot_failover.config.enabled = true;
        self.pilot_failover.state.armed = true;
        self.pilot_failover.state.had_tone_lock = true;
        self.pilot_failover.state.tone_present = true;
        self.pilot_failover.state.active_source = FailoverSource::Main;
        self.pilot_failover.state.last_event = "Pilot tone locked @ 1 kHz (MAIN healthy)".into();

        self.stage_link.demo_seeded = true;
        self.stage_link.performers = vec![
            StageLinkPerformerStrip {
                id: "SL-A1".into(),
                name: "Booth 1 (DECKS Core)".into(),
                role: "Master".into(),
                bpm: 126.0,
                phase: 1.42,
                drift_ppm: 0.0,
                jitter_us: 48.0,
                peak_level: 0.74,
                playing: true,
                online: true,
            },
            StageLinkPerformerStrip {
                id: "SL-B2".into(),
                name: "Performer B (Booth 2)".into(),
                role: "DJ".into(),
                bpm: 126.0,
                phase: 1.43,
                drift_ppm: 1.2,
                jitter_us: 92.0,
                peak_level: 0.58,
                playing: true,
                online: true,
            },
            StageLinkPerformerStrip {
                id: "SL-S3".into(),
                name: "Combine Synth Rig".into(),
                role: "DJ".into(),
                bpm: 126.0,
                phase: 1.41,
                drift_ppm: -0.6,
                jitter_us: 64.0,
                peak_level: 0.51,
                playing: true,
                online: true,
            },
            StageLinkPerformerStrip {
                id: "SL-FOH".into(),
                name: "Combine Console FOH".into(),
                role: "Watch".into(),
                bpm: 126.0,
                phase: 1.42,
                drift_ppm: 0.2,
                jitter_us: 55.0,
                peak_level: 0.78,
                playing: true,
                online: true,
            },
        ];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foh_io::read_wav_info;
    use combine_engine::show_automation::ShowMode;
    use combine_engine::timecode::encode_mtc_quarter_frames;
    use std::fs;
    use std::net::TcpListener;

    #[test]
    fn dlive_tcp_bridge_loopback_sends_conform_and_parses_rx_in_console_language() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server_thread = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));

            // Receive Conform Console MIDI bytes from client.
            let mut rx_buf = [0u8; 256];
            let mut total_rx = Vec::new();
            let mut parser = DliveMidiParser::new(0);
            let mut decoded = Vec::new();
            for _ in 0..20 {
                match sock.read(&mut rx_buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        total_rx.extend_from_slice(&rx_buf[..n]);
                        decoded.extend(parser.feed(&rx_buf[..n]));
                        if decoded.len() >= 2 {
                            break;
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }

            // Reply from console surface: DCA 3 -> 0.0 dB, Scene 18 Recalled.
            let reply1 = encode_dlive_message(
                &DliveMessage::Fader {
                    target: DliveTarget::Dca(3),
                    level_db: 0.0,
                },
                0,
            )
            .unwrap();
            let reply2 = encode_dlive_message(&DliveMessage::SceneRecall { scene_number: 18 }, 0)
                .unwrap();
            sock.write_all(&reply1).unwrap();
            sock.write_all(&reply2).unwrap();
            sock.flush().unwrap();
            decoded
        });

        let mut ctrl = ShowControlEngine::new();
        ctrl.bridge.config.combine_link_pipe.clear();
        ctrl.bridge.config.ip = addr.ip().to_string();
        ctrl.bridge.config.port = addr.port();
        ctrl.bridge.config.auto_reconnect = false;
        ctrl.bridge.start().unwrap();

        for _ in 0..60 {
            if ctrl.bridge.status().connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(ctrl.bridge.status().connected);

        // Program a cue & lane, then Conform Console over TCP loopback.
        ctrl.project
            .try_add_cue(CueEvent {
                id: 1,
                frame: 0,
                name: "Scene 14".into(),
                kind: CueKind::Scene { scene_number: 14 },
                enabled: true,
            })
            .unwrap();
        let mut lane = AutomationLane::new(
            1,
            "CH 12 Vox",
            AutomationTarget::Fader(DliveTarget::Input(12)),
        );
        lane.upsert_breakpoint(AutomationBreakpoint {
            frame: 0,
            value: -4.5,
            curve: InterpolationCurve::Linear,
        });
        ctrl.project.try_add_lane(lane).unwrap();

        let sent = ctrl.conform_console();
        assert_eq!(sent.len(), 2);

        for _ in 0..80 {
            if ctrl.bridge.status().rx_count >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        let server_decoded = server_thread.join().unwrap();
        assert!(server_decoded.contains(&DliveMessage::SceneRecall { scene_number: 14 }));
        assert!(server_decoded.contains(&DliveMessage::Fader {
            target: DliveTarget::Input(12),
            level_db: -4.5,
        }));

        let logs = ctrl.bridge.log_entries();
        assert!(logs.iter().any(|e| e.direction == MidiDirection::Tx && e.text.contains("CH 12 Fader -> -4.5 dB")));
        assert!(logs.iter().any(|e| e.direction == MidiDirection::Rx && e.text.contains("DCA 3 Fader -> 0.0 dB")));
        assert!(logs.iter().any(|e| e.direction == MidiDirection::Rx && e.text.contains("Scene 018 Recalled")));

        let live = ctrl.live_console.lock().unwrap().clone();
        assert_eq!(live.active_scene, Some(18));
        assert_eq!(live.faders.get(&DliveTarget::Dca(3)), Some(&0.0));

        ctrl.bridge.stop();
    }

    #[test]
    fn chase_conform_panic_and_ltc_mtc_roundtrip() {
        let mut ctrl = ShowControlEngine::new();
        ctrl.populate_demo_show();
        ctrl.project.set_mode(ShowMode::Show);

        // Moving playhead emits minimal automation changes.
        let cmds = ctrl.step_to_frame(3_000);
        assert!(!cmds.is_empty());
        assert!(ctrl.is_console_conformed());

        // Panic unlocks ShowMode::Edit and disarms lanes.
        let _ = ctrl.trigger_panic();
        assert_eq!(ctrl.project.mode, ShowMode::Edit);
        assert!(ctrl.project.lanes.iter().all(|l| !l.armed));

        // LTC audio decode drives timecode readout.
        let target_tc = Timecode::new(2, 10, 5, 12, TimecodeRate::Fps25).unwrap();
        let mut enc = LtcEncoder::new(48_000, target_tc);
        let mut audio = Vec::new();
        enc.encode_frames(6, &mut audio);
        ctrl.tc_mode = TimecodeToolMode::Read;
        ctrl.tc_source = TimecodeInputSource::LtcAudio;
        let mut last = None;
        for chunk in audio.chunks(256) {
            if let Some(tc) = ctrl.feed_ltc_audio(chunk) {
                last = Some(tc);
            }
        }
        assert!(last.is_some());
        assert_eq!(ctrl.ltc_telemetry().detected_rate, Some(TimecodeRate::Fps25));

        // MTC quarter-frame decode updates timecode.
        ctrl.tc_source = TimecodeInputSource::MtcMidi;
        let mtc_tc = Timecode::new(3, 15, 22, 8, TimecodeRate::Fps25).unwrap();
        let qf = encode_mtc_quarter_frames(mtc_tc);
        let mut mtc_out = None;
        for m in qf {
            mtc_out = ctrl.feed_mtc_quarter_frame(m);
        }
        assert_eq!(mtc_out, Some(mtc_tc));
        assert_eq!(ctrl.current_timecode(), mtc_tc);

        // Render LTC to 24-bit mono WAV in scratch dir.
        let dir = std::env::temp_dir().join(format!("console-ltc-wav-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("ltc-master.wav");
        let samples = ShowControlEngine::render_ltc_to_wav(&wav_path, 48_000, target_tc, 10).unwrap();
        assert!(samples > 0);
        let info = read_wav_info(&wav_path).unwrap();
        assert_eq!(info.sample_rate, 48_000);
        assert_eq!(info.channels, 1);
        assert_eq!(info.bits_per_sample, 24);
        assert!(ctrl.load_reference_audio(&wav_path).is_ok());
        assert_eq!(ctrl.ref_wave_peaks.len(), 240);
        let _ = fs::remove_dir_all(&dir);

        // Combine Link absent pipe probe gracefully returns false.
        assert!(!probe_combine_link_pipe(r"\\.\pipe\combine-link-nonexistent-test"));
    }

    #[cfg(windows)]
    #[test]
    fn link_midi_pipe_client_roundtrip_tx_rx_and_tlt_ptt_badges() {
        use std::ffi::c_void;
        use std::io::{BufRead, BufReader};
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::io::FromRawHandle;

        const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
        const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
        const PIPE_WAIT: u32 = 0x0000_0000;
        const INVALID_HANDLE: isize = -1;

        unsafe extern "system" {
            fn CreateNamedPipeW(
                name: *const u16,
                open_mode: u32,
                pipe_mode: u32,
                max_instances: u32,
                out_buf: u32,
                in_buf: u32,
                default_timeout: u32,
                sec_attrs: *mut c_void,
            ) -> *mut c_void;
            fn ConnectNamedPipe(pipe: *mut c_void, overlapped: *mut c_void) -> i32;
            fn CloseHandle(h: *mut c_void) -> i32;
        }

        let pipe_name = format!(r"\\.\pipe\combine-link-midi-test-{}", std::process::id());
        let wname: Vec<u16> = std::ffi::OsStr::new(&pipe_name)
            .encode_wide()
            .chain(Some(0))
            .collect();

        let raw_h = unsafe {
            CreateNamedPipeW(
                wname.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_WAIT,
                2,
                65_536,
                65_536,
                0,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(raw_h as isize, INVALID_HANDLE);
        let h_val = raw_h as usize;

        let server_thread = std::thread::spawn(move || {
            let h = h_val as *mut c_void;
            let connected = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) };
            if connected == 0 {
                let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                if err != 535 {
                    unsafe { CloseHandle(h) };
                    panic!("ConnectNamedPipe failed: {err}");
                }
            }
            let server_file = unsafe { File::from_raw_handle(h) };
            let mut writer = server_file.try_clone().unwrap();
            let mut reader = BufReader::new(server_file);

            // Read dlive_tx and companion_press JSON lines from Console.
            let mut line1 = String::new();
            let mut line2 = String::new();
            reader.read_line(&mut line1).unwrap();
            reader.read_line(&mut line2).unwrap();

            // Send RX dLive MIDI event (Scene 025 Recalled) + TLT/PTT badges back to Console.
            let rx_midi = encode_dlive_message(&DliveMessage::SceneRecall { scene_number: 25 }, 0)
                .unwrap();
            let rx_json = serde_json::json!({
                "op": "dlive_rx",
                "midi_bytes": rx_midi,
            });
            let tlt_json = serde_json::json!({ "op": "tlt_state", "active": true });
            let ptt_json = serde_json::json!({ "op": "ptt_state", "active": true, "failover": false });
            let badges_json = serde_json::json!({
                "op": "badges",
                "companion_connected": true,
                "last_key": "Scene 014"
            });

            let chase_json = serde_json::json!({
                "op": "companion_action",
                "target": "console",
                "action": "console_chase",
            });

            writeln!(writer, "{rx_json}").unwrap();
            writeln!(writer, "{tlt_json}").unwrap();
            writeln!(writer, "{ptt_json}").unwrap();
            writeln!(writer, "{badges_json}").unwrap();
            writeln!(writer, "{chase_json}").unwrap();
            writer.flush().unwrap();

            let mut line3 = String::new();
            let _ = reader.read_line(&mut line3);
            std::thread::sleep(Duration::from_millis(250));
            (line1, line2, line3)
        });

        unsafe {
            std::env::set_var(ENV_COMBINE_LINK_MIDI_PIPE, &pipe_name);
        }
        let mut ctrl = ShowControlEngine::new();
        unsafe {
            std::env::remove_var(ENV_COMBINE_LINK_MIDI_PIPE);
        }
        assert_eq!(ctrl.bridge.config.combine_link_pipe, pipe_name);

        ctrl.bridge.start().unwrap();
        for _ in 0..60 {
            let st = ctrl.bridge.status();
            if st.connected && st.transport == BridgeTransportMode::CombineLinkPipe {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let st = ctrl.bridge.status();
        assert!(st.connected);
        assert_eq!(st.transport, BridgeTransportMode::CombineLinkPipe);

        ctrl.bridge
            .send_message(&DliveMessage::Fader {
                target: DliveTarget::Input(12),
                level_db: -4.5,
            })
            .unwrap();
        ctrl.bridge
            .send_companion_press(1, 0, 2, "Scene 014")
            .unwrap();

        for _ in 0..80 {
            let cur = ctrl.bridge.status();
            if cur.rx_count >= 2 && cur.tlt_active && cur.ptt_active && cur.companion_connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let initial_chase = ctrl.chase_enabled;
        ctrl.poll_link_companion_actions();
        assert_eq!(ctrl.chase_enabled, !initial_chase);

        let final_st = ctrl.bridge.status();
        assert!(final_st.tlt_active);
        assert!(final_st.ptt_active);
        assert!(!final_st.ptt_failover);
        assert!(final_st.companion_connected);
        assert_eq!(final_st.last_companion_key.as_deref(), Some("console_chase"));
        assert_eq!(ctrl.live_console.lock().unwrap().active_scene, Some(25));

        let (tx1, tx2, tx3) = server_thread.join().unwrap();
        let v1: Value = serde_json::from_str(tx1.trim()).unwrap();
        let v2: Value = serde_json::from_str(tx2.trim()).unwrap();
        let v3: Value = serde_json::from_str(tx3.trim()).unwrap();
        assert_eq!(v1["op"], "dlive_tx");
        assert_eq!(v2["op"], "companion_press");
        assert_eq!(v2["key"], "Scene 014");
        assert_eq!(v3["op"], "console_state");
        assert_eq!(v3["chase"], ctrl.chase_enabled);

        ctrl.bridge.stop();
    }

    #[test]
    fn x32_osc_udp_bridge_and_live_mock_audio_ltc_chase_roundtrip() {
        use std::net::UdpSocket;

        // 1. Live mock ConsoleAudioEngine -> ShowControlEngine::tick_live_ltc_chase drives automation.
        let mut audio = crate::audio_io::ConsoleAudioEngine::default();
        audio.config.ltc_input_channel = Some(5);
        audio.enable_mock_mode(8, 48_000);

        let mut ctrl = ShowControlEngine::default();
        ctrl.populate_demo_show();
        ctrl.tc_mode = TimecodeToolMode::Read;
        ctrl.tc_source = TimecodeInputSource::LtcAudio;
        ctrl.chase_enabled = true;

        let target_tc = Timecode::new(0, 1, 20, 0, TimecodeRate::Fps25).unwrap();
        let mut enc = LtcEncoder::new(48_000, target_tc);
        let mut mono = Vec::new();
        enc.encode_frames(6, &mut mono);
        let mut interleaved = vec![0.0f32; mono.len() * 8];
        for (i, &s) in mono.iter().enumerate() {
            interleaved[i * 8 + 5] = s;
        }
        let mut decoded_tc = None;
        for chunk in interleaved.chunks(256 * 8) {
            audio.inject_mock_input_interleaved(chunk, 8);
            if let Some(tc) = ctrl.tick_live_ltc_chase(&mut audio) {
                decoded_tc = Some(tc);
            }
        }
        assert!(decoded_tc.is_some());
        assert!(ctrl.playhead_frame >= target_tc.to_total_frames());

        // 2. X32/M32 OSC UDP bridge loopback TX & RX.
        let osc_rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        osc_rx
            .set_read_timeout(Some(Duration::from_millis(600)))
            .unwrap();
        let port = osc_rx.local_addr().unwrap().port();

        ctrl.bridge.config.combine_link_pipe = r"\\.\pipe\combine-link-nonexistent-x32".into();
        ctrl.bridge.config.set_protocol(ConsoleProtocol::OscX32M32);
        ctrl.bridge.config.ip = "127.0.0.1".into();
        ctrl.bridge.config.port = port;
        ctrl.bridge.config.auto_reconnect = false;
        ctrl.bridge.start().unwrap();

        for _ in 0..50 {
            if ctrl.bridge.status().connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ctrl.bridge.status().connected);

        let tx_msg = DliveMessage::Fader {
            target: DliveTarget::Input(12),
            level_db: -4.5,
        };
        ctrl.bridge.send_message(&tx_msg).unwrap();

        let mut buf = [0u8; 512];
        let (n, peer) = osc_rx.recv_from(&mut buf).unwrap();
        let parsed = decode_console_packets(ConsoleProtocol::OscX32M32, &buf[..n], 0);
        assert_eq!(parsed.len(), 1);
        match parsed[0] {
            DliveMessage::Fader { target, level_db } => {
                assert_eq!(target, DliveTarget::Input(12));
                assert!((level_db - (-4.5)).abs() < 0.05);
            }
            ref other => panic!("unexpected parsed OSC message: {other:?}"),
        }

        // Send OSC scene recall back from mixer -> Console updates active_scene.
        let ack_pkt = encode_console_packet(
            ConsoleProtocol::OscX32M32,
            &DliveMessage::SceneRecall { scene_number: 33 },
            0,
        )
        .unwrap();
        osc_rx.send_to(&ack_pkt, peer).unwrap();
        for _ in 0..50 {
            if ctrl.live_console.lock().unwrap().active_scene == Some(33) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ctrl.live_console.lock().unwrap().active_scene, Some(33));
        ctrl.bridge.stop();
    }

    #[test]
    fn pilot_tone_hardwareless_failover_and_stage_link_clnk_beacon_work() {
        // 1. Pilot-Tone dropout triggers backup scene + primary mute / backup unmute after holdoff.
        let mut ctrl = ShowControlEngine::new();
        ctrl.pilot_failover.config.enabled = true;
        ctrl.pilot_failover.config.holdoff_ms = 200;
        ctrl.pilot_failover.config.backup_scene = 99;

        assert!(ctrl.evaluate_pilot_tone(true, 1_000).is_empty());
        assert!(ctrl.evaluate_pilot_tone(false, 1_050).is_empty());
        assert!(ctrl.evaluate_pilot_tone(false, 1_150).is_empty());
        let cmds = ctrl.evaluate_pilot_tone(false, 1_300);
        assert_eq!(cmds.len(), 3);
        assert_eq!(cmds[0], DliveMessage::SceneRecall { scene_number: 99 });
        assert_eq!(ctrl.pilot_failover.state.active_source, FailoverSource::Backup);
        assert_eq!(ctrl.pilot_failover.state.failover_count, 1);

        let reset_cmds = ctrl.reset_pilot_to_main();
        assert_eq!(reset_cmds[0], DliveMessage::SceneRecall { scene_number: 14 });
        assert_eq!(ctrl.pilot_failover.state.active_source, FailoverSource::Main);

        // 2. Stage Link Monitor decodes real 72-byte CLNK UDP beacon on loopback.
        let mut mon = StageLinkMonitor::new();
        mon.listen_addr = "127.0.0.1:0".into();
        mon.set_enabled(true);
        let addr = mon.local_addr().unwrap();

        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut pkt = [0u8; 72];
        pkt[0..4].copy_from_slice(b"CLNK");
        pkt[4] = 1; // version
        pkt[5] = 1; // DJ
        pkt[6] = 1; // playing
        pkt[16..24].copy_from_slice(&0xABCDu64.to_le_bytes());
        pkt[40..48].copy_from_slice(&128.0f64.to_le_bytes());
        pkt[56..64].copy_from_slice(&2.25f64.to_le_bytes());
        tx.send_to(&pkt, addr).unwrap();

        let snap = crate::telemetry::TelemetrySnapshot::default();
        for _ in 0..20 {
            mon.poll(&snap);
            if mon.packets_rx > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(mon.packets_rx, 1);
        assert_eq!(mon.performers.len(), 1);
        assert_eq!(mon.performers[0].role, "DJ");
        assert!((mon.performers[0].bpm - 128.0).abs() < 1e-6);
        assert!((mon.performers[0].phase - 2.25).abs() < 1e-6);
    }

    #[test]
    fn trigger_next_cue_advances_through_upcoming_cues() {
        let mut ctrl = ShowControlEngine::new();
        ctrl.populate_demo_show();
        // Demo playhead starts at 1_808; next upcoming cue is index 3 ("FX 1 Throw +4 dB" @ 2_850).
        let (idx, next) = ctrl.next_cue().expect("next cue after 1_808");
        assert_eq!(idx, 3);
        assert_eq!(next.frame, 2_850);

        assert!(ctrl.trigger_next_cue().is_some());
        assert_eq!(ctrl.playhead_frame, 2_850);
        assert_eq!(ctrl.selected_cue_idx, Some(3));

        // Next cue is index 4 ("Scene 022 Encore" @ 4_500).
        assert!(ctrl.trigger_next_cue().is_some());
        assert_eq!(ctrl.playhead_frame, 4_500);
        assert_eq!(ctrl.selected_cue_idx, Some(4));

        // End of show: no further cues after 4_500.
        assert!(ctrl.next_cue().is_none());
        assert!(ctrl.trigger_next_cue().is_none());
    }
}
