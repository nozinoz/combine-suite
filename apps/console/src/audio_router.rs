//! Real-time Multi-Bus Audio Mixer, Clock-Drift Adaptive Resampler (ASRC),
//! and Parallel WASAPI Output Sinks (`Milestone 2B`).
//!
//! Coordinates:
//! - Per-channel zero-allocation DSP reusing `combine_engine::clean_dsp::Biquad`
//!   (Low-Cut HPF, 3-Band EQ, Phase Invert, Saturation, Gain, Pan, Sends).
//! - Aggregate Sub-Bus routing with `BusDelayLine` (`0–1000 ms`) & `PaCrossoverFilter` (LR4).
//! - Lock-free parallel WASAPI output sinks for Speakers, Bluetooth (delayed), and Virtual Cables
//!   (VB-Cable / virtual mic endpoints) with cubic Hermite clock-drift ASRC.
//! - Live feed forwarding to `LanZoneTransmitter` (`CMBZN1`) and `QrWebStreamServer` (4 stems).

use crate::audio_io::ConsoleAudioEngine;
use crate::bus_dsp::{BusDelayLine, CrossoverBandMode, PaCrossoverFilter};
use crate::console_mix::{
    db_to_linear, pan_gains, AppAudioKind, BusOutputTarget, ChannelSource, ChannelTarget,
    ConsoleMixState, DspDeviceKind, MonitorMode, MAX_BUSES, MAX_INPUT_CHANNELS,
};
use crate::lan_zone::{LanZoneConfig, LanZoneTransmitter};
use crate::qr_web_stream::QrWebStreamServer;
use crate::wasapi_loopback::{
    find_pid_by_patterns, LoopbackTapHandle, ProcessLoopbackMode,
};
use combine_engine::clean_dsp::Biquad;
use combine_engine::truepeak::TruePeakLimiterHelper;
use combine_io::decks_audio_tap::{DecksMultiBusTapReader, DECKS_TAP_MAX_BUSES, DECKS_TAP_MAX_FRAMES};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::StreamConfig;
use std::f64::consts::SQRT_2;

/// Zero-allocation adaptive cubic-Hermite resampler for bridging independent audio clock domains
/// (e.g., USB Mic -> 48 kHz internal bus -> Bluetooth/Virtual Cable without buffer underflows/pops).
#[derive(Clone, Debug)]
pub struct DriftResampler {
    history: [[f32; 2]; 4],
    pos: f64,
    ratio: f64,
    target_fill: f64,
    integral: f64,
}

impl DriftResampler {
    pub fn new(target_ring_fill_frames: usize) -> Self {
        Self {
            history: [[0.0, 0.0]; 4],
            pos: 0.0,
            ratio: 1.0,
            target_fill: target_ring_fill_frames.max(64) as f64,
            integral: 0.0,
        }
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// PI clock-drift tracker nudging rate within ±5000 ppm based on ring buffer occupancy.
    pub fn update_drift(&mut self, current_fill_frames: usize) {
        let err = (current_fill_frames as f64 - self.target_fill) / self.target_fill.max(1.0);
        self.integral = (self.integral + err * 0.0005).clamp(-0.003, 0.003);
        // When ring fills up, play slightly faster (consume more frames); when draining, slightly slower.
        let adj = (err * 0.002 + self.integral).clamp(-0.005, 0.005);
        self.ratio = (1.0 + adj).clamp(0.995, 1.005);
    }

    /// Consumes frames from `ring_rx` at drifted `self.ratio` to produce exactly `out.len()` stereo frames.
    pub fn pull_resampled(&mut self, ring_rx: &mut rtrb::Consumer<[f32; 2]>, out: &mut [[f32; 2]]) {
        self.update_drift(ring_rx.slots());
        for frame in out.iter_mut() {
            while self.pos >= 1.0 {
                if let Ok(next) = ring_rx.pop() {
                    self.history[0] = self.history[1];
                    self.history[1] = self.history[2];
                    self.history[2] = self.history[3];
                    self.history[3] = next;
                    self.pos -= 1.0;
                } else {
                    break;
                }
            }
            let t = self.pos.clamp(0.0, 1.0) as f32;
            *frame = [
                hermite4(self.history[0][0], self.history[1][0], self.history[2][0], self.history[3][0], t),
                hermite4(self.history[0][1], self.history[1][1], self.history[2][1], self.history[3][1], t),
            ];
            self.pos += self.ratio;
        }
    }
}

#[inline]
fn hermite4(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let c0 = y1;
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + c0
}

/// Per-channel stereo DSP unit (`Gain`, `Low-Cut HPF`, `3-Band Quick EQ`, `SAT`, `Ø`, `Pan`).
#[derive(Clone, Debug)]
struct StripDsp {
    sr: f64,
    hpf: [Biquad; 2],
    eq_lo: [Biquad; 2],
    eq_mid: [Biquad; 2],
    eq_hi: [Biquad; 2],
    last_lc_hz: u16,
    last_lo_db: f32,
    last_mid_db: f32,
    last_hi_db: f32,
}

impl StripDsp {
    fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f64;
        Self {
            sr,
            hpf: [Biquad::high_pass(sr, 40.0, 1.0 / SQRT_2); 2],
            eq_lo: [Biquad::IDENTITY; 2],
            eq_mid: [Biquad::IDENTITY; 2],
            eq_hi: [Biquad::IDENTITY; 2],
            last_lc_hz: 40,
            last_lo_db: 0.0,
            last_mid_db: 0.0,
            last_hi_db: 0.0,
        }
    }

    fn update_eq(&mut self, lc_hz: u16, lo_db: f32, mid_db: f32, hi_db: f32) {
        if lc_hz != self.last_lc_hz {
            let c = Biquad::high_pass(self.sr, (lc_hz as f64).clamp(20.0, 500.0), 1.0 / SQRT_2);
            self.hpf[0].set(c);
            self.hpf[1].set(c);
            self.last_lc_hz = lc_hz;
        }
        if (lo_db - self.last_lo_db).abs() > 0.05 {
            let c = Biquad::low_shelf(self.sr, 120.0, 1.0, lo_db as f64);
            self.eq_lo[0].set(c);
            self.eq_lo[1].set(c);
            self.last_lo_db = lo_db;
        }
        if (mid_db - self.last_mid_db).abs() > 0.05 {
            let c = Biquad::peaking(self.sr, 1000.0, 1.0, mid_db as f64);
            self.eq_mid[0].set(c);
            self.eq_mid[1].set(c);
            self.last_mid_db = mid_db;
        }
        if (hi_db - self.last_hi_db).abs() > 0.05 {
            let c = Biquad::high_shelf(self.sr, 8000.0, 1.0, hi_db as f64);
            self.eq_hi[0].set(c);
            self.eq_hi[1].set(c);
            self.last_hi_db = hi_db;
        }
    }

    #[inline]
    fn process_sample(
        &mut self,
        input: [f32; 2],
        gain_lin: f32,
        phase_invert: bool,
        lc_on: bool,
        sat_on: bool,
        sat_drive_pct: f32,
    ) -> [f32; 2] {
        let sign = if phase_invert { -1.0f64 } else { 1.0f64 };
        let g = gain_lin as f64 * sign;
        let drive = 1.0 + (sat_drive_pct.clamp(0.0, 100.0) as f64 / 100.0) * 1.8;
        let drive_norm = if sat_on { drive.tanh().max(1e-4) } else { 1.0 };

        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let mut s = input[c] as f64 * g;
            if lc_on {
                s = self.hpf[c].process(s);
            }
            if sat_on {
                s = (s * drive).tanh() / drive_norm;
            }
            s = self.eq_lo[c].process(s);
            s = self.eq_mid[c].process(s);
            s = self.eq_hi[c].process(s);
            out[c] = s as f32;
        }
        out
    }
}

struct BusDspUnit {
    eq: StripDsp,
    delay: BusDelayLine,
    xover: PaCrossoverFilter,
}

impl BusDspUnit {
    fn new(sr: u32) -> Self {
        Self {
            eq: StripDsp::new(sr),
            delay: BusDelayLine::new(sr),
            xover: PaCrossoverFilter::new(sr, 120.0, 3200.0),
        }
    }
}

/// Real-time Console Audio Router uniting inputs -> buses (with EQ, Delay `0..1000 ms`, LR4 Crossover)
/// -> `PA Main`, `Stream Out`, `LAN Zones`, and `QR Multi-Stem Web Stream`.
pub struct ConsoleMixRouter {
    sample_rate: u32,
    ch_dsp: Vec<StripDsp>,
    bus_dsp: Vec<BusDspUnit>,
    pa_limiter: TruePeakLimiterHelper,
    stream_limiter: TruePeakLimiterHelper,
    bus_bufs: Vec<Vec<[f32; 2]>>,
    pa_buf: Vec<[f32; 2]>,
    stream_buf: Vec<[f32; 2]>,
    stem_mono_scratch: [Vec<f32>; 4],
    plugin_l: Vec<f32>,
    plugin_r: Vec<f32>,
    lan_tx: Option<LanZoneTransmitter>,
}

impl ConsoleMixRouter {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.clamp(8_000, 192_000);
        let pa_limiter = TruePeakLimiterHelper::new(sr as f32, -0.3, 1.5, 120.0);
        let stream_limiter = TruePeakLimiterHelper::new(sr as f32, -1.0, 1.5, 120.0);

        Self {
            sample_rate: sr,
            ch_dsp: (0..MAX_INPUT_CHANNELS).map(|_| StripDsp::new(sr)).collect(),
            bus_dsp: (0..MAX_BUSES).map(|_| BusDspUnit::new(sr)).collect(),
            pa_limiter,
            stream_limiter,
            bus_bufs: (0..MAX_BUSES).map(|_| vec![[0.0, 0.0]; 2048]).collect(),
            pa_buf: vec![[0.0, 0.0]; 2048],
            stream_buf: vec![[0.0, 0.0]; 2048],
            stem_mono_scratch: std::array::from_fn(|_| vec![0.0f32; 2048]),
            plugin_l: vec![0.0f32; 2048],
            plugin_r: vec![0.0f32; 2048],
            lan_tx: LanZoneTransmitter::bind_any().ok(),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Processes `frames` samples across all channels, buses, masters, LAN zones, and QR stems.
    /// Zero heap allocations when `frames <= 2048`.
    pub fn process_mix_block(
        &mut self,
        mix: &mut ConsoleMixState,
        channel_inputs: &[&[[f32; 2]]],
        frames: usize,
        pa_out: &mut [[f32; 2]],
        stream_out: &mut [[f32; 2]],
        mut bus_sinks: Option<&mut [&mut rtrb::Producer<[f32; 2]>]>,
    ) {
        let n = frames.min(pa_out.len()).min(stream_out.len()).min(2048);
        if n == 0 {
            return;
        }
        let any_solo = mix.any_solo_active();

        for b in 0..self.bus_bufs.len() {
            self.bus_bufs[b][..n].fill([0.0, 0.0]);
        }
        self.pa_buf[..n].fill([0.0, 0.0]);
        self.stream_buf[..n].fill([0.0, 0.0]);
        for s in &mut self.stem_mono_scratch {
            s[..n].fill(0.0);
        }

        // 1. Channel Strips -> Sends + Target Routing (Bus / PA / Stream)
        let ch_len = mix.channels.len().min(self.ch_dsp.len());
        for c_idx in 0..ch_len {
            let ch = &mut mix.channels[c_idx];
            let dsp = &mut self.ch_dsp[c_idx];
            dsp.update_eq(ch.low_cut_hz, ch.eq_low_db, ch.eq_mid_db, ch.eq_high_db);

            let gain_lin = db_to_linear(ch.gain_db);
            let fader_lin = if ch.muted || (any_solo && !ch.soloed) || ch.monitor == MonitorMode::Off {
                0.0
            } else {
                db_to_linear(ch.fader_db)
            };
            let (pan_l, pan_r) = pan_gains(ch.pan);
            let src_slice = channel_inputs.get(c_idx).copied().unwrap_or(&[]);

            let send_a_lin = if ch.sends_db[0] > -75.0 { db_to_linear(ch.sends_db[0]) } else { 0.0 };
            let send_b_lin = if ch.sends_db[1] > -75.0 { db_to_linear(ch.sends_db[1]) } else { 0.0 };

            let mut pk_l = 0.0f32;
            let mut pk_r = 0.0f32;

            for i in 0..n {
                let raw = src_slice.get(i).copied().unwrap_or([0.0, 0.0]);
                let shaped = dsp.process_sample(
                    raw,
                    gain_lin,
                    ch.phase_invert,
                    ch.low_cut_enabled,
                    ch.sat_enabled,
                    ch.sat_drive_pct,
                );
                self.plugin_l[i] = shaped[0];
                self.plugin_r[i] = shaped[1];
            }

            if mix.plugin_rack.active_worker_count() > 0 {
                for slot in &ch.inserts {
                    if slot.enabled && (slot.is_vst3() || slot.is_clap()) {
                        let _ = mix.plugin_rack.process_slot_stereo(
                            slot.id,
                            &mut self.plugin_l[..n],
                            &mut self.plugin_r[..n],
                        );
                    }
                }
            }

            for i in 0..n {
                let shaped = [self.plugin_l[i], self.plugin_r[i]];
                let out = [shaped[0] * fader_lin * pan_l, shaped[1] * fader_lin * pan_r];
                pk_l = pk_l.max(out[0].abs());
                pk_r = pk_r.max(out[1].abs());

                let s_base = if ch.sends_post { out } else { shaped };
                if send_a_lin > 0.0 && !self.bus_bufs.is_empty() {
                    self.bus_bufs[0][i][0] += s_base[0] * send_a_lin;
                    self.bus_bufs[0][i][1] += s_base[1] * send_a_lin;
                }
                if send_b_lin > 0.0 && self.bus_bufs.len() > 1 {
                    self.bus_bufs[1][i][0] += s_base[0] * send_b_lin;
                    self.bus_bufs[1][i][1] += s_base[1] * send_b_lin;
                }

                match ch.target {
                    ChannelTarget::PaAndStream => {
                        self.pa_buf[i][0] += out[0];
                        self.pa_buf[i][1] += out[1];
                        self.stream_buf[i][0] += out[0];
                        self.stream_buf[i][1] += out[1];
                    }
                    ChannelTarget::PaOnly => {
                        self.pa_buf[i][0] += out[0];
                        self.pa_buf[i][1] += out[1];
                    }
                    ChannelTarget::StreamOnly => {
                        self.stream_buf[i][0] += out[0];
                        self.stream_buf[i][1] += out[1];
                    }
                    ChannelTarget::Bus(b) if b < self.bus_bufs.len() => {
                        self.bus_bufs[b][i][0] += out[0];
                        self.bus_bufs[b][i][1] += out[1];
                    }
                    ChannelTarget::Bus(_) | ChannelTarget::NoOutput => {}
                }

                // Feed QR Stem 0 (Speech/Mic) if channel is mono/mic or VoiceEnhance inserted, else Stem 1 (Music)
                let mono = 0.5 * (out[0] + out[1]);
                let is_speech = ch.short_type == "MN"
                    || ch.inserts.iter().any(|s| matches!(s.kind, crate::console_mix::InsertKind::BuiltinDsp(DspDeviceKind::VoiceEnhance)));
                if is_speech {
                    self.stem_mono_scratch[0][i] += mono;
                } else {
                    self.stem_mono_scratch[1][i] += mono;
                }
            }

            if pk_l > 0.0 || pk_r > 0.0 {
                ch.meter_l = pk_l.clamp(0.0, 1.0);
                ch.meter_r = pk_r.clamp(0.0, 1.0);
                if pk_l > 0.995 || pk_r > 0.995 {
                    ch.clipped = true;
                }
            }
        }

        // 2. Buses (EQ + 0..1000 ms Delay Alignment + LR4 Crossover + Master/LAN/QR/Virtual Sink Fanout)
        let b_len = mix.buses.len().min(self.bus_dsp.len());
        for b_idx in 0..b_len {
            let bus = &mut mix.buses[b_idx];
            let unit = &mut self.bus_dsp[b_idx];
            unit.eq.update_eq(bus.low_cut_hz, bus.eq_low_db, bus.eq_mid_db, bus.eq_high_db);
            unit.delay.set_delay_ms(bus.bus_delay_ms);

            // Pick active Crossover insert parameters if present, else bus-level settings
            let (mut x_lo, mut x_hi, mut x_mode) = (bus.xover_low_hz, bus.xover_high_hz, bus.xover_mode);
            for slot in &bus.inserts {
                if slot.enabled && matches!(slot.kind, crate::console_mix::InsertKind::BuiltinDsp(DspDeviceKind::Crossover)) {
                    x_lo = slot.params.xover_low_hz;
                    x_hi = slot.params.xover_high_hz;
                    x_mode = slot.params.xover_mode;
                }
            }
            unit.xover.set_params(x_lo, x_hi, x_mode);

            let gain_lin = db_to_linear(bus.gain_db);
            let fader_lin = if bus.muted || (any_solo && !bus.soloed) {
                0.0
            } else {
                db_to_linear(bus.fader_db)
            };
            let (pan_l, pan_r) = pan_gains(bus.pan);
            let mut pk_l = 0.0f32;
            let mut pk_r = 0.0f32;

            for i in 0..n {
                let raw = self.bus_bufs[b_idx][i];
                let shaped = unit.eq.process_sample(
                    raw,
                    gain_lin,
                    bus.phase_invert,
                    bus.low_cut_enabled,
                    bus.sat_enabled,
                    bus.sat_drive_pct,
                );
                let xov = if x_mode != CrossoverBandMode::FullRange {
                    unit.xover.process_sample(shaped)
                } else {
                    shaped
                };
                let delayed = unit.delay.process_sample(xov);
                let out = [delayed[0] * fader_lin * pan_l, delayed[1] * fader_lin * pan_r];
                self.bus_bufs[b_idx][i] = out;
                pk_l = pk_l.max(out[0].abs());
                pk_r = pk_r.max(out[1].abs());

                if bus.bus_output == BusOutputTarget::StandardMaster {
                    match bus.target {
                        ChannelTarget::PaAndStream => {
                            self.pa_buf[i][0] += out[0];
                            self.pa_buf[i][1] += out[1];
                            self.stream_buf[i][0] += out[0];
                            self.stream_buf[i][1] += out[1];
                        }
                        ChannelTarget::PaOnly => {
                            self.pa_buf[i][0] += out[0];
                            self.pa_buf[i][1] += out[1];
                        }
                        ChannelTarget::StreamOnly => {
                            self.stream_buf[i][0] += out[0];
                            self.stream_buf[i][1] += out[1];
                        }
                        _ => {}
                    }
                }

                if b_idx == 1 {
                    self.stem_mono_scratch[3][i] += 0.5 * (out[0] + out[1]);
                }
            }

            if pk_l > 0.0 || pk_r > 0.0 {
                bus.meter_l = pk_l.clamp(0.0, 1.0);
                bus.meter_r = pk_r.clamp(0.0, 1.0);
            }

            if let Some(ref mut sinks) = bus_sinks {
                if let Some(tx) = sinks.get_mut(b_idx) {
                    for &frame in &self.bus_bufs[b_idx][..n] {
                        if tx.push(frame).is_err() {
                            break;
                        }
                    }
                }
            }

            if bus.bus_output == BusOutputTarget::LanZoneTx {
                if let (Some(tx), Some(zcfg)) = (self.lan_tx.as_mut(), mix.lan_zones.get(b_idx)) {
                    let live_cfg = LanZoneConfig {
                        delay_ms: bus.bus_delay_ms,
                        gain_db: bus.fader_db,
                        eq_low_db: bus.eq_low_db,
                        eq_mid_db: bus.eq_mid_db,
                        eq_high_db: bus.eq_high_db,
                        enabled: !bus.muted,
                        ..zcfg.clone()
                    };
                    tx.send_frames(&live_cfg, self.sample_rate, &self.bus_bufs[b_idx][..n]);
                }
            }
        }

        // 3. Push live QR multi-stem chunk when QR server is running
        if let Some(ref srv) = mix.qr_server {
            let s0 = &self.stem_mono_scratch[0][..n];
            let s1 = &self.stem_mono_scratch[1][..n];
            let s2 = &self.stem_mono_scratch[2][..n];
            let s3 = &self.stem_mono_scratch[3][..n];
            srv.push_stem_block(self.sample_rate, &[s0, s1, s2, s3]);
        }

        // 4. Dual Masters (`PA Main` & `Stream Out`) + Ceiling Limiting
        let pa_gain = if mix.pa_master.muted {
            0.0
        } else {
            db_to_linear(mix.pa_master.fader_db)
        };
        let st_gain = if mix.stream_master.muted {
            0.0
        } else {
            db_to_linear(mix.stream_master.fader_db + mix.stream_master.trim_db)
        };

        let mut pa_l_tmp = [0.0f32; 2048];
        let mut pa_r_tmp = [0.0f32; 2048];
        let mut st_l_tmp = [0.0f32; 2048];
        let mut st_r_tmp = [0.0f32; 2048];
        for i in 0..n {
            pa_l_tmp[i] = self.pa_buf[i][0] * pa_gain;
            pa_r_tmp[i] = self.pa_buf[i][1] * pa_gain;
            st_l_tmp[i] = self.stream_buf[i][0] * st_gain;
            st_r_tmp[i] = self.stream_buf[i][1] * st_gain;
        }
        if mix.pa_master.limiter_on {
            self.pa_limiter.update(mix.pa_master.ceiling_db, 1.5, 120.0);
            self.pa_limiter.process_stereo_block(&mut pa_l_tmp[..n], &mut pa_r_tmp[..n]);
        }
        if mix.stream_master.limiter_on {
            self.stream_limiter.update(mix.stream_master.ceiling_db, 1.5, 120.0);
            self.stream_limiter.process_stereo_block(&mut st_l_tmp[..n], &mut st_r_tmp[..n]);
        }

        for i in 0..n {
            pa_out[i] = [pa_l_tmp[i], pa_r_tmp[i]];
            stream_out[i] = [st_l_tmp[i], st_r_tmp[i]];
        }
    }
}

/// Manages parallel secondary WASAPI output render streams (Bluetooth speaker sync, Virtual Cables, Secondary Speakers)
/// each with its own `rtrb` ring buffer + `DriftResampler`.
pub struct MultiSinkOutput {
    pub label: String,
    stream: Option<cpal::Stream>,
}

impl MultiSinkOutput {
    pub fn open_device_sink(
        device_name_substr: &str,
        mut ring_rx: rtrb::Consumer<[f32; 2]>,
    ) -> Result<Self, String> {
        let host = cpal::default_host();
        let needle = device_name_substr.to_ascii_lowercase();
        let dev = host
            .output_devices()
            .map_err(|e| format!("Output devices enum failed: {e}"))?
            .find(|d| {
                d.description()
                    .map(|desc| desc.name().to_ascii_lowercase().contains(&needle))
                    .unwrap_or(false)
            })
            .ok_or_else(|| format!("Output device matching '{device_name_substr}' not found"))?;
        let label = dev.description().map(|d| d.name().to_string()).unwrap_or_else(|_| device_name_substr.to_string());
        let def_cfg = dev
            .default_output_config()
            .map_err(|e| format!("Default output config failed for {label}: {e}"))?;
        let ch = def_cfg.channels().max(1) as usize;
        let stream_cfg: StreamConfig = def_cfg.into();
        let mut resampler = DriftResampler::new(1024);
        let mut scratch = vec![[0.0f32; 2]; 1024];

        let stream = dev
            .build_output_stream(
                stream_cfg,
                move |out: &mut [f32], _| {
                    let frames = out.len() / ch;
                    if frames == 0 {
                        return;
                    }
                    let chunk = frames.min(scratch.len());
                    resampler.pull_resampled(&mut ring_rx, &mut scratch[..chunk]);
                    for f_idx in 0..frames {
                        let [l, r] = scratch[f_idx.min(chunk - 1)];
                        let base = f_idx * ch;
                        out[base] = l;
                        if ch >= 2 {
                            out[base + 1] = r;
                        }
                        for c in 2..ch {
                            out[base + c] = 0.0;
                        }
                    }
                },
                |_err| {},
                None,
            )
            .map_err(|e| format!("Build output sink '{label}' failed: {e}"))?;
        stream
            .play()
            .map_err(|e| format!("Start output sink '{label}' failed: {e}"))?;

        Ok(Self {
            label,
            stream: Some(stream),
        })
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.stream.take() {
            let _ = s.pause();
            drop(s);
        }
    }
}

impl Drop for MultiSinkOutput {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Coordinates active Windows WASAPI loopback taps + parallel output sinks (`Bluetooth`, `Virtual Cable`,
/// `Speakers`) so channels and buses in `ConsoleMixState` route live without blocking or UI-thread locks.
pub struct LiveVirtualIoCoordinator {
    loopback_key: Option<String>,
    loopback_tap: Option<LoopbackTapHandle>,
    loopback_rx: Option<rtrb::Consumer<[f32; 2]>>,
    loopback_scratch: Vec<[f32; 2]>,
    decks_taps: [Option<DecksMultiBusTapReader>; 4],
    decks_bus_bufs: [Vec<Vec<[f32; 2]>>; 4],
    decks_frames_avail: [usize; 4],
    sink_targets: Vec<Option<BusOutputTarget>>,
    sink_handles: Vec<Option<(MultiSinkOutput, rtrb::Producer<[f32; 2]>)>>,
}

impl Default for LiveVirtualIoCoordinator {
    fn default() -> Self {
        Self {
            loopback_key: None,
            loopback_tap: None,
            loopback_rx: None,
            loopback_scratch: Vec::with_capacity(1024),
            decks_taps: [None, None, None, None],
            decks_bus_bufs: std::array::from_fn(|_| {
                (0..DECKS_TAP_MAX_BUSES)
                    .map(|_| Vec::with_capacity(DECKS_TAP_MAX_FRAMES))
                    .collect()
            }),
            decks_frames_avail: [0; 4],
            sink_targets: vec![None; MAX_BUSES],
            sink_handles: (0..MAX_BUSES).map(|_| None).collect(),
        }
    }
}

pub fn app_process_patterns(app: AppAudioKind) -> &'static [&'static str] {
    match app {
        AppAudioKind::Game => &["game", "valorant", "cs2", "eldenring", "cyberpunk"],
        AppAudioKind::MusicBrowser => &["spotify", "chrome", "msedge", "firefox", "decks"],
        AppAudioKind::CommsVoice => &["discord", "zoom", "teams"],
        AppAudioKind::MediaPlayer => &["vlc", "foobar", "itunes"],
        AppAudioKind::ForageSynth => &["synth.exe", "forage"],
    }
}

impl LiveVirtualIoCoordinator {
    /// Ensures any active `SystemLoopback` / `ProcessLoopback` channel and `VirtualMicCable` / `Bluetooth`
    /// bus targets have their WASAPI workers attached, and drains captured frames cleanly.
    pub fn tick_and_mix(
        &mut self,
        mix: &mut ConsoleMixState,
        audio: &ConsoleAudioEngine,
        router: &mut ConsoleMixRouter,
        pa_out: &mut [[f32; 2]],
        stream_out: &mut [[f32; 2]],
    ) {
        // 1. Check whether any strip asks for WASAPI System or App Loopback
        let desired_loopback = mix.channels.iter().find_map(|ch| {
            if ch.muted || ch.monitor == MonitorMode::Off {
                return None;
            }
            match ch.source {
                ChannelSource::SystemLoopback => Some(("system".to_string(), None)),
                ChannelSource::ProcessLoopback(app) => Some((format!("app:{app:?}"), Some(app))),
                _ => None,
            }
        });

        match desired_loopback {
            Some((key, maybe_app)) if self.loopback_key.as_ref() != Some(&key) => {
                self.loopback_tap.take();
                self.loopback_rx = None;
                self.loopback_key = Some(key);
                let (tx, rx) = rtrb::RingBuffer::new(8192);
                let tap_res = match maybe_app {
                    None => LoopbackTapHandle::start(
                        "System Audio (Exclude Self)",
                        ProcessLoopbackMode::ExcludeSelfTree(std::process::id()),
                        tx,
                    ),
                    Some(app) => {
                        let pats = app_process_patterns(app);
                        if let Some(hit) = find_pid_by_patterns(pats) {
                            LoopbackTapHandle::start(
                                format!("App: {}", hit.exe_name),
                                ProcessLoopbackMode::IncludeTargetTree(hit.pid),
                                tx,
                            )
                        } else {
                            Err("Target process not currently running".into())
                        }
                    }
                };
                if let Ok(tap) = tap_res {
                    let _ = tap.status();
                    self.loopback_tap = Some(tap);
                    self.loopback_rx = Some(rx);
                }
            }
            None if self.loopback_key.is_some() => {
                self.loopback_tap.take();
                self.loopback_rx = None;
                self.loopback_key = None;
            }
            _ => {}
        }

        // 2. Sync secondary WASAPI render sinks (`VirtualMicCable`, `BluetoothSpeaker`)
        for (b_idx, bus) in mix.buses.iter().enumerate().take(MAX_BUSES) {
            let want = match bus.bus_output {
                BusOutputTarget::VirtualMicCable | BusOutputTarget::BluetoothSpeaker => Some(bus.bus_output),
                _ => None,
            };
            if self.sink_targets[b_idx] != want {
                self.sink_handles[b_idx] = None;
                self.sink_targets[b_idx] = want;
                if let Some(target) = want {
                    let hint = match target {
                        BusOutputTarget::VirtualMicCable => audio
                            .detected_virtual_cables()
                            .first()
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| "CABLE Input".to_string()),
                        BusOutputTarget::BluetoothSpeaker => audio
                            .detected_bluetooth_outputs()
                            .first()
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| "Bluetooth".to_string()),
                        _ => String::new(),
                    };
                    let (tx, rx) = rtrb::RingBuffer::new(8192);
                    if let Ok(sink) = MultiSinkOutput::open_device_sink(&hint, rx) {
                        self.sink_handles[b_idx] = Some((sink, tx));
                    }
                }
            }
        }

        // 3. Poll DECKS Multi-Bus SHM Taps (`Local\combine-decks-pcm-{instance}`) + Loopback rings
        for inst in 0..4usize {
            let needed = mix.channels.iter().any(|ch| {
                !ch.muted
                    && ch.monitor != MonitorMode::Off
                    && matches!(
                        ch.source,
                        ChannelSource::DecksMainMix { instance }
                        | ChannelSource::DecksDeck { instance, .. } if instance as usize == inst
                    )
            });
            self.decks_frames_avail[inst] = 0;
            if needed {
                #[cfg(windows)]
                if self.decks_taps[inst].is_none() {
                    if let Ok(r) = DecksMultiBusTapReader::open_win32(inst as u8) {
                        self.decks_taps[inst] = Some(r);
                    }
                }
                if let Some(ref mut reader) = self.decks_taps[inst] {
                    if !reader.is_writer_alive() {
                        self.decks_taps[inst] = None;
                    } else {
                        self.decks_frames_avail[inst] = reader.poll_buses(&mut self.decks_bus_bufs[inst]);
                    }
                }
            } else {
                self.decks_taps[inst] = None;
            }
        }

        self.loopback_scratch.clear();
        if let Some(ref mut rx) = self.loopback_rx {
            while self.loopback_scratch.len() < 512 {
                if let Ok(f) = rx.pop() {
                    self.loopback_scratch.push(f);
                } else {
                    break;
                }
            }
        }
        let max_decks_n = self.decks_frames_avail.iter().copied().max().unwrap_or(0);
        let n = self.loopback_scratch.len().max(max_decks_n);
        if n > 0 {
            let mut ch_refs: Vec<&[[f32; 2]]> = vec![&[]; mix.channels.len()];
            for (idx, ch) in mix.channels.iter().enumerate() {
                match ch.source {
                    ChannelSource::SystemLoopback | ChannelSource::ProcessLoopback(_) => {
                        if !self.loopback_scratch.is_empty() {
                            ch_refs[idx] = &self.loopback_scratch[..];
                        }
                    }
                    ChannelSource::DecksMainMix { instance } if (instance as usize) < 4 => {
                        let avail = self.decks_frames_avail[instance as usize];
                        if avail > 0 {
                            ch_refs[idx] = &self.decks_bus_bufs[instance as usize][0][..avail];
                        }
                    }
                    ChannelSource::DecksDeck { instance, deck }
                        if (instance as usize) < 4 && (deck as usize) < 8 =>
                    {
                        let avail = self.decks_frames_avail[instance as usize];
                        if avail > 0 {
                            ch_refs[idx] =
                                &self.decks_bus_bufs[instance as usize][1 + deck as usize][..avail];
                        }
                    }
                    _ => {}
                }
            }
            let mut sink_txs: Vec<&mut rtrb::Producer<[f32; 2]>> = Vec::new();
            for h in &mut self.sink_handles {
                if let Some((_, tx)) = h.as_mut() {
                    sink_txs.push(tx);
                }
            }
            router.process_mix_block(
                mix,
                &ch_refs,
                n,
                pa_out,
                stream_out,
                if sink_txs.is_empty() { None } else { Some(&mut sink_txs[..]) },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_resampler_absorbs_clock_skew_without_ring_underrun() {
        let (mut tx, mut rx) = rtrb::RingBuffer::new(4096);
        // Pre-fill ring to 1024 frames
        for i in 0..1024 {
            let s = (i as f32 * 0.02).sin() * 0.5;
            tx.push([s, -s]).unwrap();
        }
        let mut resampler = DriftResampler::new(1024);
        let mut out = [[0.0f32; 2]; 256];

        // Simulate producer ticking +0.3% faster than consumer over 150 blocks
        for blk in 0..150 {
            let extra = if blk % 3 == 0 { 1 } else { 0 };
            for i in 0..(256 + extra) {
                let s = ((blk * 256 + i) as f32 * 0.02).sin() * 0.5;
                let _ = tx.push([s, -s]);
            }
            resampler.pull_resampled(&mut rx, &mut out);
        }
        assert!(resampler.ratio() > 1.0, "Resampler should speed up slightly to absorb faster producer");
        assert!(rx.slots() > 256 && rx.slots() < 3500, "Ring fill remained stable at {}", rx.slots());
    }

    #[test]
    fn router_aggregates_sub_bus_applies_bt_delay_and_feeds_qr_stems() {
        let mut mix = ConsoleMixState::default();
        mix.apply_preset(crate::console_mix::ConsolePresetMode::SystemEqAndStream);
        // Set bus 0 delay to 10 ms (= 480 frames @ 48 kHz)
        mix.buses[0].bus_delay_ms = 10.0;
        mix.buses[0].bus_output = BusOutputTarget::BluetoothSpeaker;
        // Mute channel 4 (Studio Mic) so it stays silent
        mix.channels[4].muted = true;

        let srv = QrWebStreamServer::start("127.0.0.1", 0, mix.qr_config.clone()).unwrap();
        mix.qr_server = Some(srv);

        let mut router = ConsoleMixRouter::new(48_000);
        let mut impulse = vec![[0.0f32, 0.0]; 512];
        impulse[0] = [0.8, 0.8];
        let silence = vec![[0.0f32, 0.0]; 512];
        let (mut bus0_tx, mut bus0_rx) = rtrb::RingBuffer::new(2048);
        let mut pa_out = vec![[0.0f32, 0.0]; 512];
        let mut stream_out = vec![[0.0f32, 0.0]; 512];

        router.process_mix_block(
            &mut mix,
            &[&impulse, &silence, &silence, &silence, &impulse],
            512,
            &mut pa_out,
            &mut stream_out,
            Some(&mut [&mut bus0_tx]),
        );

        let mut delayed_bus = Vec::new();
        while let Ok(f) = bus0_rx.pop() {
            delayed_bus.push(f);
        }
        assert_eq!(delayed_bus.len(), 512);
        // Verify early samples before 10ms delay are near-zero while delayed peak arrives around index ~480
        let early_peak = delayed_bus[..400].iter().map(|f| f[0].abs()).fold(0.0f32, f32::max);
        let late_peak = delayed_bus[470..500].iter().map(|f| f[0].abs()).fold(0.0f32, f32::max);
        assert!(early_peak < 1e-4, "expected silence before 10ms delay, got {early_peak}");
        assert!(late_peak > 0.2, "expected delayed signal around sample 480, got {late_peak}");
        assert_eq!(mix.channels[4].meter_l, 0.0);

        if let Some(mut s) = mix.qr_server.take() {
            s.stop();
        }
    }

    #[test]
    fn app_process_patterns_include_forage_synth_exe() {
        let pats = app_process_patterns(AppAudioKind::ForageSynth);
        assert!(pats.contains(&"synth.exe"));
        assert!(pats.contains(&"forage"));
    }
}
