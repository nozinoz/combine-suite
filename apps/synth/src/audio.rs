//! Optional `cpal` live stereo audio output driver for Combine Synthesizer & Groovebox.

use crate::dsp::{PolySynth, SynthPatch};
use crate::groovebox::{GrooveboxEngine, GrooveboxPattern};
use crate::sequencer::Sequencer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineMode {
    Groovebox,
    PolySynth,
}

pub struct SharedAudioState {
    pub mode: EngineMode,
    pub synth: PolySynth,
    pub sequencer: Sequencer,
    pub groovebox: GrooveboxEngine,
    pub scope_snapshot: Vec<f32>,
    pub active_voices: usize,
    pub current_step: usize,
}

pub struct SynthAudioEngine {
    stream: Option<Stream>,
    pub shared: Arc<Mutex<SharedAudioState>>,
    pub running: bool,
    pub device_name: Option<String>,
    pub sample_rate: u32,
    pub last_error: Option<String>,
}

impl SynthAudioEngine {
    pub fn new(patch: SynthPatch, sequencer: Sequencer) -> Self {
        let synth = PolySynth::new(48_000.0, patch);
        let groovebox = GrooveboxEngine::new(48_000.0, GrooveboxPattern::default());
        let scope_snapshot = synth.scope.clone();
        Self {
            stream: None,
            shared: Arc::new(Mutex::new(SharedAudioState {
                mode: EngineMode::Groovebox,
                synth,
                sequencer,
                groovebox,
                scope_snapshot,
                active_voices: 0,
                current_step: 0,
            })),
            running: false,
            device_name: None,
            sample_rate: 48_000,
            last_error: None,
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.running {
            return Ok(());
        }
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "No default audio output device found".to_string())?;
        let dev_name = device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Default Output".into());
        let supported = device
            .default_output_config()
            .map_err(|e| format!("Failed reading output config: {e}"))?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels().max(1) as usize;
        let fmt = supported.sample_format();
        let config: StreamConfig = supported.into();

        if let Ok(mut g) = self.shared.lock() {
            g.synth.set_sample_rate(sample_rate as f64);
            g.groovebox.set_sample_rate(sample_rate as f64);
        }

        let shared = Arc::clone(&self.shared);

        let stream = match fmt {
            SampleFormat::F32 => build_stream::<f32>(&device, config, channels, shared),
            SampleFormat::I16 => build_stream::<i16>(&device, config, channels, shared),
            SampleFormat::U16 => build_stream::<u16>(&device, config, channels, shared),
            other => {
                return Err(format!("Unsupported sample format: {other:?}"));
            }
        }?;

        stream
            .play()
            .map_err(|e| format!("Failed starting audio stream: {e}"))?;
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
    shared: Arc<Mutex<SharedAudioState>>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                if let Ok(mut st) = shared.try_lock() {
                    let SharedAudioState {
                        mode,
                        synth,
                        sequencer,
                        groovebox,
                        scope_snapshot,
                        active_voices,
                        current_step,
                    } = &mut *st;
                    for frame in data.chunks_mut(channels) {
                        let (l, r) = match *mode {
                            EngineMode::Groovebox => {
                                groovebox.tick_sample(synth);
                                groovebox.render_stereo_frame(synth)
                            }
                            EngineMode::PolySynth => {
                                sequencer.tick_sample(synth);
                                synth.render_stereo_frame()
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
                    match *mode {
                        EngineMode::Groovebox => {
                            *scope_snapshot = groovebox.scope.clone();
                            *active_voices = synth.active_voice_count() + groovebox.active_drum_count();
                            *current_step = groovebox.current_step;
                        }
                        EngineMode::PolySynth => {
                            *scope_snapshot = synth.scope.clone();
                            *active_voices = synth.active_voice_count();
                            *current_step = sequencer.current_step;
                        }
                    }
                } else {
                    for s in data.iter_mut() {
                        *s = T::from_sample(0.0f32);
                    }
                }
            },
            |err| {
                eprintln!("Combine Synth audio callback error: {err}");
            },
            None,
        )
        .map_err(|e| format!("Failed building output stream: {e}"))
}
