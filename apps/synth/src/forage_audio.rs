//! Real-time Combine:Forage audio graph & metering bridge (`cpal` 0.18).
//!
//! Renders the active Group's 16 Sound voices (`DrumVoice` + `PolySynth`),
//! processes per-Sound insert FX (`FreqShifter`, `Reflex`, `EQ`), applies
//! per-Sound `Gain/Pan/Mute/Solo/AUX1/AUX2`, sums into Group & Master buses,
//! and publishes lock-free per-Sound and Master stereo peak meters.

use crate::dsp::{midi_to_hz, PolySynth, SynthPatch};
use crate::fx_dsp::{EqParams, EqProcessor, FreqShifterParams, FreqShifterProcessor, ReflexParams, ReflexProcessor};
use crate::groovebox::{PadVoiceKind, NUM_PADS};
use crate::model::{ForageProject, NoteEvent, SlotPlugin, SOUNDS_PER_GROUP};
use crate::sample_bank::{SampleBank, SampleBuffer};
use crate::sequencer::{write_wav_pcm16_stereo, BounceResult};
use crate::sync::SampleClockLock;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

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
        self.amp *= self.amp_decay;
        if self.amp < 1e-4 {
            self.active = false;
            self.amp = 0.0;
        }
        s as f32
    }
}

#[derive(Clone, Debug, Default)]
struct SampleVoice {
    active: bool,
    buffer: Option<Arc<SampleBuffer>>,
    pos: f64,
    rate_ratio: f64,
    vel: f32,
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
    ) {
        self.active = buffer.frames > 0;
        self.pos = 0.0;
        let semi = (pitch_midi as f32 - base_note as f32) + tune_semi;
        let pitch_mult = 2.0f64.powf(semi as f64 / 12.0);
        self.rate_ratio = (buffer.sample_rate.max(8_000) as f64 / sr.max(8_000.0)) * pitch_mult;
        self.vel = vel.clamp(0.05, 1.0);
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

    fn stop(&mut self) {
        self.active = false;
    }

    #[inline]
    fn render_stereo(&mut self, sr: f64) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let Some(buf) = self.buffer.as_ref() else {
            self.active = false;
            return (0.0, 0.0);
        };
        if buf.frames == 0 {
            self.active = false;
            return (0.0, 0.0);
        }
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

        let gain = self.vel * atk * self.env as f32;
        self.pos += self.rate_ratio;
        if self.use_decay {
            self.env *= self.env_decay;
            if self.env < 1e-4 {
                self.active = false;
            }
        }
        if self.pos >= buf.frames as f64 {
            self.active = false;
        }
        (l * gain, r * gain)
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

#[derive(Clone, Debug)]
struct SoundRenderSlot {
    voice: SimpleSoundVoice,
    sample_voice: SampleVoice,
    freq_shifter: FreqShifterProcessor,
    has_fs: bool,
    reflex: ReflexProcessor,
    has_reflex: bool,
    eq: EqProcessor,
    has_eq: bool,
    gain_lin: f32,
    pan: f32,
    muted: bool,
    aux1: f32,
    aux2: f32,
}

impl SoundRenderSlot {
    fn new(sr: f64) -> Self {
        Self {
            voice: SimpleSoundVoice::default(),
            sample_voice: SampleVoice::default(),
            freq_shifter: FreqShifterProcessor::new(sr, FreqShifterParams::default()),
            has_fs: false,
            reflex: ReflexProcessor::new(sr, ReflexParams::default()),
            has_reflex: false,
            eq: EqProcessor::new(sr, EqParams::default()),
            has_eq: false,
            gain_lin: 1.0,
            pan: 0.0,
            muted: false,
            aux1: 0.0,
            aux2: 0.0,
        }
    }

    fn set_sample_rate(&mut self, sr: f64) {
        self.freq_shifter.set_sample_rate(sr);
        self.reflex.set_sample_rate(sr);
        self.eq.set_sample_rate(sr);
    }
}

// ---------------------------------------------------------------------------
// Snapshot pushed from UI -> RT via Mutex<Arc<AudioSnapshot>>
// ---------------------------------------------------------------------------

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
                        }
                        SlotPlugin::FreqShifter(p) if sl.enabled => fs = Some(*p),
                        SlotPlugin::Reflex(p) if sl.enabled => reflex = Some(*p),
                        SlotPlugin::Eq(p) if sl.enabled => eq = Some(*p),
                        _ => {}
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

                let muted = g.mute || s.mute || (any_solo && !s.solo);
                let gain_lin = if s.volume_db <= -59.5 {
                    0.0
                } else {
                    10.0f32.powf(s.volume_db / 20.0)
                };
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
                }
            })
            .collect();

        let pat = proj.active_pattern();
        let master_gain_lin = if proj.data.master_volume_db <= -59.5 {
            0.0
        } else {
            10.0f32.powf(proj.data.master_volume_db / 20.0)
        };
        Self {
            playing,
            bpm: proj.data.bpm,
            swing_pct: proj.data.swing_pct,
            loop_enabled: proj.data.loop_enabled,
            metronome: proj.data.metronome_enabled,
            master_gain_lin,
            master_muted: proj.data.master_mute,
            total_steps: pat.total_steps(proj.data.sig_num),
            notes: pat.notes.clone(),
            sounds,
            link_lock,
        }
    }
}

pub struct TriggerRequest {
    pub sound_idx: usize,
    pub pitch: u8,
    pub velocity: f32,
}

// ---------------------------------------------------------------------------
// Real-time Forage Engine
// ---------------------------------------------------------------------------

struct RtForageGraph {
    sample_rate: f64,
    slots: Vec<SoundRenderSlot>,
    prehear: PrehearVoice,
    aux_reverb: ReflexProcessor,
    poly: PolySynth,
    step_pos: f64,
    last_step_int: i64,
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
            poly: PolySynth::new(sr, SynthPatch::demo_bass()),
            step_pos: 0.0,
            last_step_int: -1,
            was_link_locked: false,
            metro_amp: 0.0,
            metro_phase: 0.0,
        }
    }

    fn trigger_slot(&mut self, sound_idx: usize, pitch: u8, vel: f32, snap: &AudioSnapshot) {
        let Some(slot) = self.slots.get_mut(sound_idx) else {
            return;
        };
        if let Some(ss) = snap.sounds.get(sound_idx) {
            if let Some(buf) = &ss.sample {
                slot.voice.active = false;
                slot.sample_voice.trigger(
                    Arc::clone(buf),
                    pitch,
                    ss.base_note,
                    ss.tune_semi,
                    ss.decay,
                    ss.cutoff_hz,
                    vel,
                    self.sample_rate,
                );
                return;
            }
            slot.sample_voice.stop();
            slot.voice
                .trigger(ss.voice_kind, pitch, vel, self.sample_rate);
        } else {
            slot.sample_voice.stop();
            slot.voice
                .trigger(PadVoiceKind::Kick, pitch, vel, self.sample_rate);
        }
    }

    fn set_sample_rate(&mut self, sr: f64) {
        self.sample_rate = sr;
        for s in &mut self.slots {
            s.set_sample_rate(sr);
        }
        self.aux_reverb.set_sample_rate(sr);
        self.poly.set_sample_rate(sr);
    }

    fn sync_snapshot(&mut self, snap: &AudioSnapshot) {
        for (slot, src) in self.slots.iter_mut().zip(snap.sounds.iter()) {
            slot.gain_lin = src.gain_lin;
            slot.pan = src.pan;
            slot.muted = src.muted;
            slot.aux1 = src.aux1;
            slot.aux2 = src.aux2;
            slot.has_fs = src.fs.is_some();
            if let Some(p) = src.fs {
                slot.freq_shifter.set_params(p);
            }
            slot.has_reflex = src.reflex.is_some();
            if let Some(p) = src.reflex {
                slot.reflex.set_params(p);
            }
            slot.has_eq = src.eq.is_some();
            if let Some(p) = src.eq {
                slot.eq.set_params(p);
            }
        }
    }

    fn render_block<T>(
        &mut self,
        data: &mut [T],
        channels: usize,
        snap: &AudioSnapshot,
        triggers: &[TriggerRequest],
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

        for tr in triggers {
            self.trigger_slot(tr.sound_idx, tr.pitch, tr.velocity, snap);
        }

        let total_steps = snap.total_steps.max(16) as f64;
        let (effective_bpm, effective_playing) = if let Some(lock) = snap.link_lock {
            let target_step = (lock.step_idx as f64
                + (lock.sample_in_step as f64 / lock.samples_per_step.max(1) as f64))
                % total_steps;
            if !self.was_link_locked || (self.step_pos - target_step).abs() > 0.25 {
                self.step_pos = target_step;
                self.last_step_int = (target_step.floor() as i64) - 1;
            }
            self.was_link_locked = true;
            (lock.bpm as f32, lock.playing)
        } else {
            self.was_link_locked = false;
            (snap.bpm, snap.playing)
        };

        let steps_per_sec = (effective_bpm.clamp(20.0, 300.0) as f64 / 60.0) * 4.0;
        let step_inc = steps_per_sec / self.sample_rate.max(8000.0);

        let mut sound_peaks_l = [0.0f32; SOUNDS_PER_GROUP];
        let mut sound_peaks_r = [0.0f32; SOUNDS_PER_GROUP];
        let mut master_peak_l = 0.0f32;
        let mut master_peak_r = 0.0f32;

        for frame in data.chunks_mut(channels.max(1)) {
            if effective_playing {
                let cur_int = self.step_pos.floor() as i64;
                if cur_int != self.last_step_int {
                    self.last_step_int = cur_int;
                    let step_f = cur_int as f32;
                    for n in &snap.notes {
                        if (n.step - step_f).abs() < 0.5 && n.sound_idx < SOUNDS_PER_GROUP {
                            self.trigger_slot(
                                n.sound_idx,
                                n.pitch,
                                n.velocity as f32 / 127.0,
                                snap,
                            );
                        }
                    }
                    if snap.metronome && cur_int % 4 == 0 {
                        self.metro_amp = if cur_int % 16 == 0 { 0.35 } else { 0.18 };
                        self.metro_phase = 0.0;
                    }
                }
                self.step_pos += step_inc;
                if self.step_pos >= total_steps {
                    if snap.loop_enabled {
                        self.step_pos -= total_steps;
                        self.last_step_int = -1;
                    } else {
                        self.step_pos = 0.0;
                    }
                }
            }

            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;
            let mut aux_l = 0.0f32;
            let mut aux_r = 0.0f32;

            for (i, slot) in self.slots.iter_mut().enumerate() {
                let (mut l, mut r) = if slot.sample_voice.active {
                    slot.sample_voice.render_stereo(self.sample_rate)
                } else {
                    let dry = slot.voice.render(self.sample_rate);
                    (dry, dry)
                };
                if slot.has_fs {
                    (l, r) = slot.freq_shifter.process_sample(l, r);
                }
                if slot.has_reflex {
                    (l, r) = slot.reflex.process_sample(l, r);
                }
                if slot.has_eq {
                    (l, r) = slot.eq.process_sample(l, r);
                }
                let pan_r = ((slot.pan + 1.0) * 0.5).clamp(0.0, 1.0);
                let g_l = slot.gain_lin * (1.0 - pan_r).sqrt() * std::f32::consts::SQRT_2;
                let g_r = slot.gain_lin * pan_r.sqrt() * std::f32::consts::SQRT_2;
                l *= g_l;
                r *= g_r;
                if !slot.muted {
                    sound_peaks_l[i] = sound_peaks_l[i].max(l.abs());
                    sound_peaks_r[i] = sound_peaks_r[i].max(r.abs());
                    sum_l += l;
                    sum_r += r;
                    aux_l += l * slot.aux1;
                    aux_r += r * slot.aux1;
                }
            }

            let (rev_l, rev_r) = self.aux_reverb.process_sample(aux_l, aux_r);
            sum_l += rev_l * 0.45;
            sum_r += rev_r * 0.45;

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

/// Offline-bounces the full `ForageAudio` graph (`Sampler` + per-Sound FX + Aux Reverb + Master)
/// into a stereo PCM16 `.wav` file.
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
        graph.render_block(chunk, 2, &snap, &[], None, &tel);
    }

    write_wav_pcm16_stereo(path, &stereo, sr)
}

pub struct ForageAudioHost {
    stream: Option<Stream>,
    pub telemetry: Arc<ForageTelemetry>,
    shared_snap: Arc<Mutex<AudioSnapshot>>,
    pending_triggers: Arc<Mutex<Vec<TriggerRequest>>>,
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
            shared_snap: Arc::new(Mutex::new(AudioSnapshot::from_project(project, false))),
            pending_triggers: Arc::new(Mutex::new(Vec::new())),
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
            *g = snap;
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
    shared_snap: Arc<Mutex<AudioSnapshot>>,
    pending_triggers: Arc<Mutex<Vec<TriggerRequest>>>,
    pending_prehear: Arc<Mutex<Option<PrehearRequest>>>,
    telemetry: Arc<ForageTelemetry>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let mut graph = RtForageGraph::new(sample_rate);
    graph.set_sample_rate(sample_rate);
    let mut local_snap = shared_snap.lock().map(|g| g.clone()).unwrap_or(AudioSnapshot {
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
    });
    let mut local_triggers = Vec::with_capacity(16);
    let err_tel = Arc::clone(&telemetry);

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let t0 = std::time::Instant::now();
                if let Ok(g) = shared_snap.try_lock() {
                    local_snap = g.clone();
                }
                local_triggers.clear();
                if let Ok(mut q) = pending_triggers.try_lock() {
                    local_triggers.append(&mut *q);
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
        graph.render_block(&mut buf, 2, &snap, &triggers, None, &tel);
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
        graph.render_block(&mut buf, 2, &snap, &[], None, &tel);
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
}
