//! DECKS v2.1.0 in-process `combine-engine` cutover:
//! - `EngineService` / `TcpDoorServer` bridge (`service_door`)
//! - 8-deck hybrid E-H (`Synth` / `StemRemix` / `LiveInput`) + `DrumFillEngine` (`hybrid_decks`)
//! - External plugin insert host slot config & directory discovery (`plugin_slots`)
//! - Live `PerfCapture` + offline WAV export (`perf_export`)
//! - Hot-reloadable controller macro scripting (`macro_scripts`)
//! - Live Master Audio Tap (`\\.\pipe\combine-pcm-tap`).

pub mod clock_quant;
pub mod dvs;
pub mod hybrid_decks;
pub mod macro_scripts;
pub mod perf_export;
pub mod plugin_slots;
pub mod service_door;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use combine_engine::graph::EngineGraph;
use combine_engine::master_bus::{master_tap_ring, MasterBus, MasterTapConsumer};
use combine_engine::service::DoorAction;

#[allow(unused_imports)]
pub use clock_quant::{
    AtomicEhClockSync, QuantGrid, beat_to_tick, phase_error_ticks, quantize_nearest_tick,
    quantize_next_tick, quantize_trellis_event, tick_to_beat,
};
pub use hybrid_decks::{
    EH_DECKS, HybridSlotConfig, SynthOscMode, V2HybridAudio, V2RtShared, deck_kind_label,
    next_deck_kind,
};
#[allow(unused_imports)]
pub use dvs::{
    AtomicDvsDeckTelemetry, DvsDeckSnapshot, carrier_label, direction_label, next_carrier,
    rpm_mode_label,
};
pub use macro_scripts::{LocalMacroScriptEngine, MacroScriptRuntime};
pub use perf_export::PerfCaptureSession;
pub use plugin_slots::{PluginInsertRack, PluginTarget};
#[allow(unused_imports)]
pub use service_door::{DoorAttachClient, EngineServiceBridge, run_service_daemon};

pub const DEFAULT_PCM_TAP_PIPE: &str = r"\\.\pipe\combine-pcm-tap";

const INITIAL_RETRY_BACKOFF: Duration = Duration::from_millis(10);
const MAX_RETRY_BACKOFF: Duration = Duration::from_millis(250);
const IDLE_POLL: Duration = Duration::from_millis(4);
const CONNECT_SLEEP_SLICE: Duration = Duration::from_millis(10);
const MAX_CHUNK_FRAMES: usize = 2048;
const MAX_STALE_KEEP_FRAMES: usize = 4096;

pub fn pcm_tap_pipe_name() -> String {
    std::env::var("COMBINE_PCM_TAP_PIPE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PCM_TAP_PIPE.to_string())
}

#[inline]
fn next_retry_backoff(current: Duration) -> Duration {
    current.saturating_mul(2).min(MAX_RETRY_BACKOFF)
}

fn drain_oversized_ring(rx: &mut MasterTapConsumer, max_keep_frames: usize) -> usize {
    let available = rx.slots();
    if available <= max_keep_frames {
        return 0;
    }
    let to_drop = available - max_keep_frames;
    let mut dropped = 0usize;
    for _ in 0..to_drop {
        if rx.pop().is_some() {
            dropped += 1;
        } else {
            break;
        }
    }
    dropped
}

pub struct V2EngineBridge {
    pub graph: EngineGraph,
    pub master_bus: MasterBus,
    stop: Arc<AtomicBool>,
    tap_thread: Option<thread::JoinHandle<()>>,
}

impl V2EngineBridge {
    pub fn new(sample_rate: f32, start_pipe_worker: bool) -> Self {
        Self::create(sample_rate, start_pipe_worker, None)
    }

    pub fn with_pipe_name(sample_rate: f32, pipe_name: impl Into<String>) -> Self {
        Self::create(sample_rate, true, Some(pipe_name.into()))
    }

    fn create(sample_rate: f32, start_pipe_worker: bool, explicit_pipe: Option<String>) -> Self {
        let graph = EngineGraph::new(sample_rate);
        let mut master_bus = MasterBus::new();
        let (tap_tx, tap_rx) = master_tap_ring(16_384);
        master_bus.attach_tap(tap_tx);

        let stop = Arc::new(AtomicBool::new(false));
        let tap_thread = if start_pipe_worker {
            let stop_c = stop.clone();
            let pipe_name = explicit_pipe.unwrap_or_else(pcm_tap_pipe_name);
            Some(
                thread::Builder::new()
                    .name("combine-pcm-tap".into())
                    .spawn(move || run_pcm_tap_worker(tap_rx, pipe_name, stop_c))
                    .expect("spawn combine-pcm-tap worker"),
            )
        } else {
            None
        };

        Self {
            graph,
            master_bus,
            stop,
            tap_thread,
        }
    }

    /// Zero-alloc audio-thread master bus conditioning & tap push.
    #[inline]
    pub fn process_master_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.master_bus.process_block(left, right);
    }

    pub fn apply_master_control(&mut self, cmd: combine_api::pipe_door::MasterControlCmd) {
        self.master_bus.apply_control(cmd);
    }

    /// Poll any pending `Scope::Control` `MasterControlCmd` from `pipe_door_server`
    /// and apply it to `self.master_bus`. Returns `true` if a command was applied.
    pub fn poll_pipe_door_controls(&mut self) -> bool {
        if let Some(cmd) = crate::pipe_door_server::take_pending_master_control() {
            self.apply_master_control(cmd);
            true
        } else {
            false
        }
    }
}

impl Drop for V2EngineBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.tap_thread.take() {
            let _ = h.join();
        }
    }
}

/// Snapshot mirror used by `--attach-door` to avoid echoing remote updates back to the daemon.
#[derive(Debug, Clone, PartialEq)]
pub struct AttachMirrorState {
    pub last_epoch: u32,
    pub master_bpm: f32,
    pub active_decks: u8,
    pub playing: [bool; 8],
    pub faders: [f32; 8],
}

/// UI-side runtime coordinator owned by `App` linking `EngineServiceBridge`, E-H configs,
/// `PluginInsertRack`, `PerfCaptureSession`, and `LocalMacroScriptEngine`.
pub struct V2AppRuntime {
    pub shared: Arc<V2RtShared>,
    pub service: EngineServiceBridge,
    pub attach_client: Option<DoorAttachClient>,
    pub attach_mirror: Option<AttachMirrorState>,
    pub eh_slots: [HybridSlotConfig; EH_DECKS],
    pub plugins: PluginInsertRack,
    pub perf: PerfCaptureSession,
    pub scripts: LocalMacroScriptEngine,
    pub selected_eh_slot: usize,
    script_poll_div: u8,
}

impl V2AppRuntime {
    pub fn new(shared: Arc<V2RtShared>, master_bpm: f32, sample_rate: u32, scripts_dir: Option<PathBuf>) -> Self {
        let eh_slots = [
            HybridSlotConfig { freq_hz: 55.0, osc_mode: SynthOscMode::SubBass, ..HybridSlotConfig::default() },
            HybridSlotConfig { freq_hz: 110.0, osc_mode: SynthOscMode::Saw, ..HybridSlotConfig::default() },
            HybridSlotConfig { freq_hz: 220.0, osc_mode: SynthOscMode::Pulse, ..HybridSlotConfig::default() },
            HybridSlotConfig { freq_hz: 330.0, osc_mode: SynthOscMode::Sine, ..HybridSlotConfig::default() },
        ];
        Self {
            shared,
            service: EngineServiceBridge::new(master_bpm),
            attach_client: None,
            attach_mirror: None,
            eh_slots,
            plugins: PluginInsertRack::new(sample_rate, crate::engine::MAX_BLOCK as u32),
            perf: PerfCaptureSession::new(sample_rate, env!("CARGO_PKG_VERSION")),
            scripts: LocalMacroScriptEngine::new(scripts_dir),
            selected_eh_slot: 0,
            script_poll_div: 0,
        }
    }

    pub fn attach_plugin_endpoints(
        &mut self,
        endpoints: Option<(
            rtrb::Producer<plugin_slots::PluginSlotOp>,
            rtrb::Consumer<Box<dyn combine_engine::plugin_runtime::PluginBlock>>,
        )>,
    ) {
        if let Some(ep) = endpoints {
            self.plugins.attach_rt_channels(ep);
        }
    }

    pub fn attach_to_door(&mut self, addr: &str) {
        self.attach_client = Some(DoorAttachClient::connect(addr));
        self.attach_mirror = None;
    }

    /// Push UI/E-H/DrumFill/Plugin slot flags into lock-free atomics for the audio thread.
    pub fn push_rt_controls(&self, eh_bank_enabled: bool, drum_fill_on: bool, drum_fill_density: f32, drum_fill_div: u8) {
        self.shared.eh_bank_enabled.store(eh_bank_enabled, Ordering::Relaxed);
        self.shared.drum_fill_on.store(drum_fill_on, Ordering::Relaxed);
        self.shared
            .drum_fill_density_bits
            .store(drum_fill_density.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.shared.drum_fill_div.store(drum_fill_div, Ordering::Relaxed);
        self.shared.plugin_chain_enabled.store(self.plugins.chain_enabled, Ordering::Relaxed);
        for (i, slot) in self.eh_slots.iter().enumerate() {
            self.shared.slots[i].store(*slot);
        }
        let summaries = self.plugins.summaries();
        for i in 0..2 {
            if let Some(s) = summaries.get(i) {
                self.shared.plugin_slot_bypass[i].store(s.bypassed, Ordering::Relaxed);
            }
        }
    }

    /// Poll headless `TcpDoorServer` actions & hot-reloadable `.cscript` files every few UI frames.
    pub fn step_polls(&mut self) -> (Vec<DoorAction>, usize) {
        let door_actions = self.service.poll_actions();
        self.script_poll_div = self.script_poll_div.wrapping_add(1);
        let reloaded = if self.script_poll_div % 20 == 0 {
            self.scripts.poll_hot_reload().unwrap_or(0)
        } else {
            0
        };
        (door_actions, reloaded)
    }
}

fn run_pcm_tap_worker(mut rx: MasterTapConsumer, pipe_name: String, stop: Arc<AtomicBool>) {
    let mut bytes = Vec::with_capacity(MAX_CHUNK_FRAMES * 8);
    let mut pipe: Option<std::fs::File> = None;
    let mut backoff = INITIAL_RETRY_BACKOFF;
    let mut next_retry = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        if pipe.is_none() {
            let _ = drain_oversized_ring(&mut rx, MAX_STALE_KEEP_FRAMES);
            let now = Instant::now();
            if now < next_retry {
                let wait = (next_retry - now).min(CONNECT_SLEEP_SLICE);
                thread::sleep(wait);
                continue;
            }
            match std::fs::OpenOptions::new().write(true).open(&pipe_name) {
                Ok(f) => {
                    let _ = drain_oversized_ring(&mut rx, MAX_STALE_KEEP_FRAMES);
                    backoff = INITIAL_RETRY_BACKOFF;
                    pipe = Some(f);
                }
                Err(_) => {
                    next_retry = Instant::now() + backoff;
                    backoff = next_retry_backoff(backoff);
                    thread::sleep(CONNECT_SLEEP_SLICE.min(backoff));
                    continue;
                }
            }
        }

        bytes.clear();
        while let Some(frame) = rx.pop() {
            bytes.extend_from_slice(&frame.left.to_le_bytes());
            bytes.extend_from_slice(&frame.right.to_le_bytes());
            if bytes.len() >= MAX_CHUNK_FRAMES * 8 {
                break;
            }
        }
        if bytes.is_empty() {
            thread::sleep(IDLE_POLL);
            continue;
        }
        if let Some(ref mut f) = pipe {
            if f.write_all(&bytes).is_err() {
                pipe = None;
                let _ = drain_oversized_ring(&mut rx, MAX_STALE_KEEP_FRAMES);
                backoff = INITIAL_RETRY_BACKOFF;
                next_retry = Instant::now() + backoff;
                backoff = next_retry_backoff(backoff);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v2_engine_bridge_conditions_master_bus_and_feeds_tap_ring() {
        let mut bus = MasterBus::new();
        let (tx, mut rx) = master_tap_ring(256);
        bus.attach_tap(tx);

        let mut left = [0.25f32; 64];
        let mut right = [-0.25f32; 64];
        bus.process_block(&mut left, &mut right);

        let mut drained = 0usize;
        while rx.pop().is_some() {
            drained += 1;
        }
        assert_eq!(drained, 64);

        let bridge = V2EngineBridge::new(48_000.0, false);
        assert!(bridge.graph.decks.len() >= 4);
    }

    #[test]
    fn retry_backoff_grows_exponentially_and_caps_at_250ms() {
        let mut d = INITIAL_RETRY_BACKOFF;
        assert_eq!(d, Duration::from_millis(10));
        d = next_retry_backoff(d);
        assert_eq!(d, Duration::from_millis(20));
        d = next_retry_backoff(d);
        assert_eq!(d, Duration::from_millis(40));
        d = next_retry_backoff(d);
        assert_eq!(d, Duration::from_millis(80));
        d = next_retry_backoff(d);
        assert_eq!(d, Duration::from_millis(160));
        d = next_retry_backoff(d);
        assert_eq!(d, Duration::from_millis(250));
        d = next_retry_backoff(d);
        assert_eq!(d, Duration::from_millis(250));
    }

    #[test]
    fn poll_pipe_door_controls_applies_pending_master_control() {
        use combine_api::pipe_door::MasterControlCmd;

        let mut bridge = V2EngineBridge::new(48_000.0, false);
        while bridge.poll_pipe_door_controls() {}

        let prev_gig = crate::pipe_door_server::is_gig_mode();
        crate::pipe_door_server::set_gig_mode(false);
        assert!(!bridge.poll_pipe_door_controls());

        let cmd = MasterControlCmd {
            eq_hi: 1.35,
            eq_mid: 0.85,
            eq_lo: 1.15,
            comp_thresh_db: -12.0,
            limiter_ceiling_db: -1.5,
        };
        crate::pipe_door_server::queue_master_control_for_test(cmd);
        assert!(bridge.poll_pipe_door_controls());
        assert!(!bridge.poll_pipe_door_controls());
        assert!((bridge.master_bus.eq_high - 1.35).abs() < 1e-5);
        assert!((bridge.master_bus.eq_mid - 0.85).abs() < 1e-5);
        assert!((bridge.master_bus.eq_low - 1.15).abs() < 1e-5);
        let expected_thresh = 10.0f32.powf(-12.0 / 20.0);
        let expected_ceil = 10.0f32.powf(-1.5 / 20.0);
        assert!((bridge.master_bus.comp_threshold - expected_thresh).abs() < 1e-5);
        assert!((bridge.master_bus.limiter_ceiling - expected_ceil).abs() < 1e-5);

        crate::pipe_door_server::set_gig_mode(prev_gig);
    }

    #[cfg(windows)]
    #[test]
    fn pcm_tap_worker_attaches_after_late_server_start_and_drains_stale_frames() {
        use std::ffi::c_void;
        use std::fs::File;
        use std::io::Read;
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::io::FromRawHandle;

        const INVALID_HANDLE: isize = -1;
        const PIPE_ACCESS_INBOUND: u32 = 0x0000_0001;
        const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
        const PIPE_WAIT: u32 = 0x0000_0000;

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
        }
        use crate::win_ffi::CloseHandle;

        let pipe_name = format!(r"\\.\pipe\combine-pcm-tap-v2-test-{}", std::process::id());
        let mut bridge = V2EngineBridge::with_pipe_name(48_000.0, pipe_name.clone());

        let mut left = [0.25f32; 512];
        let mut right = [-0.25f32; 512];
        for _ in 0..14 {
            bridge.process_master_block(&mut left, &mut right);
        }
        thread::sleep(Duration::from_millis(60));

        let wname: Vec<u16> = std::ffi::OsStr::new(&pipe_name)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let h = unsafe {
            CreateNamedPipeW(
                wname.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_WAIT,
                4,
                65_536,
                65_536,
                0,
                std::ptr::null_mut(),
            )
        };
        let h_raw = h as isize;
        assert_ne!(h_raw, INVALID_HANDLE, "CreateNamedPipeW failed");

        let reader = thread::spawn(move || {
            let h = h_raw as *mut c_void;
            let connected = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) };
            if connected == 0 {
                let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                if err != 535 {
                    unsafe { CloseHandle(h) };
                    panic!("ConnectNamedPipe failed: {err}");
                }
            }
            let mut f = unsafe { File::from_raw_handle(h) };
            let mut buf = [0u8; 4096];
            let mut total = 0usize;
            for _ in 0..8 {
                match f.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        total += n;
                        if total >= 256 * 8 {
                            break;
                        }
                    }
                }
            }
            total
        });

        let mut fresh_l = [0.1f32; 256];
        let mut fresh_r = [-0.1f32; 256];
        bridge.process_master_block(&mut fresh_l, &mut fresh_r);

        let received_bytes = reader.join().unwrap();
        assert!(received_bytes >= 256 * 8, "expected >= 2048 bytes, got {received_bytes}");
        drop(bridge);
    }

    #[test]
    fn engine_service_tcp_door_roundtrip_queues_actions_for_decks() {
        use std::io::{BufRead, BufReader, Write as _};
        use std::net::TcpStream;

        let mut svc = EngineServiceBridge::new(126.0);
        let addr = svc.start_tcp("127.0.0.1:0", combine_api::console::Scope::Control).unwrap();
        svc.sync_from_decks(128.0, 8, false, false, [true; 8], [0.8; 8]);

        let mut stream = TcpStream::connect(addr).unwrap();
        writeln!(stream, r#"{{"jsonrpc":"2.0","id":1,"method":"Hello","params":{{"scope":"control"}}}}"#).unwrap();
        writeln!(stream, r#"{{"jsonrpc":"2.0","id":2,"method":"Do","params":{{"target":"master_bpm","bpm":132.5}}}}"#).unwrap();
        writeln!(stream, r#"{{"jsonrpc":"2.0","id":3,"method":"Do","params":{{"target":"play_toggle","deck":4}}}}"#).unwrap();
        stream.flush().unwrap();

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        for _ in 0..3 {
            line.clear();
            let n = reader.read_line(&mut line).unwrap();
            assert!(n > 0);
            assert!(line.contains("\"result\""), "unexpected rpc reply: {line}");
        }

        let actions = svc.poll_actions();
        assert_eq!(actions.len(), 2);
        assert!(matches!(actions[0], DoorAction::SetMasterBpm { bpm } if (bpm - 132.5).abs() < 0.01));
        assert!(matches!(actions[1], DoorAction::PlayToggle { deck: 4 }));
    }

    #[test]
    fn eight_deck_hybrid_synth_and_drum_fill_synthesize_audio_and_bypass_cleanly() {
        let shared = V2RtShared::new();
        let mut audio = V2HybridAudio::new(48_000.0);
        let aux = [[0.0f32; 2]; 256];
        let mut l = [0.0f32; 256];
        let mut r = [0.0f32; 256];

        // Idle -> exact zero output.
        audio.process_hybrid_and_fills(&shared, 256, 48_000.0, 128.0, 0.0, &aux, &mut l, &mut r);
        assert_eq!(l.iter().map(|v| v.abs()).sum::<f32>(), 0.0);

        // Enable Synth on Deck E (slot 0) + Drum Fill buildup.
        shared.slots[0].store(HybridSlotConfig {
            kind: combine_engine::deck_dsp::DeckKind::Synth,
            active: true,
            gain: 0.5,
            freq_hz: 110.0,
            cutoff_norm: 0.8,
            osc_mode: SynthOscMode::Saw,
            route: combine_engine::graph::DeckBusRoute::Main,
        });
        shared.drum_fill_on.store(true, Ordering::Relaxed);
        shared.drum_fill_density_bits.store(0.85f32.to_bits(), Ordering::Relaxed);
        shared.trigger_drum_fill_buildup();

        audio.process_hybrid_and_fills(&shared, 256, 48_000.0, 128.0, 15.0, &aux, &mut l, &mut r);
        let peak = l.iter().chain(r.iter()).map(|v| v.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.01, "expected E-H synth + drum fill audio output, peak={peak}");
        assert!(shared.buildup_active.load(Ordering::Relaxed));
    }

    #[test]
    fn plugin_rack_perf_capture_wav_export_and_macro_script_hot_reload_work() {
        let dir = std::env::temp_dir().join(format!("decks-v21-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 1. Plugin insert rack: queue smoothed gain param & process chain + scan folder.
        let mut rack = PluginInsertRack::new(48_000, 512);
        assert_eq!(rack.summaries().len(), 2);
        assert!(rack.queue_slot_param(0, 0, 0.75));
        let mut l = [0.25f32; 64];
        let mut r = [-0.25f32; 64];
        assert_eq!(rack.host.process_chain(&mut l, &mut r), 1);
        std::fs::write(dir.join("test-synth.vst3"), b"stub").unwrap();
        assert_eq!(rack.scan_custom_dir(&dir), 1);

        // 2. PerfCapture live recording + JSON save + deterministic offline WAV export.
        let mut perf = PerfCaptureSession::new(48_000, env!("CARGO_PKG_VERSION"));
        perf.start_recording(48_000, 8, [false; 8], [1.0; 8], 0.5);
        perf.capture_frame_diff(0.0, 0.0, [true, false, false, false, false, false, false, false], [0.85; 8], 0.6);
        perf.stop_recording();
        assert!(!perf.script.events.is_empty());
        let json_path = dir.join("mix.perf.json");
        let wav_path = dir.join("mix.wav");
        perf.save_json(&json_path).unwrap();
        assert!(json_path.exists());
        let mut tracks = std::collections::BTreeMap::new();
        tracks.insert(0u8, (vec![0.1f32; 1024], vec![0.1f32; 1024]));
        perf.export_offline_wav(&wav_path, 512, tracks).unwrap();
        let wav = std::fs::read(&wav_path).unwrap();
        assert!(wav.starts_with(b"RIFF") && wav.len() == 44 + 512 * 4);

        // 3. Hot-reloadable macro script runtime.
        let script_path = dir.join("live.cscript");
        std::fs::write(&script_path, "on pad1 -> drum_fill on\non pad1 -> eh_slot 0 on\n").unwrap();
        let mut vm = LocalMacroScriptEngine::new(Some(dir.clone()));
        assert_eq!(vm.loaded_scripts().len(), 1);
        assert_eq!(vm.dispatch_trigger("pad1", 1.0).len(), 2);

        // Modify file mtime/contents -> hot reload detects change.
        std::thread::sleep(Duration::from_millis(30));
        std::fs::write(&script_path, "on pad1 -> buildup\non fader -> crossfader 0.5\n").unwrap();
        assert_eq!(vm.poll_hot_reload().unwrap(), 1);
        assert_eq!(vm.dispatch_trigger("pad1", 1.0), vec![macro_scripts::ScriptCommand::TriggerBuildup]);
        assert_eq!(vm.dispatch_trigger("fader", 0.0), vec![macro_scripts::ScriptCommand::SetCrossfader { value: 0.5 }]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plugin_rack_rtrb_attach_processes_deck_and_master_and_win32_editor_lifecycle() {
        use combine_api::plugin_host::{PluginDescriptor, PluginFormat, PluginId};
        use combine_engine::plugin_runtime::{MockVst3IpcAdapter, Vst3BridgeTransport};
        use combine_io::plugin_host::{EditorSize, MockPluginEditorView};

        let shared = V2RtShared::new();
        let mut audio = V2HybridAudio::new(48_000.0);
        let mut rack = PluginInsertRack::new(48_000, 512);
        rack.attach_rt_channels(audio.take_plugin_ui_endpoints().expect("ui endpoints available once"));
        assert!(audio.take_plugin_ui_endpoints().is_none());

        let mut deck_adapter = MockVst3IpcAdapter::default();
        deck_adapter
            .send_init(
                PluginDescriptor {
                    id: PluginId(77),
                    format: PluginFormat::ClapAdapter,
                    latency_samples: 0,
                    in_process: false,
                },
                48_000,
                512,
            )
            .unwrap();
        let deck_sum = rack
            .attach_transport_slot(
                PluginTarget::Deck(0),
                PluginId(77),
                PluginFormat::Clap,
                "MockDeckFx",
                None,
                Vec::new(),
                Box::new(deck_adapter),
            )
            .unwrap();
        assert_eq!(deck_sum.plugin_id, 77);
        assert_eq!(rack.target_summaries(PluginTarget::Deck(0)).len(), 1);

        let mut master_adapter = MockVst3IpcAdapter::default();
        master_adapter
            .send_init(
                PluginDescriptor {
                    id: PluginId(88),
                    format: PluginFormat::Vst3Adapter,
                    latency_samples: 0,
                    in_process: false,
                },
                48_000,
                512,
            )
            .unwrap();
        let master_before = rack.target_summaries(PluginTarget::Master).len();
        rack.attach_transport_slot(
            PluginTarget::Master,
            PluginId(88),
            PluginFormat::Vst3Adapter,
            "MockMasterFx",
            None,
            Vec::new(),
            Box::new(master_adapter),
        )
        .unwrap();
        assert_eq!(rack.target_summaries(PluginTarget::Master).len(), master_before + 1);

        shared.plugin_chain_enabled.store(true, std::sync::atomic::Ordering::Relaxed);
        audio.prepare_block(&shared, 256, 48_000.0, 120.0, 0.0, &[]);
        assert!(audio.has_deck_inserts(0));
        assert!(audio.has_master_inserts(&shared));

        let mut stereo = vec![[0.25f32, -0.25f32]; 256];
        audio.process_deck_inserts(0, &mut stereo);
        assert!(stereo.iter().flatten().all(|s| s.is_finite()));

        let mut interleaved = vec![0.1f32; 512];
        audio.process_master_inserts_interleaved(&shared, &mut interleaved, 2, [Some(0), Some(1)]);
        assert!(interleaved.iter().all(|s| s.is_finite()));

        // Native HWND editor host open / resize / pump / close lifecycle on the UI thread.
        let view = MockPluginEditorView::new(EditorSize { width: 480, height: 320 }, true);
        let opened = rack
            .open_editor_with_view(
                PluginTarget::Deck(0),
                0,
                "DECKS | Deck A - MockDeckFx",
                Box::new(view),
                None,
                false,
            )
            .unwrap();
        assert_eq!(opened, EditorSize { width: 480, height: 320 });
        assert_eq!(rack.open_editor_count(), 1);
        assert!(rack.target_summaries(PluginTarget::Deck(0))[0].editor_open);

        let resized = rack
            .resize_editor(PluginTarget::Deck(0), 0, EditorSize { width: 640, height: 400 })
            .unwrap();
        assert_eq!(resized, EditorSize { width: 640, height: 400 });
        rack.pump_editors();
        assert!(rack.has_open_editor(PluginTarget::Deck(0), 0));

        // Detach closes open HWND editor and returns the retired block through the trash ring off-RT.
        assert!(rack.detach_slot(PluginTarget::Deck(0), 0));
        assert_eq!(rack.open_editor_count(), 0);
        audio.prepare_block(&shared, 256, 48_000.0, 120.0, 0.0, &[]);
        assert!(!audio.has_deck_inserts(0));
        assert_eq!(rack.drain_trash(), 1);
    }
}
