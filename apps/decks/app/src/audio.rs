//! Opens the sound card(s) and feeds them from the engine. While a stream plays, its callback
//! borrows the engine from an `EngineSlot` (rt.rs); a supervisor thread opens the streams, takes
//! the engine back when a device fails, stops calling back (the watchdog) or another one is
//! chosen, stops the old streams on a thread of their own (a wedged driver may never return), and
//! reopens the device (or the default output when it is gone) with backoff.

use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

use crate::engine::{MAX_BLOCK, RingIn, Routing};
use crate::health::{DeviceInfo, Stats};
use crate::rt::{EngineSlot, RtEngine};

/// The open main output, as the header shows it.
pub struct AudioOut {
    pub description: String,
    pub phones_status: String,
}

/// Default sample rate used when there is no sound card.
pub const FALLBACK_SR: f32 = 44100.0;

/// Frames the sound card asks for per callback (the buffer size), 0 until it has run.
pub(crate) static BUFFER_FRAMES: AtomicU32 = AtomicU32::new(0);pub fn buffer_frames() -> u32 {
    BUFFER_FRAMES.load(Relaxed)
}

/// LOAD indicator (manual 655-658): the part of each buffer's time the audio processing needs,
/// 0..1 (peak, falling back slowly), stored as f32 bits.
pub(crate) static CPU_LOAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);pub fn cpu_load() -> f32 {
    f32::from_bits(CPU_LOAD.load(std::sync::atomic::Ordering::Relaxed))
}
pub(crate) fn note_load(used: std::time::Duration, frames: usize, rate: u32) {    let budget = frames as f64 / rate.max(1) as f64;
    let l = (used.as_secs_f64() / budget.max(1e-6)) as f32;
    let old = cpu_load();
    let v = if l > old { l } else { old * 0.97 + l * 0.03 };
    CPU_LOAD.store(v.min(2.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Names of all sound inputs (Preferences > Input Routing > Input Aux).
pub fn list_inputs() -> Vec<String> {
    let host = cpal::default_host();
    match host.input_devices() {
        Ok(devs) => devs.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect(),
        Err(_) => Vec::new(),
    }
}

/// Open an input device for Input Aux at the main output's rate: its samples (stereo,
/// interleaved) go into `ring`, which the engine reads (it skips what is too far behind).
pub fn start_input(name: &str, rate: u32, mut ring: RingIn) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let dev = host
        .input_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.description().map(|x| x.name() == name).unwrap_or(false))
        .ok_or("input device not found")?;
    let ranges: Vec<_> = dev.supported_input_configs().map_err(|e| e.to_string())?.collect();
    let pick = ranges
        .iter()
        .filter(|r| r.min_sample_rate() <= rate && rate <= r.max_sample_rate())
        .find(|r| r.sample_format() == cpal::SampleFormat::F32)
        .cloned()
        .ok_or_else(|| format!("the input can't record at {:.1} kHz like the main output", rate as f32 / 1000.0))?;
    let cfg = pick.with_sample_rate(rate).config();
    let ch = (cfg.channels as usize).max(1);
    let stream = dev
        .build_input_stream(
            cfg,
            move |data: &[f32], _| {
                for f in data.chunks(ch) {
                    if ring.slots() < 2 {
                        // the engine is not reading (no output running): drop the rest
                        break;
                    }
                    let l = f[0];
                    let r = if f.len() > 1 { f[1] } else { l };
                    let _ = ring.push(l);
                    let _ = ring.push(r);
                }
            },
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}


mod setup;
mod watcher;
mod supervisor;
mod cpal_backend;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use setup::*;
#[allow(unused_imports)]
pub(crate) use watcher::*;
#[allow(unused_imports)]
pub(crate) use supervisor::*;
#[allow(unused_imports)]
pub(crate) use cpal_backend::*;
