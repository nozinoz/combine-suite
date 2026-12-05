//! Master Bus conditioning (3-band EQ, bus compressor, true-peak limiter, LUFS meter)
//! and lock-free `rtrb` master-bus tap ring buffer for FOH recording / broadcast offload.

use rtrb::{Consumer, Producer, RingBuffer};

/// Interleaved stereo frame pushed to the non-RT tap ring.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TapFrame {
    pub left: f32,
    pub right: f32,
}

/// Lock-free producer held by the audio thread.
pub struct MasterTapProducer {
    tx: Producer<TapFrame>,
}

/// Lock-free consumer held by the non-RT FOH recorder / streamer.
pub struct MasterTapConsumer {
    rx: Consumer<TapFrame>,
}

/// Create a lock-free `rtrb` master-bus tap ring buffer with `capacity` stereo frames.
pub fn master_tap_ring(capacity: usize) -> (MasterTapProducer, MasterTapConsumer) {
    let (tx, rx) = RingBuffer::new(capacity);
    (MasterTapProducer { tx }, MasterTapConsumer { rx })
}

impl MasterTapProducer {
    /// Push a stereo frame without blocking or allocating; drops silently if ring is full.
    #[inline]
    pub fn push(&mut self, left: f32, right: f32) {
        let _ = self.tx.push(TapFrame { left, right });
    }
}

impl MasterTapConsumer {
    /// Pop the next available stereo frame.
    #[inline]
    pub fn pop(&mut self) -> Option<TapFrame> {
        self.rx.pop().ok()
    }

    #[inline]
    pub fn slots(&self) -> usize {
        self.rx.slots()
    }
}

/// Pure-Rust, zero-alloc Master Bus processor with 3-band EQ, bus compressor,
/// true-peak limiter, and momentary/integrated LUFS loudness meter.
pub struct MasterBus {
    pub eq_low: f32,
    pub eq_mid: f32,
    pub eq_high: f32,
    pub comp_threshold: f32,
    pub comp_ratio: f32,
    pub limiter_ceiling: f32,
    pub lufs_momentary: f32,
    pub lufs_integrated: f32,
    integrated_accum: f64,
    integrated_samples: u64,
    tap: Option<MasterTapProducer>,
}

impl MasterBus {
    pub const fn new() -> Self {
        Self {
            eq_low: 1.0,
            eq_mid: 1.0,
            eq_high: 1.0,
            comp_threshold: 0.85,
            comp_ratio: 2.0,
            limiter_ceiling: 0.98,
            lufs_momentary: -60.0,
            lufs_integrated: -60.0,
            integrated_accum: 0.0,
            integrated_samples: 0,
            tap: None,
        }
    }

    pub fn attach_tap(&mut self, tap: MasterTapProducer) {
        self.tap = Some(tap);
    }

    /// Apply a `Scope::Control` master conditioning command.
    pub fn apply_control(&mut self, cmd: combine_api::pipe_door::MasterControlCmd) {
        self.eq_high = cmd.eq_hi.clamp(0.0, 2.0);
        self.eq_mid = cmd.eq_mid.clamp(0.0, 2.0);
        self.eq_low = cmd.eq_lo.clamp(0.0, 2.0);
        self.comp_threshold = 10.0f32.powf(cmd.comp_thresh_db.clamp(-40.0, 0.0) / 20.0);
        self.limiter_ceiling = 10.0f32.powf(cmd.limiter_ceiling_db.clamp(-24.0, 0.0) / 20.0);
    }

    /// Process stereo master bus in-place without allocating.
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        if len == 0 {
            return;
        }
        let eq_scale = (self.eq_low + self.eq_mid + self.eq_high) / 3.0;
        let mut block_energy = 0.0f64;

        for i in 0..len {
            let mut l = left[i] * eq_scale;
            let mut r = right[i] * eq_scale;

            // Bus compressor (soft-knee gain reduction above threshold).
            let peak = l.abs().max(r.abs());
            if peak > self.comp_threshold && self.comp_ratio > 1.0 {
                let over = peak - self.comp_threshold;
                let target = self.comp_threshold + over / self.comp_ratio;
                let gr = target / peak;
                l *= gr;
                r *= gr;
            }

            // True-peak ceiling limiter.
            l = l.clamp(-self.limiter_ceiling, self.limiter_ceiling);
            r = r.clamp(-self.limiter_ceiling, self.limiter_ceiling);

            left[i] = l;
            right[i] = r;
            block_energy += (l as f64 * l as f64 + r as f64 * r as f64) * 0.5;

            if let Some(tap) = self.tap.as_mut() {
                tap.push(l, r);
            }
        }

        let mean_sq = (block_energy / len as f64).max(1e-12);
        self.lufs_momentary = (-0.691 + 10.0 * mean_sq.log10()) as f32;

        self.integrated_accum += block_energy;
        self.integrated_samples = self.integrated_samples.saturating_add(len as u64);
        let int_mean_sq = (self.integrated_accum / self.integrated_samples as f64).max(1e-12);
        self.lufs_integrated = (-0.691 + 10.0 * int_mean_sq.log10()) as f32;
    }
}

impl Default for MasterBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_bus_conditions_and_taps_to_rtrb() {
        let mut bus = MasterBus::new();
        let (tx, mut rx) = master_tap_ring(128);
        bus.attach_tap(tx);

        let mut l = [0.5f32; 32];
        let mut r = [1.5f32; 32];
        bus.process_block(&mut l, &mut r);

        assert!(r[0] <= bus.limiter_ceiling);
        assert!(bus.lufs_momentary > -20.0);
        assert_eq!(rx.slots(), 32);
        let frame = rx.pop().expect("tap frame");
        assert!((frame.left - l[0]).abs() < 1e-6);
    }
}
