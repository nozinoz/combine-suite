//! Phase-locked E-H Synth / StemRemix / Trellis clock quantization hooks (Part 1 #3/#6 foundation).
//!
//! All state shared with the audio thread lives in lock-free atomics inside [`AtomicEhClockSync`]
//! using `combine_api::trellis::BeatTick` (`TICKS_PER_BEAT = 960`, `TICKS_PER_BAR = 3840`).

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicU8, Ordering};

use combine_api::trellis::{BeatTick, TrellisEvent};

use super::hybrid_decks::EH_DECKS;

const NO_PENDING_TICK: i64 = i64::MIN;

/// Musical quantization division aligned with `combine_api::trellis::BeatTick`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum QuantGrid {
    Free = 0,
    Sixteenth = 1,
    Eighth = 2,
    #[default]
    Quarter = 3,
    Half = 4,
    Bar = 5,
}

impl QuantGrid {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Free,
            1 => Self::Sixteenth,
            2 => Self::Eighth,
            3 => Self::Quarter,
            4 => Self::Half,
            _ => Self::Bar,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "free" | "off" | "none" | "0" => Some(Self::Free),
            "1/16" | "16th" | "sixteenth" => Some(Self::Sixteenth),
            "1/8" | "8th" | "eighth" => Some(Self::Eighth),
            "1/4" | "4th" | "beat" | "quarter" => Some(Self::Quarter),
            "1/2" | "2nd" | "half" => Some(Self::Half),
            "1" | "bar" | "1bar" | "4/4" => Some(Self::Bar),
            _ => None,
        }
    }

    pub fn ticks(self) -> i64 {
        match self {
            Self::Free => 0,
            Self::Sixteenth => BeatTick::TICKS_PER_BEAT / 4,
            Self::Eighth => BeatTick::TICKS_PER_BEAT / 2,
            Self::Quarter => BeatTick::TICKS_PER_BEAT,
            Self::Half => BeatTick::TICKS_PER_BEAT * 2,
            Self::Bar => BeatTick::TICKS_PER_BAR,
        }
    }

    pub fn beats(self) -> f64 {
        self.ticks() as f64 / BeatTick::TICKS_PER_BEAT as f64
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "FREE",
            Self::Sixteenth => "1/16",
            Self::Eighth => "1/8",
            Self::Quarter => "1/4",
            Self::Half => "1/2",
            Self::Bar => "BAR",
        }
    }
}

/// Convert a continuous beat position (`beat0`) to exact Trellis `BeatTick`.
pub fn beat_to_tick(beat: f64) -> BeatTick {
    if !beat.is_finite() {
        return BeatTick(0);
    }
    let scaled = beat * (BeatTick::TICKS_PER_BEAT as f64);
    if scaled >= (i64::MAX as f64) {
        BeatTick(i64::MAX)
    } else if scaled <= ((i64::MIN + 1) as f64) {
        BeatTick(i64::MIN + 1)
    } else {
        BeatTick(scaled.round() as i64)
    }
}

/// Convert a Trellis `BeatTick` back to continuous beat position.
pub fn tick_to_beat(tick: BeatTick) -> f64 {
    tick.0 as f64 / BeatTick::TICKS_PER_BEAT as f64
}

/// Snap `now` forward to the next (or current exact) grid boundary.
pub fn quantize_next_tick(now: BeatTick, grid: QuantGrid) -> BeatTick {
    let step = grid.ticks();
    if step <= 0 {
        return now;
    }
    let rem = now.0.rem_euclid(step);
    if rem == 0 {
        now
    } else {
        BeatTick(now.0.saturating_add(step - rem))
    }
}

/// Snap `now` to the nearest grid boundary (ties round upward).
pub fn quantize_nearest_tick(now: BeatTick, grid: QuantGrid) -> BeatTick {
    let step = grid.ticks();
    if step <= 0 {
        return now;
    }
    let rem = now.0.rem_euclid(step);
    if rem * 2 >= step {
        BeatTick(now.0.saturating_add(step - rem))
    } else {
        BeatTick(now.0.saturating_sub(rem))
    }
}

/// Signed error in Trellis ticks between `now` and the nearest grid line.
pub fn phase_error_ticks(now: BeatTick, grid: QuantGrid) -> i64 {
    now.0 - quantize_nearest_tick(now, grid).0
}

/// Snap a `TrellisEvent`'s beat tick onto `grid` without mutating any other field.
pub fn quantize_trellis_event(mut ev: TrellisEvent, grid: QuantGrid) -> TrellisEvent {
    ev.tick = quantize_nearest_tick(ev.tick, grid);
    ev
}

/// Lock-free Trellis beat-clock and E-H slot phase-lock state shared between UI/scripts and audio.
pub struct AtomicEhClockSync {
    master_tick: AtomicI64,
    master_bpm_bits: AtomicU64,
    slot_grid: [AtomicU8; EH_DECKS],
    slot_phase_lock: [AtomicBool; EH_DECKS],
    pending_trigger_tick: [AtomicI64; EH_DECKS],
    pub quantized_triggers_fired: AtomicU64,
}

impl Default for AtomicEhClockSync {
    fn default() -> Self {
        Self::new()
    }
}

impl AtomicEhClockSync {
    pub fn new() -> Self {
        Self {
            master_tick: AtomicI64::new(0),
            master_bpm_bits: AtomicU64::new(124.0f64.to_bits()),
            slot_grid: [
                AtomicU8::new(QuantGrid::Quarter as u8),
                AtomicU8::new(QuantGrid::Quarter as u8),
                AtomicU8::new(QuantGrid::Eighth as u8),
                AtomicU8::new(QuantGrid::Sixteenth as u8),
            ],
            slot_phase_lock: [
                AtomicBool::new(true),
                AtomicBool::new(true),
                AtomicBool::new(true),
                AtomicBool::new(true),
            ],
            pending_trigger_tick: [
                AtomicI64::new(NO_PENDING_TICK),
                AtomicI64::new(NO_PENDING_TICK),
                AtomicI64::new(NO_PENDING_TICK),
                AtomicI64::new(NO_PENDING_TICK),
            ],
            quantized_triggers_fired: AtomicU64::new(0),
        }
    }

    pub fn publish_master_clock(&self, bpm: f64, beat0: f64) {
        self.master_bpm_bits
            .store(bpm.clamp(20.0, 300.0).to_bits(), Ordering::Relaxed);
        self.master_tick.store(beat_to_tick(beat0).0, Ordering::Relaxed);
    }

    pub fn master_tick(&self) -> BeatTick {
        BeatTick(self.master_tick.load(Ordering::Relaxed))
    }

    pub fn master_bpm(&self) -> f64 {
        f64::from_bits(self.master_bpm_bits.load(Ordering::Relaxed)).clamp(20.0, 300.0)
    }

    pub fn set_slot_quant(&self, slot: usize, grid: QuantGrid, phase_locked: bool) {
        if let (Some(g), Some(p)) = (self.slot_grid.get(slot), self.slot_phase_lock.get(slot)) {
            g.store(grid as u8, Ordering::Relaxed);
            p.store(phase_locked, Ordering::Relaxed);
        }
    }

    pub fn slot_quant(&self, slot: usize) -> (QuantGrid, bool) {
        let grid = self
            .slot_grid
            .get(slot)
            .map(|a| QuantGrid::from_u8(a.load(Ordering::Relaxed)))
            .unwrap_or_default();
        let locked = self
            .slot_phase_lock
            .get(slot)
            .map(|a| a.load(Ordering::Relaxed))
            .unwrap_or(true);
        (grid, locked)
    }

    /// Schedule an E-H slot trigger on the next `grid` boundary from `now`.
    pub fn schedule_quantized_trigger(&self, slot: usize, now: BeatTick, grid: QuantGrid) -> BeatTick {
        let target = quantize_next_tick(now, grid);
        if let Some(cell) = self.pending_trigger_tick.get(slot) {
            cell.store(target.0, Ordering::Relaxed);
        }
        target
    }

    /// Schedule using the latest published master Trellis tick.
    pub fn schedule_from_master(&self, slot: usize, grid: QuantGrid) -> BeatTick {
        self.schedule_quantized_trigger(slot, self.master_tick(), grid)
    }

    pub fn clear_pending_trigger(&self, slot: usize) {
        if let Some(cell) = self.pending_trigger_tick.get(slot) {
            cell.store(NO_PENDING_TICK, Ordering::Relaxed);
        }
    }

    pub fn pending_trigger(&self, slot: usize) -> Option<BeatTick> {
        self.pending_trigger_tick
            .get(slot)
            .map(|c| c.load(Ordering::Relaxed))
            .filter(|&v| v != NO_PENDING_TICK)
            .map(BeatTick)
    }

    pub fn has_pending_trigger(&self, slot: usize) -> bool {
        self.pending_trigger(slot).is_some()
    }

    /// Check if a pending quantized trigger for `slot` lands inside the current audio block.
    ///
    /// Returns `Some(sample_offset)` when due (and clears the pending trigger atomically),
    /// clamping `sample_offset` to `0..frames`. Returns `None` if either nothing is pending
    /// or the target beat tick lies beyond `block_start_beat + block_beats`.
    pub fn consume_due_sample_offset(
        &self,
        slot: usize,
        block_start_beat: f64,
        frames: usize,
        sr: f32,
        bpm: f64,
    ) -> Option<usize> {
        let target_raw = self.pending_trigger_tick.get(slot)?.load(Ordering::Relaxed);
        if target_raw == NO_PENDING_TICK || frames == 0 {
            return None;
        }
        let sr = sr.max(8_000.0) as f64;
        let bps = bpm.max(20.0) / 60.0;
        let block_beats = (frames as f64 / sr) * bps;
        let block_end_beat = block_start_beat + block_beats;
        let target_beat = tick_to_beat(BeatTick(target_raw));
        if target_beat > block_end_beat {
            return None;
        }
        self.pending_trigger_tick[slot].store(NO_PENDING_TICK, Ordering::Relaxed);
        self.quantized_triggers_fired.fetch_add(1, Ordering::Relaxed);
        let beat_offset = (target_beat - block_start_beat).max(0.0);
        let sample_offset = ((beat_offset / bps) * sr).round() as usize;
        Some(sample_offset.min(frames - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_api::trellis::EventShape;

    #[test]
    fn beat_tick_roundtrip_and_grid_quantization() {
        assert_eq!(beat_to_tick(0.0), BeatTick(0));
        assert_eq!(beat_to_tick(1.0), BeatTick(BeatTick::TICKS_PER_BEAT));
        assert_eq!(beat_to_tick(4.0), BeatTick(BeatTick::TICKS_PER_BAR));
        assert!((tick_to_beat(BeatTick(BeatTick::TICKS_PER_BEAT)) - 1.0).abs() < 1e-9);

        // Next grid boundaries
        assert_eq!(quantize_next_tick(BeatTick(960), QuantGrid::Quarter), BeatTick(960));
        assert_eq!(quantize_next_tick(BeatTick(961), QuantGrid::Quarter), BeatTick(1920));
        assert_eq!(quantize_next_tick(BeatTick(100), QuantGrid::Sixteenth), BeatTick(240));
        assert_eq!(quantize_next_tick(BeatTick(1000), QuantGrid::Bar), BeatTick(3840));
        assert_eq!(quantize_next_tick(BeatTick(1000), QuantGrid::Free), BeatTick(1000));

        // Nearest boundary + signed phase error
        assert_eq!(quantize_nearest_tick(BeatTick(1050), QuantGrid::Quarter), BeatTick(960));
        assert_eq!(phase_error_ticks(BeatTick(1050), QuantGrid::Quarter), 90);
        assert_eq!(quantize_nearest_tick(BeatTick(1800), QuantGrid::Quarter), BeatTick(1920));
        assert_eq!(phase_error_ticks(BeatTick(1800), QuantGrid::Quarter), -120);
    }

    #[test]
    fn trellis_event_snaps_to_grid_preserving_payload() {
        let ev = TrellisEvent {
            tick: BeatTick(1190),
            audio_frame_anchor: 48_000,
            value: 0.75,
            shape: EventShape::Linear,
        };
        let q = quantize_trellis_event(ev, QuantGrid::Eighth);
        assert_eq!(q.tick, BeatTick(960));
        assert_eq!(q.audio_frame_anchor, 48_000);
        assert_eq!(q.value, 0.75);
        assert_eq!(q.shape, EventShape::Linear);
    }

    #[test]
    fn atomic_clock_sync_fires_due_triggers_at_sample_offset() {
        let sync = AtomicEhClockSync::new();
        sync.publish_master_clock(120.0, 0.90);
        let scheduled = sync.schedule_from_master(0, QuantGrid::Quarter);
        assert_eq!(scheduled, BeatTick(960)); // beat 1.00

        // Block covering beat [0.90, 0.95] -> not due yet
        assert_eq!(sync.consume_due_sample_offset(0, 0.90, 1200, 48_000.0, 120.0), None);
        assert!(sync.has_pending_trigger(0));

        // Block covering beat [0.98, 1.02267] at 120 BPM (2 beats/sec -> 0.02 beat = 480 samples)
        let off = sync.consume_due_sample_offset(0, 0.98, 1024, 48_000.0, 120.0);
        assert_eq!(off, Some(480));
        assert!(!sync.has_pending_trigger(0));
        assert_eq!(sync.quantized_triggers_fired.load(Ordering::Relaxed), 1);
    }
}
