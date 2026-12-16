//! DECKS v2.0.0 in-process `combine-engine` cutover & live Master Audio Tap (`\\.\pipe\combine-pcm-tap`).
//!
//! Wires `EngineGraph`, `MasterBus`, `FlightRecorder`, and `MasterTapProducer` / `MasterTapConsumer`
//! so DECKS runs on `combine-engine` in-process and streams conditioned stereo `f32` PCM frames
//! to `\\.\pipe\combine-pcm-tap` (`COMBINE_PCM_TAP_PIPE`) off the audio thread.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use combine_engine::graph::EngineGraph;
use combine_engine::master_bus::{master_tap_ring, MasterBus, MasterTapConsumer};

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
        // Drain any pre-existing command if another test ran first.
        while bridge.poll_pipe_door_controls() {}

        let prev_gig = crate::pipe_door_server::is_gig_mode();
        crate::pipe_door_server::set_gig_mode(false);

        // Publish a snapshot and trigger queue via DoorMethod::Do on a test hub?
        // Verify public poll_pipe_door_controls path using pipe_door_server's global queue
        // by exercising the same JSON-RPC Do flow when piped or directly when none is queued.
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
            fn CloseHandle(h: *mut c_void) -> i32;
        }

        let pipe_name = format!(r"\\.\pipe\combine-pcm-tap-v2-test-{}", std::process::id());
        let mut bridge = V2EngineBridge::with_pipe_name(48_000.0, pipe_name.clone());

        // Push > MAX_STALE_KEEP_FRAMES while no server exists yet; worker should back off cleanly
        // and drain oversized stale frames instead of spinning or filling the ring indefinitely.
        let mut left = [0.25f32; 512];
        let mut right = [-0.25f32; 512];
        for _ in 0..14 {
            bridge.process_master_block(&mut left, &mut right);
        }
        thread::sleep(Duration::from_millis(60));

        // Now start the inbound pipe server after DECKS already started playing.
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

        // Push fresh frames once server is listening.
        let mut fresh_l = [0.1f32; 256];
        let mut fresh_r = [-0.1f32; 256];
        bridge.process_master_block(&mut fresh_l, &mut fresh_r);

        let received_bytes = reader.join().unwrap();
        assert!(received_bytes >= 256 * 8, "expected >= 2048 bytes, got {received_bytes}");
        drop(bridge);
    }
}
