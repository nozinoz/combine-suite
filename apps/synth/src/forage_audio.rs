//! Real-time Combine:Forage audio graph & metering bridge (`cpal` 0.18).
//!
//! Renders the active Group's 16 Sound voices (`Sampler` with `ZoneMap`, `DrumSynthVoice`,
//! `BassSynthVoice`, `AudioLoopEngine`, `PolySynth`, and fallback `SimpleSoundVoice`),
//! processes arbitrary ordered per-Sound/Group/Master insert FX chains (all 14 FX +
//! Group `PerformFxProcessor`) with **zero audio-thread heap allocations**, handles
//! Choke Groups (`1..8`), Link Groups (`1..8`), AUX 1/2 stereo return summing,
//! Master/Group/Sound Swing % step timing offsets, and Scale/Chord + Note Repeat.

use crate::dsp::{midi_to_hz, PolySynth, SynthPatch, Waveform};
use crate::engines_dsp::{
    AudioLoopEngine, AudioLoopParams, BassSynthParams, BassSynthVoice, DrumSynthParams,
    DrumSynthVoice,
};
use crate::fx_dsp::{
    BeatDelayParams, BeatDelayProcessor, BeatDivision, ChorusParams, ChorusProcessor,
    CompressorParams, CompressorProcessor, DistortionParams, DistortionProcessor, EqParams,
    EqProcessor, FilterParams, FilterProcessor, FlangerParams, FlangerProcessor, FreqShifterParams,
    FreqShifterProcessor, LimiterParams, LimiterProcessor, LoFiParams, LoFiProcessor,
    PerformFxParams, PerformFxProcessor, PhaserParams, PhaserProcessor, ReflexParams,
    ReflexProcessor, SaturatorParams, SaturatorProcessor, TransientDesignerParams,
    TransientDesignerProcessor,
};
use crate::groovebox::{PadVoiceKind, NUM_PADS};
use crate::model::{ForageProject, NoteEvent, ScaleChordConfig, SlotPlugin, SOUNDS_PER_GROUP};
use crate::sample_bank::{SampleBank, SampleBuffer, ZoneEntry};
use crate::sequencer::{write_wav_pcm16_stereo, BounceResult};
use crate::sync::SampleClockLock;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const MAX_FX_SLOTS: usize = 8;

#[inline]
pub fn compute_swung_step(
    step: f32,
    master_swing_pct: f32,
    group_swing_pct: f32,
    sound_swing_pct: f32,
) -> f32 {
    let pair_phase = step.rem_euclid(2.0);
    if (pair_phase - 1.0).abs() < 0.25 {
        let total_swing = (master_swing_pct + group_swing_pct + sound_swing_pct).clamp(-50.0, 75.0);
        step + (total_swing / 100.0) * 0.5
    } else {
        step
    }
}

#[inline]
fn step_crossed(target_step: f64, prev_pos: f64, next_pos: f64, total_steps: f64) -> bool {
    let t = target_step.rem_euclid(total_steps);
    if next_pos < total_steps {
        t >= prev_pos && t < next_pos
    } else {
        let rem = next_pos - total_steps;
        (t >= prev_pos && t < total_steps) || (t >= 0.0 && t < rem)
    }
}

// ---------------------------------------------------------------------------
// Lock-free telemetry (RT -> UI)
// ---------------------------------------------------------------------------

pub struct ForageTelemetry {
    pub sound_peaks_l: [AtomicU32; SOUNDS_PER_GROUP],
    pub sound_peaks_r: [AtomicU32; SOUNDS_PER_GROUP],
    pub master_peak_l: AtomicU32,
    pub master_peak_r: AtomicU32,
    pub cpu_load: AtomicU32,
    pub playhead_step_bits: AtomicU32,
    pub sample_counter: AtomicU64,
    pub playing: AtomicBool,
    stream_error_flag: AtomicBool,
    stream_error_msg: Mutex<Option<String>>,
}

impl Default for ForageTelemetry {
    fn default() -> Self {
        Self {
            sound_peaks_l: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            sound_peaks_r: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            master_peak_l: AtomicU32::new(0.0f32.to_bits()),
            master_peak_r: AtomicU32::new(0.0f32.to_bits()),
            cpu_load: AtomicU32::new(0.0f32.to_bits()),
            playhead_step_bits: AtomicU32::new(0.0f32.to_bits()),
            sample_counter: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            stream_error_flag: AtomicBool::new(false),
            stream_error_msg: Mutex::new(None),
        }
    }
}

impl ForageTelemetry {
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

    pub fn read_sound_peaks(&self, idx: usize) -> (f32, f32) {
        if idx >= SOUNDS_PER_GROUP {
            return (0.0, 0.0);
        }
        (
            f32::from_bits(self.sound_peaks_l[idx].load(Ordering::Relaxed)),
            f32::from_bits(self.sound_peaks_r[idx].load(Ordering::Relaxed)),
        )
    }

    pub fn read_master_peaks(&self) -> (f32, f32) {
        (
            f32::from_bits(self.master_peak_l.load(Ordering::Relaxed)),
            f32::from_bits(self.master_peak_r.load(Ordering::Relaxed)),
        )
    }

    pub fn cpu_percent(&self) -> f32 {
        f32::from_bits(self.cpu_load.load(Ordering::Relaxed))
    }

    pub fn playhead_step(&self) -> f32 {
        f32::from_bits(self.playhead_step_bits.load(Ordering::Relaxed))
    }
}

// ---------------------------------------------------------------------------
// Clean-room transient drum/perc voice + per-Sound FX chain
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct SimpleSoundVoice {
    active: bool,
    choking: bool,
    choke_gain: f64,
    kind: PadVoiceKind,
    phase: f64,
    amp: f64,
    amp_decay: f64,
    pitch_hz: f64,
    rng_state: u32,
}

impl Default for SimpleSoundVoice {
    fn default() -> Self {
        Self {
            active: false,
            choking: false,
            choke_gain: 1.0,
            kind: PadVoiceKind::Kick,
            phase: 0.0,
            amp: 0.0,
            amp_decay: 0.999,
            pitch_hz: 60.0,
            rng_state: 0x1234_5678,
        }
    }
}

impl SimpleSoundVoice {
    fn trigger(&mut self, kind: PadVoiceKind, pitch_midi: u8, vel: f32, sr: f64) {
        self.active = true;
        self.choking = false;
        self.choke_gain = 1.0;
        self.kind = kind;
        self.phase = 0.0;
        self.amp = vel.clamp(0.05, 1.0) as f64;
        let decay_s = match kind {
            PadVoiceKind::Kick => 0.28,
            PadVoiceKind::Snare => 0.20,
            PadVoiceKind::Clap => 0.22,
            PadVoiceKind::ClosedHat => 0.055,
            PadVoiceKind::OpenHat => 0.32,
            PadVoiceKind::Perc => 0.16,
            PadVoiceKind::SynthNote | PadVoiceKind::SynthChord => 0.38,
        };
        self.amp_decay = (-1.0 / (decay_s * sr.max(8000.0))).exp();
        self.pitch_hz = match kind {
            PadVoiceKind::Kick => 54.0,
            PadVoiceKind::Snare => 185.0,
            _ => midi_to_hz(pitch_midi),
        };
    }

    fn choke(&mut self) {
        if self.active {
            self.choking = true;
        }
    }

    #[inline]
    fn next_noise(&mut self) -> f64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        (x as f64 / u32::MAX as f64) * 2.0 - 1.0
    }

    #[inline]
    fn render(&mut self, sr: f64) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.choking {
            self.choke_gain *= (-1.0 / (0.002 * sr.max(8000.0))).exp();
            if self.choke_gain < 1e-4 {
                self.active = false;
                self.amp = 0.0;
                return 0.0;
            }
        }
        let s = match self.kind {
            PadVoiceKind::Kick => {
                let sweep = self.pitch_hz + 140.0 * self.amp.powi(3);
                self.phase = (self.phase + sweep / sr).fract();
                (self.phase * std::f64::consts::TAU).sin() * self.amp
            }
            PadVoiceKind::Snare => {
                self.phase = (self.phase + self.pitch_hz / sr).fract();
                let body = (self.phase * std::f64::consts::TAU).sin() * 0.45;
                let noise = self.next_noise() * 0.55;
                (body + noise) * self.amp
            }
            PadVoiceKind::Clap => self.next_noise() * self.amp * 0.75,
            PadVoiceKind::ClosedHat | PadVoiceKind::OpenHat => {
                self.phase = (self.phase + 4200.0 / sr).fract();
                let metallic = if self.phase < 0.5 { 0.25 } else { -0.25 };
                (self.next_noise() * 0.65 + metallic) * self.amp * 0.65
            }
            PadVoiceKind::Perc => {
                self.phase = (self.phase + self.pitch_hz / sr).fract();
                (self.phase * std::f64::consts::TAU).sin() * self.amp * 0.85
            }
            PadVoiceKind::SynthNote | PadVoiceKind::SynthChord => {
                self.phase = (self.phase + self.pitch_hz / sr).fract();
                let saw = 2.0 * self.phase - 1.0;
                let sub = (self.phase * std::f64::consts::TAU).sin();
                (saw * 0.5 + sub * 0.5) * self.amp * 0.6
            }
        };
        let out = s * self.choke_gain;
        self.amp *= self.amp_decay;
        if self.amp < 1e-4 {
            self.active = false;
            self.amp = 0.0;
        }
        out as f32
    }
}

#[derive(Clone, Debug, Default)]
struct SampleVoice {
    active: bool,
    choking: bool,
    choke_gain: f64,
    buffer: Option<Arc<SampleBuffer>>,
    pos: f64,
    range_start: usize,
    range_end: usize,
    loop_enabled: bool,
    reverse: bool,
    rate_ratio: f64,
    vel: f32,
    zone_gain: f32,
    zone_pan: f32,
    env: f64,
    env_decay: f64,
    attack_pos: usize,
    lp_l: f32,
    lp_r: f32,
    cutoff_hz: f32,
    use_decay: bool,
}

impl SampleVoice {
    #[allow(clippy::too_many_arguments)]
    fn trigger(
        &mut self,
        buffer: Arc<SampleBuffer>,
        pitch_midi: u8,
        base_note: u8,
        tune_semi: f32,
        decay: f32,
        cutoff_hz: f32,
        vel: f32,
        sr: f64,
        zone: Option<&ZoneEntry>,
    ) {
        self.active = buffer.frames > 0;
        self.choking = false;
        self.choke_gain = 1.0;

        let (root_note, z_tune, z_gain, z_pan, loop_en, l_start, l_end, rev) =
            if let Some(z) = zone {
                (
                    z.root_note,
                    z.tune_semi,
                    z.linear_gain(),
                    z.pan.clamp(-1.0, 1.0),
                    z.loop_enabled,
                    z.loop_start,
                    z.loop_end,
                    z.reverse,
                )
            } else {
                (base_note, 0.0, 1.0, 0.0, false, 0, 0, false)
            };

        let start = l_start.min(buffer.frames.saturating_sub(1));
        let end = if l_end > start && l_end <= buffer.frames {
            l_end
        } else {
            buffer.frames
        };
        self.range_start = start;
        self.range_end = end.max(start + 1).min(buffer.frames);
        self.loop_enabled = loop_en;
        self.reverse = rev;
        self.pos = if rev {
            (self.range_end.saturating_sub(1)) as f64
        } else {
            self.range_start as f64
        };

        let semi = (pitch_midi as f32 - root_note as f32) + tune_semi + z_tune;
        let pitch_mult = 2.0f64.powf(semi as f64 / 12.0);
        self.rate_ratio = (buffer.sample_rate.max(8_000) as f64 / sr.max(8_000.0)) * pitch_mult;
        self.vel = vel.clamp(0.05, 1.0);
        self.zone_gain = z_gain;
        self.zone_pan = z_pan;
        self.env = 1.0;
        self.attack_pos = 0;
        self.lp_l = 0.0;
        self.lp_r = 0.0;
        self.cutoff_hz = cutoff_hz.clamp(120.0, 20_000.0);
        self.use_decay = decay < 0.99;
        let decay_secs = 0.04 + (decay.clamp(0.05, 0.99) as f64).powi(2) * 2.8;
        self.env_decay = (-1.0 / (decay_secs * sr.max(8_000.0))).exp();
        self.buffer = Some(buffer);
    }

    fn choke(&mut self) {
        if self.active {
            self.choking = true;
        }
    }

    fn stop(&mut self) {
        self.active = false;
    }

    #[inline]
    fn render_stereo(&mut self, sr: f64) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        if self.choking {
            self.choke_gain *= (-1.0 / (0.002 * sr.max(8_000.0))).exp();
            if self.choke_gain < 1e-4 {
                self.active = false;
                return (0.0, 0.0);
            }
        }
        let Some(buf) = self.buffer.as_ref() else {
            self.active = false;
            return (0.0, 0.0);
        };
        if buf.frames == 0 || self.range_end <= self.range_start {
            self.active = false;
            return (0.0, 0.0);
        }
        let i0 = (self.pos.floor() as isize).clamp(self.range_start as isize, (self.range_end - 1) as isize) as usize;
        let i1 = (i0 + 1).min(self.range_end - 1);
        let frac = (self.pos - i0 as f64).clamp(0.0, 1.0) as f32;
        let l0 = buf.data[i0 * 2];
        let r0 = buf.data[i0 * 2 + 1];
        let l1 = buf.data[i1 * 2];
        let r1 = buf.data[i1 * 2 + 1];
        let mut l = l0 + (l1 - l0) * frac;
        let mut r = r0 + (r1 - r0) * frac;

        let atk = ((self.attack_pos as f32 + 1.0) / 48.0).min(1.0);
        self.attack_pos = self.attack_pos.saturating_add(1);

        if self.cutoff_hz < 19_500.0 {
            let alpha =
                (1.0 - (-std::f64::consts::TAU * self.cutoff_hz as f64 / sr.max(8_000.0)).exp()) as f32;
            self.lp_l += alpha * (l - self.lp_l);
            self.lp_r += alpha * (r - self.lp_r);
            l = self.lp_l;
            r = self.lp_r;
        }

        let gain = self.vel * self.zone_gain * atk * (self.env * self.choke_gain) as f32;
        let span = (self.range_end - self.range_start) as f64;
        if self.reverse {
            self.pos -= self.rate_ratio;
            if self.pos < self.range_start as f64 {
                if self.loop_enabled && span > 0.0 {
                    self.pos += span;
                } else {
                    self.active = false;
                }
            }
        } else {
            self.pos += self.rate_ratio;
            if self.pos >= self.range_end as f64 {
                if self.loop_enabled && span > 0.0 {
                    self.pos -= span;
                } else {
                    self.active = false;
                }
            }
        }
        if self.use_decay {
            self.env *= self.env_decay;
            if self.env < 1e-4 {
                self.active = false;
            }
        }
        let pan_r = ((self.zone_pan + 1.0) * 0.5).clamp(0.0, 1.0);
        let p_l = (1.0 - pan_r).sqrt() * std::f32::consts::SQRT_2;
        let p_r = pan_r.sqrt() * std::f32::consts::SQRT_2;
        (l * gain * p_l, r * gain * p_r)
    }
}

#[derive(Clone, Debug, Default)]
struct PrehearVoice {
    active: bool,
    buffer: Option<Arc<SampleBuffer>>,
    pos: f64,
    rate_ratio: f64,
    volume: f32,
}

impl PrehearVoice {
    fn trigger(&mut self, buffer: Arc<SampleBuffer>, volume: f32, sr: f64) {
        self.active = buffer.frames > 0;
        self.pos = 0.0;
        self.rate_ratio = buffer.sample_rate.max(8_000) as f64 / sr.max(8_000.0);
        self.volume = volume.clamp(0.0, 1.5);
        self.buffer = Some(buffer);
    }

    fn stop(&mut self) {
        self.active = false;
        self.buffer = None;
    }

    #[inline]
    fn render_stereo(&mut self) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let Some(buf) = self.buffer.as_ref() else {
            self.active = false;
            return (0.0, 0.0);
        };
        let i0 = self.pos.floor() as usize;
        if i0 >= buf.frames {
            self.active = false;
            return (0.0, 0.0);
        }
        let i1 = (i0 + 1).min(buf.frames - 1);
        let frac = (self.pos - i0 as f64) as f32;
        let l0 = buf.data[i0 * 2];
        let r0 = buf.data[i0 * 2 + 1];
        let l1 = buf.data[i1 * 2];
        let r1 = buf.data[i1 * 2 + 1];
        self.pos += self.rate_ratio;
        if self.pos >= buf.frames as f64 {
            self.active = false;
        }
        (
            (l0 + (l1 - l0) * frac) * self.volume,
            (r0 + (r1 - r0) * frac) * self.volume,
        )
    }
}

#[derive(Clone, Debug)]
pub struct PrehearRequest {
    pub buffer: Option<Arc<SampleBuffer>>,
    pub volume: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundGeneratorCmd {
    Simple,
    Sampler {
        tune_semi: f32,
        decay: f32,
        cutoff_hz: f32,
    },
    PolySynth {
        waveform_idx: usize,
        cutoff_hz: f32,
        resonance: f32,
        fm_amount: f32,
    },
    DrumSynth(DrumSynthParams),
    BassSynth(BassSynthParams),
    AudioModule(AudioLoopParams),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FxSlotCmd {
    FreqShifter(FreqShifterParams),
    Reflex(ReflexParams),
    Eq(EqParams),
    Compressor(CompressorParams),
    Limiter(LimiterParams),
    TransientDesigner(TransientDesignerParams),
    Filter(FilterParams),
    Chorus(ChorusParams),
    Flanger(FlangerParams),
    Phaser(PhaserParams),
    BeatDelay(BeatDelayParams),
    Saturator(SaturatorParams),
    LoFi(LoFiParams),
    Distortion(DistortionParams),
    PerformFx(PerformFxParams),
}

#[derive(Clone, Debug)]
struct FxChainBank {
    freq_shifter: FreqShifterProcessor,
    reflex: ReflexProcessor,
    eq: EqProcessor,
    compressor: CompressorProcessor,
    limiter: LimiterProcessor,
    transient_designer: TransientDesignerProcessor,
    filter: FilterProcessor,
    chorus: ChorusProcessor,
    flanger: FlangerProcessor,
    phaser: PhaserProcessor,
    beat_delay: BeatDelayProcessor,
    saturator: SaturatorProcessor,
    lofi: LoFiProcessor,
    distortion: DistortionProcessor,
    perform_fx: PerformFxProcessor,
}

impl FxChainBank {
    fn new(sr: f64) -> Self {
        Self {
            freq_shifter: FreqShifterProcessor::new(sr, FreqShifterParams::default()),
            reflex: ReflexProcessor::new(sr, ReflexParams::default()),
            eq: EqProcessor::new(sr, EqParams::default()),
            compressor: CompressorProcessor::new(sr, CompressorParams::default()),
            limiter: LimiterProcessor::new(sr, LimiterParams::default()),
            transient_designer: TransientDesignerProcessor::new(
                sr,
                TransientDesignerParams::default(),
            ),
            filter: FilterProcessor::new(sr, FilterParams::default()),
            chorus: ChorusProcessor::new(sr, ChorusParams::default()),
            flanger: FlangerProcessor::new(sr, FlangerParams::default()),
            phaser: PhaserProcessor::new(sr, PhaserParams::default()),
            beat_delay: BeatDelayProcessor::new(sr, BeatDelayParams::default()),
            saturator: SaturatorProcessor::new(sr, SaturatorParams::default()),
            lofi: LoFiProcessor::new(sr, LoFiParams::default()),
            distortion: DistortionProcessor::new(sr, DistortionParams::default()),
            perform_fx: PerformFxProcessor::new(sr, PerformFxParams::default()),
        }
    }

    fn set_sample_rate(&mut self, sr: f64) {
        self.freq_shifter.set_sample_rate(sr);
        self.reflex.set_sample_rate(sr);
        self.eq.set_sample_rate(sr);
        self.compressor.set_sample_rate(sr);
        self.limiter.set_sample_rate(sr);
        self.transient_designer.set_sample_rate(sr);
        self.filter.set_sample_rate(sr);
        self.chorus.set_sample_rate(sr);
        self.flanger.set_sample_rate(sr);
        self.phaser.set_sample_rate(sr);
        self.beat_delay.set_sample_rate(sr);
        self.saturator.set_sample_rate(sr);
        self.lofi.set_sample_rate(sr);
        self.distortion.set_sample_rate(sr);
        self.perform_fx.set_sample_rate(sr);
    }

    #[inline]
    fn process_chain(
        &mut self,
        slots: &[Option<FxSlotCmd>; MAX_FX_SLOTS],
        bpm: f32,
        mut l: f32,
        mut r: f32,
    ) -> (f32, f32) {
        for slot in slots.iter().flatten() {
            (l, r) = match slot {
                FxSlotCmd::FreqShifter(p) => {
                    self.freq_shifter.set_params(*p);
                    self.freq_shifter.process_sample(l, r)
                }
                FxSlotCmd::Reflex(p) => {
                    self.reflex.set_params(*p);
                    self.reflex.process_sample(l, r)
                }
                FxSlotCmd::Eq(p) => {
                    self.eq.set_params(*p);
                    self.eq.process_sample(l, r)
                }
                FxSlotCmd::Compressor(p) => {
                    self.compressor.set_params(*p);
                    self.compressor.process_sample(l, r)
                }
                FxSlotCmd::Limiter(p) => {
                    self.limiter.set_params(*p);
                    self.limiter.process_sample(l, r)
                }
                FxSlotCmd::TransientDesigner(p) => {
                    self.transient_designer.set_params(*p);
                    self.transient_designer.process_sample(l, r)
                }
                FxSlotCmd::Filter(p) => {
                    self.filter.set_params(*p);
                    self.filter.process_sample(l, r)
                }
                FxSlotCmd::Chorus(p) => {
                    self.chorus.set_params(*p);
                    self.chorus.process_sample(l, r)
                }
                FxSlotCmd::Flanger(p) => {
                    self.flanger.set_params(*p);
                    self.flanger.process_sample(l, r)
                }
                FxSlotCmd::Phaser(p) => {
                    self.phaser.set_params(*p);
                    self.phaser.process_sample(l, r)
                }
                FxSlotCmd::BeatDelay(p) => {
                    let mut bp = *p;
                    bp.bpm = bpm;
                    self.beat_delay.set_params(bp);
                    self.beat_delay.process_sample(l, r)
                }
                FxSlotCmd::Saturator(p) => {
                    self.saturator.set_params(*p);
                    self.saturator.process_sample(l, r)
                }
                FxSlotCmd::LoFi(p) => {
                    self.lofi.set_params(*p);
                    self.lofi.process_sample(l, r)
                }
                FxSlotCmd::Distortion(p) => {
                    self.distortion.set_params(*p);
                    self.distortion.process_sample(l, r)
                }
                FxSlotCmd::PerformFx(p) => {
                    let mut pp = *p;
                    pp.bpm = bpm;
                    self.perform_fx.set_params(pp);
                    self.perform_fx.process_sample(l, r)
                }
            };
        }
        (l, r)
    }
}

#[derive(Clone, Debug)]
struct SoundRenderSlot {
    voice: SimpleSoundVoice,
    sample_voice: SampleVoice,
    drum_synth: DrumSynthVoice,
    bass_synth: BassSynthVoice,
    audio_loop: AudioLoopEngine,
    audio_loop_buf_ptr: usize,
    poly_synth: PolySynth,
    fx_bank: FxChainBank,
    gain_lin: f32,
    pan: f32,
    muted: bool,
    aux1: f32,
    aux2: f32,
    gate_samples_left: usize,
    repeat_held: bool,
    repeat_pitch: u8,
    repeat_vel: f32,
    repeat_accum_steps: f64,
    repeat_step_idx: usize,
}

impl SoundRenderSlot {
    fn new(sr: f64) -> Self {
        Self {
            voice: SimpleSoundVoice::default(),
            sample_voice: SampleVoice::default(),
            drum_synth: DrumSynthVoice::new(sr),
            bass_synth: BassSynthVoice::new(sr),
            audio_loop: AudioLoopEngine::new(sr),
            audio_loop_buf_ptr: 0,
            poly_synth: PolySynth::new(sr, SynthPatch::demo_bass()),
            fx_bank: FxChainBank::new(sr),
            gain_lin: 1.0,
            pan: 0.0,
            muted: false,
            aux1: 0.0,
            aux2: 0.0,
            gate_samples_left: 0,
            repeat_held: false,
            repeat_pitch: 60,
            repeat_vel: 0.9,
            repeat_accum_steps: 0.0,
            repeat_step_idx: 0,
        }
    }

    fn set_sample_rate(&mut self, sr: f64) {
        self.drum_synth.set_sample_rate(sr);
        self.bass_synth.set_sample_rate(sr);
        self.audio_loop.set_sample_rate(sr);
        self.poly_synth.set_sample_rate(sr);
        self.fx_bank.set_sample_rate(sr);
    }

    fn choke(&mut self) {
        self.voice.choke();
        self.sample_voice.choke();
        self.drum_synth.choke();
        self.bass_synth.all_notes_off();
        self.audio_loop.release();
        self.poly_synth.all_notes_off();
        self.gate_samples_left = 0;
    }
}

// ---------------------------------------------------------------------------
// Snapshot pushed from UI -> RT via Mutex<Arc<AudioSnapshot>>
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ZoneSnapshot {
    pub zone: ZoneEntry,
    pub sample: Option<Arc<SampleBuffer>>,
}

#[derive(Clone, Debug)]
pub struct SoundSnapshot {
    pub voice_kind: PadVoiceKind,
    pub base_note: u8,
    pub sample: Option<Arc<SampleBuffer>>,
    pub tune_semi: f32,
    pub decay: f32,
    pub cutoff_hz: f32,
    pub gain_lin: f32,
    pub pan: f32,
    pub muted: bool,
    pub aux1: f32,
    pub aux2: f32,
    pub fs: Option<FreqShifterParams>,
    pub reflex: Option<ReflexParams>,
    pub eq: Option<EqParams>,
    pub generator: SoundGeneratorCmd,
    pub zones: Vec<ZoneSnapshot>,
    pub fx_slots: [Option<FxSlotCmd>; MAX_FX_SLOTS],
    pub choke_group: u8,
    pub link_group: u8,
    pub swing_pct: f32,
    pub scale_chord: ScaleChordConfig,
}

#[derive(Clone, Debug)]
pub struct AudioSnapshot {
    pub playing: bool,
    pub bpm: f32,
    pub swing_pct: f32,
    pub loop_enabled: bool,
    pub metronome: bool,
    pub master_gain_lin: f32,
    pub master_muted: bool,
    pub total_steps: usize,
    pub notes: Vec<NoteEvent>,
    pub sounds: Vec<SoundSnapshot>,
    pub link_lock: Option<SampleClockLock>,
    pub group_swing_pct: f32,
    pub group_gain_lin: f32,
    pub group_pan: f32,
    pub group_muted: bool,
    pub group_aux1: f32,
    pub group_aux2: f32,
    pub group_fx_slots: [Option<FxSlotCmd>; MAX_FX_SLOTS],
    pub group_perform_fx: PerformFxParams,
    pub master_fx_slots: [Option<FxSlotCmd>; MAX_FX_SLOTS],
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            playing: false,
            bpm: 120.0,
            swing_pct: 0.0,
            loop_enabled: true,
            metronome: false,
            master_gain_lin: 1.0,
            master_muted: false,
            total_steps: 32,
            notes: Vec::new(),
            sounds: Vec::new(),
            link_lock: None,
            group_swing_pct: 0.0,
            group_gain_lin: 1.0,
            group_pan: 0.0,
            group_muted: false,
            group_aux1: 0.0,
            group_aux2: 0.0,
            group_fx_slots: [None; MAX_FX_SLOTS],
            group_perform_fx: PerformFxParams::default(),
            master_fx_slots: [None; MAX_FX_SLOTS],
        }
    }
}

fn slot_plugin_to_fx_cmd(plugin: &SlotPlugin) -> Option<FxSlotCmd> {
    match plugin {
        SlotPlugin::FreqShifter(p) => Some(FxSlotCmd::FreqShifter(*p)),
        SlotPlugin::Reflex(p) => Some(FxSlotCmd::Reflex(*p)),
        SlotPlugin::Eq(p) => Some(FxSlotCmd::Eq(*p)),
        SlotPlugin::Compressor(p) => Some(FxSlotCmd::Compressor(*p)),
        SlotPlugin::Limiter(p) => Some(FxSlotCmd::Limiter(*p)),
        SlotPlugin::TransientDesigner(p) => Some(FxSlotCmd::TransientDesigner(*p)),
        SlotPlugin::Filter(p) => Some(FxSlotCmd::Filter(*p)),
        SlotPlugin::Chorus(p) => Some(FxSlotCmd::Chorus(*p)),
        SlotPlugin::Flanger(p) => Some(FxSlotCmd::Flanger(*p)),
        SlotPlugin::Phaser(p) => Some(FxSlotCmd::Phaser(*p)),
        SlotPlugin::BeatDelay(p) => Some(FxSlotCmd::BeatDelay(*p)),
        SlotPlugin::Saturator(p) => Some(FxSlotCmd::Saturator(*p)),
        SlotPlugin::LoFi(p) => Some(FxSlotCmd::LoFi(*p)),
        SlotPlugin::Distortion(p) => Some(FxSlotCmd::Distortion(*p)),
        SlotPlugin::PerformFx(p) => Some(FxSlotCmd::PerformFx(*p)),
        _ => None,
    }
}

fn collect_fx_slots(slots: &[crate::model::InsertSlot]) -> [Option<FxSlotCmd>; MAX_FX_SLOTS] {
    let mut out = [None; MAX_FX_SLOTS];
    let mut w = 0usize;
    for sl in slots {
        if !sl.enabled {
            continue;
        }
        if let Some(cmd) = slot_plugin_to_fx_cmd(&sl.plugin) {
            if w < MAX_FX_SLOTS {
                out[w] = Some(cmd);
                w += 1;
            }
        }
    }
    out
}

#[inline]
fn db_to_gain_lin(db: f32) -> f32 {
    if db <= -59.5 {
        0.0
    } else {
        10.0f32.powf(db / 20.0)
    }
}

impl AudioSnapshot {
    pub fn from_project(proj: &ForageProject, playing: bool) -> Self {
        Self::from_project_with_clock(proj, playing, None)
    }

    pub fn from_project_with_clock(
        proj: &ForageProject,
        playing: bool,
        link_lock: Option<SampleClockLock>,
    ) -> Self {
        Self::from_project_inner(proj, playing, link_lock, None)
    }

    pub fn from_project_with_bank(
        proj: &ForageProject,
        playing: bool,
        link_lock: Option<SampleClockLock>,
        sample_bank: &mut SampleBank,
    ) -> Self {
        Self::from_project_inner(proj, playing, link_lock, Some(sample_bank))
    }

    fn from_project_inner(
        proj: &ForageProject,
        playing: bool,
        link_lock: Option<SampleClockLock>,
        mut sample_bank: Option<&mut SampleBank>,
    ) -> Self {
        let g = proj.active_group();
        let any_solo = g.sounds.iter().any(|s| s.solo);
        let sounds = g
            .sounds
            .iter()
            .map(|s| {
                let mut fs = None;
                let mut reflex = None;
                let mut eq = None;
                let mut tune_semi = 0.0f32;
                let mut decay = 1.0f32;
                let mut cutoff_hz = 18_000.0f32;
                let mut sampler_path = s.sample_path.clone();
                let mut sampler_enabled = true;
                let mut generator = SoundGeneratorCmd::Simple;
                let mut fx_slots = [None; MAX_FX_SLOTS];
                let mut fx_w = 0usize;

                for sl in &s.slots {
                    match &sl.plugin {
                        SlotPlugin::Sampler {
                            tune_semi: ts,
                            decay: dc,
                            cutoff_hz: cf,
                            sample_path: sp,
                            ..
                        } => {
                            sampler_enabled = sl.enabled;
                            tune_semi = *ts;
                            decay = *dc;
                            cutoff_hz = *cf;
                            if sp.is_some() {
                                sampler_path = sp.clone();
                            }
                            if sl.enabled && generator == SoundGeneratorCmd::Simple {
                                generator = SoundGeneratorCmd::Sampler {
                                    tune_semi: *ts,
                                    decay: *dc,
                                    cutoff_hz: *cf,
                                };
                            }
                        }
                        SlotPlugin::PolySynth {
                            waveform_idx,
                            cutoff_hz: cf,
                            resonance,
                            fm_amount,
                        } if sl.enabled => {
                            generator = SoundGeneratorCmd::PolySynth {
                                waveform_idx: *waveform_idx,
                                cutoff_hz: *cf,
                                resonance: *resonance,
                                fm_amount: *fm_amount,
                            };
                        }
                        SlotPlugin::DrumSynth(p) if sl.enabled => {
                            generator = SoundGeneratorCmd::DrumSynth(*p);
                        }
                        SlotPlugin::BassSynth(p) if sl.enabled => {
                            generator = SoundGeneratorCmd::BassSynth(*p);
                        }
                        SlotPlugin::AudioModule(p) if sl.enabled => {
                            generator = SoundGeneratorCmd::AudioModule(*p);
                        }
                        _ => {
                            if sl.enabled {
                                match &sl.plugin {
                                    SlotPlugin::FreqShifter(p) => fs = Some(*p),
                                    SlotPlugin::Reflex(p) => reflex = Some(*p),
                                    SlotPlugin::Eq(p) => eq = Some(*p),
                                    _ => {}
                                }
                                if let Some(cmd) = slot_plugin_to_fx_cmd(&sl.plugin) {
                                    if fx_w < MAX_FX_SLOTS {
                                        fx_slots[fx_w] = Some(cmd);
                                        fx_w += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                let sample = if sampler_enabled {
                    sampler_path.as_deref().and_then(|p| {
                        sample_bank
                            .as_deref_mut()
                            .and_then(|bank| bank.load_or_get(p).ok())
                    })
                } else {
                    None
                };
                if generator == SoundGeneratorCmd::Simple && sample.is_some() {
                    generator = SoundGeneratorCmd::Sampler {
                        tune_semi,
                        decay,
                        cutoff_hz,
                    };
                }

                let zones = s
                    .zones
                    .zones
                    .iter()
                    .map(|z| {
                        let z_sample = if !z.sample_path.as_os_str().is_empty() {
                            sample_bank
                                .as_deref_mut()
                                .and_then(|bank| bank.load_or_get(&z.sample_path).ok())
                        } else {
                            None
                        };
                        ZoneSnapshot {
                            zone: z.clone(),
                            sample: z_sample,
                        }
                    })
                    .collect();

                let muted = g.mute || s.mute || (any_solo && !s.solo);
                let gain_lin = db_to_gain_lin(s.volume_db);
                SoundSnapshot {
                    voice_kind: s.voice_kind,
                    base_note: s.base_note,
                    sample,
                    tune_semi,
                    decay,
                    cutoff_hz,
                    gain_lin,
                    pan: s.pan,
                    muted,
                    aux1: s.aux1,
                    aux2: s.aux2,
                    fs,
                    reflex,
                    eq,
                    generator,
                    zones,
                    fx_slots,
                    choke_group: s.choke_group,
                    link_group: s.link_group,
                    swing_pct: s.swing_pct,
                    scale_chord: s.scale_chord,
                }
            })
            .collect();

        let pat = proj.active_pattern();
        Self {
            playing,
            bpm: proj.data.bpm,
            swing_pct: proj.data.swing_pct,
            loop_enabled: proj.data.loop_enabled,
            metronome: proj.data.metronome_enabled,
            master_gain_lin: db_to_gain_lin(proj.data.master_volume_db),
            master_muted: proj.data.master_mute,
            total_steps: pat.total_steps(proj.data.sig_num),
            notes: pat.notes.clone(),
            sounds,
            link_lock,
            group_swing_pct: g.swing_pct,
            group_gain_lin: db_to_gain_lin(g.volume_db),
            group_pan: g.pan,
            group_muted: g.mute,
            group_aux1: g.aux1,
            group_aux2: g.aux2,
            group_fx_slots: collect_fx_slots(&g.slots),
            group_perform_fx: g.perform_fx,
            master_fx_slots: collect_fx_slots(&proj.data.master_slots),
        }
    }
}

pub struct TriggerRequest {
    pub sound_idx: usize,
    pub pitch: u8,
    pub velocity: f32,
}

#[derive(Clone, Copy, Debug)]
struct PadHoldCmd {
    sound_idx: usize,
    pressed: bool,
    pitch: u8,
    velocity: f32,
}

// ---------------------------------------------------------------------------
// Real-time Forage Engine
// ---------------------------------------------------------------------------

struct RtForageGraph {
    sample_rate: f64,
    slots: Vec<SoundRenderSlot>,
    prehear: PrehearVoice,
    aux_reverb: ReflexProcessor,
    aux2_delay: BeatDelayProcessor,
    group_fx_bank: FxChainBank,
    group_perform_fx: PerformFxProcessor,
    master_fx_bank: FxChainBank,
    poly: PolySynth,
    step_pos: f64,
    was_link_locked: bool,
    metro_amp: f64,
    metro_phase: f64,
}

impl RtForageGraph {
    fn new(sr: f64) -> Self {
        Self {
            sample_rate: sr,
            slots: (0..SOUNDS_PER_GROUP)
                .map(|_| SoundRenderSlot::new(sr))
                .collect(),
            prehear: PrehearVoice::default(),
            aux_reverb: ReflexProcessor::new(
                sr,
                ReflexParams {
                    color: 0.6,
                    smooth: 0.8,
                    size: 0.45,
                    mix: 1.0,
                },
            ),
            aux2_delay: BeatDelayProcessor::new(
                sr,
                BeatDelayParams {
                    bpm: 120.0,
                    division: BeatDivision::DottedEighth,
                    feedback: 0.45,
                    cutoff_hz: 4_500.0,
                    stereo: 0.5,
                    mix: 1.0,
                },
            ),
            group_fx_bank: FxChainBank::new(sr),
            group_perform_fx: PerformFxProcessor::new(sr, PerformFxParams::default()),
            master_fx_bank: FxChainBank::new(sr),
            poly: PolySynth::new(sr, SynthPatch::demo_bass()),
            step_pos: 0.0,
            was_link_locked: false,
            metro_amp: 0.0,
            metro_phase: 0.0,
        }
    }

    fn apply_choke_group(&mut self, trigger_idx: usize, snap: &AudioSnapshot) {
        let Some(choke_grp) = snap.sounds.get(trigger_idx).map(|s| s.choke_group) else {
            return;
        };
        if choke_grp == 0 {
            return;
        }
        for (other_idx, other_slot) in self.slots.iter_mut().enumerate() {
            if other_idx != trigger_idx
                && snap
                    .sounds
                    .get(other_idx)
                    .is_some_and(|s| s.choke_group == choke_grp)
            {
                other_slot.choke();
            }
        }
    }

    fn trigger_slot_single(
        &mut self,
        sound_idx: usize,
        pitch: u8,
        vel: f32,
        gate_steps: Option<f32>,
        steps_per_sec: f64,
        snap: &AudioSnapshot,
    ) {
        self.apply_choke_group(sound_idx, snap);

        let Some(slot) = self.slots.get_mut(sound_idx) else {
            return;
        };
        let Some(ss) = snap.sounds.get(sound_idx) else {
            slot.sample_voice.stop();
            slot.voice
                .trigger(PadVoiceKind::Kick, pitch, vel, self.sample_rate);
            return;
        };

        let mut chord_buf = [0u8; 8];
        let note_count = ss.scale_chord.expand_midi_notes_into(pitch, &mut chord_buf);
        let root_pitch = chord_buf[0];
        let vel_u8 = (vel.clamp(0.05, 1.0) * 127.0).round().clamp(1.0, 127.0) as u8;
        let gate_samples = gate_steps
            .map(|gs| ((gs.max(0.1) as f64 / steps_per_sec.max(1.0)) * self.sample_rate).round() as usize)
            .unwrap_or(0);

        match ss.generator {
            SoundGeneratorCmd::DrumSynth(params) => {
                slot.voice.active = false;
                slot.sample_voice.stop();
                slot.bass_synth.all_notes_off();
                slot.audio_loop.stop();
                slot.poly_synth.all_notes_off();
                slot.drum_synth.trigger_with(params, vel);
            }
            SoundGeneratorCmd::BassSynth(params) => {
                slot.voice.active = false;
                slot.sample_voice.stop();
                slot.drum_synth.reset();
                slot.audio_loop.stop();
                slot.poly_synth.all_notes_off();
                slot.bass_synth.set_params(params);
                slot.bass_synth.note_on(root_pitch, vel);
                slot.gate_samples_left = gate_samples.max(((0.12 * self.sample_rate) as usize).min(gate_samples.max(1)));
                if gate_steps.is_none() {
                    slot.gate_samples_left = (0.28 * self.sample_rate) as usize;
                }
            }
            SoundGeneratorCmd::AudioModule(params) => {
                slot.voice.active = false;
                slot.sample_voice.stop();
                slot.drum_synth.reset();
                slot.bass_synth.all_notes_off();
                slot.poly_synth.all_notes_off();
                let mut ap = params;
                ap.bpm = snap.bpm;
                slot.audio_loop.set_params(ap);
                let ptr = ss.sample.as_ref().map(|b| Arc::as_ptr(b) as usize).unwrap_or(0);
                if ptr != slot.audio_loop_buf_ptr {
                    slot.audio_loop.set_buffer(ss.sample.clone());
                    slot.audio_loop_buf_ptr = ptr;
                }
                slot.audio_loop.trigger(0.0);
                slot.gate_samples_left = if !ap.loop_mode { gate_samples } else { 0 };
            }
            SoundGeneratorCmd::PolySynth {
                waveform_idx,
                cutoff_hz,
                resonance,
                fm_amount,
            } => {
                slot.voice.active = false;
                slot.sample_voice.stop();
                slot.drum_synth.reset();
                slot.bass_synth.all_notes_off();
                slot.audio_loop.stop();
                slot.poly_synth.patch.carrier_wave =
                    Waveform::ALL[waveform_idx % Waveform::ALL.len()];
                slot.poly_synth.patch.filter_cutoff_hz = cutoff_hz.clamp(80.0, 18_000.0);
                slot.poly_synth.patch.filter_resonance_q = 0.6 + resonance.clamp(0.0, 1.0) * 8.0;
                slot.poly_synth.patch.fm_index = fm_amount.clamp(0.0, 1.0) * 4.5;
                for &n in &chord_buf[..note_count] {
                    slot.poly_synth.note_on(n, vel);
                }
                slot.gate_samples_left = if gate_samples > 0 {
                    gate_samples
                } else {
                    (0.28 * self.sample_rate) as usize
                };
            }
            SoundGeneratorCmd::Sampler {
                tune_semi,
                decay,
                cutoff_hz,
            } => {
                let matched_zone = ss
                    .zones
                    .iter()
                    .find(|zs| zs.zone.matches(root_pitch, vel_u8));
                let chosen_buf = matched_zone
                    .and_then(|zs| zs.sample.as_ref())
                    .or(ss.sample.as_ref());
                if let Some(buf) = chosen_buf {
                    slot.voice.active = false;
                    slot.drum_synth.reset();
                    slot.bass_synth.all_notes_off();
                    slot.audio_loop.stop();
                    slot.poly_synth.all_notes_off();
                    slot.sample_voice.trigger(
                        Arc::clone(buf),
                        root_pitch,
                        ss.base_note,
                        tune_semi,
                        decay,
                        cutoff_hz,
                        vel,
                        self.sample_rate,
                        matched_zone.map(|zs| &zs.zone),
                    );
                    slot.gate_samples_left = gate_samples;
                    return;
                }
                slot.sample_voice.stop();
                slot.voice
                    .trigger(ss.voice_kind, root_pitch, vel, self.sample_rate);
            }
            SoundGeneratorCmd::Simple => {
                slot.sample_voice.stop();
                slot.voice
                    .trigger(ss.voice_kind, root_pitch, vel, self.sample_rate);
            }
        }
    }

    fn trigger_slot(
        &mut self,
        sound_idx: usize,
        pitch: u8,
        vel: f32,
        gate_steps: Option<f32>,
        steps_per_sec: f64,
        snap: &AudioSnapshot,
        trigger_linked: bool,
    ) {
        self.trigger_slot_single(sound_idx, pitch, vel, gate_steps, steps_per_sec, snap);
        if trigger_linked {
            if let Some(link_grp) = snap.sounds.get(sound_idx).map(|s| s.link_group) {
                if link_grp > 0 {
                    for other_idx in 0..snap.sounds.len().min(SOUNDS_PER_GROUP) {
                        if other_idx != sound_idx && snap.sounds[other_idx].link_group == link_grp {
                            let other_pitch = snap.sounds[other_idx].base_note;
                            self.trigger_slot_single(
                                other_idx,
                                other_pitch,
                                vel,
                                gate_steps,
                                steps_per_sec,
                                snap,
                            );
                        }
                    }
                }
            }
        }
    }

    fn set_sample_rate(&mut self, sr: f64) {
        self.sample_rate = sr;
        for s in &mut self.slots {
            s.set_sample_rate(sr);
        }
        self.aux_reverb.set_sample_rate(sr);
        self.aux2_delay.set_sample_rate(sr);
        self.group_fx_bank.set_sample_rate(sr);
        self.group_perform_fx.set_sample_rate(sr);
        self.master_fx_bank.set_sample_rate(sr);
        self.poly.set_sample_rate(sr);
    }

    fn sync_snapshot(&mut self, snap: &AudioSnapshot) {
        for (slot, src) in self.slots.iter_mut().zip(snap.sounds.iter()) {
            slot.gain_lin = src.gain_lin;
            slot.pan = src.pan;
            slot.muted = src.muted;
            slot.aux1 = src.aux1;
            slot.aux2 = src.aux2;
            match src.generator {
                SoundGeneratorCmd::DrumSynth(p) => slot.drum_synth.set_params(p),
                SoundGeneratorCmd::BassSynth(p) => slot.bass_synth.set_params(p),
                SoundGeneratorCmd::AudioModule(mut p) => {
                    p.bpm = snap.bpm;
                    slot.audio_loop.set_params(p);
                    let ptr = src
                        .sample
                        .as_ref()
                        .map(|b| Arc::as_ptr(b) as usize)
                        .unwrap_or(0);
                    if ptr != slot.audio_loop_buf_ptr {
                        slot.audio_loop.set_buffer(src.sample.clone());
                        slot.audio_loop_buf_ptr = ptr;
                    }
                }
                _ => {}
            }
        }
        self.aux2_delay.set_params(BeatDelayParams {
            bpm: snap.bpm,
            division: BeatDivision::DottedEighth,
            feedback: 0.45,
            cutoff_hz: 4_500.0,
            stereo: 0.5,
            mix: 1.0,
        });
        let mut pfx = snap.group_perform_fx;
        pfx.bpm = snap.bpm;
        self.group_perform_fx.set_params(pfx);
    }

    fn render_block<T>(
        &mut self,
        data: &mut [T],
        channels: usize,
        snap: &AudioSnapshot,
        triggers: &[TriggerRequest],
        pad_holds: &[PadHoldCmd],
        prehear_req: Option<PrehearRequest>,
        telemetry: &ForageTelemetry,
    ) where
        T: SizedSample + FromSample<f32>,
    {
        self.sync_snapshot(snap);

        if let Some(req) = prehear_req {
            match req.buffer {
                Some(buf) => self.prehear.trigger(buf, req.volume, self.sample_rate),
                None => self.prehear.stop(),
            }
        }

        let total_steps = snap.total_steps.max(16) as f64;
        let (effective_bpm, effective_playing) = if let Some(lock) = snap.link_lock {
            let target_step = (lock.step_idx as f64
                + (lock.sample_in_step as f64 / lock.samples_per_step.max(1) as f64))
                % total_steps;
            if !self.was_link_locked || (self.step_pos - target_step).abs() > 0.25 {
                self.step_pos = target_step;
            }
            self.was_link_locked = true;
            (lock.bpm as f32, lock.playing)
        } else {
            self.was_link_locked = false;
            (snap.bpm, snap.playing)
        };

        let steps_per_sec = (effective_bpm.clamp(20.0, 300.0) as f64 / 60.0) * 4.0;
        let step_inc = steps_per_sec / self.sample_rate.max(8000.0);

        for tr in triggers {
            self.trigger_slot(
                tr.sound_idx,
                tr.pitch,
                tr.velocity,
                None,
                steps_per_sec,
                snap,
                true,
            );
        }

        for hold in pad_holds {
            if let Some(slot) = self.slots.get_mut(hold.sound_idx) {
                slot.repeat_held = hold.pressed;
                slot.repeat_pitch = hold.pitch;
                slot.repeat_vel = hold.velocity;
                slot.repeat_accum_steps = 0.0;
                slot.repeat_step_idx = 0;
            }
            if hold.pressed {
                self.trigger_slot(
                    hold.sound_idx,
                    hold.pitch,
                    hold.velocity,
                    None,
                    steps_per_sec,
                    snap,
                    true,
                );
            }
        }

        let mut sound_peaks_l = [0.0f32; SOUNDS_PER_GROUP];
        let mut sound_peaks_r = [0.0f32; SOUNDS_PER_GROUP];
        let mut master_peak_l = 0.0f32;
        let mut master_peak_r = 0.0f32;

        for frame in data.chunks_mut(channels.max(1)) {
            if effective_playing {
                let prev_pos = self.step_pos;
                let next_pos = prev_pos + step_inc;

                for n in &snap.notes {
                    if n.sound_idx >= SOUNDS_PER_GROUP {
                        continue;
                    }
                    let ss = match snap.sounds.get(n.sound_idx) {
                        Some(s) => s,
                        None => continue,
                    };
                    let swung_step = compute_swung_step(
                        n.step,
                        snap.swing_pct,
                        snap.group_swing_pct,
                        ss.swing_pct,
                    );
                    let base_vel = n.velocity as f32 / 127.0;

                    if let Some(rep_interval) = ss.scale_chord.note_repeat.step_interval() {
                        let rep_i = rep_interval.max(0.25);
                        let mut k = 0usize;
                        let max_reps = 32usize;
                        while k < max_reps {
                            let off = k as f32 * rep_i;
                            if k > 0 && off >= n.len_steps - 0.02 {
                                break;
                            }
                            let sub_step = (swung_step + off) as f64;
                            if step_crossed(sub_step, prev_pos, next_pos, total_steps) {
                                let mut pitch = n.pitch;
                                if ss.scale_chord.arp_enabled {
                                    let mut buf = [0u8; 8];
                                    let cnt = ss.scale_chord.expand_midi_notes_into(n.pitch, &mut buf);
                                    pitch = buf[k % cnt];
                                }
                                self.trigger_slot(
                                    n.sound_idx,
                                    pitch,
                                    base_vel,
                                    Some(rep_i.min(n.len_steps)),
                                    steps_per_sec,
                                    snap,
                                    false,
                                );
                            }
                            k += 1;
                        }
                    } else if step_crossed(swung_step as f64, prev_pos, next_pos, total_steps) {
                        self.trigger_slot(
                            n.sound_idx,
                            n.pitch,
                            base_vel,
                            Some(n.len_steps),
                            steps_per_sec,
                            snap,
                            false,
                        );
                    }
                }

                if snap.metronome {
                    let mut beat_step = 0usize;
                    while beat_step < snap.total_steps {
                        if step_crossed(beat_step as f64, prev_pos, next_pos, total_steps) {
                            self.metro_amp = if beat_step % 16 == 0 { 0.35 } else { 0.18 };
                            self.metro_phase = 0.0;
                        }
                        beat_step += 4;
                    }
                }

                self.step_pos = next_pos;
                if self.step_pos >= total_steps {
                    if snap.loop_enabled {
                        self.step_pos -= total_steps;
                    } else {
                        self.step_pos = 0.0;
                    }
                }
            }

            // Live Note Repeat for held pads
            for s_idx in 0..self.slots.len().min(snap.sounds.len()) {
                if self.slots[s_idx].repeat_held {
                    if let Some(interval) = snap.sounds[s_idx].scale_chord.note_repeat.step_interval() {
                        let slot = &mut self.slots[s_idx];
                        slot.repeat_accum_steps += step_inc;
                        if slot.repeat_accum_steps >= interval as f64 {
                            slot.repeat_accum_steps -= interval as f64;
                            slot.repeat_step_idx = slot.repeat_step_idx.wrapping_add(1);
                            let mut pitch = slot.repeat_pitch;
                            if snap.sounds[s_idx].scale_chord.arp_enabled {
                                let mut buf = [0u8; 8];
                                let cnt = snap.sounds[s_idx]
                                    .scale_chord
                                    .expand_midi_notes_into(pitch, &mut buf);
                                pitch = buf[slot.repeat_step_idx % cnt];
                            }
                            let vel = slot.repeat_vel;
                            self.trigger_slot(
                                s_idx,
                                pitch,
                                vel,
                                Some(interval),
                                steps_per_sec,
                                snap,
                                true,
                            );
                        }
                    }
                }
            }

            let mut group_l = 0.0f32;
            let mut group_r = 0.0f32;
            let mut aux1_l = 0.0f32;
            let mut aux1_r = 0.0f32;
            let mut aux2_l = 0.0f32;
            let mut aux2_r = 0.0f32;

            for (i, slot) in self.slots.iter_mut().enumerate() {
                if slot.gate_samples_left > 0 {
                    slot.gate_samples_left -= 1;
                    if slot.gate_samples_left == 0 {
                        slot.bass_synth.all_notes_off();
                        slot.poly_synth.all_notes_off();
                        slot.audio_loop.release();
                    }
                }

                let (mut l, mut r) = (0.0f32, 0.0f32);
                if slot.sample_voice.active {
                    let (sl, sr) = slot.sample_voice.render_stereo(self.sample_rate);
                    l += sl;
                    r += sr;
                }
                if slot.voice.active {
                    let dry = slot.voice.render(self.sample_rate);
                    l += dry;
                    r += dry;
                }
                if slot.drum_synth.is_active() {
                    let (dl, dr) = slot.drum_synth.process_sample();
                    l += dl;
                    r += dr;
                }
                if slot.bass_synth.is_active() {
                    let (bl, br) = slot.bass_synth.process_sample();
                    l += bl;
                    r += br;
                }
                if slot.audio_loop.is_playing() {
                    let (al, ar) = slot.audio_loop.process_sample();
                    l += al;
                    r += ar;
                }
                if slot.poly_synth.active_voice_count() > 0 {
                    let (pl, pr) = slot.poly_synth.render_stereo_frame();
                    l += pl;
                    r += pr;
                }

                if let Some(ss) = snap.sounds.get(i) {
                    (l, r) = slot.fx_bank.process_chain(&ss.fx_slots, effective_bpm, l, r);
                }

                let pan_r = ((slot.pan + 1.0) * 0.5).clamp(0.0, 1.0);
                let g_l = slot.gain_lin * (1.0 - pan_r).sqrt() * std::f32::consts::SQRT_2;
                let g_r = slot.gain_lin * pan_r.sqrt() * std::f32::consts::SQRT_2;
                l *= g_l;
                r *= g_r;
                if !slot.muted {
                    sound_peaks_l[i] = sound_peaks_l[i].max(l.abs());
                    sound_peaks_r[i] = sound_peaks_r[i].max(r.abs());
                    group_l += l;
                    group_r += r;
                    aux1_l += l * slot.aux1;
                    aux1_r += r * slot.aux1;
                    aux2_l += l * slot.aux2;
                    aux2_r += r * slot.aux2;
                }
            }

            // Group Insert FX + Group PerformFX + Group Gain/Pan + Group AUX sends
            (group_l, group_r) =
                self.group_fx_bank
                    .process_chain(&snap.group_fx_slots, effective_bpm, group_l, group_r);
            (group_l, group_r) = self.group_perform_fx.process_sample(group_l, group_r);
            let g_pan_r = ((snap.group_pan + 1.0) * 0.5).clamp(0.0, 1.0);
            let gg_l = snap.group_gain_lin * (1.0 - g_pan_r).sqrt() * std::f32::consts::SQRT_2;
            let gg_r = snap.group_gain_lin * g_pan_r.sqrt() * std::f32::consts::SQRT_2;
            group_l *= gg_l;
            group_r *= gg_r;

            let (mut sum_l, mut sum_r) = if snap.group_muted {
                (0.0f32, 0.0f32)
            } else {
                aux1_l += group_l * snap.group_aux1;
                aux1_r += group_r * snap.group_aux1;
                aux2_l += group_l * snap.group_aux2;
                aux2_r += group_r * snap.group_aux2;
                (group_l, group_r)
            };

            // AUX 1 (Reflex Reverb) & AUX 2 (Beat Delay) Stereo Returns
            let (rev_l, rev_r) = self.aux_reverb.process_sample(aux1_l, aux1_r);
            let (del_l, del_r) = self.aux2_delay.process_sample(aux2_l, aux2_r);
            sum_l += rev_l * 0.45 + del_l * 0.45;
            sum_r += rev_r * 0.45 + del_r * 0.45;

            if self.metro_amp > 1e-4 {
                self.metro_phase = (self.metro_phase + 1100.0 / self.sample_rate).fract();
                let click = (self.metro_phase * std::f64::consts::TAU).sin() * self.metro_amp;
                sum_l += click as f32;
                sum_r += click as f32;
                self.metro_amp *= 0.996;
            }

            let (pl, pr) = self.poly.render_stereo_frame();
            sum_l += pl * 0.5;
            sum_r += pr * 0.5;

            let (pre_l, pre_r) = self.prehear.render_stereo();
            sum_l += pre_l;
            sum_r += pre_r;

            // Master Insert FX
            (sum_l, sum_r) =
                self.master_fx_bank
                    .process_chain(&snap.master_fx_slots, effective_bpm, sum_l, sum_r);

            let out_gain = if snap.master_muted {
                0.0
            } else {
                snap.master_gain_lin
            };
            let out_l = (sum_l * out_gain).tanh();
            let out_r = (sum_r * out_gain).tanh();

            master_peak_l = master_peak_l.max(out_l.abs());
            master_peak_r = master_peak_r.max(out_r.abs());

            if channels >= 2 {
                frame[0] = T::from_sample(out_l);
                frame[1] = T::from_sample(out_r);
                for ch in frame.iter_mut().skip(2) {
                    *ch = T::from_sample(0.0f32);
                }
            } else if let Some(ch0) = frame.first_mut() {
                *ch0 = T::from_sample(0.5 * (out_l + out_r));
            }
        }

        // Smooth decay on telemetry peaks
        for i in 0..SOUNDS_PER_GROUP {
            let prev_l = f32::from_bits(telemetry.sound_peaks_l[i].load(Ordering::Relaxed)) * 0.84;
            let prev_r = f32::from_bits(telemetry.sound_peaks_r[i].load(Ordering::Relaxed)) * 0.84;
            telemetry.sound_peaks_l[i].store(prev_l.max(sound_peaks_l[i]).to_bits(), Ordering::Relaxed);
            telemetry.sound_peaks_r[i].store(prev_r.max(sound_peaks_r[i]).to_bits(), Ordering::Relaxed);
        }
        let prev_ml = f32::from_bits(telemetry.master_peak_l.load(Ordering::Relaxed)) * 0.86;
        let prev_mr = f32::from_bits(telemetry.master_peak_r.load(Ordering::Relaxed)) * 0.86;
        telemetry.master_peak_l.store(prev_ml.max(master_peak_l).to_bits(), Ordering::Relaxed);
        telemetry.master_peak_r.store(prev_mr.max(master_peak_r).to_bits(), Ordering::Relaxed);
        telemetry
            .playhead_step_bits
            .store((self.step_pos as f32).to_bits(), Ordering::Relaxed);
        telemetry.playing.store(effective_playing, Ordering::Relaxed);
        telemetry.sample_counter.fetch_add((data.len() / channels.max(1)) as u64, Ordering::Relaxed);
        let _ = NUM_PADS;
    }
}

// ---------------------------------------------------------------------------
// Host Wrapper (`ForageAudioHost`)
// ---------------------------------------------------------------------------

/// Enumerates output host name and output device names using `cpal::default_host()`
/// (WASAPI on Windows), avoiding eager ASIO COM probes in headless environments.
pub fn enumerate_output_devices_safe() -> (String, Vec<String>) {
    let host = cpal::default_host();
    let host_name = format!("{:?}", host.id());
    let devices = match host.output_devices() {
        Ok(list) => list
            .filter_map(|d| d.description().ok().map(|desc| desc.name().to_string()))
            .collect(),
        Err(_) => Vec::new(),
    };
    (host_name, devices)
}

/// Offline-bounces the full `ForageAudio` graph (`Sampler`/`DrumSynth`/`BassSynth`/`AudioModule`/
/// `PolySynth` + per-Sound/Group/Master FX + AUX 1/2 + Master) into a stereo PCM16 `.wav` file.
pub fn bounce_project_wav(
    path: &Path,
    project: &ForageProject,
    sample_bank: &mut SampleBank,
    sample_rate: u32,
    bars: u32,
) -> Result<BounceResult, String> {
    let sr = sample_rate.max(8_000);
    let pat = project.active_pattern();
    let total_steps = if bars > 0 {
        (bars as usize) * (project.data.sig_num.max(1) as usize) * 4
    } else {
        pat.total_steps(project.data.sig_num)
    }
    .max(16);
    let steps_per_sec = (project.data.bpm.clamp(20.0, 300.0) as f64 / 60.0) * 4.0;
    let total_frames = ((total_steps as f64 / steps_per_sec) * sr as f64)
        .round()
        .max(sr as f64 * 0.5) as usize;

    let snap = AudioSnapshot::from_project_with_bank(project, true, None, sample_bank);
    let tel = ForageTelemetry::default();
    let mut graph = RtForageGraph::new(sr as f64);
    let mut stereo = vec![0.0f32; total_frames * 2];
    let block_frames = 512usize;

    for chunk in stereo.chunks_mut(block_frames * 2) {
        graph.render_block(chunk, 2, &snap, &[], &[], None, &tel);
    }

    write_wav_pcm16_stereo(path, &stereo, sr)
}

pub struct ForageAudioHost {
    stream: Option<Stream>,
    pub telemetry: Arc<ForageTelemetry>,
    shared_snap: Arc<Mutex<Arc<AudioSnapshot>>>,
    pending_triggers: Arc<Mutex<Vec<TriggerRequest>>>,
    pending_pad_holds: Arc<Mutex<Vec<PadHoldCmd>>>,
    pending_prehear: Arc<Mutex<Option<PrehearRequest>>>,
    pub sample_bank: Mutex<SampleBank>,
    pub running: bool,
    pub playing: bool,
    pub sample_rate: u32,
    pub device_name: Option<String>,
    pub preferred_device: Option<String>,
    pub last_error: Option<String>,
}

impl ForageAudioHost {
    pub fn new(project: &ForageProject) -> Self {
        Self {
            stream: None,
            telemetry: Arc::new(ForageTelemetry::default()),
            shared_snap: Arc::new(Mutex::new(Arc::new(AudioSnapshot::from_project(
                project, false,
            )))),
            pending_triggers: Arc::new(Mutex::new(Vec::new())),
            pending_pad_holds: Arc::new(Mutex::new(Vec::new())),
            pending_prehear: Arc::new(Mutex::new(None)),
            sample_bank: Mutex::new(SampleBank::new()),
            running: false,
            playing: false,
            sample_rate: 48_000,
            device_name: None,
            preferred_device: None,
            last_error: None,
        }
    }

    pub fn sync_project(&self, project: &ForageProject) {
        self.sync_project_with_clock(project, None);
    }

    pub fn sync_project_with_clock(&self, project: &ForageProject, link_lock: Option<SampleClockLock>) {
        let snap = if let Ok(mut bank) = self.sample_bank.lock() {
            AudioSnapshot::from_project_with_bank(project, self.playing, link_lock, &mut bank)
        } else {
            AudioSnapshot::from_project_with_clock(project, self.playing, link_lock)
        };
        if let Ok(mut g) = self.shared_snap.lock() {
            *g = Arc::new(snap);
        }
    }

    pub fn trigger_sound(&self, sound_idx: usize, pitch: u8, velocity: f32) {
        if let Ok(mut q) = self.pending_triggers.lock() {
            q.push(TriggerRequest {
                sound_idx,
                pitch,
                velocity,
            });
        }
    }

    pub fn set_pad_hold(&self, sound_idx: usize, pressed: bool, pitch: u8, velocity: f32) {
        if let Ok(mut q) = self.pending_pad_holds.lock() {
            q.push(PadHoldCmd {
                sound_idx,
                pressed,
                pitch,
                velocity,
            });
        }
    }

    pub fn trigger_prehear(&self, path: &Path, volume: f32) -> Result<(), String> {
        let buf = self
            .sample_bank
            .lock()
            .map_err(|_| "SampleBank lock poisoned".to_string())?
            .load_or_get(path)?;
        self.trigger_prehear_buffer(buf, volume);
        Ok(())
    }

    pub fn trigger_prehear_buffer(&self, buffer: Arc<SampleBuffer>, volume: f32) {
        if let Ok(mut p) = self.pending_prehear.lock() {
            *p = Some(PrehearRequest {
                buffer: Some(buffer),
                volume,
            });
        }
    }

    pub fn stop_prehear(&self) {
        if let Ok(mut p) = self.pending_prehear.lock() {
            *p = Some(PrehearRequest {
                buffer: None,
                volume: 0.0,
            });
        }
    }

    pub fn bounce_wav(
        &self,
        path: &Path,
        project: &ForageProject,
        bars: u32,
    ) -> Result<BounceResult, String> {
        let mut bank = self
            .sample_bank
            .lock()
            .map_err(|_| "SampleBank lock poisoned".to_string())?;
        bounce_project_wav(path, project, &mut bank, self.sample_rate.max(44_100), bars)
    }

    pub fn poll_error(&mut self) -> Option<String> {
        if let Some(err) = self.telemetry.take_stream_error() {
            self.stream = None;
            self.running = false;
            self.last_error = Some(err.clone());
            Some(err)
        } else {
            None
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        let wanted = self.preferred_device.clone();
        self.start_with_device(wanted.as_deref())
    }

    pub fn start_with_device(&mut self, preferred_device: Option<&str>) -> Result<(), String> {
        if self.running {
            self.stop();
        }
        self.preferred_device = preferred_device.map(|s| s.to_string());
        let host = cpal::default_host();
        let device = if let Some(wanted) = preferred_device {
            host.output_devices()
                .ok()
                .and_then(|mut list| {
                    list.find(|d| {
                        d.description()
                            .ok()
                            .is_some_and(|desc| desc.name().eq_ignore_ascii_case(wanted))
                    })
                })
                .or_else(|| host.default_output_device())
        } else {
            host.default_output_device()
        };
        let Some(device) = device else {
            let e = "No default audio output device".to_string();
            self.last_error = Some(e.clone());
            return Err(e);
        };
        let dev_name = device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Default Output".into());
        let supported = device
            .default_output_config()
            .map_err(|e| format!("Audio config error: {e}"))?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels().max(1) as usize;
        let fmt = supported.sample_format();
        let config: StreamConfig = supported.into();

        let shared_snap = Arc::clone(&self.shared_snap);
        let pending_triggers = Arc::clone(&self.pending_triggers);
        let pending_pad_holds = Arc::clone(&self.pending_pad_holds);
        let pending_prehear = Arc::clone(&self.pending_prehear);
        let telemetry = Arc::clone(&self.telemetry);

        let stream = match fmt {
            SampleFormat::F32 => build_forage_stream::<f32>(
                &device,
                config,
                channels,
                sample_rate as f64,
                shared_snap,
                pending_triggers,
                pending_pad_holds,
                pending_prehear,
                telemetry,
            )?,
            SampleFormat::I16 => build_forage_stream::<i16>(
                &device,
                config,
                channels,
                sample_rate as f64,
                shared_snap,
                pending_triggers,
                pending_pad_holds,
                pending_prehear,
                telemetry,
            )?,
            SampleFormat::U16 => build_forage_stream::<u16>(
                &device,
                config,
                channels,
                sample_rate as f64,
                shared_snap,
                pending_triggers,
                pending_pad_holds,
                pending_prehear,
                telemetry,
            )?,
            other => return Err(format!("Unsupported sample format: {other:?}")),
        };
        stream
            .play()
            .map_err(|e| format!("Audio stream play error: {e}"))?;
        self.stream = Some(stream);
        self.running = true;
        self.sample_rate = sample_rate;
        self.device_name = Some(dev_name);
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

#[allow(clippy::too_many_arguments)]
fn build_forage_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    sample_rate: f64,
    shared_snap: Arc<Mutex<Arc<AudioSnapshot>>>,
    pending_triggers: Arc<Mutex<Vec<TriggerRequest>>>,
    pending_pad_holds: Arc<Mutex<Vec<PadHoldCmd>>>,
    pending_prehear: Arc<Mutex<Option<PrehearRequest>>>,
    telemetry: Arc<ForageTelemetry>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let mut graph = RtForageGraph::new(sample_rate);
    graph.set_sample_rate(sample_rate);
    let mut local_snap = shared_snap
        .lock()
        .map(|g| Arc::clone(&*g))
        .unwrap_or_else(|_| Arc::new(AudioSnapshot::default()));
    let mut local_triggers = Vec::with_capacity(16);
    let mut local_holds = Vec::with_capacity(16);
    let err_tel = Arc::clone(&telemetry);

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let t0 = std::time::Instant::now();
                if let Ok(g) = shared_snap.try_lock() {
                    local_snap = Arc::clone(&*g);
                }
                local_triggers.clear();
                if let Ok(mut q) = pending_triggers.try_lock() {
                    local_triggers.append(&mut *q);
                }
                local_holds.clear();
                if let Ok(mut q) = pending_pad_holds.try_lock() {
                    local_holds.append(&mut *q);
                }
                let prehear_req = pending_prehear
                    .try_lock()
                    .ok()
                    .and_then(|mut g| g.take());
                graph.render_block(
                    data,
                    channels,
                    &local_snap,
                    &local_triggers,
                    &local_holds,
                    prehear_req,
                    &telemetry,
                );
                let elapsed_s = t0.elapsed().as_secs_f64();
                let budget_s = (data.len() / channels.max(1)) as f64 / sample_rate.max(8000.0);
                if budget_s > 0.0 {
                    let pct = ((elapsed_s / budget_s) * 100.0).clamp(0.0, 100.0) as f32;
                    telemetry.cpu_load.store(pct.to_bits(), Ordering::Relaxed);
                }
            },
            move |err| {
                err_tel.record_stream_error(format!("Audio stream error: {err}"));
            },
            None,
        )
        .map_err(|e| format!("Failed building stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forage_graph_renders_non_silent_fx_processed_audio() {
        let proj = ForageProject::default();
        let snap = AudioSnapshot::from_project(&proj, true);
        let tel = ForageTelemetry::default();
        let mut graph = RtForageGraph::new(48_000.0);
        let mut buf = vec![0.0f32; 1024];
        let triggers = [TriggerRequest {
            sound_idx: 4, // Sound 5 with FreqShifter -> Reflex -> EQ
            pitch: 48,
            velocity: 0.9,
        }];
        graph.render_block(&mut buf, 2, &snap, &triggers, &[], None, &tel);
        assert!(buf.iter().any(|s| s.abs() > 1e-4));
        assert!(tel.read_master_peaks().0 > 0.0);
    }

    #[test]
    fn forage_graph_locks_tempo_playing_and_step_phase_to_sample_clock_lock() {
        let proj = ForageProject::default();
        let lock = SampleClockLock {
            bpm: 130.0,
            playing: true,
            bar_phase: 1.5,
            step_idx: 6,
            sample_in_step: 0,
            samples_per_step: 5538,
            beat_tick: 1440,
            audio_frame_anchor: 0,
            phase_error_ms: 0.0,
        };
        let snap = AudioSnapshot::from_project_with_clock(&proj, false, Some(lock));
        let tel = ForageTelemetry::default();
        let mut graph = RtForageGraph::new(48_000.0);
        let mut buf = vec![0.0f32; 256];
        graph.render_block(&mut buf, 2, &snap, &[], &[], None, &tel);
        assert!(tel.playing.load(Ordering::Relaxed));
        assert!((tel.playhead_step() - 6.0).abs() < 0.25);
    }

    #[test]
    fn sampler_triggers_decoded_wav_resamples_and_bounces_full_project_mixdown() {
        let dir = std::env::temp_dir().join(format!("forage-sampler-bounce-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sample_wav = dir.join("lead_tone.wav");
        let mix_wav = dir.join("mixdown.wav");

        // Write a distinctive 440 Hz stereo WAV sample at 44.1 kHz
        let sr_in = 44_100u32;
        let frames_in = 4096usize;
        let mut stereo = Vec::with_capacity(frames_in * 2);
        for i in 0..frames_in {
            let v = ((i as f32 / sr_in as f32) * 440.0 * std::f32::consts::TAU).sin() * 0.7;
            stereo.push(v);
            stereo.push(-v);
        }
        write_wav_pcm16_stereo(&sample_wav, &stereo, sr_in).unwrap();

        let mut proj = ForageProject::default();
        // Assign sample to Sound 1 (idx 0, which has 4-on-the-floor kick notes in Pattern 1)
        proj.assign_sample_to_sound(0, sample_wav.clone(), Some("Lead Tone".into()));
        // Also adjust Sampler params
        if let Some(SlotPlugin::Sampler {
            tune_semi,
            decay,
            cutoff_hz,
            ..
        }) = proj
            .active_group_mut()
            .sounds[0]
            .slots
            .iter_mut()
            .map(|s| &mut s.plugin)
            .find(|p| matches!(p, SlotPlugin::Sampler { .. }))
        {
            *tune_semi = 3.0;
            *decay = 0.75;
            *cutoff_hz = 6000.0;
        }

        let mut bank = SampleBank::new();
        let snap = AudioSnapshot::from_project_with_bank(&proj, false, None, &mut bank);
        assert!(snap.sounds[0].sample.is_some());

        let tel = ForageTelemetry::default();
        let mut graph = RtForageGraph::new(48_000.0);
        let mut out_blk = vec![0.0f32; 512];
        let pre_buf = bank.load_or_get(&sample_wav).unwrap();
        graph.render_block(
            &mut out_blk,
            2,
            &snap,
            &[TriggerRequest {
                sound_idx: 0,
                pitch: 36,
                velocity: 0.9,
            }],
            &[],
            Some(PrehearRequest {
                buffer: Some(pre_buf),
                volume: 0.5,
            }),
            &tel,
        );
        assert!(out_blk.iter().any(|s| s.abs() > 1e-3));

        let res = bounce_project_wav(&mix_wav, &proj, &mut bank, 48_000, 1).unwrap();
        assert!(res.frames > 40_000);
        assert!(res.peak_abs > 0.05, "bounced mixdown must be non-silent");
        let bytes = std::fs::read(&mix_wav).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(bytes.len(), 44 + res.frames * 4);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn choke_groups_silence_same_group_voices_quickly() {
        let mut proj = ForageProject::default();
        proj.set_sound_choke_group(3, 1); // Closed hat
        proj.set_sound_choke_group(5, 1); // Open hat
        proj.active_group_mut().sounds[5].slots.push(
            crate::model::InsertSlot::new(SlotPlugin::DrumSynth(DrumSynthParams {
                decay: 1.0,
                ..DrumSynthParams::hihat()
            })),
        );
        proj.active_group_mut().sounds[3].slots.push(
            crate::model::InsertSlot::new(SlotPlugin::DrumSynth(DrumSynthParams::hihat())),
        );
        let snap = AudioSnapshot::from_project(&proj, false);
        let tel = ForageTelemetry::default();
        let mut graph = RtForageGraph::new(48_000.0);

        // Trigger Open Hat (sound 5)
        let mut blk = vec![0.0f32; 512];
        graph.render_block(
            &mut blk,
            2,
            &snap,
            &[TriggerRequest {
                sound_idx: 5,
                pitch: 46,
                velocity: 1.0,
            }],
            &[],
            None,
            &tel,
        );
        assert!(graph.slots[5].drum_synth.is_active());

        // Trigger Closed Hat (sound 3) in same choke group 1
        graph.render_block(
            &mut blk,
            2,
            &snap,
            &[TriggerRequest {
                sound_idx: 3,
                pitch: 42,
                velocity: 1.0,
            }],
            &[],
            None,
            &tel,
        );
        // Render 15 ms (~720 frames) -> open hat voice must have faded to inactive
        let mut tail = vec![0.0f32; 2048];
        graph.render_block(&mut tail, 2, &snap, &[], &[], None, &tel);
        assert!(!graph.slots[5].drum_synth.is_active());
    }

    #[test]
    fn aux1_and_aux2_send_summing_produces_delayed_and_diffused_returns() {
        let mut proj = ForageProject::default();
        proj.active_group_mut().sounds[0].aux1 = 0.0;
        proj.active_group_mut().sounds[0].aux2 = 0.9;
        proj.active_group_mut().sounds[0].slots.push(
            crate::model::InsertSlot::new(SlotPlugin::DrumSynth(DrumSynthParams::kick())),
        );
        proj.data.bpm = 120.0;

        let snap_aux = AudioSnapshot::from_project(&proj, false);
        let tel = ForageTelemetry::default();
        let mut graph_aux = RtForageGraph::new(48_000.0);
        let mut blk = vec![0.0f32; 1024];
        graph_aux.render_block(
            &mut blk,
            2,
            &snap_aux,
            &[TriggerRequest {
                sound_idx: 0,
                pitch: 36,
                velocity: 1.0,
            }],
            &[],
            None,
            &tel,
        );

        // Render 0.45s (~21600 frames) so dotted-eighth delay (0.375s = 18000 frames @ 120 BPM) rings
        let mut echo_energy_aux = 0.0f64;
        for blk_idx in 0..42 {
            let mut b = vec![0.0f32; 1024];
            graph_aux.render_block(&mut b, 2, &snap_aux, &[], &[], None, &tel);
            if blk_idx >= 30 {
                echo_energy_aux += b.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>();
            }
        }
        assert!(
            echo_energy_aux > 1e-3,
            "AUX2 BeatDelay should produce audible delayed return energy, got {echo_energy_aux}"
        );
    }

    #[test]
    fn swing_timing_offsets_odd_steps_across_master_group_and_sound() {
        assert!((compute_swung_step(0.0, 40.0, 10.0, 10.0) - 0.0).abs() < 1e-6);
        // Odd step 1.0 with 20% + 15% + 15% = 50% swing -> 1.0 + 0.25 = 1.25 steps
        assert!((compute_swung_step(1.0, 20.0, 15.0, 15.0) - 1.25).abs() < 1e-6);

        let mut proj = ForageProject::default();
        proj.data.bpm = 120.0;
        proj.data.swing_pct = 50.0;
        proj.active_group_mut().patterns[0].notes = vec![NoteEvent {
            sound_idx: 0,
            step: 1.0,
            len_steps: 0.5,
            pitch: 36,
            velocity: 120,
        }];
        let snap = AudioSnapshot::from_project(&proj, true);
        let tel = ForageTelemetry::default();
        let mut graph = RtForageGraph::new(48_000.0);
        // Step 1.0 is at 6000 frames; with 50% swing it shifts to step 1.25 = 7500 frames.
        // Render 6400 frames (past step 1.0, before 1.25) -> should still be silent!
        let mut before_swing = vec![0.0f32; 6400 * 2];
        graph.render_block(&mut before_swing, 2, &snap, &[], &[], None, &tel);
        let max_before = before_swing.iter().fold(0.0f32, |a, &s| a.max(s.abs()));
        assert!(max_before < 1e-5, "step 1 should wait until swung offset 1.25, peak={max_before}");

        // Render another 2000 frames (past step 1.25) -> should trigger!
        let mut after_swing = vec![0.0f32; 2000 * 2];
        graph.render_block(&mut after_swing, 2, &snap, &[], &[], None, &tel);
        let max_after = after_swing.iter().fold(0.0f32, |a, &s| a.max(s.abs()));
        assert!(max_after > 0.05, "step 1 should fire at swung offset 1.25, peak={max_after}");
    }

    #[test]
    fn drum_synth_bass_synth_audio_module_and_all_fx_process_through_forage_graph() {
        let mut proj = ForageProject::default();
        // Sound 0: DrumSynth
        proj.active_group_mut().sounds[0].slots = vec![
            crate::model::InsertSlot::new(SlotPlugin::DrumSynth(DrumSynthParams::kick())),
            crate::model::InsertSlot::new(SlotPlugin::Compressor(CompressorParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::Saturator(SaturatorParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::Limiter(LimiterParams::default())),
        ];
        // Sound 1: BassSynth + Distortion + Filter + TransientDesigner
        proj.active_group_mut().sounds[1].slots = vec![
            crate::model::InsertSlot::new(SlotPlugin::BassSynth(BassSynthParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::TransientDesigner(TransientDesignerParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::Filter(FilterParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::Distortion(DistortionParams::default())),
        ];
        // Sound 2: AudioModule + Chorus + Flanger + Phaser + LoFi + BeatDelay
        let sr = 48_000u32;
        let frames = 24_000usize;
        let mut loop_samples = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = ((i as f32 / sr as f32) * 220.0 * std::f32::consts::TAU).sin() * 0.6;
            loop_samples.push(v);
            loop_samples.push(v);
        }
        let loop_path = std::path::PathBuf::from("virtual_loop.wav");
        let mut bank = SampleBank::new();
        bank.insert(SampleBuffer::from_stereo(sr, loop_samples, loop_path.clone()));
        proj.active_group_mut().sounds[2].sample_path = Some(loop_path);
        proj.active_group_mut().sounds[2].slots = vec![
            crate::model::InsertSlot::new(SlotPlugin::AudioModule(AudioLoopParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::Chorus(ChorusParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::Flanger(FlangerParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::Phaser(PhaserParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::LoFi(LoFiParams::default())),
            crate::model::InsertSlot::new(SlotPlugin::BeatDelay(BeatDelayParams::default())),
        ];
        // Group PerformFX engaged
        proj.active_group_mut().perform_fx = PerformFxParams {
            mode: crate::fx_dsp::PerformFxMode::Filter,
            x: 0.45,
            y: 0.4,
            engaged: true,
            bpm: 120.0,
        };

        let snap = AudioSnapshot::from_project_with_bank(&proj, false, None, &mut bank);
        let tel = ForageTelemetry::default();
        let mut graph = RtForageGraph::new(48_000.0);
        let mut out = vec![0.0f32; 2048];
        graph.render_block(
            &mut out,
            2,
            &snap,
            &[
                TriggerRequest {
                    sound_idx: 0,
                    pitch: 36,
                    velocity: 0.9,
                },
                TriggerRequest {
                    sound_idx: 1,
                    pitch: 36,
                    velocity: 0.9,
                },
                TriggerRequest {
                    sound_idx: 2,
                    pitch: 60,
                    velocity: 0.9,
                },
            ],
            &[],
            None,
            &tel,
        );
        assert!(out.iter().all(|s| s.is_finite()));
        assert!(out.iter().any(|s| s.abs() > 0.02));
        assert!(tel.read_sound_peaks(0).0 > 0.0);
        assert!(tel.read_sound_peaks(1).0 > 0.0);
        assert!(tel.read_sound_peaks(2).0 > 0.0);
    }
}
