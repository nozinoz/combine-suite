//! Lock-free multitrack `rtrb` ring pools (record with pre-record retention & playback),
//! per-channel arm masks, lock-free peak meters, and deterministic non-RT linear SRC.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use rtrb::{Consumer, Producer, RingBuffer};

/// Shared lock-free per-channel arm/enable mask.
#[derive(Debug, Clone)]
pub struct ChannelArmMask {
    flags: Arc<Vec<AtomicBool>>,
}

impl ChannelArmMask {
    pub fn new(channels: usize, default_armed: bool) -> Self {
        let mut flags = Vec::with_capacity(channels);
        for _ in 0..channels {
            flags.push(AtomicBool::new(default_armed));
        }
        Self {
            flags: Arc::new(flags),
        }
    }

    #[inline]
    pub fn channels(&self) -> usize {
        self.flags.len()
    }

    #[inline]
    pub fn is_armed(&self, ch: usize) -> bool {
        self.flags
            .get(ch)
            .is_some_and(|f| f.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn set_armed(&self, ch: usize, armed: bool) {
        if let Some(flag) = self.flags.get(ch) {
            flag.store(armed, Ordering::Relaxed);
        }
    }

    /// Set arm states from a 64-bit bitmask (bit `ch` controls channel `ch`).
    pub fn set_bitmask(&self, mask: u64) {
        for (ch, flag) in self.flags.iter().enumerate() {
            let armed = ch < 64 && ((mask >> ch) & 1) != 0;
            flag.store(armed, Ordering::Relaxed);
        }
    }

    /// Read the first 64 channels as a compact bitmask.
    pub fn bitmask(&self) -> u64 {
        let mut mask = 0u64;
        for (ch, flag) in self.flags.iter().take(64).enumerate() {
            if flag.load(Ordering::Relaxed) {
                mask |= 1u64 << ch;
            }
        }
        mask
    }
}

/// Shared lock-free per-channel peak meter tracker (linear amplitude).
#[derive(Debug, Clone)]
pub struct ChannelPeakMeters {
    peaks: Arc<Vec<AtomicU32>>,
}

impl ChannelPeakMeters {
    pub fn new(channels: usize) -> Self {
        let mut peaks = Vec::with_capacity(channels);
        for _ in 0..channels {
            peaks.push(AtomicU32::new(0.0f32.to_bits()));
        }
        Self {
            peaks: Arc::new(peaks),
        }
    }

    #[inline]
    pub fn channels(&self) -> usize {
        self.peaks.len()
    }

    #[inline]
    pub fn observe(&self, ch: usize, sample: f32) {
        let Some(slot) = self.peaks.get(ch) else {
            return;
        };
        let mag = sample.abs();
        if !mag.is_finite() {
            return;
        }
        let mut cur_bits = slot.load(Ordering::Relaxed);
        loop {
            let cur = f32::from_bits(cur_bits);
            if mag <= cur {
                break;
            }
            match slot.compare_exchange_weak(
                cur_bits,
                mag.to_bits(),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => cur_bits = actual,
            }
        }
    }

    #[inline]
    pub fn peak(&self, ch: usize) -> f32 {
        self.peaks
            .get(ch)
            .map(|p| f32::from_bits(p.load(Ordering::Relaxed)))
            .unwrap_or(0.0)
    }

    #[inline]
    pub fn take_peak(&self, ch: usize) -> f32 {
        self.peaks
            .get(ch)
            .map(|p| f32::from_bits(p.swap(0.0f32.to_bits(), Ordering::Relaxed)))
            .unwrap_or(0.0)
    }

    pub fn reset_all(&self) {
        let zero = 0.0f32.to_bits();
        for p in self.peaks.iter() {
            p.store(zero, Ordering::Relaxed);
        }
    }
}

/// Fixed-capacity rolling pre-record circular buffer for a single channel (non-RT worker side).
#[derive(Debug, Clone)]
struct PreRecordRing {
    buf: Vec<f32>,
    write_pos: usize,
    len: usize,
}

impl PreRecordRing {
    fn new(capacity: usize) -> Self {
        Self {
            buf: vec![0.0; capacity],
            write_pos: 0,
            len: 0,
        }
    }

    fn capacity(&self) -> usize {
        self.buf.len()
    }

    fn push_slice(&mut self, src: &[f32]) {
        let cap = self.buf.len();
        if cap == 0 || src.is_empty() {
            return;
        }
        if src.len() >= cap {
            let tail = &src[src.len() - cap..];
            self.buf.copy_from_slice(tail);
            self.write_pos = 0;
            self.len = cap;
            return;
        }
        let first = (cap - self.write_pos).min(src.len());
        self.buf[self.write_pos..self.write_pos + first].copy_from_slice(&src[..first]);
        let rem = src.len() - first;
        if rem > 0 {
            self.buf[..rem].copy_from_slice(&src[first..]);
        }
        self.write_pos = (self.write_pos + src.len()) % cap;
        self.len = (self.len + src.len()).min(cap);
    }

    fn drain_into(&mut self, out: &mut Vec<f32>) -> usize {
        let count = self.len;
        if count == 0 {
            return 0;
        }
        let cap = self.buf.len();
        let start = (self.write_pos + cap - count) % cap;
        let first = (cap - start).min(count);
        out.extend_from_slice(&self.buf[start..start + first]);
        let rem = count - first;
        if rem > 0 {
            out.extend_from_slice(&self.buf[..rem]);
        }
        self.write_pos = 0;
        self.len = 0;
        count
    }
}

/// Real-time audio-thread writer half of [`MultitrackRecordPool`].
pub struct MultitrackRecordWriter {
    producers: Vec<Producer<f32>>,
    arm_mask: ChannelArmMask,
    peaks: ChannelPeakMeters,
    dropped: Arc<Vec<AtomicU64>>,
}

impl MultitrackRecordWriter {
    pub fn channels(&self) -> usize {
        self.producers.len()
    }

    pub fn arm_mask(&self) -> &ChannelArmMask {
        &self.arm_mask
    }

    pub fn peaks(&self) -> &ChannelPeakMeters {
        &self.peaks
    }

    pub fn dropped_samples(&self, ch: usize) -> u64 {
        self.dropped
            .get(ch)
            .map(|d| d.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Push one interleaved multi-channel frame from the RT callback (zero allocations).
    #[inline]
    pub fn push_frame(&mut self, frame: &[f32]) {
        let n = self.producers.len().min(frame.len());
        for ch in 0..n {
            let s = frame[ch];
            self.peaks.observe(ch, s);
            if !self.arm_mask.is_armed(ch) {
                continue;
            }
            if self.producers[ch].push(s).is_err() {
                self.dropped[ch].fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Push a planar slice for a single channel `ch` from the RT callback (zero allocations).
    pub fn push_channel_block(&mut self, ch: usize, samples: &[f32]) -> usize {
        if ch >= self.producers.len() || samples.is_empty() {
            return 0;
        }
        for &s in samples {
            self.peaks.observe(ch, s);
        }
        if !self.arm_mask.is_armed(ch) {
            return 0;
        }
        let prod = &mut self.producers[ch];
        let avail = prod.slots().min(samples.len());
        let mut written = 0usize;
        if avail > 0
            && let Ok(mut chunk) = prod.write_chunk(avail)
        {
            let (first, second) = chunk.as_mut_slices();
            let n1 = first.len();
            first.copy_from_slice(&samples[..n1]);
            let n2 = second.len();
            if n2 > 0 {
                second.copy_from_slice(&samples[n1..n1 + n2]);
            }
            written = n1 + n2;
            chunk.commit_all();
        }
        if written < samples.len() {
            self.dropped[ch].fetch_add((samples.len() - written) as u64, Ordering::Relaxed);
        }
        written
    }
}

/// Non-RT disk/worker reader half of [`MultitrackRecordPool`], including rolling pre-record ring.
pub struct MultitrackRecordReader {
    consumers: Vec<Consumer<f32>>,
    prerecord: Vec<PreRecordRing>,
    arm_mask: ChannelArmMask,
    peaks: ChannelPeakMeters,
    dropped: Arc<Vec<AtomicU64>>,
}

impl MultitrackRecordReader {
    pub fn channels(&self) -> usize {
        self.consumers.len()
    }

    pub fn pre_record_frames(&self) -> usize {
        self.prerecord.first().map_or(0, PreRecordRing::capacity)
    }

    pub fn prerecord_len(&self, ch: usize) -> usize {
        self.prerecord.get(ch).map_or(0, |r| r.len)
    }

    pub fn arm_mask(&self) -> &ChannelArmMask {
        &self.arm_mask
    }

    pub fn peaks(&self) -> &ChannelPeakMeters {
        &self.peaks
    }

    pub fn dropped_samples(&self, ch: usize) -> u64 {
        self.dropped
            .get(ch)
            .map(|d| d.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Drain all currently queued `rtrb` samples across every channel into the rolling pre-record
    /// circular buffers, retaining only the most recent `pre_record_frames` per channel.
    pub fn drain_to_prerecord(&mut self) -> usize {
        let mut total = 0usize;
        for (ch, rx) in self.consumers.iter_mut().enumerate() {
            let avail = rx.slots();
            if avail == 0 {
                continue;
            }
            if let Ok(chunk) = rx.read_chunk(avail) {
                let (first, second) = chunk.as_slices();
                self.prerecord[ch].push_slice(first);
                self.prerecord[ch].push_slice(second);
                let n = first.len() + second.len();
                chunk.commit_all();
                total += n;
            }
        }
        total
    }

    /// Flush retained pre-record frames for channel `ch` in chronological order into `out`.
    pub fn take_prerecord(&mut self, ch: usize, out: &mut Vec<f32>) -> usize {
        self.prerecord
            .get_mut(ch)
            .map_or(0, |ring| ring.drain_into(out))
    }

    /// Non-RT bulk drain of channel `ch` directly from the lock-free `rtrb` into `dst`.
    pub fn drain_channel(&mut self, ch: usize, dst: &mut [f32]) -> usize {
        let Some(rx) = self.consumers.get_mut(ch) else {
            return 0;
        };
        let to_read = rx.slots().min(dst.len());
        if to_read == 0 {
            return 0;
        }
        if let Ok(chunk) = rx.read_chunk(to_read) {
            let (first, second) = chunk.as_slices();
            let n1 = first.len();
            dst[..n1].copy_from_slice(first);
            let n2 = second.len();
            if n2 > 0 {
                dst[n1..n1 + n2].copy_from_slice(second);
            }
            chunk.commit_all();
            n1 + n2
        } else {
            0
        }
    }
}

/// Multi-channel lock-free recording ring pool with configurable pre-record retention,
/// per-channel arm mask, and peak meter tracking.
pub struct MultitrackRecordPool {
    capacity_frames: usize,
    writer: MultitrackRecordWriter,
    reader: MultitrackRecordReader,
}

impl MultitrackRecordPool {
    /// Create a pool for `channels` tracks, each with `capacity_frames` `rtrb` slots and
    /// `pre_record_frames` rolling pre-record retention.
    pub fn new(channels: usize, capacity_frames: usize, pre_record_frames: usize) -> Self {
        let cap = capacity_frames.max(16);
        let mut producers = Vec::with_capacity(channels);
        let mut consumers = Vec::with_capacity(channels);
        let mut prerecord = Vec::with_capacity(channels);
        let mut dropped = Vec::with_capacity(channels);
        for _ in 0..channels {
            let (tx, rx) = RingBuffer::new(cap);
            producers.push(tx);
            consumers.push(rx);
            prerecord.push(PreRecordRing::new(pre_record_frames));
            dropped.push(AtomicU64::new(0));
        }
        let arm_mask = ChannelArmMask::new(channels, true);
        let peaks = ChannelPeakMeters::new(channels);
        let dropped = Arc::new(dropped);
        Self {
            capacity_frames: cap,
            writer: MultitrackRecordWriter {
                producers,
                arm_mask: arm_mask.clone(),
                peaks: peaks.clone(),
                dropped: Arc::clone(&dropped),
            },
            reader: MultitrackRecordReader {
                consumers,
                prerecord,
                arm_mask,
                peaks,
                dropped,
            },
        }
    }

    /// Convenience constructor using sample rate and durations in seconds (e.g. 10s pre-record).
    pub fn with_seconds(
        channels: usize,
        sample_rate: u32,
        ring_secs: f32,
        pre_record_secs: f32,
    ) -> Self {
        let sr = sample_rate.max(1) as f64;
        let cap = (sr * ring_secs.max(0.1) as f64).round() as usize;
        let pre = (sr * pre_record_secs.max(0.0) as f64).round() as usize;
        Self::new(channels, cap, pre)
    }

    /// Split into RT writer and non-RT worker reader halves.
    pub fn split(self) -> (MultitrackRecordWriter, MultitrackRecordReader) {
        (self.writer, self.reader)
    }

    pub fn channels(&self) -> usize {
        self.writer.channels()
    }

    pub fn capacity_frames(&self) -> usize {
        self.capacity_frames
    }

    pub fn pre_record_frames(&self) -> usize {
        self.reader.pre_record_frames()
    }

    pub fn set_channel_armed(&self, ch: usize, armed: bool) {
        self.writer.arm_mask().set_armed(ch, armed);
    }

    pub fn is_channel_armed(&self, ch: usize) -> bool {
        self.writer.arm_mask().is_armed(ch)
    }

    pub fn set_arm_bitmask(&self, mask: u64) {
        self.writer.arm_mask().set_bitmask(mask);
    }

    pub fn peak(&self, ch: usize) -> f32 {
        self.writer.peaks().peak(ch)
    }

    pub fn take_peak(&self, ch: usize) -> f32 {
        self.writer.peaks().take_peak(ch)
    }

    pub fn push_frame(&mut self, frame: &[f32]) {
        self.writer.push_frame(frame);
    }

    pub fn push_channel_block(&mut self, ch: usize, samples: &[f32]) -> usize {
        self.writer.push_channel_block(ch, samples)
    }

    pub fn drain_to_prerecord(&mut self) -> usize {
        self.reader.drain_to_prerecord()
    }

    pub fn take_prerecord(&mut self, ch: usize, out: &mut Vec<f32>) -> usize {
        self.reader.take_prerecord(ch, out)
    }

    pub fn prerecord_len(&self, ch: usize) -> usize {
        self.reader.prerecord_len(ch)
    }

    pub fn drain_channel(&mut self, ch: usize, dst: &mut [f32]) -> usize {
        self.reader.drain_channel(ch, dst)
    }
}

/// Non-RT worker writer half of [`MultitrackPlaybackPool`].
pub struct MultitrackPlaybackWriter {
    producers: Vec<Producer<f32>>,
    arm_mask: ChannelArmMask,
    peaks: ChannelPeakMeters,
    underruns: Arc<Vec<AtomicU64>>,
}

impl MultitrackPlaybackWriter {
    pub fn channels(&self) -> usize {
        self.producers.len()
    }

    pub fn arm_mask(&self) -> &ChannelArmMask {
        &self.arm_mask
    }

    pub fn peaks(&self) -> &ChannelPeakMeters {
        &self.peaks
    }

    pub fn underruns(&self, ch: usize) -> u64 {
        self.underruns
            .get(ch)
            .map(|u| u.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Fill channel `ch` from a non-RT worker slice into the lock-free `rtrb` ring.
    pub fn fill_channel(&mut self, ch: usize, src: &[f32]) -> usize {
        let Some(prod) = self.producers.get_mut(ch) else {
            return 0;
        };
        let to_write = prod.slots().min(src.len());
        if to_write == 0 {
            return 0;
        }
        if let Ok(mut chunk) = prod.write_chunk(to_write) {
            let (first, second) = chunk.as_mut_slices();
            let n1 = first.len();
            first.copy_from_slice(&src[..n1]);
            let n2 = second.len();
            if n2 > 0 {
                second.copy_from_slice(&src[n1..n1 + n2]);
            }
            chunk.commit_all();
            n1 + n2
        } else {
            0
        }
    }
}

/// Real-time audio-thread reader half of [`MultitrackPlaybackPool`].
pub struct MultitrackPlaybackReader {
    consumers: Vec<Consumer<f32>>,
    arm_mask: ChannelArmMask,
    peaks: ChannelPeakMeters,
    underruns: Arc<Vec<AtomicU64>>,
}

impl MultitrackPlaybackReader {
    pub fn channels(&self) -> usize {
        self.consumers.len()
    }

    pub fn arm_mask(&self) -> &ChannelArmMask {
        &self.arm_mask
    }

    pub fn peaks(&self) -> &ChannelPeakMeters {
        &self.peaks
    }

    pub fn underruns(&self, ch: usize) -> u64 {
        self.underruns
            .get(ch)
            .map(|u| u.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Pop one interleaved multi-channel frame on the RT audio thread (zero allocations).
    /// Unarmed or underrun channels output `0.0`.
    #[inline]
    pub fn pop_frame(&mut self, out: &mut [f32]) {
        let n = self.consumers.len().min(out.len());
        for ch in 0..n {
            if !self.arm_mask.is_armed(ch) {
                let _ = self.consumers[ch].pop();
                out[ch] = 0.0;
                continue;
            }
            match self.consumers[ch].pop() {
                Ok(s) => {
                    self.peaks.observe(ch, s);
                    out[ch] = s;
                }
                Err(_) => {
                    self.underruns[ch].fetch_add(1, Ordering::Relaxed);
                    out[ch] = 0.0;
                }
            }
        }
    }

    /// Pop a planar block for channel `ch` on the RT audio thread (zero allocations).
    /// Remaining samples on underrun are zero-filled. Returns count of samples read from the ring.
    pub fn pop_channel_block(&mut self, ch: usize, out: &mut [f32]) -> usize {
        if ch >= self.consumers.len() || out.is_empty() {
            return 0;
        }
        let rx = &mut self.consumers[ch];
        let avail = rx.slots().min(out.len());
        let mut read = 0usize;
        if avail > 0
            && let Ok(chunk) = rx.read_chunk(avail)
        {
            let (first, second) = chunk.as_slices();
            let n1 = first.len();
            out[..n1].copy_from_slice(first);
            let n2 = second.len();
            if n2 > 0 {
                out[n1..n1 + n2].copy_from_slice(second);
            }
            read = n1 + n2;
            chunk.commit_all();
        }
        if !self.arm_mask.is_armed(ch) {
            out.fill(0.0);
            return read;
        }
        if read < out.len() {
            out[read..].fill(0.0);
            self.underruns[ch].fetch_add((out.len() - read) as u64, Ordering::Relaxed);
        }
        for &s in &out[..read] {
            self.peaks.observe(ch, s);
        }
        read
    }
}

/// Multi-channel lock-free playback ring pool with per-channel arm/enable mask and peak metering.
pub struct MultitrackPlaybackPool {
    capacity_frames: usize,
    writer: MultitrackPlaybackWriter,
    reader: MultitrackPlaybackReader,
}

impl MultitrackPlaybackPool {
    pub fn new(channels: usize, capacity_frames: usize) -> Self {
        let cap = capacity_frames.max(16);
        let mut producers = Vec::with_capacity(channels);
        let mut consumers = Vec::with_capacity(channels);
        let mut underruns = Vec::with_capacity(channels);
        for _ in 0..channels {
            let (tx, rx) = RingBuffer::new(cap);
            producers.push(tx);
            consumers.push(rx);
            underruns.push(AtomicU64::new(0));
        }
        let arm_mask = ChannelArmMask::new(channels, true);
        let peaks = ChannelPeakMeters::new(channels);
        let underruns = Arc::new(underruns);
        Self {
            capacity_frames: cap,
            writer: MultitrackPlaybackWriter {
                producers,
                arm_mask: arm_mask.clone(),
                peaks: peaks.clone(),
                underruns: Arc::clone(&underruns),
            },
            reader: MultitrackPlaybackReader {
                consumers,
                arm_mask,
                peaks,
                underruns,
            },
        }
    }

    pub fn split(self) -> (MultitrackPlaybackWriter, MultitrackPlaybackReader) {
        (self.writer, self.reader)
    }

    pub fn channels(&self) -> usize {
        self.writer.channels()
    }

    pub fn capacity_frames(&self) -> usize {
        self.capacity_frames
    }

    pub fn set_channel_armed(&self, ch: usize, armed: bool) {
        self.writer.arm_mask().set_armed(ch, armed);
    }

    pub fn is_channel_armed(&self, ch: usize) -> bool {
        self.writer.arm_mask().is_armed(ch)
    }

    pub fn peak(&self, ch: usize) -> f32 {
        self.writer.peaks().peak(ch)
    }

    pub fn fill_channel(&mut self, ch: usize, src: &[f32]) -> usize {
        self.writer.fill_channel(ch, src)
    }

    pub fn pop_frame(&mut self, out: &mut [f32]) {
        self.reader.pop_frame(out);
    }

    pub fn pop_channel_block(&mut self, ch: usize, out: &mut [f32]) -> usize {
        self.reader.pop_channel_block(ch, out)
    }
}

/// Deterministic linear-interpolation sample-rate converter for non-RT worker boundaries
/// (e.g. `96_000 -> 48_000` Hz or `44_100 -> 48_000` Hz).
#[derive(Debug, Clone)]
pub struct LinearSrc {
    in_rate: u32,
    out_rate: u32,
    step: f64,
    phase: f64,
    last_sample: f32,
    initialized: bool,
}

impl LinearSrc {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let ir = in_rate.max(1);
        let or = out_rate.max(1);
        Self {
            in_rate: ir,
            out_rate: or,
            step: ir as f64 / or as f64,
            phase: 0.0,
            last_sample: 0.0,
            initialized: false,
        }
    }

    pub const fn in_rate(&self) -> u32 {
        self.in_rate
    }

    pub const fn out_rate(&self) -> u32 {
        self.out_rate
    }

    pub const fn ratio(&self) -> f64 {
        self.step
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.last_sample = 0.0;
        self.initialized = false;
    }

    /// Resample `input` into `output` without allocation.
    /// Returns `(consumed_input_samples, written_output_samples)`.
    pub fn process_into(&mut self, input: &[f32], output: &mut [f32]) -> (usize, usize) {
        if input.is_empty() || output.is_empty() {
            return (0, 0);
        }
        if !self.initialized {
            self.last_sample = input[0];
            self.phase = 0.0;
            self.initialized = true;
        }
        let len = input.len();
        let max_phase = (len - 1) as f64;
        let mut written = 0usize;

        while written < output.len() {
            if self.phase > max_phase + 1e-12 {
                break;
            }
            let idx = self.phase.floor() as isize;
            let sample = if idx < 0 {
                let frac = (self.phase + 1.0).clamp(0.0, 1.0) as f32;
                self.last_sample + (input[0] - self.last_sample) * frac
            } else {
                let u = idx as usize;
                let frac = (self.phase - idx as f64).clamp(0.0, 1.0) as f32;
                if u + 1 < len {
                    input[u] + (input[u + 1] - input[u]) * frac
                } else {
                    input[len - 1]
                }
            };
            output[written] = sample;
            written += 1;
            self.phase += self.step;
        }

        let consumed = if self.phase > max_phase + 1e-12 {
            len
        } else {
            (self.phase.floor().max(0.0) as usize).min(len)
        };
        if consumed > 0 {
            self.last_sample = input[consumed - 1];
            self.phase -= consumed as f64;
        }
        (consumed, written)
    }

    /// Convenience non-RT helper that resamples the full `input` slice and appends to `output`.
    pub fn process_vec(&mut self, input: &[f32], output: &mut Vec<f32>) -> usize {
        if input.is_empty() {
            return 0;
        }
        let est = ((input.len() as f64 / self.step).ceil() as usize) + 4;
        let mut scratch = vec![0.0f32; est];
        let mut offset = 0usize;
        let mut total_written = 0usize;
        while offset < input.len() {
            let (consumed, written) = self.process_into(&input[offset..], &mut scratch);
            output.extend_from_slice(&scratch[..written]);
            total_written += written;
            if consumed == 0 && written == 0 {
                break;
            }
            offset += consumed;
        }
        total_written
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_pool_transfers_channels_tracks_arm_and_peaks() {
        let mut pool = MultitrackRecordPool::new(4, 1024, 128);
        pool.set_channel_armed(1, false);
        assert!(pool.is_channel_armed(0));
        assert!(!pool.is_channel_armed(1));

        for i in 0..64 {
            let v = (i as f32 + 1.0) * 0.01;
            pool.push_frame(&[v, 0.9, -v, 0.25]);
        }

        assert!((pool.peak(0) - 0.64).abs() < 1e-5);
        assert!((pool.peak(1) - 0.90).abs() < 1e-5);

        let mut ch0 = [0.0f32; 64];
        let mut ch1 = [0.0f32; 64];
        let mut ch2 = [0.0f32; 64];
        assert_eq!(pool.drain_channel(0, &mut ch0), 64);
        assert_eq!(pool.drain_channel(1, &mut ch1), 0); // disarmed -> skipped
        assert_eq!(pool.drain_channel(2, &mut ch2), 64);
        assert!((ch0[63] - 0.64).abs() < 1e-6);
        assert!((ch2[63] + 0.64).abs() < 1e-6);
    }

    #[test]
    fn record_pool_prerecord_retains_latest_window() {
        // 10s @ 48kHz capacity helper check:
        let ten_sec = MultitrackRecordPool::with_seconds(2, 48_000, 12.0, 10.0);
        assert_eq!(ten_sec.pre_record_frames(), 480_000);
        assert_eq!(ten_sec.capacity_frames(), 576_000);

        // Small deterministic retention test (cap=256, pre-record=16).
        let (mut tx, mut rx) = MultitrackRecordPool::new(1, 256, 16).split();
        let samples: Vec<f32> = (0..40).map(|i| i as f32).collect();
        assert_eq!(tx.push_channel_block(0, &samples), 40);
        assert_eq!(rx.drain_to_prerecord(), 40);
        assert_eq!(rx.prerecord_len(0), 16);

        let mut flushed = Vec::new();
        assert_eq!(rx.take_prerecord(0, &mut flushed), 16);
        assert_eq!(flushed.len(), 16);
        let expected: Vec<f32> = (24..40).map(|i| i as f32).collect();
        assert_eq!(flushed, expected);
        assert_eq!(rx.prerecord_len(0), 0);
    }

    #[test]
    fn playback_pool_fills_and_detects_underrun() {
        let (mut writer, mut reader) = MultitrackPlaybackPool::new(2, 128).split();
        let src = [0.1f32, 0.2, 0.3, 0.4];
        assert_eq!(writer.fill_channel(0, &src), 4);
        assert_eq!(writer.fill_channel(1, &[-0.5, -0.25]), 2);

        let mut out0 = [9.0f32; 6];
        let read0 = reader.pop_channel_block(0, &mut out0);
        assert_eq!(read0, 4);
        assert_eq!(&out0[..4], &src);
        assert_eq!(&out0[4..], &[0.0, 0.0]);
        assert_eq!(reader.underruns(0), 2);
    }

    #[test]
    fn linear_src_96k_to_48k_and_chunk_continuity() {
        let mut src = LinearSrc::new(96_000, 48_000);
        assert!((src.ratio() - 2.0).abs() < 1e-12);

        let input: Vec<f32> = (0..100).map(|i| i as f32 * 0.01).collect();
        let mut whole = Vec::new();
        src.process_vec(&input, &mut whole);
        assert_eq!(whole.len(), 50);
        for (i, &v) in whole.iter().enumerate() {
            let expected = (i * 2) as f32 * 0.01;
            assert!((v - expected).abs() < 1e-6, "idx {i}: {v} vs {expected}");
        }

        // Verify chunked processing matches single-shot across odd chunk split.
        src.reset();
        let mut chunked = Vec::new();
        src.process_vec(&input[..37], &mut chunked);
        src.process_vec(&input[37..], &mut chunked);
        assert_eq!(chunked, whole);
    }
}
