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
use combine_api::plugin_host::{ParameterId, ParameterValue, PluginId};
use combine_api::trellis::BeatTick;

use crate::deck_dsp::{DeckKind, SynthWaveform};
use crate::drum_fill::DrumFillEngine;
use crate::graph::{DeckBusRoute, EngineGraph};
use crate::json_lite::JsonValue;
use crate::master_bus::MasterBus;
use crate::perf_capture::{PerfAudioSource, PerfCaptureRecorder, PerfEventKind};
use crate::plugin_runtime::DeckInsertBank;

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
    SetDeckKind { deck: usize, kind: DeckKind },
    SetDeckRoute { deck: usize, route: DeckBusRoute },
    SetDeckEq { deck: usize, low: f32, mid: f32, high: f32 },
    SetDeckFilter { deck: usize, value: f32 },
    SetDeckGain { deck: usize, value: f32 },
    SetStemMute { deck: usize, stem: u8, muted: bool },
    DrumFill {
        density: Option<f32>,
        toggle_buildup: bool,
        cancel_buildup: bool,
        trigger_crash: bool,
    },
    SynthNote { deck: usize, note: u8, velocity: f32, on: bool },
    SynthPatch {
        deck: usize,
        waveform: SynthWaveform,
        cutoff: f32,
        fm_amount: f32,
    },
    PerfCaptureControl {
        start: bool,
        stop: bool,
        clear: bool,
        session_id: Option<String>,
    },
    PluginParam {
        deck: usize,
        plugin_id: u64,
        param_id: u32,
        value: f32,
        ramp_samples: u32,
    },
}

/// Headless engine state served by [`EngineService`] without any UI dependencies.
pub struct EngineServiceState {
    pub epoch: u32,
    pub sample_rate: f32,
    pub master_bpm: f32,
    pub gig_mode: bool,
    pub active_decks: u8,
    pub frame_cursor: u64,
    pub beat_pos: f64,
    pub decks: [ConsoleDeckState; 8],
    pub deck_faders: [f32; 8],
    pub graph: EngineGraph,
    pub drum_fill: DrumFillEngine,
    pub inserts: DeckInsertBank,
    pub perf_capture: PerfCaptureRecorder,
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
            .field("frame_cursor", &self.frame_cursor)
            .field("beat_pos", &self.beat_pos)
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
        Self::with_sample_rate(master_bpm, 48_000.0)
    }

    pub fn with_sample_rate(master_bpm: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let bpm = master_bpm.clamp(20.0, 300.0);
        let mut graph = EngineGraph::with_active_decks(sr, 4);
        graph.master_bpm = bpm;
        Self {
            epoch: 1,
            sample_rate: sr,
            master_bpm: bpm,
            gig_mode: false,
            active_decks: 4,
            frame_cursor: 0,
            beat_pos: 0.0,
            decks: [ConsoleDeckState::default(); 8],
            deck_faders: [1.0; 8],
            graph,
            drum_fill: DrumFillEngine::new(sr, bpm),
            inserts: DeckInsertBank::new(sr as u32, 512),
            perf_capture: PerfCaptureRecorder::new(sr as u32, 512, 4),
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

    #[inline]
    pub fn current_beat_tick(&self) -> BeatTick {
        BeatTick((self.beat_pos * BeatTick::TICKS_PER_BEAT as f64).round() as i64)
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

    /// Render one headless stereo audio block across all active `DeckKind::{Track, LiveInput, StemRemix, Synth}`
    /// decks (`A..H`), [`DeckInsertBank`] plugin slots, [`DrumFillEngine`], and [`MasterBus`],
    /// advancing `frame_cursor` and `beat_pos` deterministically.
    pub fn process_audio_block(
        &mut self,
        source: &mut dyn PerfAudioSource,
        master_l: &mut [f32],
        master_r: &mut [f32],
        cue_l: &mut [f32],
        cue_r: &mut [f32],
    ) {
        let frames = master_l.len().min(master_r.len()).min(cue_l.len()).min(cue_r.len());
        if frames == 0 {
            return;
        }
        let n_decks = (self.active_decks as usize).clamp(4, 8);
        let mut bufs_l: Vec<Vec<f32>> = vec![vec![0.0f32; frames]; n_decks];
        let mut bufs_r: Vec<Vec<f32>> = vec![vec![0.0f32; frames]; n_decks];

        for d in 0..n_decks {
            let kind = self.graph.deck(d).map(|dk| dk.kind).unwrap_or(DeckKind::Track);
            let playing = self.decks[d].playing;
            match kind {
                DeckKind::Synth => {
                    // Synth rendering is driven inside EngineGraph::process_multi_deck_block_with_inserts.
                }
                DeckKind::Track | DeckKind::LiveInput | DeckKind::StemRemix => {
                    if playing || kind == DeckKind::LiveInput {
                        source.render_deck_block(
                            d as u8,
                            self.frame_cursor,
                            self.frame_cursor,
                            &mut bufs_l[d],
                            &mut bufs_r[d],
                        );
                    }
                }
            }
        }

        let mut slice_l: Vec<&mut [f32]> = bufs_l.iter_mut().map(|v| v.as_mut_slice()).collect();
        let mut slice_r: Vec<&mut [f32]> = bufs_r.iter_mut().map(|v| v.as_mut_slice()).collect();

        let beat_start = self.beat_pos;
        self.graph.process_multi_deck_block_with_inserts(
            &mut slice_l,
            &mut slice_r,
            &mut master_l[..frames],
            &mut master_r[..frames],
            &mut cue_l[..frames],
            &mut cue_r[..frames],
            None,
            None,
            Some(&mut self.inserts),
            Some(&mut self.drum_fill),
            beat_start,
            0,
            1_000_000,
        );

        self.master_bus
            .process_block(&mut master_l[..frames], &mut master_r[..frames]);

        for d in 0..n_decks {
            if let Some(dk) = self.graph.deck(d) {
                self.decks[d].level_peak = dk.peak_level;
                self.decks[d].bpm = self.master_bpm;
            }
        }

        self.frame_cursor = self.frame_cursor.saturating_add(frames as u64);
        let beats_per_sample =
            (self.master_bpm.max(20.0) as f64) / (60.0 * self.sample_rate.max(8_000.0) as f64);
        self.beat_pos += frames as f64 * beats_per_sample;
    }

    pub fn apply_action(&mut self, action: DoorAction) -> Result<(), DoorErrorCode> {
        let tick = self.current_beat_tick();
        let frame = self.frame_cursor;
        match &action {
            DoorAction::MasterControl(cmd) => {
                self.master_bus.apply_control(*cmd);
                let avg_eq = (cmd.eq_lo + cmd.eq_mid + cmd.eq_hi) / 3.0;
                self.perf_capture
                    .record_at(frame, tick, 255, PerfEventKind::MasterGain { value: avg_eq });
            }
            DoorAction::DeckFader { deck, value } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                let v = value.clamp(0.0, 1.0);
                self.deck_faders[*deck] = v;
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.fader = v;
                }
                self.perf_capture
                    .record_at(frame, tick, *deck as u8, PerfEventKind::Fader { value: v });
            }
            DoorAction::DeckCue { deck, active } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.decks[*deck].cue_active = *active;
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.cue = *active;
                }
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::Cue {
                        active: *active,
                        cue_frame: frame,
                    },
                );
            }
            DoorAction::PlayToggle { deck } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                let next = !self.decks[*deck].playing;
                self.decks[*deck].playing = next;
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::PlayState { playing: next },
                );
            }
            DoorAction::SetMasterBpm { bpm } => {
                if !bpm.is_finite() || !(20.0..=300.0).contains(bpm) {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.master_bpm = *bpm;
                self.graph.master_bpm = *bpm;
                self.drum_fill.grid.bpm = *bpm;
            }
            DoorAction::SetActiveDecks { count } => {
                if !(4..=8).contains(count) {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.active_decks = *count;
                self.graph.set_active_decks(*count);
                self.perf_capture.script.active_decks = *count;
            }
            DoorAction::SetDeckKind { deck, kind } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.graph
                    .set_deck_kind(*deck, *kind)
                    .map_err(|_| DoorErrorCode::InvalidRequest)?;
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::DeckKindChange { kind: *kind },
                );
            }
            DoorAction::SetDeckRoute { deck, route } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.graph
                    .set_deck_route(*deck, *route)
                    .map_err(|_| DoorErrorCode::InvalidRequest)?;
            }
            DoorAction::SetDeckEq {
                deck,
                low,
                mid,
                high,
            } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.eq_low = low.clamp(0.0, 2.0);
                    dk.eq_mid = mid.clamp(0.0, 2.0);
                    dk.eq_high = high.clamp(0.0, 2.0);
                }
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::Eq {
                        low: *low,
                        mid: *mid,
                        high: *high,
                    },
                );
            }
            DoorAction::SetDeckFilter { deck, value } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                let v = value.clamp(0.0, 1.0);
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.filter = v;
                }
                self.perf_capture
                    .record_at(frame, tick, *deck as u8, PerfEventKind::Filter { value: v });
            }
            DoorAction::SetDeckGain { deck, value } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                let v = value.clamp(0.0, 4.0);
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.gain = v;
                }
                self.perf_capture
                    .record_at(frame, tick, *deck as u8, PerfEventKind::Gain { value: v });
            }
            DoorAction::SetStemMute { deck, stem, muted } => {
                if *deck >= self.active_decks as usize || *stem >= 4 {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.stem_mutes[*stem as usize] = *muted;
                }
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::StemMute {
                        stem_idx: *stem,
                        muted: *muted,
                    },
                );
            }
            DoorAction::DrumFill {
                density,
                toggle_buildup,
                cancel_buildup,
                trigger_crash,
            } => {
                if let Some(d) = density {
                    if !d.is_finite() {
                        return Err(DoorErrorCode::InvalidRequest);
                    }
                    self.drum_fill.fill_density = d.clamp(0.0, 1.0);
                }
                if *cancel_buildup {
                    self.drum_fill.cancel_buildup();
                } else if *toggle_buildup {
                    self.drum_fill.toggle_buildup(self.beat_pos);
                }
                if *trigger_crash {
                    self.drum_fill.crash.trigger(self.drum_fill.crash_preset);
                    self.drum_fill.crashes_triggered += 1;
                }
                self.perf_capture.record_at(
                    frame,
                    tick,
                    255,
                    PerfEventKind::DrumFill {
                        density: *density,
                        toggle_buildup: *toggle_buildup,
                        cancel_buildup: *cancel_buildup,
                        trigger_crash: *trigger_crash,
                    },
                );
            }
            DoorAction::SynthNote {
                deck,
                note,
                velocity,
                on,
            } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.kind = DeckKind::Synth;
                    if *on {
                        dk.synth.note_on(*note, *velocity);
                    } else {
                        dk.synth.note_off();
                    }
                }
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::SynthNote {
                        note: *note,
                        velocity: *velocity,
                        on: *on,
                    },
                );
            }
            DoorAction::SynthPatch {
                deck,
                waveform,
                cutoff,
                fm_amount,
            } => {
                if *deck >= self.active_decks as usize {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                if let Some(dk) = self.graph.deck_mut(*deck) {
                    dk.kind = DeckKind::Synth;
                    dk.synth.waveform = *waveform;
                    dk.synth.cutoff = cutoff.clamp(0.03, 1.0);
                    dk.synth.fm_amount = fm_amount.clamp(0.0, 2.0);
                }
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::SynthPatch {
                        waveform: *waveform,
                        cutoff: *cutoff,
                        fm_amount: *fm_amount,
                    },
                );
            }
            DoorAction::PerfCaptureControl {
                start,
                stop,
                clear,
                session_id,
            } => {
                if *clear {
                    self.perf_capture.clear();
                }
                if *start {
                    self.perf_capture
                        .start(session_id.as_deref(), self.active_decks);
                } else if *stop {
                    self.perf_capture.stop();
                }
            }
            DoorAction::PluginParam {
                deck,
                plugin_id,
                param_id,
                value,
                ramp_samples,
            } => {
                if *deck >= self.active_decks as usize || !value.is_finite() {
                    return Err(DoorErrorCode::InvalidRequest);
                }
                self.inserts
                    .queue_deck_parameter(
                        *deck,
                        PluginId(*plugin_id),
                        ParameterId(*param_id),
                        ParameterValue(value.clamp(0.0, 1.0)),
                        *ramp_samples,
                    )
                    .map_err(|_| DoorErrorCode::InvalidRequest)?;
                self.perf_capture.record_at(
                    frame,
                    tick,
                    *deck as u8,
                    PerfEventKind::Param {
                        param_id: *param_id,
                        value: *value,
                    },
                );
            }
        }
        self.epoch = self.epoch.saturating_add(1);
        self.graph.epoch = self.epoch;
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
            [
                "master_bus",
                "deck_fader",
                "deck_cue",
                "play_toggle",
                "master_bpm",
                "active_decks",
                "deck_kind",
                "deck_route",
                "deck_eq",
                "deck_filter",
                "deck_gain",
                "stem_mute",
                "drum_fill",
                "synth_note",
                "synth_patch",
                "perf_capture",
                "plugin_param",
            ]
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
        "decks_detail" => {
            let mut arr = Vec::with_capacity(state.active_decks as usize);
            for d in 0..(state.active_decks as usize).min(8) {
                let mut obj = BTreeMap::new();
                let dk = state.graph.deck(d);
                obj.insert("deck".into(), JsonValue::Int(d as i64));
                obj.insert(
                    "kind".into(),
                    JsonValue::String(dk.map(|k| k.kind.label()).unwrap_or("Track").into()),
                );
                obj.insert("fader".into(), JsonValue::Float(state.deck_faders[d] as f64));
                obj.insert("playing".into(), JsonValue::Bool(state.decks[d].playing));
                obj.insert("cue_active".into(), JsonValue::Bool(state.decks[d].cue_active));
                obj.insert("level_peak".into(), JsonValue::Float(state.decks[d].level_peak as f64));
                obj.insert(
                    "insert_latency".into(),
                    JsonValue::Int(state.inserts.deck_latency_samples(d) as i64),
                );
                arr.push(JsonValue::Object(obj));
            }
            let mut m = BTreeMap::new();
            m.insert("active_decks".into(), JsonValue::Int(state.active_decks as i64));
            m.insert("fill_density".into(), JsonValue::Float(state.drum_fill.fill_density as f64));
            m.insert("crashes_triggered".into(), JsonValue::Int(state.drum_fill.crashes_triggered as i64));
            m.insert("decks".into(), JsonValue::Array(arr));
            Ok(JsonValue::Object(m))
        }
        "perf_capture" => {
            let mut m = BTreeMap::new();
            m.insert("active".into(), JsonValue::Bool(state.perf_capture.active));
            m.insert("session_id".into(), JsonValue::String(state.perf_capture.script.session_id.clone()));
            m.insert("event_count".into(), JsonValue::Int(state.perf_capture.script.events.len() as i64));
            m.insert("frame_cursor".into(), JsonValue::Int(state.frame_cursor as i64));
            m.insert("beat_tick".into(), JsonValue::Int(state.current_beat_tick().0));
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
        "deck_kind" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let kind_str = p.get("kind").and_then(JsonValue::as_str).ok_or(DoorErrorCode::InvalidRequest)?;
            let kind = DeckKind::from_label(kind_str).ok_or(DoorErrorCode::InvalidRequest)?;
            DoorAction::SetDeckKind { deck, kind }
        }
        "deck_route" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let route_str = p.get("route").and_then(JsonValue::as_str).ok_or(DoorErrorCode::InvalidRequest)?;
            let aux = p.get("aux").and_then(JsonValue::as_u64).unwrap_or(0) as u8;
            let route = match route_str.trim().to_ascii_lowercase().as_str() {
                "main" => DeckBusRoute::Main,
                "cue" | "cue_only" => DeckBusRoute::CueOnly,
                "aux" => DeckBusRoute::Aux(aux),
                "muted" => DeckBusRoute::Muted,
                _ => return Err(DoorErrorCode::InvalidRequest),
            };
            DoorAction::SetDeckRoute { deck, route }
        }
        "deck_eq" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let low = p.get("low").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32;
            let mid = p.get("mid").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32;
            let high = p.get("high").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32;
            DoorAction::SetDeckEq { deck, low, mid, high }
        }
        "deck_filter" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let value = p.get("value").and_then(JsonValue::as_f64).ok_or(DoorErrorCode::InvalidRequest)? as f32;
            DoorAction::SetDeckFilter { deck, value }
        }
        "deck_gain" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let value = p.get("value").and_then(JsonValue::as_f64).ok_or(DoorErrorCode::InvalidRequest)? as f32;
            DoorAction::SetDeckGain { deck, value }
        }
        "stem_mute" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let stem = p.get("stem").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as u8;
            let muted = p.get("muted").and_then(JsonValue::as_bool).ok_or(DoorErrorCode::InvalidRequest)?;
            DoorAction::SetStemMute { deck, stem, muted }
        }
        "drum_fill" => {
            let density = p.get("density").and_then(JsonValue::as_f64).map(|v| v as f32);
            let buildup = p.get("buildup").and_then(JsonValue::as_str).unwrap_or("none");
            let toggle_buildup = buildup.eq_ignore_ascii_case("toggle");
            let cancel_buildup = buildup.eq_ignore_ascii_case("cancel");
            let trigger_crash = p.get("crash").and_then(JsonValue::as_bool).unwrap_or(false);
            DoorAction::DrumFill {
                density,
                toggle_buildup,
                cancel_buildup,
                trigger_crash,
            }
        }
        "synth_note" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let note = p.get("note").and_then(JsonValue::as_u64).unwrap_or(60) as u8;
            let velocity = p.get("velocity").and_then(JsonValue::as_f64).unwrap_or(0.85) as f32;
            let on = p.get("on").and_then(JsonValue::as_bool).unwrap_or(true);
            DoorAction::SynthNote { deck, note, velocity, on }
        }
        "synth_patch" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let wf_str = p.get("waveform").and_then(JsonValue::as_str).unwrap_or("saw");
            let waveform = SynthWaveform::from_label(wf_str).ok_or(DoorErrorCode::InvalidRequest)?;
            let cutoff = p.get("cutoff").and_then(JsonValue::as_f64).unwrap_or(0.72) as f32;
            let fm_amount = p.get("fm_amount").and_then(JsonValue::as_f64).unwrap_or(0.15) as f32;
            DoorAction::SynthPatch { deck, waveform, cutoff, fm_amount }
        }
        "perf_capture" => {
            let action_str = p.get("action").and_then(JsonValue::as_str).ok_or(DoorErrorCode::InvalidRequest)?;
            let session_id = p.get("session_id").and_then(JsonValue::as_str).map(str::to_string);
            let clear = p.get("clear").and_then(JsonValue::as_bool).unwrap_or(false);
            match action_str.trim().to_ascii_lowercase().as_str() {
                "start" => DoorAction::PerfCaptureControl { start: true, stop: false, clear, session_id },
                "stop" => DoorAction::PerfCaptureControl { start: false, stop: true, clear, session_id },
                "clear" => DoorAction::PerfCaptureControl { start: false, stop: false, clear: true, session_id },
                _ => return Err(DoorErrorCode::InvalidRequest),
            }
        }
        "plugin_param" => {
            let deck = p.get("deck").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as usize;
            let plugin_id = p.get("plugin_id").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)?;
            let param_id = p.get("param_id").and_then(JsonValue::as_u64).ok_or(DoorErrorCode::InvalidRequest)? as u32;
            let value = p.get("value").and_then(JsonValue::as_f64).ok_or(DoorErrorCode::InvalidRequest)? as f32;
            let ramp_samples = p.get("ramp_samples").and_then(JsonValue::as_u64).unwrap_or(0) as u32;
            DoorAction::PluginParam { deck, plugin_id, param_id, value, ramp_samples }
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

    #[test]
    fn headless_service_wires_8_deck_hybrid_synth_drum_fill_and_perf_capture() {
        use crate::perf_capture::{MemoryTrackSource, OfflineRenderDriver};

        let mut svc = EngineService::new(124.0);
        let mut router = EngineDoorRouter::new(Scope::Admin);
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":1,"method":"Hello","params":{"scope":"control"}}"#,
            &mut svc.state,
        );

        // Enable 8 decks and start beat-stamped PerfCapture.
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":2,"method":"Do","params":{"target":"active_decks","count":8}}"#,
            &mut svc.state,
        );
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":3,"method":"Do","params":{"target":"perf_capture","action":"start","session_id":"live-8deck"}}"#,
            &mut svc.state,
        );

        // Configure Hybrid 8-deck types: Track(0), LiveInput(4), StemRemix(5), Synth(6).
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":4,"method":"Do","params":{"target":"deck_kind","deck":4,"kind":"LiveInput"}}"#,
            &mut svc.state,
        );
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":5,"method":"Do","params":{"target":"deck_kind","deck":5,"kind":"StemRemix"}}"#,
            &mut svc.state,
        );
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":6,"method":"Do","params":{"target":"deck_kind","deck":6,"kind":"Synth"}}"#,
            &mut svc.state,
        );
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":7,"method":"Do","params":{"target":"synth_patch","deck":6,"waveform":"saw","cutoff":0.8,"fm_amount":0.2}}"#,
            &mut svc.state,
        );
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":8,"method":"Do","params":{"target":"synth_note","deck":6,"note":57,"velocity":0.9,"on":true}}"#,
            &mut svc.state,
        );
        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":9,"method":"Do","params":{"target":"play_toggle","deck":0}}"#,
            &mut svc.state,
        );

        // Render 512 frames live, then trigger crash + record beat-stamped drum fill.
        let mut src = MemoryTrackSource::default();
        src.insert_deck(0, vec![0.2f32; 2048], vec![0.2f32; 2048]);
        let mut ml = vec![0.0f32; 512];
        let mut mr = vec![0.0f32; 512];
        let mut cl = vec![0.0f32; 512];
        let mut cr = vec![0.0f32; 512];
        svc.state.process_audio_block(&mut src, &mut ml, &mut mr, &mut cl, &mut cr);
        assert!(svc.state.frame_cursor == 512);
        assert!(svc.state.beat_pos > 0.0);

        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":10,"method":"Do","params":{"target":"drum_fill","density":0.0,"crash":true}}"#,
            &mut svc.state,
        );
        svc.state.process_audio_block(&mut src, &mut ml, &mut mr, &mut cl, &mut cr);
        let live_energy: f32 = ml.iter().map(|s| s * s).sum();
        assert!(live_energy > 0.05);

        let ask_pc = router
            .handle_request(
                r#"{"jsonrpc":"2.0","id":11,"method":"Ask","params":{"target":"perf_capture"}}"#,
                &mut svc.state,
            )
            .unwrap();
        let pc_val = JsonValue::parse(&ask_pc).unwrap();
        assert_eq!(pc_val.get("result").unwrap().get("active").unwrap().as_bool(), Some(true));
        assert!(pc_val.get("result").unwrap().get("event_count").unwrap().as_i64().unwrap() >= 7);

        let _ = router.handle_request(
            r#"{"jsonrpc":"2.0","id":12,"method":"Do","params":{"target":"perf_capture","action":"stop"}}"#,
            &mut svc.state,
        );
        let offline = OfflineRenderDriver::render(&svc.state.perf_capture.script, &mut src, 1024);
        assert!(offline.peak > 0.05);
    }
}
