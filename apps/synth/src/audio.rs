//! Lock-free `cpal` live stereo audio output driver for Combine Synthesizer & Groovebox.
//!
//! Uses a wait-free SPSC `Copy` command ring buffer (UI -> RT) and atomic telemetry/scope
//! slots (RT -> UI) so the real-time audio callback never locks, blocks, drops to silence
//! on `try_lock()`, or performs heap allocations (`Vec::clone()`).

use crate::dsp::{PatchParams, PolySynth, SynthPatch};
use crate::groovebox::{
    GroovePadSpec, GrooveStep, GrooveboxEngine, GrooveboxPattern, PadParams, SynthLaneStep,
    NUM_PADS,
};
use crate::sequencer::{SeqStep, Sequencer, NUM_STEPS};
use crate::sync::SampleClockLock;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const SCOPE_LEN: usize = 256;
const CMD_RING_CAP: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineMode {
    Groovebox,
    PolySynth,
}

/// Copy-only Groovebox pattern parameters for lock-free UI -> RT updates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroovePatternParams {
    pub bpm: f32,
    pub swing: f32,
    pub pad_steps: [[GrooveStep; NUM_STEPS]; NUM_PADS],
    pub synth_lane: [SynthLaneStep; NUM_STEPS],
}

impl From<&GrooveboxPattern> for GroovePatternParams {
    fn from(p: &GrooveboxPattern) -> Self {
        Self {
            bpm: p.bpm,
            swing: p.swing,
            pad_steps: p.pad_steps,
            synth_lane: p.synth_lane,
        }
    }
}

/// Copy-only commands sent from UI to the real-time audio thread over a lock-free SPSC ring.
#[derive(Clone, Copy, Debug)]
pub enum AudioCommand {
    SetMode(EngineMode),
    SetPatch(PatchParams),
    SetSequencer {
        bpm: f32,
        gate: f32,
        running: bool,
        steps: [SeqStep; NUM_STEPS],
    },
    ResetSequencer,
    SetGroovebox {
        running: bool,
        pattern: GroovePatternParams,
    },
    SetGroovePads([PadParams; NUM_PADS]),
    ResetGroovebox,
    SyncToLock(SampleClockLock),
    NoteOn {
        note: u8,
        velocity: f32,
    },
    NoteOff {
        note: u8,
    },
    AllNotesOff,
    TriggerPad {
        pad_idx: usize,
        velocity: f32,
        accent: bool,
    },
}

/// Wait-free Single-Producer Single-Consumer (UI -> RT) `Copy` command ring buffer.
pub struct CommandRing {
    head: AtomicUsize,
    tail: AtomicUsize,
    slots: [UnsafeCell<AudioCommand>; CMD_RING_CAP],
}

// Safety: SPSC discipline — only the UI thread calls `push` and only the RT thread (or stopped UI) calls `pop`/`clear`.
// Every `AudioCommand` variant is `Copy + Send + 'static`.
unsafe impl Send for CommandRing {}
unsafe impl Sync for CommandRing {}

impl Default for CommandRing {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandRing {
    pub fn new() -> Self {
        Self {
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            slots: [const { UnsafeCell::new(AudioCommand::AllNotesOff) }; CMD_RING_CAP],
        }
    }

    /// Pushes a command from the producer (UI) thread. Returns `false` if full.
    pub fn push(&self, cmd: AudioCommand) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let next = (head + 1) % CMD_RING_CAP;
        if next == self.tail.load(Ordering::Acquire) {
            return false;
        }
        // Safety: `head` slot is exclusively owned by producer until `head` is published with `Release`.
        unsafe {
            *self.slots[head].get() = cmd;
        }
        self.head.store(next, Ordering::Release);
        true
    }

    /// Pops a command from the consumer (RT) thread.
    pub fn pop(&self) -> Option<AudioCommand> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None;
        }
        // Safety: `tail` slot was published with `Release` by producer and won't be overwritten until `tail` advances.
        let cmd = unsafe { *self.slots[tail].get() };
        let next = (tail + 1) % CMD_RING_CAP;
        self.tail.store(next, Ordering::Release);
        Some(cmd)
    }

    pub fn clear(&self) {
        let head = self.head.load(Ordering::Acquire);
        self.tail.store(head, Ordering::Release);
    }
}

/// Lock-free bridge between the UI thread and the real-time `cpal` audio callback.
pub struct AudioBridge {
    pub commands: CommandRing,
    pub active_voices: AtomicUsize,
    pub current_step: AtomicUsize,
    pub scope: [AtomicU32; SCOPE_LEN],
    pub pad_flash: [AtomicU32; NUM_PADS],
    stream_error_flag: AtomicBool,
    stream_error_msg: Mutex<Option<String>>,
}

impl Default for AudioBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioBridge {
    pub fn new() -> Self {
        Self {
            commands: CommandRing::new(),
            active_voices: AtomicUsize::new(0),
            current_step: AtomicUsize::new(0),
            scope: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            pad_flash: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            stream_error_flag: AtomicBool::new(false),
            stream_error_msg: Mutex::new(None),
        }
    }

    /// Called by `cpal` error callback when an audio stream disconnects or fails.
    pub fn record_stream_error(&self, msg: String) {
        if let Ok(mut g) = self.stream_error_msg.lock() {
            *g = Some(msg);
        }
        self.stream_error_flag.store(true, Ordering::Release);
    }

    pub fn take_stream_error(&self) -> Option<String> {
        if !self.stream_error_flag.swap(false, Ordering::AcqRel) {
            return None;
        }
        self.stream_error_msg
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .or_else(|| Some("Audio stream interrupted".into()))
    }

    pub fn clear_error(&self) {
        self.stream_error_flag.store(false, Ordering::Release);
        if let Ok(mut g) = self.stream_error_msg.lock() {
            *g = None;
        }
    }

    pub fn read_scope_into(&self, dst: &mut Vec<f32>) {
        if dst.len() != SCOPE_LEN {
            dst.resize(SCOPE_LEN, 0.0);
        }
        for (slot, out) in self.scope.iter().zip(dst.iter_mut()) {
            *out = f32::from_bits(slot.load(Ordering::Relaxed));
        }
    }

    pub fn read_pad_flash(&self, dst: &mut [f32; NUM_PADS]) {
        for (slot, out) in self.pad_flash.iter().zip(dst.iter_mut()) {
            *out = f32::from_bits(slot.load(Ordering::Relaxed));
        }
    }
}

/// Real-time audio state owned exclusively by the audio thread (or by UI when audio is off).
#[derive(Clone)]
pub struct RtAudioState {
    pub mode: EngineMode,
    pub synth: PolySynth,
    pub sequencer: Sequencer,
    pub groovebox: GrooveboxEngine,
}

impl RtAudioState {
    pub fn new(sample_rate: f64, patch: SynthPatch, sequencer: Sequencer) -> Self {
        let synth = PolySynth::new(sample_rate, patch);
        let groovebox = GrooveboxEngine::new(sample_rate, GrooveboxPattern::default());
        Self {
            mode: EngineMode::Groovebox,
            synth,
            sequencer,
            groovebox,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.synth.set_sample_rate(sample_rate);
        self.groovebox.set_sample_rate(sample_rate);
    }

    pub fn apply_command(&mut self, cmd: AudioCommand) {
        match cmd {
            AudioCommand::SetMode(m) => self.mode = m,
            AudioCommand::SetPatch(p) => self.synth.patch.apply_params(p),
            AudioCommand::SetSequencer {
                bpm,
                gate,
                running,
                steps,
            } => {
                self.sequencer.bpm = bpm;
                self.sequencer.gate = gate;
                self.sequencer.steps = steps;
                if self.sequencer.running != running {
                    self.sequencer.set_running(running, &mut self.synth);
                }
            }
            AudioCommand::ResetSequencer => {
                self.sequencer.reset_playhead(&mut self.synth);
            }
            AudioCommand::SetGroovebox { running, pattern } => {
                self.groovebox.pattern.bpm = pattern.bpm;
                self.groovebox.pattern.swing = pattern.swing;
                self.groovebox.pattern.pad_steps = pattern.pad_steps;
                self.groovebox.pattern.synth_lane = pattern.synth_lane;
                if self.groovebox.running != running {
                    self.groovebox.set_running(running, &mut self.synth);
                }
            }
            AudioCommand::SetGroovePads(pads) => {
                for (dst, src) in self.groovebox.pads.iter_mut().zip(pads.iter()) {
                    dst.apply_params(*src);
                }
            }
            AudioCommand::ResetGroovebox => {
                self.groovebox.reset_playhead(&mut self.synth);
            }
            AudioCommand::SyncToLock(lock) => {
                self.sequencer.sync_to_sample_lock(&lock, &mut self.synth);
                self.groovebox.sync_to_sample_lock(&lock, &mut self.synth);
            }
            AudioCommand::NoteOn { note, velocity } => {
                self.synth.note_on(note, velocity);
            }
            AudioCommand::NoteOff { note } => {
                self.synth.note_off(note);
            }
            AudioCommand::AllNotesOff => {
                self.synth.all_notes_off();
            }
            AudioCommand::TriggerPad {
                pad_idx,
                velocity,
                accent,
            } => {
                self.groovebox
                    .trigger_pad(pad_idx, velocity, accent, &mut self.synth);
            }
        }
    }

    /// Renders a stereo/mono block and publishes atomic scope & voice telemetry without allocating or locking.
    pub fn render_block<T>(&mut self, data: &mut [T], channels: usize, bridge: &AudioBridge)
    where
        T: SizedSample + FromSample<f32>,
    {
        while let Some(cmd) = bridge.commands.pop() {
            self.apply_command(cmd);
        }

        for frame in data.chunks_mut(channels.max(1)) {
            let (l, r) = match self.mode {
                EngineMode::Groovebox => {
                    self.groovebox.tick_sample(&mut self.synth);
                    self.groovebox.render_stereo_frame(&mut self.synth)
                }
                EngineMode::PolySynth => {
                    self.sequencer.tick_sample(&mut self.synth);
                    self.synth.render_stereo_frame()
                }
            };
            if channels >= 2 {
                frame[0] = T::from_sample(l);
                frame[1] = T::from_sample(r);
                for ch in frame.iter_mut().skip(2) {
                    *ch = T::from_sample(0.0f32);
                }
            } else if let Some(ch0) = frame.first_mut() {
                *ch0 = T::from_sample(0.5 * (l + r));
            }
        }

        match self.mode {
            EngineMode::Groovebox => {
                for (dst, &src) in bridge.scope.iter().zip(self.groovebox.scope.iter()) {
                    dst.store(src.to_bits(), Ordering::Relaxed);
                }
                for (dst, flash) in bridge
                    .pad_flash
                    .iter()
                    .zip(self.groovebox.pad_flash.iter_mut())
                {
                    dst.store(flash.to_bits(), Ordering::Relaxed);
                    *flash *= 0.85;
                }
                bridge.active_voices.store(
                    self.synth.active_voice_count() + self.groovebox.active_drum_count(),
                    Ordering::Relaxed,
                );
                bridge
                    .current_step
                    .store(self.groovebox.current_step, Ordering::Relaxed);
            }
            EngineMode::PolySynth => {
                for (dst, &src) in bridge.scope.iter().zip(self.synth.scope.iter()) {
                    dst.store(src.to_bits(), Ordering::Relaxed);
                }
                bridge
                    .active_voices
                    .store(self.synth.active_voice_count(), Ordering::Relaxed);
                bridge
                    .current_step
                    .store(self.sequencer.current_step, Ordering::Relaxed);
            }
        }
    }
}

pub struct SynthAudioEngine {
    stream: Option<Stream>,
    pub bridge: Arc<AudioBridge>,
    pub staging_state: RtAudioState,
    pub running: bool,
    pub device_name: Option<String>,
    pub sample_rate: u32,
    pub last_error: Option<String>,
}

impl SynthAudioEngine {
    pub fn new(patch: SynthPatch, sequencer: Sequencer) -> Self {
        let staging_state = RtAudioState::new(48_000.0, patch, sequencer);
        Self {
            stream: None,
            bridge: Arc::new(AudioBridge::new()),
            staging_state,
            running: false,
            device_name: None,
            sample_rate: 48_000,
            last_error: None,
        }
    }

    pub fn send_command(&mut self, cmd: AudioCommand) {
        self.staging_state.apply_command(cmd);
        if self.running {
            self.bridge.commands.push(cmd);
        }
    }

    pub fn set_pads(&mut self, pads: &[GroovePadSpec]) {
        if pads.len() >= NUM_PADS {
            let arr: [PadParams; NUM_PADS] = std::array::from_fn(|i| PadParams::from(&pads[i]));
            self.send_command(AudioCommand::SetGroovePads(arr));
        }
    }

    pub fn poll_stream_error(&mut self) -> Option<String> {
        if let Some(err) = self.bridge.take_stream_error() {
            self.stream = None;
            self.running = false;
            self.last_error = Some(err.clone());
            Some(err)
        } else {
            None
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.running {
            return Ok(());
        }
        self.bridge.clear_error();
        self.bridge.commands.clear();

        let host = cpal::default_host();
        let device = match host.default_output_device() {
            Some(d) => d,
            None => {
                let err = "No default audio output device found".to_string();
                self.last_error = Some(err.clone());
                return Err(err);
            }
        };
        let dev_name = device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Default Output".into());
        let supported = match device.default_output_config() {
            Ok(c) => c,
            Err(e) => {
                let err = format!("Failed reading output config: {e}");
                self.last_error = Some(err.clone());
                return Err(err);
            }
        };
        let sample_rate = supported.sample_rate();
        let channels = supported.channels().max(1) as usize;
        let fmt = supported.sample_format();
        let config: StreamConfig = supported.into();

        self.staging_state.set_sample_rate(sample_rate as f64);
        let rt_state = self.staging_state.clone();
        let bridge = Arc::clone(&self.bridge);

        let stream_res = match fmt {
            SampleFormat::F32 => build_stream::<f32>(&device, config, channels, rt_state, bridge),
            SampleFormat::I16 => build_stream::<i16>(&device, config, channels, rt_state, bridge),
            SampleFormat::U16 => build_stream::<u16>(&device, config, channels, rt_state, bridge),
            other => Err(format!("Unsupported sample format: {other:?}")),
        };
        let stream = match stream_res {
            Ok(s) => s,
            Err(err) => {
                self.last_error = Some(err.clone());
                return Err(err);
            }
        };

        if let Err(e) = stream.play() {
            let err = format!("Failed starting audio stream: {e}");
            self.last_error = Some(err.clone());
            return Err(err);
        }
        self.stream = Some(stream);
        self.running = true;
        self.device_name = Some(dev_name);
        self.sample_rate = sample_rate;
        self.last_error = None;
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.stream.take() {
            let _ = s.pause();
        }
        self.running = false;
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    mut rt_state: RtAudioState,
    bridge: Arc<AudioBridge>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let err_bridge = Arc::clone(&bridge);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                rt_state.render_block(data, channels, &bridge);
            },
            move |err| {
                err_bridge.record_stream_error(format!("Audio stream error: {err}"));
            },
            None,
        )
        .map_err(|e| format!("Failed building output stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_free_command_ring_and_rt_render_avoid_locks_and_surface_errors() {
        let bridge = AudioBridge::new();
        let mut rt = RtAudioState::new(
            48_000.0,
            SynthPatch::demo_bass(),
            Sequencer::demo_acid_bass(),
        );
        assert!(bridge.commands.push(AudioCommand::SetMode(EngineMode::Groovebox)));
        assert!(bridge.commands.push(AudioCommand::TriggerPad {
            pad_idx: 0,
            velocity: 0.9,
            accent: true,
        }));

        let mut buf = vec![0.0f32; 512];
        rt.render_block(&mut buf, 2, &bridge);
        assert!(buf.iter().any(|&s| s.abs() > 1e-4));

        let mut scope = Vec::new();
        bridge.read_scope_into(&mut scope);
        assert_eq!(scope.len(), SCOPE_LEN);
        assert!(bridge.active_voices.load(Ordering::Relaxed) >= 1);

        // Stream errors surface cleanly to UI without stderr
        let mut engine = SynthAudioEngine::new(SynthPatch::demo_bass(), Sequencer::demo_acid_bass());
        engine.running = true;
        engine.bridge.record_stream_error("Device unplugged".into());
        let surfaced = engine.poll_stream_error();
        assert_eq!(surfaced.as_deref(), Some("Device unplugged"));
        assert!(!engine.running);
        assert_eq!(engine.last_error.as_deref(), Some("Device unplugged"));
    }
}
