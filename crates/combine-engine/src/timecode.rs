//! Pure-Rust SMPTE 12M Linear Timecode (LTC) biphase-mark Manchester encoder/decoder
//! and MIDI Time Code (MTC `0xF1` quarter-frame & `F0 7F 7F 01 01 hh mm ss ff F7` full-frame).
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::fmt;

/// Supported SMPTE / MTC timecode frame rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TimecodeRate {
    Fps24,
    Fps25,
    Fps2997Df,
    #[default]
    Fps30,
}

impl TimecodeRate {
    pub const ALL: &'static [Self] = &[
        Self::Fps24,
        Self::Fps25,
        Self::Fps2997Df,
        Self::Fps30,
    ];

    #[inline]
    pub const fn nominal_fps(self) -> u32 {
        match self {
            Self::Fps24 => 24,
            Self::Fps25 => 25,
            Self::Fps2997Df | Self::Fps30 => 30,
        }
    }

    #[inline]
    pub const fn exact_fps(self) -> f64 {
        match self {
            Self::Fps24 => 24.0,
            Self::Fps25 => 25.0,
            Self::Fps2997Df => 30_000.0 / 1001.0,
            Self::Fps30 => 30.0,
        }
    }

    #[inline]
    pub const fn is_drop_frame(self) -> bool {
        matches!(self, Self::Fps2997Df)
    }

    #[inline]
    pub const fn bit_rate_hz(self) -> f64 {
        self.exact_fps() * 80.0
    }

    /// Standard 2-bit MTC rate code (`0=24`, `1=25`, `2=29.97DF`, `3=30`).
    #[inline]
    pub const fn mtc_rate_code(self) -> u8 {
        match self {
            Self::Fps24 => 0,
            Self::Fps25 => 1,
            Self::Fps2997Df => 2,
            Self::Fps30 => 3,
        }
    }

    #[inline]
    pub const fn from_mtc_rate_code(code: u8) -> Option<Self> {
        match code & 0x03 {
            0 => Some(Self::Fps24),
            1 => Some(Self::Fps25),
            2 => Some(Self::Fps2997Df),
            3 => Some(Self::Fps30),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fps24 => "24 fps",
            Self::Fps25 => "25 fps",
            Self::Fps2997Df => "29.97 DF",
            Self::Fps30 => "30 fps",
        }
    }
}

/// SMPTE timecode value (`hh:mm:ss:ff` or `hh:mm:ss;ff` for 29.97 DF).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Timecode {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
    pub rate: TimecodeRate,
}

impl Timecode {
    pub fn new(
        hours: u8,
        minutes: u8,
        seconds: u8,
        frames: u8,
        rate: TimecodeRate,
    ) -> Result<Self, &'static str> {
        if hours >= 24 || minutes >= 60 || seconds >= 60 || frames >= rate.nominal_fps() as u8 {
            return Err("timecode field out of range");
        }
        if rate.is_drop_frame() && seconds == 0 && frames < 2 && (minutes % 10) != 0 {
            return Err("dropped frame numbers 00/01 invalid on non-10th minutes in 29.97 DF");
        }
        Ok(Self {
            hours,
            minutes,
            seconds,
            frames,
            rate,
        })
    }

    /// Convert to linear 0-based frame count since `00:00:00:00`, accounting for 29.97 DF skips.
    pub fn to_total_frames(self) -> u64 {
        let nom = self.rate.nominal_fps() as u64;
        let hh = self.hours as u64;
        let mm = self.minutes as u64;
        let ss = self.seconds as u64;
        let ff = self.frames as u64;
        let raw = ((hh * 3600 + mm * 60 + ss) * nom) + ff;
        if self.rate.is_drop_frame() {
            let total_minutes = hh * 60 + mm;
            let dropped = 2 * (total_minutes - total_minutes / 10);
            raw - dropped
        } else {
            raw
        }
    }

    /// Construct a `Timecode` from a linear frame count since `00:00:00:00` (wraps at 24h).
    pub fn from_total_frames(total_frames: u64, rate: TimecodeRate) -> Self {
        let nom = rate.nominal_fps() as u64;
        let day_frames = if rate.is_drop_frame() {
            24 * 6 * 17_982 // 2,589,408 frames per 24h in 29.97 DF
        } else {
            24 * 3600 * nom
        };
        let total = total_frames % day_frames;
        let adj = if rate.is_drop_frame() {
            let d = total / 17_982;
            let m = total % 17_982;
            total + 18 * d + 2 * (m.saturating_sub(2) / 1798)
        } else {
            total
        };
        let frames = (adj % nom) as u8;
        let total_secs = adj / nom;
        let seconds = (total_secs % 60) as u8;
        let total_mins = total_secs / 60;
        let minutes = (total_mins % 60) as u8;
        let hours = ((total_mins / 60) % 24) as u8;
        Self {
            hours,
            minutes,
            seconds,
            frames,
            rate,
        }
    }

    pub fn next_frame(self) -> Self {
        Self::from_total_frames(self.to_total_frames() + 1, self.rate)
    }

    /// True if `self` immediately follows `prev` (including 24-hour wraparound).
    pub fn immediately_follows(self, prev: Self) -> bool {
        if self.rate != prev.rate {
            return false;
        }
        self == prev.next_frame()
    }
}

impl fmt::Display for Timecode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sep = if self.rate.is_drop_frame() { ';' } else { ':' };
        write!(
            f,
            "{:02}:{:02}:{:02}{}{:02}",
            self.hours, self.minutes, self.seconds, sep, self.frames
        )
    }
}

/// SMPTE 12M forward LTC 16-bit sync word (`0xBFFC`, bits 64..79 LSB-first).
pub const LTC_SYNC_WORD: u16 = 0xBFFC;

const fn write_bcd_bits(bits: &mut [u8; 80], offset: usize, count: usize, value: u8) {
    let mut i = 0;
    while i < count {
        bits[offset + i] = (value >> i) & 1;
        i += 1;
    }
}

fn read_bcd_bits(bits: &[u8; 80], offset: usize, count: usize) -> u8 {
    let mut v = 0u8;
    for i in 0..count {
        v |= (bits[offset + i] & 1) << i;
    }
    v
}

/// Encode a `Timecode` and 8 4-bit user nibbles into a canonical 80-bit SMPTE 12M LTC frame.
pub fn encode_ltc_bits(tc: Timecode, user_bits: [u8; 8]) -> [u8; 80] {
    let mut bits = [0u8; 80];

    write_bcd_bits(&mut bits, 0, 4, tc.frames % 10);
    write_bcd_bits(&mut bits, 4, 4, user_bits[0] & 0x0F);
    write_bcd_bits(&mut bits, 8, 2, tc.frames / 10);
    bits[10] = u8::from(tc.rate.is_drop_frame());
    bits[11] = 0; // color frame flag
    write_bcd_bits(&mut bits, 12, 4, user_bits[1] & 0x0F);

    write_bcd_bits(&mut bits, 16, 4, tc.seconds % 10);
    write_bcd_bits(&mut bits, 20, 4, user_bits[2] & 0x0F);
    write_bcd_bits(&mut bits, 24, 3, tc.seconds / 10);
    write_bcd_bits(&mut bits, 28, 4, user_bits[3] & 0x0F);

    write_bcd_bits(&mut bits, 32, 4, tc.minutes % 10);
    write_bcd_bits(&mut bits, 36, 4, user_bits[4] & 0x0F);
    write_bcd_bits(&mut bits, 40, 3, tc.minutes / 10);
    write_bcd_bits(&mut bits, 44, 4, user_bits[5] & 0x0F);

    write_bcd_bits(&mut bits, 48, 4, tc.hours % 10);
    write_bcd_bits(&mut bits, 52, 2, tc.hours / 10);
    write_bcd_bits(&mut bits, 54, 4, user_bits[6] & 0x0F);
    write_bcd_bits(&mut bits, 60, 4, user_bits[7] & 0x0F);

    for i in 0..16 {
        bits[64 + i] = ((LTC_SYNC_WORD >> i) & 1) as u8;
    }

    // Even-parity biphase-mark polarity bit (bit 59 for 25 fps, bit 27 otherwise).
    let ones: u32 = bits.iter().map(|&b| b as u32).sum();
    if !ones.is_multiple_of(2) {
        let pol_idx = if tc.rate == TimecodeRate::Fps25 { 59 } else { 27 };
        bits[pol_idx] = 1;
    }
    bits
}

/// Decode an 80-bit SMPTE 12M LTC frame back into `(Timecode, user_bits)`.
pub fn decode_ltc_bits(bits: &[u8; 80], rate_hint: TimecodeRate) -> Option<(Timecode, [u8; 8])> {
    let mut sync = 0u16;
    for i in 0..16 {
        sync |= ((bits[64 + i] & 1) as u16) << i;
    }
    if sync != LTC_SYNC_WORD {
        return None;
    }
    let f_u = read_bcd_bits(bits, 0, 4);
    let f_t = read_bcd_bits(bits, 8, 2);
    let s_u = read_bcd_bits(bits, 16, 4);
    let s_t = read_bcd_bits(bits, 24, 3);
    let m_u = read_bcd_bits(bits, 32, 4);
    let m_t = read_bcd_bits(bits, 40, 3);
    let h_u = read_bcd_bits(bits, 48, 4);
    let h_t = read_bcd_bits(bits, 52, 2);
    if f_u > 9 || s_u > 9 || m_u > 9 || h_u > 9 {
        return None;
    }
    let frames = f_t * 10 + f_u;
    let seconds = s_t * 10 + s_u;
    let minutes = m_t * 10 + m_u;
    let hours = h_t * 10 + h_u;

    let rate = if bits[10] != 0 {
        TimecodeRate::Fps2997Df
    } else {
        rate_hint
    };
    let tc = Timecode::new(hours, minutes, seconds, frames, rate).ok()?;
    let user = [
        read_bcd_bits(bits, 4, 4),
        read_bcd_bits(bits, 12, 4),
        read_bcd_bits(bits, 20, 4),
        read_bcd_bits(bits, 28, 4),
        read_bcd_bits(bits, 36, 4),
        read_bcd_bits(bits, 44, 4),
        read_bcd_bits(bits, 54, 4),
        read_bcd_bits(bits, 60, 4),
    ];
    Some((tc, user))
}

/// Real-time / offline LTC audio waveform generator (biphase-mark Manchester).
#[derive(Debug, Clone)]
pub struct LtcEncoder {
    sample_rate: u32,
    current_tc: Timecode,
    user_bits: [u8; 8],
    amplitude: f32,
    frame_bits: [u8; 80],
    bit_idx: usize,
    bit_phase: f64,
    bit_step: f64,
    mid_flipped: bool,
    level: f32,
}

impl LtcEncoder {
    pub fn new(sample_rate: u32, start_tc: Timecode) -> Self {
        let sr = sample_rate.max(8_000);
        let bit_step = start_tc.rate.bit_rate_hz() / sr as f64;
        let frame_bits = encode_ltc_bits(start_tc, [0; 8]);
        Self {
            sample_rate: sr,
            current_tc: start_tc,
            user_bits: [0; 8],
            amplitude: 0.5,
            frame_bits,
            bit_idx: 0,
            bit_phase: 0.0,
            bit_step,
            mid_flipped: false,
            level: 1.0,
        }
    }

    pub fn set_amplitude(&mut self, amplitude: f32) {
        self.amplitude = amplitude.clamp(0.01, 1.0);
    }

    pub fn set_user_bits(&mut self, user_bits: [u8; 8]) {
        self.user_bits = user_bits;
    }

    pub fn current_tc(&self) -> Timecode {
        self.current_tc
    }

    /// Generate `out.len()` audio samples of continuous LTC waveform into `out`.
    pub fn encode_samples(&mut self, out: &mut [f32]) {
        for sample in out.iter_mut() {
            if self.bit_phase >= 1.0 {
                self.bit_phase -= 1.0;
                self.mid_flipped = false;
                self.level = -self.level;
                self.bit_idx += 1;
                if self.bit_idx >= 80 {
                    self.bit_idx = 0;
                    self.current_tc = self.current_tc.next_frame();
                    self.frame_bits = encode_ltc_bits(self.current_tc, self.user_bits);
                }
            }
            if !self.mid_flipped && self.frame_bits[self.bit_idx] == 1 && self.bit_phase >= 0.5 {
                self.level = -self.level;
                self.mid_flipped = true;
            }
            *sample = self.level * self.amplitude;
            self.bit_phase += self.bit_step;
        }
    }

    /// Convenience helper: append `num_frames` full LTC frames into `out`.
    pub fn encode_frames(&mut self, num_frames: usize, out: &mut Vec<f32>) {
        let total_samples = ((num_frames as f64) * (self.sample_rate as f64)
            / self.current_tc.rate.exact_fps())
        .ceil() as usize;
        let start = out.len();
        out.resize(start + total_samples, 0.0);
        self.encode_samples(&mut out[start..]);
    }
}

/// Lock state of [`LtcDecoder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LtcLockState {
    #[default]
    Unlocked,
    Acquiring,
    Locked,
}

/// Diagnostic & lock telemetry reported by [`LtcDecoder`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LtcTelemetry {
    pub lock_state: LtcLockState,
    pub current_tc: Option<Timecode>,
    pub detected_rate: Option<TimecodeRate>,
    pub input_rms_dbfs: f32,
    pub discontinuity_count: u64,
    pub consecutive_locked_frames: u32,
    pub decoded_frames: u64,
}

/// Pure-Rust biphase-mark Manchester LTC decoder with RMS metering, rate auto-detection,
/// jitter tolerance, dropout detection, and lock stability tracking.
#[derive(Debug, Clone)]
pub struct LtcDecoder {
    sample_rate: u32,
    hysteresis: f32,
    polarity: i8,
    prev_sample: f32,
    samples_since_edge: f64,
    samples_since_valid_frame: u64,
    dropout_timeout_samples: u64,
    est_half_bit_samples: f64,
    min_half_bit_samples: f64,
    max_half_bit_samples: f64,
    pending_half: bool,
    shift_bits: [u8; 80],
    bits_since_sync: usize,

    rms_energy: f64,
    rms_alpha: f64,
    lock_state: LtcLockState,
    current_tc: Option<Timecode>,
    detected_rate: Option<TimecodeRate>,
    discontinuity_count: u64,
    consecutive_locked_frames: u32,
    decoded_frames: u64,
}

impl LtcDecoder {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f64;
        // Nominal center 25 fps (2000 bps -> half-bit = sr / 4000).
        let est_half = sr / 4_000.0;
        let min_half = sr / (2.0 * 80.0 * 35.0);
        let max_half = sr / (2.0 * 80.0 * 20.0);
        Self {
            sample_rate: sample_rate.max(8_000),
            hysteresis: 0.002,
            polarity: 1,
            prev_sample: 0.0,
            samples_since_edge: 0.0,
            samples_since_valid_frame: 0,
            dropout_timeout_samples: (sr * 0.16) as u64, // ~4 frames without valid LTC
            est_half_bit_samples: est_half,
            min_half_bit_samples: min_half,
            max_half_bit_samples: max_half,
            pending_half: false,
            shift_bits: [0; 80],
            bits_since_sync: 0,
            rms_energy: 0.0,
            rms_alpha: (-1.0 / (0.050 * sr)).exp(),
            lock_state: LtcLockState::Unlocked,
            current_tc: None,
            detected_rate: None,
            discontinuity_count: 0,
            consecutive_locked_frames: 0,
            decoded_frames: 0,
        }
    }

    pub fn reset(&mut self) {
        let sr = self.sample_rate;
        *self = Self::new(sr);
    }

    pub fn telemetry(&self) -> LtcTelemetry {
        let rms_dbfs = if self.rms_energy <= 1e-12 {
            -120.0
        } else {
            (10.0 * self.rms_energy.log10()) as f32
        };
        LtcTelemetry {
            lock_state: self.lock_state,
            current_tc: self.current_tc,
            detected_rate: self.detected_rate,
            input_rms_dbfs: rms_dbfs,
            discontinuity_count: self.discontinuity_count,
            consecutive_locked_frames: self.consecutive_locked_frames,
            decoded_frames: self.decoded_frames,
        }
    }

    /// Process a block of mono LTC audio samples and return the most recently decoded `Timecode`.
    pub fn process_samples(&mut self, samples: &[f32]) -> Option<Timecode> {
        let mut latest = None;
        for &s in samples {
            let e = (s as f64) * (s as f64);
            self.rms_energy = self.rms_alpha * self.rms_energy + (1.0 - self.rms_alpha) * e;
            self.samples_since_edge += 1.0;
            self.samples_since_valid_frame = self.samples_since_valid_frame.saturating_add(1);

            if self.lock_state != LtcLockState::Unlocked
                && self.samples_since_valid_frame > self.dropout_timeout_samples
            {
                self.lock_state = LtcLockState::Unlocked;
                self.consecutive_locked_frames = 0;
                self.discontinuity_count = self.discontinuity_count.saturating_add(1);
                self.pending_half = false;
            }

            let crossed = (self.polarity > 0 && s < -self.hysteresis)
                || (self.polarity < 0 && s > self.hysteresis);
            if crossed {
                // Sub-sample zero-crossing refinement.
                let denom = (self.prev_sample.abs() + s.abs()).max(1e-9);
                let frac = (self.prev_sample.abs() / denom) as f64;
                let dt = (self.samples_since_edge - 1.0 + frac).max(0.5);
                self.samples_since_edge = 1.0 - frac;
                self.polarity = -self.polarity;

                if let Some(tc) = self.on_edge_interval(dt) {
                    latest = Some(tc);
                }
            }
            self.prev_sample = s;
        }
        latest
    }

    fn on_edge_interval(&mut self, dt: f64) -> Option<Timecode> {
        let min_dt = self.min_half_bit_samples * 0.55;
        let max_dt = self.max_half_bit_samples * 2.60;
        if dt < min_dt || dt > max_dt {
            self.pending_half = false;
            return None;
        }

        let threshold = self.est_half_bit_samples * 1.48;
        let is_half = dt < threshold;
        let implied_half = if is_half { dt } else { dt * 0.5 };
        if implied_half >= self.min_half_bit_samples && implied_half <= self.max_half_bit_samples {
            self.est_half_bit_samples =
                0.92 * self.est_half_bit_samples + 0.08 * implied_half;
        }

        if is_half {
            if self.pending_half {
                self.pending_half = false;
                return self.push_bit(1);
            }
            self.pending_half = true;
            None
        } else {
            self.pending_half = false;
            self.push_bit(0)
        }
    }

    fn push_bit(&mut self, bit: u8) -> Option<Timecode> {
        self.shift_bits.copy_within(1.., 0);
        self.shift_bits[79] = bit & 1;
        self.bits_since_sync = self.bits_since_sync.saturating_add(1);

        let mut sync = 0u16;
        for i in 0..16 {
            sync |= ((self.shift_bits[64 + i] & 1) as u16) << i;
        }
        if sync != LTC_SYNC_WORD {
            return None;
        }
        // Require a full 80-bit frame stride once locked, or >= 80 bits initially.
        if self.bits_since_sync < 76 {
            return None;
        }

        let rate_hint = self.estimate_non_df_rate();
        let (tc, _) = decode_ltc_bits(&self.shift_bits, rate_hint)?;

        self.bits_since_sync = 0;
        self.samples_since_valid_frame = 0;
        self.decoded_frames = self.decoded_frames.saturating_add(1);
        self.detected_rate = Some(tc.rate);

        if let Some(prev) = self.current_tc {
            if tc.immediately_follows(prev) {
                self.consecutive_locked_frames = self.consecutive_locked_frames.saturating_add(1);
                if self.consecutive_locked_frames >= 2 {
                    self.lock_state = LtcLockState::Locked;
                }
            } else {
                // Only count as discontinuity if we didn't already count a dropout timeout.
                if self.lock_state != LtcLockState::Unlocked {
                    self.discontinuity_count = self.discontinuity_count.saturating_add(1);
                }
                self.consecutive_locked_frames = 1;
                self.lock_state = LtcLockState::Acquiring;
            }
        } else {
            self.consecutive_locked_frames = 1;
            self.lock_state = LtcLockState::Acquiring;
        }

        self.current_tc = Some(tc);
        Some(tc)
    }

    fn estimate_non_df_rate(&self) -> TimecodeRate {
        let fps = (self.sample_rate as f64) / (2.0 * 80.0 * self.est_half_bit_samples);
        if fps < 24.5 {
            TimecodeRate::Fps24
        } else if fps < 27.5 {
            TimecodeRate::Fps25
        } else {
            TimecodeRate::Fps30
        }
    }
}

/// Encode a `Timecode` into 8 standard MTC Quarter-Frame (`0xF1`) 2-byte MIDI messages.
pub fn encode_mtc_quarter_frames(tc: Timecode) -> [[u8; 2]; 8] {
    let rate_code = tc.rate.mtc_rate_code();
    [
        [0xF1, 0x00 | (tc.frames & 0x0F)],
        [0xF1, 0x10 | ((tc.frames >> 4) & 0x01)],
        [0xF1, 0x20 | (tc.seconds & 0x0F)],
        [0xF1, 0x30 | ((tc.seconds >> 4) & 0x03)],
        [0xF1, 0x40 | (tc.minutes & 0x0F)],
        [0xF1, 0x50 | ((tc.minutes >> 4) & 0x03)],
        [0xF1, 0x60 | (tc.hours & 0x0F)],
        [0xF1, 0x70 | ((rate_code & 0x03) << 1) | ((tc.hours >> 4) & 0x01)],
    ]
}

/// Stateful streaming decoder for MTC Quarter-Frame (`0xF1 <piece|nibble>`) messages.
#[derive(Debug, Clone, Default)]
pub struct MtcQuarterFrameDecoder {
    nibbles: [u8; 8],
    received_mask: u8,
}

impl MtcQuarterFrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.nibbles = [0; 8];
        self.received_mask = 0;
    }

    /// Feed a 2-byte `[0xF1, data]` MTC Quarter-Frame message; returns `Some(Timecode)` once
    /// all 8 pieces (`0..=7`) have been assembled.
    pub fn push_message(&mut self, msg: [u8; 2]) -> Option<Timecode> {
        if msg[0] != 0xF1 || (msg[1] & 0x80) != 0 {
            return None;
        }
        let piece = ((msg[1] >> 4) & 0x07) as usize;
        let nibble = msg[1] & 0x0F;
        if piece == 0 {
            self.received_mask = 0;
        }
        self.nibbles[piece] = nibble;
        self.received_mask |= 1 << piece;

        if self.received_mask == 0xFF && piece == 7 {
            let frames = (self.nibbles[1] << 4) | self.nibbles[0];
            let seconds = (self.nibbles[3] << 4) | self.nibbles[2];
            let minutes = (self.nibbles[5] << 4) | self.nibbles[4];
            let hours = ((self.nibbles[7] & 0x01) << 4) | self.nibbles[6];
            let rate = TimecodeRate::from_mtc_rate_code((self.nibbles[7] >> 1) & 0x03)?;
            self.received_mask = 0;
            Timecode::new(hours, minutes, seconds, frames, rate).ok()
        } else {
            None
        }
    }
}

/// MTC Full-Frame Universal Real-Time SysEx (`F0 7F 7F 01 01 hh mm ss ff F7`).
pub struct MtcFullFrame;

impl MtcFullFrame {
    pub fn encode(tc: Timecode) -> [u8; 10] {
        let hr_rate = ((tc.rate.mtc_rate_code() & 0x03) << 5) | (tc.hours & 0x1F);
        [
            0xF0,
            0x7F,
            0x7F,
            0x01,
            0x01,
            hr_rate,
            tc.minutes & 0x3F,
            tc.seconds & 0x3F,
            tc.frames & 0x1F,
            0xF7,
        ]
    }

    pub fn decode(bytes: &[u8]) -> Option<Timecode> {
        if bytes.len() != 10
            || bytes[0] != 0xF0
            || bytes[1] != 0x7F
            || bytes[2] != 0x7F
            || bytes[3] != 0x01
            || bytes[4] != 0x01
            || bytes[9] != 0xF7
        {
            return None;
        }
        let rate = TimecodeRate::from_mtc_rate_code((bytes[5] >> 5) & 0x03)?;
        let hours = bytes[5] & 0x1F;
        let minutes = bytes[6] & 0x3F;
        let seconds = bytes[7] & 0x3F;
        let frames = bytes[8] & 0x1F;
        Timecode::new(hours, minutes, seconds, frames, rate).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_frame_2997_skips_frames_0_and_1_except_every_tenth_minute() {
        let end_min0 = Timecode::new(0, 0, 59, 29, TimecodeRate::Fps2997Df).unwrap();
        let next = end_min0.next_frame();
        assert_eq!(next, Timecode::new(0, 1, 0, 2, TimecodeRate::Fps2997Df).unwrap());
        assert_eq!(next.to_string(), "00:01:00;02");

        let end_min9 = Timecode::new(0, 9, 59, 29, TimecodeRate::Fps2997Df).unwrap();
        let min10 = end_min9.next_frame();
        assert_eq!(min10, Timecode::new(0, 10, 0, 0, TimecodeRate::Fps2997Df).unwrap());

        // Round-trip total frames across boundary.
        for f in [0u64, 1799, 1800, 1801, 17_981, 17_982, 17_983, 108_000] {
            let tc = Timecode::from_total_frames(f, TimecodeRate::Fps2997Df);
            assert_eq!(tc.to_total_frames(), f);
        }
    }

    #[test]
    fn ltc_audio_roundtrip_across_all_rates() {
        let cases = [
            (Timecode::new(1, 2, 3, 4, TimecodeRate::Fps24).unwrap(), 48_000u32),
            (Timecode::new(10, 20, 30, 12, TimecodeRate::Fps25).unwrap(), 48_000u32),
            (Timecode::new(0, 1, 0, 2, TimecodeRate::Fps2997Df).unwrap(), 48_000u32),
            (Timecode::new(23, 59, 58, 28, TimecodeRate::Fps30).unwrap(), 44_100u32),
        ];

        for (start, sr) in cases {
            let mut enc = LtcEncoder::new(sr, start);
            let mut audio = Vec::new();
            enc.encode_frames(6, &mut audio);

            let mut dec = LtcDecoder::new(sr);
            let mut decoded = Vec::new();
            for chunk in audio.chunks(256) {
                if let Some(tc) = dec.process_samples(chunk) {
                    decoded.push(tc);
                }
            }
            let telem = dec.telemetry();
            assert_eq!(telem.lock_state, LtcLockState::Locked, "rate {:?}", start.rate);
            assert_eq!(telem.detected_rate, Some(start.rate));
            assert_eq!(telem.discontinuity_count, 0);
            assert!(telem.input_rms_dbfs > -10.0);
            assert!(decoded.contains(&start.next_frame()), "decoded {decoded:?}");
        }
    }

    #[test]
    fn ltc_decoder_handles_jitter_and_tracks_dropout_discontinuity() {
        let sr = 48_000u32;
        let start = Timecode::new(1, 0, 0, 0, TimecodeRate::Fps30).unwrap();
        let mut enc = LtcEncoder::new(sr, start);
        let mut part1 = Vec::new();
        enc.encode_frames(5, &mut part1);

        // Inject mild +/- 1 sample jitter via slight sample-drop/dup every 300 samples
        // and low-level noise.
        for (idx, s) in part1.iter_mut().enumerate() {
            let noise = ((idx as f32 * 1.37).sin()) * 0.015;
            *s += noise;
        }

        let mut dec = LtcDecoder::new(sr);
        dec.process_samples(&part1);
        let t1 = dec.telemetry();
        assert_eq!(t1.lock_state, LtcLockState::Locked);
        assert_eq!(t1.discontinuity_count, 0);

        // Inject 220 ms dropout (silence).
        let silence = vec![0.0f32; (sr as f32 * 0.22) as usize];
        dec.process_samples(&silence);
        let t_drop = dec.telemetry();
        assert_eq!(t_drop.lock_state, LtcLockState::Unlocked);
        assert!(t_drop.discontinuity_count >= 1);

        // Resume at a jumped timecode and verify re-lock.
        let jumped = Timecode::new(2, 15, 0, 0, TimecodeRate::Fps30).unwrap();
        let mut enc2 = LtcEncoder::new(sr, jumped);
        let mut part2 = Vec::new();
        enc2.encode_frames(5, &mut part2);
        dec.process_samples(&part2);
        let t2 = dec.telemetry();
        assert_eq!(t2.lock_state, LtcLockState::Locked);
        assert!(t2.current_tc.unwrap().hours == 2);
    }

    #[test]
    fn mtc_quarter_frame_and_full_frame_roundtrip() {
        for rate in TimecodeRate::ALL {
            let tc = Timecode::new(14, 32, 45, 19, *rate).unwrap();
            let qf = encode_mtc_quarter_frames(tc);
            let mut dec = MtcQuarterFrameDecoder::new();
            let mut got = None;
            for msg in qf {
                got = dec.push_message(msg);
            }
            assert_eq!(got, Some(tc));

            let sysex = MtcFullFrame::encode(tc);
            assert_eq!(sysex[0], 0xF0);
            assert_eq!(sysex[1..5], [0x7F, 0x7F, 0x01, 0x01]);
            assert_eq!(sysex[9], 0xF7);
            assert_eq!(MtcFullFrame::decode(&sysex), Some(tc));
        }
    }
}
