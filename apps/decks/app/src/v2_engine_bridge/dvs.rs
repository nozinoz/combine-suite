//! Lock-free DVS Control Vinyl / CD telemetry bridge (`combine_engine::dvs::DvsDecoder`).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};

use combine_engine::dvs::{DvsCarrier, DvsDirection, DvsOutput, DvsRpmMode};

#[inline]
pub fn carrier_to_u8(c: DvsCarrier) -> u8 {
    match c {
        DvsCarrier::Tone1000Hz => 0,
        DvsCarrier::Tone1200Hz => 1,
        DvsCarrier::Tone2000Hz => 2,
        DvsCarrier::Custom(_) => 0,
    }
}

#[inline]
pub fn carrier_from_u8(v: u8) -> DvsCarrier {
    match v % 3 {
        0 => DvsCarrier::Tone1000Hz,
        1 => DvsCarrier::Tone1200Hz,
        _ => DvsCarrier::Tone2000Hz,
    }
}

#[inline]
pub fn next_carrier(c: DvsCarrier) -> DvsCarrier {
    carrier_from_u8(carrier_to_u8(c) + 1)
}

#[inline]
pub fn carrier_label(c: DvsCarrier) -> &'static str {
    match c {
        DvsCarrier::Tone1000Hz => "1000 Hz",
        DvsCarrier::Tone1200Hz => "1200 Hz",
        DvsCarrier::Tone2000Hz => "2000 Hz",
        DvsCarrier::Custom(_) => "CUSTOM",
    }
}

#[inline]
pub fn rpm_mode_label(mode: DvsRpmMode) -> &'static str {
    match mode {
        DvsRpmMode::Rpm33 => "33 RPM",
        DvsRpmMode::Rpm45 => "45 RPM",
    }
}

#[inline]
pub fn direction_label(dir: DvsDirection) -> &'static str {
    match dir {
        DvsDirection::Forward => "FWD",
        DvsDirection::Reverse => "REV",
        DvsDirection::Stopped => "STOP",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DvsDeckSnapshot {
    pub enabled: bool,
    pub carrier: DvsCarrier,
    pub rpm_mode: DvsRpmMode,
    pub output: DvsOutput,
    pub calibrated: bool,
}

/// Lock-free per-deck DVS telemetry published on the audio thread and read by `ui_vinyl.rs`.
pub struct AtomicDvsDeckTelemetry {
    pub enabled: AtomicBool,
    pub carrier_idx: AtomicU8,
    pub rpm_45: AtomicBool,
    pub velocity_bits: AtomicU32,
    pub rpm_bits: AtomicU32,
    pub direction: AtomicU8,
    pub signal_quality_bits: AtomicU32,
    pub carrier_rms_bits: AtomicU32,
    pub rel_pos_sec_bits: AtomicU64,
    pub signal_present: AtomicBool,
    pub needle_drop_count: AtomicU64,
}

impl AtomicDvsDeckTelemetry {
    pub fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            carrier_idx: AtomicU8::new(0),
            rpm_45: AtomicBool::new(false),
            velocity_bits: AtomicU32::new(0.0f32.to_bits()),
            rpm_bits: AtomicU32::new(0.0f32.to_bits()),
            direction: AtomicU8::new(0),
            signal_quality_bits: AtomicU32::new(0.0f32.to_bits()),
            carrier_rms_bits: AtomicU32::new(0.0f32.to_bits()),
            rel_pos_sec_bits: AtomicU64::new(0.0f64.to_bits()),
            signal_present: AtomicBool::new(false),
            needle_drop_count: AtomicU64::new(0),
        }
    }

    pub fn store(&self, enabled: bool, carrier: DvsCarrier, rpm_mode: DvsRpmMode, out: DvsOutput) {
        self.enabled.store(enabled, Ordering::Relaxed);
        self.carrier_idx.store(carrier_to_u8(carrier), Ordering::Relaxed);
        self.rpm_45.store(rpm_mode == DvsRpmMode::Rpm45, Ordering::Relaxed);
        self.velocity_bits.store(out.velocity.to_bits(), Ordering::Relaxed);
        self.rpm_bits.store(out.rpm.to_bits(), Ordering::Relaxed);
        let dir = match out.direction {
            DvsDirection::Stopped => 0,
            DvsDirection::Forward => 1,
            DvsDirection::Reverse => 2,
        };
        self.direction.store(dir, Ordering::Relaxed);
        self.signal_quality_bits.store(out.signal_quality.to_bits(), Ordering::Relaxed);
        self.carrier_rms_bits.store(out.carrier_rms.to_bits(), Ordering::Relaxed);
        self.rel_pos_sec_bits
            .store(out.relative_position_sec.to_bits(), Ordering::Relaxed);
        self.signal_present.store(out.signal_present, Ordering::Relaxed);
        self.needle_drop_count.store(out.needle_drop_count, Ordering::Relaxed);
    }

    pub fn load(&self) -> DvsDeckSnapshot {
        let sig = self.signal_present.load(Ordering::Relaxed);
        let sq = f32::from_bits(self.signal_quality_bits.load(Ordering::Relaxed));
        let dir = match self.direction.load(Ordering::Relaxed) {
            1 => DvsDirection::Forward,
            2 => DvsDirection::Reverse,
            _ => DvsDirection::Stopped,
        };
        DvsDeckSnapshot {
            enabled: self.enabled.load(Ordering::Relaxed),
            carrier: carrier_from_u8(self.carrier_idx.load(Ordering::Relaxed)),
            rpm_mode: if self.rpm_45.load(Ordering::Relaxed) {
                DvsRpmMode::Rpm45
            } else {
                DvsRpmMode::Rpm33
            },
            output: DvsOutput {
                velocity: f32::from_bits(self.velocity_bits.load(Ordering::Relaxed)),
                rpm: f32::from_bits(self.rpm_bits.load(Ordering::Relaxed)),
                direction: dir,
                relative_position_sec: f64::from_bits(self.rel_pos_sec_bits.load(Ordering::Relaxed)),
                signal_quality: sq,
                carrier_rms: f32::from_bits(self.carrier_rms_bits.load(Ordering::Relaxed)),
                needle_drop_detected: false,
                needle_drop_count: self.needle_drop_count.load(Ordering::Relaxed),
                signal_present: sig,
            },
            calibrated: sig && sq >= 0.7,
        }
    }
}
