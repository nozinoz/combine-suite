//! Headless `combine_engine::service::EngineServiceState` + `TcpDoorServer` bridge (`V2-061`).
//!
//! Provides:
//! - `EngineServiceBridge` for in-process GUI/audio and headless daemon loops.
//! - `--headless-service [bind_addr]` + `--headless-ticks <N>` daemon loop driving
//!   `EngineServiceState` + `TcpDoorServer` + `V2HybridAudio` + `MasterBus` + `V2EngineBridge`
//!   without opening an `eframe` window.
//! - `--attach-door <addr>` non-blocking JSON-RPC 2.0 client reusing `combine_engine::service`
//!   framing (`StreamDoorChannel` / `DoorTransport`).

use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use combine_api::console::{ConsoleDeckState, Scope};
use combine_engine::deck_dsp::{DeckKind, SynthWaveform};
use combine_engine::graph::DeckBusRoute;
use combine_engine::json_lite::JsonValue;
use combine_engine::perf_capture::PerfAudioSource;
use combine_engine::service::{
    DoorAction, DoorIoError, DoorTransport, EngineServiceState, TcpDoorServer,
};

use super::hybrid_decks::{EH_DECKS, HybridSlotConfig, SynthOscMode, V2HybridAudio, V2RtShared};
use super::perf_export::PerfCaptureSession;
use super::V2EngineBridge;

/// Default loopback TCP bind address for `--headless-service` when omitted.
pub const DEFAULT_HEADLESS_DOOR_ADDR: &str = "127.0.0.1:47800";

const HEADLESS_BLOCK_FRAMES: usize = 512;
const HEADLESS_SAMPLE_RATE: f32 = 48_000.0;
const HEADLESS_DEFAULT_BPM: f32 = 124.0;
const HEADLESS_TICK_SLEEP: Duration = Duration::from_millis(10);
const ATTACH_POLL_INTERVAL: Duration = Duration::from_millis(50);
const ATTACH_RETRY_INTERVAL: Duration = Duration::from_millis(250);

static HEADLESS_STOP: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
}

#[cfg(windows)]
unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> i32 {
    if matches!(ctrl_type, 0 | 1 | 2) {
        HEADLESS_STOP.store(true, Ordering::SeqCst);
        1
    } else {
        0
    }
}

fn install_ctrl_c_handler() {
    HEADLESS_STOP.store(false, Ordering::SeqCst);
    #[cfg(windows)]
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), 1);
    }
}

fn remove_ctrl_c_handler() {
    #[cfg(windows)]
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), 0);
    }
}

/// CLI startup mode selected by `--headless-service` / `--service-daemon` / `--attach-door`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliDoorMode {
    HeadlessService {
        bind_addr: String,
        max_ticks: Option<u64>,
    },
    ServiceDaemon {
        bind_addr: String,
        max_ticks: Option<u64>,
    },
    AttachDoor {
        addr: String,
    },
}

/// Parse `--headless-service [bind_addr]`, `--service-daemon [bind_addr]`,
/// `--headless-ticks <N>`, `--daemon-ticks <N>`, and `--attach-door <addr>`.
pub fn parse_cli_door_args(args: &[String]) -> Result<Option<CliDoorMode>, String> {
    let mut headless_addr: Option<String> = None;
    let mut daemon_addr: Option<String> = None;
    let mut max_ticks: Option<u64> = None;
    let mut attach_addr: Option<String> = None;

    let mut i = 1usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--headless-service" {
            let next_is_val = args
                .get(i + 1)
                .is_some_and(|n| !n.starts_with('-') && !n.trim().is_empty());
            if next_is_val {
                headless_addr = Some(args[i + 1].trim().to_string());
                i += 1;
            } else {
                headless_addr = Some(DEFAULT_HEADLESS_DOOR_ADDR.to_string());
            }
        } else if let Some(val) = arg.strip_prefix("--headless-service=") {
            let trimmed = val.trim();
            headless_addr = Some(if trimmed.is_empty() {
                DEFAULT_HEADLESS_DOOR_ADDR.to_string()
            } else {
                trimmed.to_string()
            });
        } else if arg == "--service-daemon" {
            let next_is_val = args
                .get(i + 1)
                .is_some_and(|n| !n.starts_with('-') && !n.trim().is_empty());
            if next_is_val {
                daemon_addr = Some(args[i + 1].trim().to_string());
                i += 1;
            } else {
                daemon_addr = Some(DEFAULT_HEADLESS_DOOR_ADDR.to_string());
            }
        } else if let Some(val) = arg.strip_prefix("--service-daemon=") {
            let trimmed = val.trim();
            daemon_addr = Some(if trimmed.is_empty() {
                DEFAULT_HEADLESS_DOOR_ADDR.to_string()
            } else {
                trimmed.to_string()
            });
        } else if arg == "--headless-ticks" || arg == "--daemon-ticks" {
            let Some(val) = args.get(i + 1) else {
                return Err(format!("{arg} requires an integer count"));
            };
            let parsed = val
                .trim()
                .parse::<u64>()
                .map_err(|_| format!("invalid {arg} value: {val}"))?;
            max_ticks = Some(parsed);
            i += 1;
        } else if let Some(val) = arg.strip_prefix("--headless-ticks=").or_else(|| arg.strip_prefix("--daemon-ticks=")) {
            let parsed = val
                .trim()
                .parse::<u64>()
                .map_err(|_| format!("invalid tick count value: {val}"))?;
            max_ticks = Some(parsed);
        } else if arg == "--attach-door" {
            let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-') && !v.trim().is_empty()) else {
                return Err("--attach-door requires a TCP address (e.g. 127.0.0.1:47800)".to_string());
            };
            attach_addr = Some(val.trim().to_string());
            i += 1;
        } else if let Some(val) = arg.strip_prefix("--attach-door=") {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                return Err("--attach-door requires a TCP address".to_string());
            }
            attach_addr = Some(trimmed.to_string());
        }
        i += 1;
    }

    let modes = usize::from(headless_addr.is_some())
        + usize::from(daemon_addr.is_some())
        + usize::from(attach_addr.is_some());
    if modes > 1 {
        return Err("--headless-service, --service-daemon, and --attach-door cannot be used together".to_string());
    }
    if max_ticks.is_some() && headless_addr.is_none() && daemon_addr.is_none() {
        return Err("--headless-ticks / --daemon-ticks requires --headless-service or --service-daemon".to_string());
    }
    if let Some(bind_addr) = headless_addr {
        Ok(Some(CliDoorMode::HeadlessService {
            bind_addr,
            max_ticks,
        }))
    } else if let Some(bind_addr) = daemon_addr {
        Ok(Some(CliDoorMode::ServiceDaemon {
            bind_addr,
            max_ticks,
        }))
    } else if let Some(addr) = attach_addr {
        Ok(Some(CliDoorMode::AttachDoor { addr }))
    } else {
        Ok(None)
    }
}

/// Bridges `combine_engine::service` state and cross-platform TCP JSON-RPC door commands
/// into the live DECKS UI/audio command loop without blocking the audio thread.
pub struct EngineServiceBridge {
    local_state: Arc<Mutex<EngineServiceState>>,
    tcp_server: Option<TcpDoorServer>,
    last_bpm: f32,
}

impl EngineServiceBridge {
    pub fn new(master_bpm: f32) -> Self {
        let local_state = Arc::new(Mutex::new(EngineServiceState::new(master_bpm)));
        let tcp_server = std::env::var("COMBINE_DOOR_TCP_ADDR")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .and_then(|addr| {
                TcpDoorServer::spawn(&addr, EngineServiceState::new(master_bpm), Scope::Control).ok()
            });
        Self {
            local_state,
            tcp_server,
            last_bpm: master_bpm,
        }
    }

    /// Explicitly start a loopback/local `TcpDoorServer` (used by headless/integration setups & tests).
    pub fn start_tcp(
        &mut self,
        bind_addr: &str,
        max_scope: Scope,
    ) -> std::io::Result<SocketAddr> {
        let seed = self
            .local_state
            .lock()
            .map(|s| EngineServiceState::with_sample_rate(s.master_bpm, s.sample_rate))
            .unwrap_or_else(|_| EngineServiceState::new(self.last_bpm));
        let srv = TcpDoorServer::spawn(bind_addr, seed, max_scope)?;
        let addr = srv.local_addr();
        self.tcp_server = Some(srv);
        Ok(addr)
    }

    pub fn tcp_addr(&self) -> Option<SocketAddr> {
        self.tcp_server.as_ref().map(|s| s.local_addr())
    }

    pub fn shared_state(&self) -> &Arc<Mutex<EngineServiceState>> {
        self.tcp_server
            .as_ref()
            .map(|s| s.state())
            .unwrap_or(&self.local_state)
    }

    /// Non-blocking snapshot sync from DECKS `Engine` state into `EngineServiceState`.
    pub fn sync_from_decks(
        &mut self,
        master_bpm: f32,
        active_decks: u8,
        gig_mode: bool,
        overloaded: bool,
        deck_playing: [bool; 8],
        deck_faders: [f32; 8],
    ) {
        self.last_bpm = master_bpm;
        if let Ok(mut st) = self.shared_state().try_lock() {
            st.master_bpm = master_bpm;
            st.active_decks = active_decks.clamp(4, 8);
            st.gig_mode = gig_mode;
            st.overloaded = overloaded;
            for i in 0..8 {
                let mut ds: ConsoleDeckState = st.decks[i];
                ds.playing = deck_playing[i];
                st.decks[i] = ds;
                st.deck_faders[i] = deck_faders[i];
            }
            st.epoch = st.epoch.wrapping_add(1).max(1);
        }
    }

    /// Drain queued `DoorAction` commands from connected TCP clients without blocking UI.
    pub fn poll_actions(&mut self) -> Vec<DoorAction> {
        if let Ok(mut st) = self.shared_state().try_lock() {
            if st.applied_actions.is_empty() {
                Vec::new()
            } else {
                std::mem::take(&mut st.applied_actions)
            }
        } else {
            Vec::new()
        }
    }
}

struct SilentHeadlessSource;

impl PerfAudioSource for SilentHeadlessSource {
    fn render_deck_block(
        &mut self,
        _deck: u8,
        _deck_frame_start: u64,
        _master_frame: u64,
        _out_l: &mut [f32],
        _out_r: &mut [f32],
    ) {
    }
}

/// Self-contained headless audio/service runtime driven by `--headless-service`.
pub struct HeadlessDaemonRuntime {
    pub service: EngineServiceBridge,
    pub shared: Arc<V2RtShared>,
    pub v2_audio: V2HybridAudio,
    pub v2_bridge: V2EngineBridge,
    pub eh_slots: [HybridSlotConfig; EH_DECKS],
    pub drum_fill_on: bool,
    pub drum_fill_density: f32,
    pub drum_fill_div: u8,
    pub perf: PerfCaptureSession,
    pub ticks_completed: u64,
    aux_in: Vec<[f32; 2]>,
    master_l: Vec<f32>,
    master_r: Vec<f32>,
    cue_l: Vec<f32>,
    cue_r: Vec<f32>,
}

impl HeadlessDaemonRuntime {
    pub fn bind(bind_addr: &str) -> Result<Self, String> {
        let mut service = EngineServiceBridge::new(HEADLESS_DEFAULT_BPM);
        service
            .start_tcp(bind_addr, Scope::Control)
            .map_err(|e| format!("failed to bind headless EngineService on {bind_addr}: {e}"))?;
        let tap_enabled = std::env::var("COMBINE_PCM_TAP_PIPE")
            .ok()
            .is_some_and(|v| !v.trim().is_empty());
        let shared = V2RtShared::new();
        let v2_audio = V2HybridAudio::new(HEADLESS_SAMPLE_RATE);
        let v2_bridge = V2EngineBridge::new(HEADLESS_SAMPLE_RATE, tap_enabled);
        let eh_slots = [
            HybridSlotConfig {
                freq_hz: 55.0,
                osc_mode: SynthOscMode::SubBass,
                ..HybridSlotConfig::default()
            },
            HybridSlotConfig {
                freq_hz: 110.0,
                osc_mode: SynthOscMode::Saw,
                ..HybridSlotConfig::default()
            },
            HybridSlotConfig {
                freq_hz: 220.0,
                osc_mode: SynthOscMode::Pulse,
                ..HybridSlotConfig::default()
            },
            HybridSlotConfig {
                freq_hz: 330.0,
                osc_mode: SynthOscMode::Sine,
                ..HybridSlotConfig::default()
            },
        ];
        Ok(Self {
            service,
            shared,
            v2_audio,
            v2_bridge,
            eh_slots,
            drum_fill_on: false,
            drum_fill_density: 0.5,
            drum_fill_div: 2,
            perf: PerfCaptureSession::new(HEADLESS_SAMPLE_RATE as u32, env!("CARGO_PKG_VERSION")),
            ticks_completed: 0,
            aux_in: vec![[0.0; 2]; HEADLESS_BLOCK_FRAMES],
            master_l: vec![0.0; HEADLESS_BLOCK_FRAMES],
            master_r: vec![0.0; HEADLESS_BLOCK_FRAMES],
            cue_l: vec![0.0; HEADLESS_BLOCK_FRAMES],
            cue_r: vec![0.0; HEADLESS_BLOCK_FRAMES],
        })
    }

    pub fn bound_addr(&self) -> Option<SocketAddr> {
        self.service.tcp_addr()
    }

    /// Execute one deterministic audio + `MasterBus` + `V2HybridAudio` + `EngineServiceState` tick.
    pub fn step_tick(&mut self) {
        let mut src = SilentHeadlessSource;
        let frames = HEADLESS_BLOCK_FRAMES;
        let _ = self.v2_bridge.poll_pipe_door_controls();

        let state_arc = Arc::clone(self.service.shared_state());
        let (actions, master_bpm, beat_pos, active_decks, playing, faders, master_vol) = {
            let Ok(mut st) = state_arc.lock() else {
                return;
            };
            let actions = if st.applied_actions.is_empty() {
                Vec::new()
            } else {
                std::mem::take(&mut st.applied_actions)
            };
            for act in &actions {
                self.apply_bridge_action(act);
            }
            self.push_rt_flags();

            self.master_l[..frames].fill(0.0);
            self.master_r[..frames].fill(0.0);
            self.cue_l[..frames].fill(0.0);
            self.cue_r[..frames].fill(0.0);

            st.process_audio_block(
                &mut src,
                &mut self.master_l[..frames],
                &mut self.master_r[..frames],
                &mut self.cue_l[..frames],
                &mut self.cue_r[..frames],
            );

            self.v2_audio.prepare_block(
                &self.shared,
                frames,
                HEADLESS_SAMPLE_RATE,
                st.master_bpm as f64,
                st.beat_pos,
                &self.aux_in[..frames],
            );
            if self.v2_audio.block_active {
                for n in 0..frames {
                    self.master_l[n] += self.v2_audio.out_l[n];
                    self.master_r[n] += self.v2_audio.out_r[n];
                }
                let hyb_peak = f32::from_bits(self.shared.hybrid_peak_bits.load(Ordering::Relaxed));
                for idx in 0..EH_DECKS {
                    if self.eh_slots[idx].active {
                        st.decks[4 + idx].playing = true;
                        st.decks[4 + idx].level_peak = st.decks[4 + idx].level_peak.max(hyb_peak);
                    }
                }
            }
            self.v2_bridge
                .process_master_block(&mut self.master_l[..frames], &mut self.master_r[..frames]);

            let mut playing = [false; 8];
            let mut faders = [1.0f32; 8];
            for d in 0..8 {
                playing[d] = st.decks[d].playing;
                faders[d] = st.deck_faders[d];
            }
            (
                actions,
                st.master_bpm,
                st.beat_pos,
                st.active_decks,
                playing,
                faders,
                st.master_bus.limiter_ceiling,
            )
        };

        for act in actions {
            if let DoorAction::PerfCaptureControl {
                start,
                stop,
                clear,
                session_id: _,
            } = act
            {
                if clear {
                    self.perf.stop_recording();
                    self.perf.script.events.clear();
                } else if stop {
                    self.perf.stop_recording();
                } else if start {
                    self.perf.start_recording(
                        HEADLESS_SAMPLE_RATE as u32,
                        active_decks,
                        playing,
                        faders,
                        master_vol,
                    );
                }
            }
        }
        if self.perf.recording {
            let elapsed = self.ticks_completed as f64 * (frames as f64 / HEADLESS_SAMPLE_RATE as f64);
            let _ = master_bpm;
            self.perf
                .capture_frame_diff(elapsed, beat_pos, playing, faders, master_vol);
        }
        self.ticks_completed = self.ticks_completed.saturating_add(1);
    }

    fn apply_bridge_action(&mut self, act: &DoorAction) {
        match act {
            DoorAction::MasterControl(cmd) => self.v2_bridge.apply_master_control(*cmd),
            DoorAction::DeckFader { deck, value } if (4..8).contains(deck) => {
                self.eh_slots[deck - 4].gain = value.clamp(0.0, 1.5);
            }
            DoorAction::PlayToggle { deck } if (4..8).contains(deck) => {
                self.eh_slots[deck - 4].active = !self.eh_slots[deck - 4].active;
            }
            DoorAction::SetDeckKind { deck, kind } if (4..8).contains(deck) => {
                self.eh_slots[deck - 4].kind = *kind;
            }
            DoorAction::SetDeckRoute { deck, route } if (4..8).contains(deck) => {
                self.eh_slots[deck - 4].route = *route;
            }
            DoorAction::SetDeckGain { deck, value } if (4..8).contains(deck) => {
                self.eh_slots[deck - 4].gain = value.clamp(0.0, 1.5);
            }
            DoorAction::DrumFill {
                density,
                toggle_buildup,
                cancel_buildup,
                trigger_crash,
            } => {
                if let Some(d) = density {
                    self.drum_fill_density = d.clamp(0.0, 1.0);
                    self.drum_fill_on = self.drum_fill_density > 0.0;
                }
                if *toggle_buildup && !*cancel_buildup {
                    self.shared.trigger_drum_fill_buildup();
                }
                if *cancel_buildup {
                    self.shared.buildup_active.store(false, Ordering::Relaxed);
                }
                if *trigger_crash {
                    self.shared.crashes_triggered.fetch_add(1, Ordering::Relaxed);
                }
            }
            DoorAction::SynthNote {
                deck,
                note,
                velocity,
                on,
            } if (4..8).contains(deck) => {
                let slot = &mut self.eh_slots[deck - 4];
                slot.kind = DeckKind::Synth;
                slot.active = *on;
                slot.freq_hz =
                    (440.0 * 2.0f32.powf((*note as f32 - 69.0) / 12.0)).clamp(27.5, 1760.0);
                if *on {
                    slot.gain = (velocity.clamp(0.0, 1.0) * 0.85).clamp(0.05, 1.5);
                }
            }
            DoorAction::SynthPatch {
                deck,
                waveform,
                cutoff,
                fm_amount: _,
            } if (4..8).contains(deck) => {
                let slot = &mut self.eh_slots[deck - 4];
                slot.osc_mode = match waveform {
                    SynthWaveform::Sine => SynthOscMode::Sine,
                    SynthWaveform::Saw => SynthOscMode::Saw,
                    SynthWaveform::Square => SynthOscMode::Pulse,
                    SynthWaveform::Triangle => SynthOscMode::SubBass,
                };
                slot.cutoff_norm = cutoff.clamp(0.05, 1.0);
            }
            _ => {}
        }
    }

    fn push_rt_flags(&self) {
        self.shared.drum_fill_on.store(self.drum_fill_on, Ordering::Relaxed);
        self.shared
            .drum_fill_density_bits
            .store(self.drum_fill_density.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.shared.drum_fill_div.store(self.drum_fill_div, Ordering::Relaxed);
        for (i, slot) in self.eh_slots.iter().enumerate() {
            self.shared.slots[i].store(*slot);
        }
    }
}

/// Entry point for `--headless-service [bind_addr]` + optional `--headless-ticks <N>`.
pub fn run_headless_service(bind_addr: &str, max_ticks: Option<u64>) -> Result<(), String> {
    run_daemon_loop("headless EngineService", bind_addr, max_ticks)
}

/// Entry point for `--service-daemon [bind_addr]` headless booth/rack mode (runs
/// `EngineServiceBridge` + `TcpDoorServer` + `V2HybridAudio` + Trellis clock sync without a GUI window).
pub fn run_service_daemon(bind_addr: &str, max_ticks: Option<u64>) -> Result<(), String> {
    run_daemon_loop("service daemon", bind_addr, max_ticks)
}

fn run_daemon_loop(label: &str, bind_addr: &str, max_ticks: Option<u64>) -> Result<(), String> {
    install_ctrl_c_handler();
    let mut daemon = HeadlessDaemonRuntime::bind(bind_addr)?;
    let bound = daemon
        .bound_addr()
        .ok_or_else(|| format!("{label} TcpDoorServer missing bound address"))?;
    println!("DECKS {label} listening on {bound}");
    let _ = std::io::stdout().flush();

    while !HEADLESS_STOP.load(Ordering::SeqCst)
        && max_ticks.is_none_or(|limit| daemon.ticks_completed < limit)
    {
        daemon.step_tick();
        if HEADLESS_STOP.load(Ordering::SeqCst)
            || max_ticks.is_some_and(|limit| daemon.ticks_completed >= limit)
        {
            break;
        }
        thread::sleep(HEADLESS_TICK_SLEEP);
    }

    remove_ctrl_c_handler();
    Ok(())
}

/// Remote deck state parsed from `combine_engine::service` JSON-RPC snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RemoteDeckSnapshot {
    pub playing: bool,
    pub bpm: f32,
    pub level_peak: f32,
    pub cue_active: bool,
}

/// Remote `ExtendedConsoleSnapshot` parsed from `--attach-door` JSON-RPC messages.
#[derive(Debug, Clone, PartialEq)]
pub struct DoorRemoteSnapshot {
    pub epoch: u32,
    pub master_bpm: f32,
    pub active_decks: u8,
    pub gig_mode: bool,
    pub overloaded: bool,
    pub decks: [RemoteDeckSnapshot; 8],
}

/// Parse a `snapshot` notification `params` or `Ask` `result` object into [`DoorRemoteSnapshot`].
pub fn parse_snapshot_json(val: &JsonValue) -> Option<DoorRemoteSnapshot> {
    let master_bpm = val.get("master_bpm")?.as_f64()? as f32;
    let epoch = val.get("epoch").and_then(JsonValue::as_u64).unwrap_or(0) as u32;
    let active_decks = val
        .get("active_decks")
        .and_then(JsonValue::as_u64)
        .unwrap_or(4)
        .clamp(4, 8) as u8;
    let gig_mode = val
        .get("gig_mode")
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);
    let overloaded = val
        .get("overload")
        .and_then(|o| o.get("overloaded"))
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);
    let mut decks = [RemoteDeckSnapshot::default(); 8];
    if let Some(arr) = val.get("decks").and_then(JsonValue::as_array) {
        for (idx, entry) in arr.iter().take(8).enumerate() {
            decks[idx] = RemoteDeckSnapshot {
                playing: entry.get("playing").and_then(JsonValue::as_bool).unwrap_or(false),
                bpm: entry.get("bpm").and_then(JsonValue::as_f64).unwrap_or(0.0) as f32,
                level_peak: entry
                    .get("level_peak")
                    .and_then(JsonValue::as_f64)
                    .unwrap_or(0.0) as f32,
                cue_active: entry
                    .get("cue_active")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false),
            };
        }
    }
    Some(DoorRemoteSnapshot {
        epoch,
        master_bpm,
        active_decks,
        gig_mode,
        overloaded,
        decks,
    })
}

/// Format a [`DoorAction`] into a JSON-RPC 2.0 `Do` request line using `combine_engine::json_lite`.
pub fn door_action_to_rpc_json(id: u64, action: &DoorAction) -> String {
    let mut p = BTreeMap::new();
    match action {
        DoorAction::MasterControl(cmd) => {
            p.insert("target".into(), JsonValue::String("master_bus".into()));
            p.insert("eq_hi".into(), JsonValue::Float(cmd.eq_hi as f64));
            p.insert("eq_mid".into(), JsonValue::Float(cmd.eq_mid as f64));
            p.insert("eq_lo".into(), JsonValue::Float(cmd.eq_lo as f64));
            p.insert("comp_thresh_db".into(), JsonValue::Float(cmd.comp_thresh_db as f64));
            p.insert("limiter_ceiling_db".into(), JsonValue::Float(cmd.limiter_ceiling_db as f64));
        }
        DoorAction::DeckFader { deck, value } => {
            p.insert("target".into(), JsonValue::String("deck_fader".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("value".into(), JsonValue::Float(*value as f64));
        }
        DoorAction::DeckCue { deck, active } => {
            p.insert("target".into(), JsonValue::String("deck_cue".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("active".into(), JsonValue::Bool(*active));
        }
        DoorAction::PlayToggle { deck } => {
            p.insert("target".into(), JsonValue::String("play_toggle".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
        }
        DoorAction::SetMasterBpm { bpm } => {
            p.insert("target".into(), JsonValue::String("master_bpm".into()));
            p.insert("bpm".into(), JsonValue::Float(*bpm as f64));
        }
        DoorAction::SetActiveDecks { count } => {
            p.insert("target".into(), JsonValue::String("active_decks".into()));
            p.insert("count".into(), JsonValue::Int(*count as i64));
        }
        DoorAction::SetDeckKind { deck, kind } => {
            p.insert("target".into(), JsonValue::String("deck_kind".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("kind".into(), JsonValue::String(kind.label().into()));
        }
        DoorAction::SetDeckRoute { deck, route } => {
            p.insert("target".into(), JsonValue::String("deck_route".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            let (route_str, aux) = match route {
                DeckBusRoute::Main => ("main", 0),
                DeckBusRoute::CueOnly => ("cue", 0),
                DeckBusRoute::Aux(a) => ("aux", *a),
                DeckBusRoute::Muted => ("muted", 0),
            };
            p.insert("route".into(), JsonValue::String(route_str.into()));
            p.insert("aux".into(), JsonValue::Int(aux as i64));
        }
        DoorAction::SetDeckEq { deck, low, mid, high } => {
            p.insert("target".into(), JsonValue::String("deck_eq".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("low".into(), JsonValue::Float(*low as f64));
            p.insert("mid".into(), JsonValue::Float(*mid as f64));
            p.insert("high".into(), JsonValue::Float(*high as f64));
        }
        DoorAction::SetDeckFilter { deck, value } => {
            p.insert("target".into(), JsonValue::String("deck_filter".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("value".into(), JsonValue::Float(*value as f64));
        }
        DoorAction::SetDeckGain { deck, value } => {
            p.insert("target".into(), JsonValue::String("deck_gain".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("value".into(), JsonValue::Float(*value as f64));
        }
        DoorAction::SetStemMute { deck, stem, muted } => {
            p.insert("target".into(), JsonValue::String("stem_mute".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("stem".into(), JsonValue::Int(*stem as i64));
            p.insert("muted".into(), JsonValue::Bool(*muted));
        }
        DoorAction::DrumFill {
            density,
            toggle_buildup,
            cancel_buildup,
            trigger_crash,
        } => {
            p.insert("target".into(), JsonValue::String("drum_fill".into()));
            if let Some(d) = density {
                p.insert("density".into(), JsonValue::Float(*d as f64));
            }
            let buildup = if *cancel_buildup {
                "cancel"
            } else if *toggle_buildup {
                "toggle"
            } else {
                "none"
            };
            p.insert("buildup".into(), JsonValue::String(buildup.into()));
            p.insert("crash".into(), JsonValue::Bool(*trigger_crash));
        }
        DoorAction::SynthNote {
            deck,
            note,
            velocity,
            on,
        } => {
            p.insert("target".into(), JsonValue::String("synth_note".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("note".into(), JsonValue::Int(*note as i64));
            p.insert("velocity".into(), JsonValue::Float(*velocity as f64));
            p.insert("on".into(), JsonValue::Bool(*on));
        }
        DoorAction::SynthPatch {
            deck,
            waveform,
            cutoff,
            fm_amount,
        } => {
            p.insert("target".into(), JsonValue::String("synth_patch".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            let wf = match waveform {
                SynthWaveform::Sine => "sine",
                SynthWaveform::Saw => "saw",
                SynthWaveform::Square => "square",
                SynthWaveform::Triangle => "triangle",
            };
            p.insert("waveform".into(), JsonValue::String(wf.into()));
            p.insert("cutoff".into(), JsonValue::Float(*cutoff as f64));
            p.insert("fm_amount".into(), JsonValue::Float(*fm_amount as f64));
        }
        DoorAction::PerfCaptureControl {
            start,
            stop,
            clear,
            session_id,
        } => {
            p.insert("target".into(), JsonValue::String("perf_capture".into()));
            let act_str = if *start {
                "start"
            } else if *stop {
                "stop"
            } else {
                "clear"
            };
            p.insert("action".into(), JsonValue::String(act_str.into()));
            p.insert("clear".into(), JsonValue::Bool(*clear));
            if let Some(sid) = session_id {
                p.insert("session_id".into(), JsonValue::String(sid.clone()));
            }
        }
        DoorAction::PluginParam {
            deck,
            plugin_id,
            param_id,
            value,
            ramp_samples,
        } => {
            p.insert("target".into(), JsonValue::String("plugin_param".into()));
            p.insert("deck".into(), JsonValue::Int(*deck as i64));
            p.insert("plugin_id".into(), JsonValue::Int(*plugin_id as i64));
            p.insert("param_id".into(), JsonValue::Int(*param_id as i64));
            p.insert("value".into(), JsonValue::Float(*value as f64));
            p.insert("ramp_samples".into(), JsonValue::Int(*ramp_samples as i64));
        }
    }

    let mut req = BTreeMap::new();
    req.insert("jsonrpc".into(), JsonValue::String("2.0".into()));
    req.insert("id".into(), JsonValue::Int(id as i64));
    req.insert("method".into(), JsonValue::String("Do".into()));
    req.insert("params".into(), JsonValue::Object(p));
    JsonValue::Object(req).to_json_string()
}

fn rpc_request_line(id: u64, method: &str, params: Option<JsonValue>) -> String {
    let mut req = BTreeMap::new();
    req.insert("jsonrpc".into(), JsonValue::String("2.0".into()));
    req.insert("id".into(), JsonValue::Int(id as i64));
    req.insert("method".into(), JsonValue::String(method.into()));
    if let Some(p) = params {
        req.insert("params".into(), p);
    }
    JsonValue::Object(req).to_json_string()
}

/// Non-blocking TCP JSON-RPC client for `--attach-door <addr>` reusing `StreamDoorChannel`.
pub struct DoorAttachClient {
    addr: String,
    stop: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    latest_snapshot: Arc<Mutex<Option<DoorRemoteSnapshot>>>,
    outbox: Arc<Mutex<VecDeque<DoorAction>>>,
    thread: Option<JoinHandle<()>>,
}

impl DoorAttachClient {
    pub fn connect(addr: impl Into<String>) -> Self {
        let addr = addr.into();
        let stop = Arc::new(AtomicBool::new(false));
        let connected = Arc::new(AtomicBool::new(false));
        let last_error = Arc::new(Mutex::new(None));
        let latest_snapshot = Arc::new(Mutex::new(None));
        let outbox = Arc::new(Mutex::new(VecDeque::new()));

        let addr_c = addr.clone();
        let stop_c = Arc::clone(&stop);
        let conn_c = Arc::clone(&connected);
        let err_c = Arc::clone(&last_error);
        let snap_c = Arc::clone(&latest_snapshot);
        let out_c = Arc::clone(&outbox);

        let thread = thread::Builder::new()
            .name("combine-door-attach".to_string())
            .spawn(move || {
                run_attach_worker(addr_c, stop_c, conn_c, err_c, snap_c, out_c);
            })
            .ok();

        Self {
            addr,
            stop,
            connected,
            last_error,
            latest_snapshot,
            outbox,
            thread,
        }
    }

    pub fn addr(&self) -> &str {
        &self.addr
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|g| g.clone())
    }

    pub fn send_action(&self, action: DoorAction) {
        if let Ok(mut q) = self.outbox.lock() {
            q.push_back(action);
        }
    }

    pub fn take_latest_snapshot(&self) -> Option<DoorRemoteSnapshot> {
        self.latest_snapshot.lock().ok().and_then(|mut g| g.take())
    }
}

impl Drop for DoorAttachClient {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

fn connect_door_stream(addr: &str) -> std::io::Result<TcpStream> {
    if let Ok(sock) = addr.parse::<SocketAddr>() {
        TcpStream::connect_timeout(&sock, Duration::from_secs(2))
    } else {
        TcpStream::connect(addr)
    }
}

struct NonBlockingTcpTransport {
    stream: TcpStream,
    rx_buf: Vec<u8>,
}

impl NonBlockingTcpTransport {
    fn new(stream: TcpStream) -> std::io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            rx_buf: Vec::with_capacity(4096),
        })
    }

    fn take_line(&mut self) -> Option<String> {
        let pos = self.rx_buf.iter().position(|&b| b == b'\n')?;
        let line_bytes: Vec<u8> = self.rx_buf.drain(..=pos).collect();
        let s = String::from_utf8_lossy(&line_bytes).trim().to_string();
        if s.is_empty() {
            self.take_line()
        } else {
            Some(s)
        }
    }
}

impl DoorTransport for NonBlockingTcpTransport {
    fn recv_line(&mut self) -> Result<Option<String>, DoorIoError> {
        if let Some(line) = self.take_line() {
            return Ok(Some(line));
        }
        let mut tmp = [0u8; 4096];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => return Err(DoorIoError::Closed),
                Ok(n) => {
                    self.rx_buf.extend_from_slice(&tmp[..n]);
                    if let Some(line) = self.take_line() {
                        return Ok(Some(line));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(DoorIoError::from(e)),
            }
        }
    }

    fn send_line(&mut self, line: &str) -> Result<(), DoorIoError> {
        let mut payload = Vec::with_capacity(line.len() + 1);
        payload.extend_from_slice(line.as_bytes());
        if !line.ends_with('\n') {
            payload.push(b'\n');
        }
        let mut written = 0usize;
        let deadline = Instant::now() + Duration::from_millis(500);
        while written < payload.len() {
            match self.stream.write(&payload[written..]) {
                Ok(0) => return Err(DoorIoError::Closed),
                Ok(n) => written += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Err(DoorIoError::WouldBlock);
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(DoorIoError::from(e)),
            }
        }
        Ok(())
    }
}

fn run_attach_worker(
    addr: String,
    stop: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    latest_snapshot: Arc<Mutex<Option<DoorRemoteSnapshot>>>,
    outbox: Arc<Mutex<VecDeque<DoorAction>>>,
) {
    let mut next_id = 1u64;
    while !stop.load(Ordering::Relaxed) {
        let stream = match connect_door_stream(&addr) {
            Ok(s) => s,
            Err(e) => {
                connected.store(false, Ordering::Relaxed);
                if let Ok(mut err) = last_error.lock() {
                    *err = Some(e.to_string());
                }
                thread::sleep(ATTACH_RETRY_INTERVAL);
                continue;
            }
        };
        let Ok(mut transport) = NonBlockingTcpTransport::new(stream) else {
            thread::sleep(ATTACH_RETRY_INTERVAL);
            continue;
        };

        let mut hello_params = BTreeMap::new();
        hello_params.insert("scope".into(), JsonValue::String("observe+control".into()));
        hello_params.insert("client".into(), JsonValue::String("decks-ui".into()));
        let hello = rpc_request_line(next_id, "Hello", Some(JsonValue::Object(hello_params)));
        next_id += 1;
        let watch = rpc_request_line(next_id, "Watch", None);
        next_id += 1;

        if transport.send_line(&hello).is_err() || transport.send_line(&watch).is_err() {
            connected.store(false, Ordering::Relaxed);
            thread::sleep(ATTACH_RETRY_INTERVAL);
            continue;
        }
        connected.store(true, Ordering::Relaxed);
        if let Ok(mut err) = last_error.lock() {
            *err = None;
        }

        let mut last_poll = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            let mut sent_any = false;
            loop {
                let next_act = outbox.lock().ok().and_then(|mut q| q.pop_front());
                let Some(act) = next_act else {
                    break;
                };
                let line = door_action_to_rpc_json(next_id, &act);
                next_id += 1;
                if transport.send_line(&line).is_err() {
                    connected.store(false, Ordering::Relaxed);
                    break;
                }
                sent_any = true;
            }
            if !connected.load(Ordering::Relaxed) {
                break;
            }

            if sent_any || last_poll.elapsed() >= ATTACH_POLL_INTERVAL {
                let mut ask_params = BTreeMap::new();
                ask_params.insert("target".into(), JsonValue::String("snapshot".into()));
                let ask = rpc_request_line(next_id, "Ask", Some(JsonValue::Object(ask_params)));
                next_id += 1;
                if transport.send_line(&ask).is_err() {
                    connected.store(false, Ordering::Relaxed);
                    break;
                }
                last_poll = Instant::now();
            }

            loop {
                match transport.recv_line() {
                    Ok(Some(line)) => {
                        if let Ok(val) = JsonValue::parse(&line) {
                            let snap = if val.get("method").and_then(JsonValue::as_str)
                                == Some("snapshot")
                            {
                                val.get("params").and_then(parse_snapshot_json)
                            } else {
                                val.get("result").and_then(parse_snapshot_json)
                            };
                            if let Some(parsed) = snap
                                && let Ok(mut slot) = latest_snapshot.lock()
                            {
                                *slot = Some(parsed);
                            }
                        }
                    }
                    Ok(None) | Err(DoorIoError::WouldBlock) => break,
                    Err(DoorIoError::Closed) | Err(DoorIoError::Io(_)) => {
                        connected.store(false, Ordering::Relaxed);
                        break;
                    }
                }
            }
            if !connected.load(Ordering::Relaxed) {
                break;
            }
            thread::sleep(Duration::from_millis(8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[test]
    fn cli_door_args_parse_headless_defaults_explicit_ticks_and_attach() {
        let args_default: Vec<String> = vec!["decks.exe".into(), "--headless-service".into()];
        assert_eq!(
            parse_cli_door_args(&args_default).unwrap(),
            Some(CliDoorMode::HeadlessService {
                bind_addr: DEFAULT_HEADLESS_DOOR_ADDR.to_string(),
                max_ticks: None,
            })
        );

        let args_eq_ticks: Vec<String> = vec![
            "decks.exe".into(),
            "--headless-service=127.0.0.1:0".into(),
            "--headless-ticks".into(),
            "12".into(),
        ];
        assert_eq!(
            parse_cli_door_args(&args_eq_ticks).unwrap(),
            Some(CliDoorMode::HeadlessService {
                bind_addr: "127.0.0.1:0".to_string(),
                max_ticks: Some(12),
            })
        );

        let args_omitted_before_ticks: Vec<String> = vec![
            "decks.exe".into(),
            "--headless-service".into(),
            "--headless-ticks=5".into(),
        ];
        assert_eq!(
            parse_cli_door_args(&args_omitted_before_ticks).unwrap(),
            Some(CliDoorMode::HeadlessService {
                bind_addr: DEFAULT_HEADLESS_DOOR_ADDR.to_string(),
                max_ticks: Some(5),
            })
        );

        let args_attach: Vec<String> = vec![
            "decks.exe".into(),
            "--attach-door".into(),
            "127.0.0.1:47800".into(),
        ];
        assert_eq!(
            parse_cli_door_args(&args_attach).unwrap(),
            Some(CliDoorMode::AttachDoor {
                addr: "127.0.0.1:47800".to_string(),
            })
        );

        let bad_combo: Vec<String> = vec![
            "decks.exe".into(),
            "--headless-service".into(),
            "--attach-door=127.0.0.1:47800".into(),
        ];
        assert!(parse_cli_door_args(&bad_combo).is_err());
    }

    #[test]
    fn headless_daemon_drives_audio_and_snapshot_over_tcp_rpc() {
        let mut daemon = HeadlessDaemonRuntime::bind("127.0.0.1:0").expect("bind ephemeral door");
        let addr = daemon.bound_addr().expect("bound addr");

        let stream = TcpStream::connect(addr).expect("connect tcp");
        let mut writer = stream.try_clone().expect("clone");
        let mut reader = BufReader::new(stream);

        let cmds = [
            r#"{"jsonrpc":"2.0","id":1,"method":"Hello","params":{"scope":"control"}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"Do","params":{"target":"active_decks","count":8}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"Do","params":{"target":"master_bpm","bpm":134.5}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"Do","params":{"target":"perf_capture","action":"start","session_id":"daemon-test"}}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"Do","params":{"target":"play_toggle","deck":0}}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"Do","params":{"target":"synth_note","deck":4,"note":60,"velocity":0.95,"on":true}}"#,
        ];
        for c in cmds {
            writeln!(writer, "{c}").unwrap();
        }
        writer.flush().unwrap();

        let mut line = String::new();
        for _ in 0..cmds.len() {
            line.clear();
            let n = reader.read_line(&mut line).unwrap();
            assert!(n > 0);
            assert!(line.contains("\"result\""), "unexpected rpc reply: {line}");
        }

        // Step deterministic headless audio ticks (EngineServiceState + V2HybridAudio + MasterBus + V2EngineBridge).
        for _ in 0..4 {
            daemon.step_tick();
        }

        writeln!(
            writer,
            r#"{{"jsonrpc":"2.0","id":7,"method":"Ask","params":{{"target":"snapshot"}}}}"#
        )
        .unwrap();
        writeln!(
            writer,
            r#"{{"jsonrpc":"2.0","id":8,"method":"Ask","params":{{"target":"perf_capture"}}}}"#
        )
        .unwrap();
        writer.flush().unwrap();

        line.clear();
        reader.read_line(&mut line).unwrap();
        let snap_val = JsonValue::parse(&line).unwrap();
        let snap = parse_snapshot_json(snap_val.get("result").unwrap()).unwrap();
        assert!((snap.master_bpm - 134.5).abs() < 0.01);
        assert_eq!(snap.active_decks, 8);
        assert!(snap.decks[0].playing);
        assert!(snap.decks[4].playing);
        assert!(
            snap.decks[4].level_peak > 0.01,
            "expected synth audio peak on deck E, got {}",
            snap.decks[4].level_peak
        );

        line.clear();
        reader.read_line(&mut line).unwrap();
        let pc_val = JsonValue::parse(&line).unwrap();
        let pc_res = pc_val.get("result").unwrap();
        assert_eq!(pc_res.get("active").and_then(JsonValue::as_bool), Some(true));
        assert!(pc_res.get("event_count").and_then(JsonValue::as_i64).unwrap_or(0) >= 2);
        assert_eq!(
            pc_res.get("frame_cursor").and_then(JsonValue::as_i64),
            Some((HEADLESS_BLOCK_FRAMES * 4) as i64)
        );
        assert!(daemon.perf.recording);
        assert_eq!(daemon.ticks_completed, 4);
    }

    #[test]
    fn door_attach_client_syncs_snapshots_and_forwards_actions() {
        let mut daemon = HeadlessDaemonRuntime::bind("127.0.0.1:0").expect("bind ephemeral door");
        let addr = daemon.bound_addr().expect("bound addr");

        let client = DoorAttachClient::connect(addr.to_string());
        let deadline = Instant::now() + Duration::from_secs(2);
        while !client.is_connected() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(client.is_connected(), "attach client failed to connect");

        client.send_action(DoorAction::SetMasterBpm { bpm: 129.0 });
        client.send_action(DoorAction::PlayToggle { deck: 1 });

        let mut synced = None;
        let mut last_snap = None;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            daemon.step_tick();
            if let Some(snap) = client.take_latest_snapshot() {
                last_snap = Some(snap.clone());
                if (snap.master_bpm - 129.0).abs() < 0.01 && snap.decks[1].playing {
                    synced = Some(snap);
                    break;
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        let srv_state = daemon.service.shared_state().lock().ok().map(|s| (s.master_bpm, s.decks[1].playing, s.epoch));
        let snap = synced.unwrap_or_else(|| {
            panic!(
                "expected attached client to observe updated remote snapshot; connected={}, err={:?}, last_snap={:?}, srv_state={:?}",
                client.is_connected(),
                client.last_error(),
                last_snap,
                srv_state
            )
        });
        assert!((snap.master_bpm - 129.0).abs() < 0.01);
        assert!(snap.decks[1].playing);
    }

    #[test]
    fn parse_cli_door_args_supports_service_daemon_and_daemon_ticks() {
        let daemon_args: Vec<String> = vec![
            "decks.exe".into(),
            "--service-daemon=127.0.0.1:0".into(),
            "--daemon-ticks".into(),
            "24".into(),
        ];
        assert_eq!(
            parse_cli_door_args(&daemon_args).unwrap(),
            Some(CliDoorMode::ServiceDaemon {
                bind_addr: "127.0.0.1:0".to_string(),
                max_ticks: Some(24),
            })
        );

        let default_daemon: Vec<String> = vec!["decks.exe".into(), "--service-daemon".into()];
        assert_eq!(
            parse_cli_door_args(&default_daemon).unwrap(),
            Some(CliDoorMode::ServiceDaemon {
                bind_addr: DEFAULT_HEADLESS_DOOR_ADDR.to_string(),
                max_ticks: None,
            })
        );

        let combo_err: Vec<String> = vec![
            "decks.exe".into(),
            "--service-daemon".into(),
            "--headless-service".into(),
        ];
        assert!(parse_cli_door_args(&combo_err).is_err());
    }
}
