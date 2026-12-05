//! DECKS v2.0.0 in-process `combine-engine` cutover & live Master Audio Tap (`\\.\pipe\combine-pcm-tap`).
//!
//! Wires `EngineGraph`, `MasterBus`, `FlightRecorder`, and `MasterTapProducer` / `MasterTapConsumer`
//! so DECKS runs on `combine-engine` in-process and streams conditioned stereo `f32` PCM frames
//! to `\\.\pipe\combine-pcm-tap` (`COMBINE_PCM_TAP_PIPE`) off the audio thread.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use combine_engine::graph::EngineGraph;
use combine_engine::master_bus::{master_tap_ring, MasterBus, MasterTapConsumer};

pub const DEFAULT_PCM_TAP_PIPE: &str = r"\\.\pipe\combine-pcm-tap";

pub fn pcm_tap_pipe_name() -> String {
    std::env::var("COMBINE_PCM_TAP_PIPE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PCM_TAP_PIPE.to_string())
}

pub struct V2EngineBridge {
    pub graph: EngineGraph,
    pub master_bus: MasterBus,
    stop: Arc<AtomicBool>,
    tap_thread: Option<thread::JoinHandle<()>>,
}

impl V2EngineBridge {
    pub fn new(sample_rate: f32, start_pipe_worker: bool) -> Self {
        let graph = EngineGraph::new(sample_rate);
        let mut master_bus = MasterBus::new();
        let (tap_tx, tap_rx) = master_tap_ring(16_384);
        master_bus.attach_tap(tap_tx);

        let stop = Arc::new(AtomicBool::new(false));
        let tap_thread = if start_pipe_worker {
            let stop_c = stop.clone();
            let pipe_name = pcm_tap_pipe_name();
            Some(thread::spawn(move || run_pcm_tap_worker(tap_rx, pipe_name, stop_c)))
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
    let mut bytes = Vec::with_capacity(2048 * 8);
    let mut pipe: Option<std::fs::File> = None;

    while !stop.load(Ordering::Relaxed) {
        bytes.clear();
        while let Some(frame) = rx.pop() {
            bytes.extend_from_slice(&frame.left.to_le_bytes());
            bytes.extend_from_slice(&frame.right.to_le_bytes());
            if bytes.len() >= 2048 * 8 {
                break;
            }
        }
        if bytes.is_empty() {
            thread::sleep(Duration::from_millis(4));
            continue;
        }
        if pipe.is_none() {
            pipe = std::fs::OpenOptions::new().write(true).open(&pipe_name).ok();
        }
        if let Some(ref mut f) = pipe {
            if f.write_all(&bytes).is_err() {
                pipe = None;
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
}
