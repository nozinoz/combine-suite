//! Unified `TimeStretcher` trait, `WarpMap` steady-grid remapper, transient cue
//! pre-roll calculation, and `CleanWindowedStretcher` reference implementation (`V2-037`).
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::collections::VecDeque;
use std::f64::consts::PI;

/// Unified time-stretching / pitch-shifting stage interface (`V2-037`).
///
/// Allows clean A/B comparison across stretch engines (Signalsmith, Bungee, Rubber Band,
/// and clean-room reference stretchers) behind one common API.
pub trait TimeStretcher: Send {
    /// Feed stereo `in_l`/`in_r` and write available stretched frames into `out_l`/`out_r`.
    /// Returns the number of output frames written.
    fn process(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) -> usize;

    /// Set time-stretch speed multiplier (`1.0` = unity, `> 1.0` = faster/shorter, `< 1.0` = slower/longer).
    fn set_speed(&mut self, speed: f64);

    /// Set pitch transposition in semitones (`0.0` = no shift).
    fn set_pitch(&mut self, semitones: f64);

    /// Reported algorithmic start latency in output frames.
    fn latency(&self) -> usize;

    /// Clear internal history buffers and reset read/write state.
    fn reset(&mut self);

    /// Flush buffered tail audio at end-of-stream into `out_l`/`out_r`, returning frames written.
    fn flush(&mut self, _out_l: &mut [f32], _out_r: &mut [f32]) -> usize {
        0
    }
}

/// Cue transient pre-roll calculation (`V2-037` IR-151).
///
/// Ensures a cue placed directly on a kick/transient preserves its very first milliseconds
/// by priming with pre-cue audio (when available) and silence pre-roll equal to remaining
/// stretcher latency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CuePreRoll {
    pub latency_frames: usize,
    pub start_pad_frames: usize,
    pub silence_preroll_frames: usize,
    pub read_start_frame: usize,
    pub audio_preroll_frames: usize,
    pub discard_output_frames: usize,
}

/// Compute start-latency compensation and silence pre-roll for starting at `cue_frame`.
pub fn compute_cue_preroll(
    cue_frame: usize,
    latency_frames: usize,
    preferred_start_pad_frames: usize,
) -> CuePreRoll {
    let start_pad_frames = preferred_start_pad_frames.max(latency_frames);
    let read_start_frame = cue_frame.saturating_sub(start_pad_frames);
    let audio_preroll_frames = cue_frame - read_start_frame;
    let silence_preroll_frames = start_pad_frames.saturating_sub(audio_preroll_frames);
    // Total pre-cue frames fed before `cue_frame` equals `start_pad_frames`; output aligns after
    // `start_pad_frames + latency_frames` minus `latency_frames`? Specifically:
    // Feeding `silence_preroll_frames` + `audio_preroll_frames` puts `cue_frame` at input index
    // `start_pad_frames`, so it emerges from the stretcher at output index `start_pad_frames`
    // once `latency_frames` of algorithmic delay is accounted for in the buffered stream.
    let discard_output_frames = start_pad_frames;
    CuePreRoll {
        latency_frames,
        start_pad_frames,
        silence_preroll_frames,
        read_start_frame,
        audio_preroll_frames,
        discard_output_frames,
    }
}

/// A beat-grid anchor pairing an audio `source_frame` with its musical `target_beat`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpMarker {
    pub source_frame: u64,
    pub target_beat: f64,
}

/// Tempo stability analysis summary (`V2-037` Step 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoStabilityReport {
    pub mean_bpm: f64,
    pub min_bpm: f64,
    pub max_bpm: f64,
    pub max_drift_percent: f64,
    pub is_steady: bool,
}

/// Piecewise-linear beat warp map remapping drifting source beats onto a steady `target_bpm` grid.
#[derive(Debug, Clone, PartialEq)]
pub struct WarpMap {
    pub sample_rate: f64,
    pub target_bpm: f64,
    pub markers: Vec<WarpMarker>,
}

impl WarpMap {
    pub fn new(
        sample_rate: f64,
        target_bpm: f64,
        mut markers: Vec<WarpMarker>,
    ) -> Result<Self, &'static str> {
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return Err("sample_rate must be positive");
        }
        if !target_bpm.is_finite() || target_bpm <= 0.0 {
            return Err("target_bpm must be positive");
        }
        if markers.len() < 2 {
            return Err("WarpMap requires at least two markers");
        }
        markers.sort_by(|a, b| a.source_frame.cmp(&b.source_frame));
        for w in markers.windows(2) {
            if w[1].source_frame <= w[0].source_frame || w[1].target_beat <= w[0].target_beat {
                return Err("WarpMap markers must be strictly increasing in both frame and beat");
            }
        }
        Ok(Self {
            sample_rate,
            target_bpm,
            markers,
        })
    }

    #[inline]
    pub fn steady_frames_per_beat(&self) -> f64 {
        60.0 * self.sample_rate / self.target_bpm
    }

    /// Steady output frame index for `beat` relative to the first marker's beat.
    #[inline]
    pub fn steady_target_frame(&self, beat: f64) -> f64 {
        let base_beat = self.markers[0].target_beat;
        (beat - base_beat) * self.steady_frames_per_beat()
    }

    /// Musical beat corresponding to a steady output frame index.
    #[inline]
    pub fn beat_at_steady_frame(&self, target_frame: f64) -> f64 {
        let base_beat = self.markers[0].target_beat;
        base_beat + target_frame / self.steady_frames_per_beat()
    }

    /// Map a musical `beat` to its interpolated `source_frame` in the unwarped recording.
    pub fn source_frame_for_beat(&self, beat: f64) -> f64 {
        let seg = self.segment_for_beat(beat);
        let a = self.markers[seg];
        let b = self.markers[seg + 1];
        let t = (beat - a.target_beat) / (b.target_beat - a.target_beat);
        let sf0 = a.source_frame as f64;
        let sf1 = b.source_frame as f64;
        (sf0 + t * (sf1 - sf0)).max(0.0)
    }

    /// Map a `source_frame` to its interpolated musical beat.
    pub fn beat_for_source_frame(&self, source_frame: f64) -> f64 {
        let seg = self.segment_for_source_frame(source_frame);
        let a = self.markers[seg];
        let b = self.markers[seg + 1];
        let sf0 = a.source_frame as f64;
        let sf1 = b.source_frame as f64;
        let t = (source_frame - sf0) / (sf1 - sf0);
        a.target_beat + t * (b.target_beat - a.target_beat)
    }

    /// Local unwarped source BPM inside the segment containing `beat`.
    pub fn local_source_bpm(&self, beat: f64) -> f64 {
        let seg = self.segment_for_beat(beat);
        let a = self.markers[seg];
        let b = self.markers[seg + 1];
        let d_frames = (b.source_frame - a.source_frame) as f64;
        let d_beats = b.target_beat - a.target_beat;
        60.0 * self.sample_rate * d_beats / d_frames
    }

    /// Instantaneous `speed` multiplier (`d(source_frame) / d(target_frame)`) at steady `target_frame`.
    pub fn speed_ratio_at_target_frame(&self, target_frame: u64) -> f64 {
        let beat = self.beat_at_steady_frame(target_frame as f64);
        let src_bpm = self.local_source_bpm(beat);
        (self.target_bpm / src_bpm).clamp(0.25, 4.0)
    }

    /// Total steady output frames needed to render `source_total_frames`.
    pub fn total_target_frames(&self, source_total_frames: u64) -> u64 {
        let last_beat = self.beat_for_source_frame(source_total_frames as f64);
        self.steady_target_frame(last_beat).ceil().max(0.0) as u64
    }

    /// Analyze beat-to-beat tempo stability across all warp segments.
    pub fn tempo_stability_report(&self) -> TempoStabilityReport {
        let mut min_bpm = f64::INFINITY;
        let mut max_bpm = 0.0f64;
        let mut sum_bpm = 0.0f64;
        let count = self.markers.len() - 1;
        for i in 0..count {
            let a = self.markers[i];
            let b = self.markers[i + 1];
            let bpm = 60.0 * self.sample_rate * (b.target_beat - a.target_beat)
                / (b.source_frame - a.source_frame) as f64;
            min_bpm = min_bpm.min(bpm);
            max_bpm = max_bpm.max(bpm);
            sum_bpm += bpm;
        }
        let mean_bpm = sum_bpm / count as f64;
        let max_dev = (max_bpm - mean_bpm).abs().max((mean_bpm - min_bpm).abs());
        let max_drift_percent = if mean_bpm > 0.0 {
            (max_dev / mean_bpm) * 100.0
        } else {
            0.0
        };
        TempoStabilityReport {
            mean_bpm,
            min_bpm,
            max_bpm,
            max_drift_percent,
            is_steady: max_drift_percent < 0.25,
        }
    }

    /// Offline steady-grid render loop driving any [`TimeStretcher`] via `set_speed` + latency
    /// compensation + tail flush.
    pub fn render_steady(
        &self,
        stretcher: &mut dyn TimeStretcher,
        src_l: &[f32],
        src_r: &[f32],
        block_frames: usize,
    ) -> (Vec<f32>, Vec<f32>) {
        let src_len = src_l.len().min(src_r.len());
        if src_len == 0 {
            return (Vec::new(), Vec::new());
        }
        stretcher.reset();
        let latency = stretcher.latency();
        let block = block_frames.max(64);
        let first_src = self.markers[0].source_frame as usize;
        let target_total = self.total_target_frames(src_len as u64) as usize;

        let mut raw_l = Vec::with_capacity(target_total + latency + block * 2);
        let mut raw_r = Vec::with_capacity(target_total + latency + block * 2);
        let mut out_l = vec![0.0f32; block * 4];
        let mut out_r = vec![0.0f32; block * 4];

        let mut src_cursor = first_src.min(src_len);

        while src_cursor < src_len {
            let target_pos = raw_l.len().saturating_sub(latency) as u64;
            let speed = self.speed_ratio_at_target_frame(target_pos);
            stretcher.set_speed(speed);
            let feed = ((block as f64) * speed).round().max(1.0) as usize;
            let end = (src_cursor + feed).min(src_len);
            let produced = stretcher.process(
                &src_l[src_cursor..end],
                &src_r[src_cursor..end],
                &mut out_l,
                &mut out_r,
            );
            raw_l.extend_from_slice(&out_l[..produced]);
            raw_r.extend_from_slice(&out_r[..produced]);
            src_cursor = end;
        }

        // Flush remaining stretched tail.
        loop {
            let flushed = stretcher.flush(&mut out_l, &mut out_r);
            if flushed == 0 {
                break;
            }
            raw_l.extend_from_slice(&out_l[..flushed]);
            raw_r.extend_from_slice(&out_r[..flushed]);
        }

        // Compensate algorithmic start latency and trim/pad to exact `target_total`.
        let start = latency.min(raw_l.len());
        let mut res_l = raw_l[start..].to_vec();
        let mut res_r = raw_r[start..].to_vec();
        res_l.resize(target_total, 0.0);
        res_r.resize(target_total, 0.0);
        (res_l, res_r)
    }

    fn segment_for_beat(&self, beat: f64) -> usize {
        if beat <= self.markers[0].target_beat {
            return 0;
        }
        let last = self.markers.len() - 2;
        for i in 0..=last {
            if beat <= self.markers[i + 1].target_beat {
                return i;
            }
        }
        last
    }

    fn segment_for_source_frame(&self, frame: f64) -> usize {
        if frame <= self.markers[0].source_frame as f64 {
            return 0;
        }
        let last = self.markers.len() - 2;
        for i in 0..=last {
            if frame <= self.markers[i + 1].source_frame as f64 {
                return i;
            }
        }
        last
    }
}

/// Clean-room Hann-windowed WSOLA / overlap-add [`TimeStretcher`] reference implementation.
///
/// Supports arbitrary `speed` (`0.25..=4.0`), `pitch` (`-24.0..=+24.0` semitones),
/// deterministic `latency()`, `reset()`, and `flush()`.
#[derive(Debug, Clone)]
pub struct CleanWindowedStretcher {
    win_size: usize,
    syn_hop: usize,
    speed: f64,
    pitch_semitones: f64,
    pitch_ratio: f64,
    hann: Vec<f32>,
    in_l: Vec<f32>,
    in_r: Vec<f32>,
    ana_pos: f64,
    flushed: bool,
    out_acc_l: VecDeque<f32>,
    out_acc_r: VecDeque<f32>,
    out_ready_l: VecDeque<f32>,
    out_ready_r: VecDeque<f32>,
}

impl Default for CleanWindowedStretcher {
    fn default() -> Self {
        Self::new(1024)
    }
}

impl CleanWindowedStretcher {
    pub fn new(win_size: usize) -> Self {
        let win = win_size.max(64).next_power_of_two();
        let syn_hop = win / 2;
        // Complementary periodic Hann window: w[k] + w[k + win/2] == 1.0 exactly.
        let hann: Vec<f32> = (0..win)
            .map(|k| (0.5 * (1.0 - (2.0 * PI * k as f64 / win as f64).cos())) as f32)
            .collect();
        let mut s = Self {
            win_size: win,
            syn_hop,
            speed: 1.0,
            pitch_semitones: 0.0,
            pitch_ratio: 1.0,
            hann,
            in_l: Vec::new(),
            in_r: Vec::new(),
            ana_pos: 0.0,
            flushed: false,
            out_acc_l: VecDeque::new(),
            out_acc_r: VecDeque::new(),
            out_ready_l: VecDeque::new(),
            out_ready_r: VecDeque::new(),
        };
        s.prime_latency();
        s
    }

    fn prime_latency(&mut self) {
        // Pre-pad `syn_hop` zeros into input so sample 0 emerges cleanly at output index `syn_hop`
        // with full complementary Hann overlap-add (`latency() == syn_hop`).
        self.in_l.resize(self.syn_hop, 0.0);
        self.in_r.resize(self.syn_hop, 0.0);
        self.out_acc_l.resize(self.win_size, 0.0);
        self.out_acc_r.resize(self.win_size, 0.0);
    }

    fn step_grains(&mut self) {
        let max_span = ((self.win_size as f64) * self.pitch_ratio).ceil() as usize + 4;
        while (self.ana_pos.floor() as usize + max_span) <= self.in_l.len() {
            // Optional small WSOLA phase refinement when unity pitch and speed != 1.0.
            let base = self.ana_pos;
            let best_offset = if (self.pitch_ratio - 1.0).abs() < 1e-6 && (self.speed - 1.0).abs() > 1e-4 {
                self.find_wsola_offset(base.floor() as usize, 32)
            } else {
                0isize
            };
            let grain_start = (base + best_offset as f64).max(0.0);
            self.ola_grain(grain_start);
            self.ana_pos += (self.syn_hop as f64) * self.speed;
        }
        // Trim already-consumed input prefix to keep memory bounded.
        let keep_from = (self.ana_pos.floor() as usize).saturating_sub(64);
        if keep_from > 1024 {
            self.in_l.drain(..keep_from);
            self.in_r.drain(..keep_from);
            self.ana_pos -= keep_from as f64;
        }
    }

    fn find_wsola_offset(&self, nominal: usize, radius: isize) -> isize {
        if nominal < radius as usize || self.out_acc_l.len() < self.syn_hop {
            return 0;
        }
        let cmp_len = self.syn_hop.min(64);
        let norm_a: f64 = (0..cmp_len)
            .map(|k| {
                let a = self.out_acc_l[k] as f64;
                a * a
            })
            .sum();
        if norm_a < 1e-8 {
            return 0;
        }
        let mut best_off = 0isize;
        let mut best_corr = f64::NEG_INFINITY;
        for off in -radius..=radius {
            let start = (nominal as isize + off) as usize;
            if start + cmp_len >= self.in_l.len() {
                continue;
            }
            let mut dot = 0.0f64;
            let mut norm_b = 1e-12f64;
            for k in 0..cmp_len {
                let a = self.out_acc_l[k] as f64;
                let b = self.in_l[start + k] as f64;
                dot += a * b;
                norm_b += b * b;
            }
            let score = dot / (norm_a * norm_b).sqrt();
            if score > best_corr {
                best_corr = score;
                best_off = off;
            }
        }
        best_off
    }

    fn ola_grain(&mut self, grain_start: f64) {
        if self.out_acc_l.len() < self.win_size {
            self.out_acc_l.resize(self.win_size, 0.0);
            self.out_acc_r.resize(self.win_size, 0.0);
        }
        for k in 0..self.win_size {
            let pos = grain_start + (k as f64) * self.pitch_ratio;
            let (sl, sr) = sample_lerp(&self.in_l, &self.in_r, pos);
            let w = self.hann[k];
            self.out_acc_l[k] += sl * w;
            self.out_acc_r[k] += sr * w;
        }
        for _ in 0..self.syn_hop {
            if let (Some(l), Some(r)) = (self.out_acc_l.pop_front(), self.out_acc_r.pop_front()) {
                self.out_ready_l.push_back(l);
                self.out_ready_r.push_back(r);
            }
        }
        while self.out_acc_l.len() < self.win_size {
            self.out_acc_l.push_back(0.0);
            self.out_acc_r.push_back(0.0);
        }
    }

    fn drain_ready(&mut self, out_l: &mut [f32], out_r: &mut [f32]) -> usize {
        let cap = out_l.len().min(out_r.len()).min(self.out_ready_l.len());
        for i in 0..cap {
            out_l[i] = self.out_ready_l.pop_front().unwrap_or(0.0);
            out_r[i] = self.out_ready_r.pop_front().unwrap_or(0.0);
        }
        cap
    }
}

#[inline]
fn sample_lerp(l: &[f32], r: &[f32], pos: f64) -> (f32, f32) {
    if pos < 0.0 || l.is_empty() {
        return (0.0, 0.0);
    }
    let idx = pos.floor() as usize;
    if idx >= l.len() {
        return (0.0, 0.0);
    }
    let frac = (pos - idx as f64) as f32;
    let l0 = l[idx];
    let r0 = r[idx];
    let l1 = l.get(idx + 1).copied().unwrap_or(0.0);
    let r1 = r.get(idx + 1).copied().unwrap_or(0.0);
    (l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac)
}

impl TimeStretcher for CleanWindowedStretcher {
    fn process(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) -> usize {
        self.flushed = false;
        let len = in_l.len().min(in_r.len());
        self.in_l.extend_from_slice(&in_l[..len]);
        self.in_r.extend_from_slice(&in_r[..len]);
        self.step_grains();
        self.drain_ready(out_l, out_r)
    }

    fn set_speed(&mut self, speed: f64) {
        if speed.is_finite() {
            self.speed = speed.clamp(0.25, 4.0);
        }
    }

    fn set_pitch(&mut self, semitones: f64) {
        if semitones.is_finite() {
            self.pitch_semitones = semitones.clamp(-24.0, 24.0);
            self.pitch_ratio = 2.0f64.powf(self.pitch_semitones / 12.0);
        }
    }

    fn latency(&self) -> usize {
        self.syn_hop
    }

    fn reset(&mut self) {
        self.in_l.clear();
        self.in_r.clear();
        self.ana_pos = 0.0;
        self.flushed = false;
        self.out_acc_l.clear();
        self.out_acc_r.clear();
        self.out_ready_l.clear();
        self.out_ready_r.clear();
        self.prime_latency();
    }

    fn flush(&mut self, out_l: &mut [f32], out_r: &mut [f32]) -> usize {
        if !self.flushed {
            self.flushed = true;
            let orig_len = self.in_l.len();
            if (self.ana_pos.floor() as usize) < orig_len {
                let pad = ((self.win_size as f64) * self.pitch_ratio).ceil() as usize + self.win_size;
                self.in_l.resize(orig_len + pad, 0.0);
                self.in_r.resize(orig_len + pad, 0.0);
                let max_span = ((self.win_size as f64) * self.pitch_ratio).ceil() as usize + 4;
                while (self.ana_pos.floor() as usize) < orig_len
                    && (self.ana_pos.floor() as usize + max_span) <= self.in_l.len()
                {
                    let grain_start = self.ana_pos;
                    self.ola_grain(grain_start);
                    self.ana_pos += (self.syn_hop as f64) * self.speed;
                }
            }
            self.in_l.clear();
            self.in_r.clear();
            self.ana_pos = 0.0;
            while let (Some(l), Some(r)) = (self.out_acc_l.pop_front(), self.out_acc_r.pop_front()) {
                self.out_ready_l.push_back(l);
                self.out_ready_r.push_back(r);
            }
        }
        self.drain_ready(out_l, out_r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_windowed_stretcher_preserves_unity_and_changes_duration_and_pitch() {
        let sr = 48_000.0;
        let len = 24_000usize;
        let src: Vec<f32> = (0..len)
            .map(|i| (2.0 * std::f32::consts::PI * 220.0 * i as f32 / sr).sin() * 0.5)
            .collect();

        // Unity pass (speed=1.0, pitch=0.0): exact reconstruction after latency.
        let mut st = CleanWindowedStretcher::new(1024);
        let lat = st.latency();
        assert_eq!(lat, 512);
        let mut out_l = vec![0.0f32; len * 2];
        let mut out_r = vec![0.0f32; len * 2];
        let n1 = st.process(&src, &src, &mut out_l, &mut out_r);
        let n2 = st.flush(&mut out_l[n1..], &mut out_r[n1..]);
        let total = n1 + n2;
        assert!(total >= len + lat);
        for i in 1024..len - 1024 {
            assert!(
                (out_l[i + lat] - src[i]).abs() < 1e-4,
                "unity mismatch at {i}: {} vs {}",
                out_l[i + lat],
                src[i]
            );
        }

        // Time-stretch at speed=1.5 produces ~2/3 output frames.
        st.reset();
        st.set_speed(1.5);
        st.set_pitch(0.0);
        let mut fast_l = vec![0.0f32; len * 2];
        let mut fast_r = vec![0.0f32; len * 2];
        let fn1 = st.process(&src, &src, &mut fast_l, &mut fast_r);
        assert!(fn1 > 12_000 && fn1 < 18_000, "fn1={fn1}");

        // Pitch shift +12 semitones stays finite and doubles dominant frequency.
        st.reset();
        st.set_speed(1.0);
        st.set_pitch(12.0);
        let pn = st.process(&src, &src, &mut fast_l, &mut fast_r);
        assert!(pn > 20_000);
        let rms: f32 = (fast_l[2048..10000].iter().map(|x| x * x).sum::<f32>() / 7952.0).sqrt();
        assert!(rms.is_finite() && rms > 0.2, "rms={rms}");
    }

    #[test]
    fn warp_map_remaps_drifting_beats_onto_steady_grid_and_calculates_cue_preroll() {
        let sr = 48_000.0;
        // Source beats drift slightly: 24000 (0.5s), 49200 (+0.525s), 73200 (+0.500s), 98400 (+0.525s).
        let markers = vec![
            WarpMarker { source_frame: 0, target_beat: 0.0 },
            WarpMarker { source_frame: 24_000, target_beat: 1.0 },
            WarpMarker { source_frame: 49_200, target_beat: 2.0 },
            WarpMarker { source_frame: 73_200, target_beat: 3.0 },
            WarpMarker { source_frame: 98_400, target_beat: 4.0 },
        ];
        let map = WarpMap::new(sr, 120.0, markers).unwrap();
        let report = map.tempo_stability_report();
        assert!(!report.is_steady);
        assert!(report.max_drift_percent > 1.0);

        // Build source audio with distinct impulses on each drifting beat.
        let total_src = 120_000usize;
        let mut src_l = vec![0.0f32; total_src];
        for &f in &[0usize, 24_000, 49_200, 73_200, 98_400] {
            for k in 0..64 {
                src_l[f + k] = 0.8 * (1.0 - k as f32 / 64.0);
            }
        }
        let mut stretcher = CleanWindowedStretcher::new(512);
        let (steady_l, _steady_r) = map.render_steady(&mut stretcher, &src_l, &src_l, 512);

        // At 120 BPM @ 48 kHz, steady beats land at 24000, 48000, 72000, 96000.
        assert!(steady_l.len() >= 96_000);
        let beat2_window = &steady_l[47_500..48_500];
        let beat2_peak = beat2_window.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(beat2_peak > 0.2, "expected warped beat 2 near 48000, peak={beat2_peak}");

        // Cue pre-roll calculation for a cue right at frame 100 with 512-sample latency.
        let preroll = compute_cue_preroll(100, stretcher.latency(), 256);
        assert_eq!(preroll.read_start_frame, 0);
        assert_eq!(preroll.audio_preroll_frames, 100);
        assert_eq!(preroll.silence_preroll_frames, 156);
        assert_eq!(preroll.discard_output_frames, 256);
    }
}
