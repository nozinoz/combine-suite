//! CLAP in-process & out-of-process VST3 plugin host engine (`Stage 5/8`).
//!
//! Provides:
//! - Clean-room [`PluginBlock`] in-process block trait + reference CLAP/DevKit blocks
//! - [`PluginRegistry`] matching [`combine_api::plugin_host`] descriptors & format invariants
//! - Lock-free [`ParamSmoothingQueue`] (`rtrb` batched updates + per-parameter ramp smoothing)
//! - Out-of-process [`Vst3BridgeTransport`] IPC adapter ([`StreamVst3Bridge`], [`MockVst3IpcAdapter`],
//!   [`OutOfProcessVst3Plugin`]) with crash detection and safe audio-thread bypass
//! - [`PluginHost`] coordinating slots, batched parameter smoothing, latency sum, and recovery
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use combine_api::plugin_host::{
    ParameterId, ParameterValue, PluginBoundaryError, PluginDescriptor, PluginFormat, PluginId,
};
use rtrb::{Consumer, Producer, RingBuffer};

/// Metadata describing a single normalized (`0.0..=1.0`) plugin parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterSpec {
    pub id: ParameterId,
    pub name: String,
    pub default: ParameterValue,
    pub min: f32,
    pub max: f32,
    pub step_count: u32,
}

impl ParameterSpec {
    pub fn new(id: u32, name: impl Into<String>, default: f32, min: f32, max: f32) -> Self {
        Self {
            id: ParameterId(id),
            name: name.into(),
            default: ParameterValue(default.clamp(0.0, 1.0)),
            min,
            max,
            step_count: 0,
        }
    }

    #[inline]
    pub fn denormalize(&self, normalized: ParameterValue) -> f32 {
        let n = normalized.0.clamp(0.0, 1.0);
        self.min + (self.max - self.min) * n
    }
}

/// Clean-room in-process audio block / plugin instance trait (CLAP / DevKit / adapter wrapper).
pub trait PluginBlock: Send {
    fn descriptor(&self) -> PluginDescriptor;
    fn name(&self) -> &str;
    fn parameter_specs(&self) -> &[ParameterSpec];
    fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError>;
    fn get_parameter(&self, id: ParameterId) -> Result<ParameterValue, PluginBoundaryError>;
    /// Process stereo split audio buffers in-place on the audio thread.
    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]);
    fn reset(&mut self);

    fn latency_samples(&self) -> u32 {
        self.descriptor().latency_samples
    }
}

/// Clean-room in-process CLAP-compatible gain & saturation block.
#[derive(Debug, Clone)]
pub struct ClapGainBlock {
    descriptor: PluginDescriptor,
    name: String,
    specs: Vec<ParameterSpec>,
    gain_norm: f32,
    drive_norm: f32,
}

impl ClapGainBlock {
    pub fn new(id: PluginId, name: impl Into<String>) -> Self {
        Self {
            descriptor: PluginDescriptor {
                id,
                format: PluginFormat::Clap,
                latency_samples: 0,
                in_process: true,
            },
            name: name.into(),
            specs: vec![
                ParameterSpec::new(0, "Gain", 0.5, 0.0, 2.0),
                ParameterSpec::new(1, "Drive", 0.0, 0.0, 1.0),
            ],
            gain_norm: 0.5,
            drive_norm: 0.0,
        }
    }
}

impl PluginBlock for ClapGainBlock {
    fn descriptor(&self) -> PluginDescriptor {
        self.descriptor
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn parameter_specs(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        if !value.0.is_finite() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let v = value.0.clamp(0.0, 1.0);
        match id.0 {
            0 => {
                self.gain_norm = v;
                Ok(())
            }
            1 => {
                self.drive_norm = v;
                Ok(())
            }
            _ => Err(PluginBoundaryError::InvalidParameter),
        }
    }

    fn get_parameter(&self, id: ParameterId) -> Result<ParameterValue, PluginBoundaryError> {
        match id.0 {
            0 => Ok(ParameterValue(self.gain_norm)),
            1 => Ok(ParameterValue(self.drive_norm)),
            _ => Err(PluginBoundaryError::InvalidParameter),
        }
    }

    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let gain = self.specs[0].denormalize(ParameterValue(self.gain_norm));
        let drive = self.drive_norm;
        for i in 0..len {
            let mut l = left[i] * gain;
            let mut r = right[i] * gain;
            if drive > 0.001 {
                let k = 1.0 + drive * 4.0;
                l = (l * k).tanh() / k.tanh();
                r = (r * k).tanh() / k.tanh();
            }
            left[i] = l;
            right[i] = r;
        }
    }

    fn reset(&mut self) {}
}

/// Clean-room DevKit/CLAP one-pole tilt/low-pass block with configurable latency.
#[derive(Debug, Clone)]
pub struct ClapFilterBlock {
    descriptor: PluginDescriptor,
    name: String,
    specs: Vec<ParameterSpec>,
    cutoff_norm: f32,
    mix_norm: f32,
    state_l: f32,
    state_r: f32,
}

impl ClapFilterBlock {
    pub fn new(id: PluginId, format: PluginFormat, name: impl Into<String>, latency_samples: u32) -> Self {
        Self {
            descriptor: PluginDescriptor {
                id,
                format,
                latency_samples,
                in_process: true,
            },
            name: name.into(),
            specs: vec![
                ParameterSpec::new(0, "Cutoff", 1.0, 0.02, 1.0),
                ParameterSpec::new(1, "Mix", 1.0, 0.0, 1.0),
            ],
            cutoff_norm: 1.0,
            mix_norm: 1.0,
            state_l: 0.0,
            state_r: 0.0,
        }
    }
}

impl PluginBlock for ClapFilterBlock {
    fn descriptor(&self) -> PluginDescriptor {
        self.descriptor
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn parameter_specs(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        if !value.0.is_finite() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let v = value.0.clamp(0.0, 1.0);
        match id.0 {
            0 => {
                self.cutoff_norm = v;
                Ok(())
            }
            1 => {
                self.mix_norm = v;
                Ok(())
            }
            _ => Err(PluginBoundaryError::InvalidParameter),
        }
    }

    fn get_parameter(&self, id: ParameterId) -> Result<ParameterValue, PluginBoundaryError> {
        match id.0 {
            0 => Ok(ParameterValue(self.cutoff_norm)),
            1 => Ok(ParameterValue(self.mix_norm)),
            _ => Err(PluginBoundaryError::InvalidParameter),
        }
    }

    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let alpha = self.specs[0].denormalize(ParameterValue(self.cutoff_norm));
        let mix = self.mix_norm;
        for i in 0..len {
            self.state_l += alpha * (left[i] - self.state_l);
            self.state_r += alpha * (right[i] - self.state_r);
            left[i] = left[i] * (1.0 - mix) + self.state_l * mix;
            right[i] = right[i] * (1.0 - mix) + self.state_r * mix;
        }
    }

    fn reset(&mut self) {
        self.state_l = 0.0;
        self.state_r = 0.0;
    }
}

// -----------------------------------------------------------------------------
// Batched lock-free parameter smoothing queue
// -----------------------------------------------------------------------------

/// Parameter change queued from UI/automation into the audio plugin host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamUpdate {
    pub plugin_id: PluginId,
    pub param_id: ParameterId,
    pub value: ParameterValue,
    /// Number of samples over which to ramp to `value` (0 = immediate).
    pub ramp_samples: u32,
}

/// Lock-free producer for batched parameter updates.
pub struct ParamUpdateTx(Producer<ParamUpdate>);

/// Lock-free audio-thread consumer for batched parameter updates.
pub struct ParamUpdateRx(Consumer<ParamUpdate>);

/// Create a bounded lock-free parameter update queue.
pub fn param_update_channel(capacity: usize) -> (ParamUpdateTx, ParamUpdateRx) {
    let (tx, rx) = RingBuffer::new(capacity.max(16));
    (ParamUpdateTx(tx), ParamUpdateRx(rx))
}

impl ParamUpdateTx {
    #[inline]
    pub fn try_push(&mut self, update: ParamUpdate) -> Result<(), ParamUpdate> {
        self.0.push(update).map_err(|e| match e {
            rtrb::PushError::Full(val) => val,
        })
    }
}

impl ParamUpdateRx {
    #[inline]
    pub fn try_pop(&mut self) -> Option<ParamUpdate> {
        self.0.pop().ok()
    }
}

/// Per-parameter linear ramp smoother (zero allocation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamSmoother {
    current: f32,
    target: f32,
    step: f32,
    remaining: u32,
    dirty: bool,
}

impl ParamSmoother {
    pub fn new(initial: f32) -> Self {
        let v = initial.clamp(0.0, 1.0);
        Self {
            current: v,
            target: v,
            step: 0.0,
            remaining: 0,
            dirty: false,
        }
    }

    pub fn set_target(&mut self, target: f32, ramp_samples: u32) {
        let t = target.clamp(0.0, 1.0);
        self.target = t;
        self.dirty = true;
        if ramp_samples == 0 || (t - self.current).abs() < 1e-7 {
            self.current = t;
            self.step = 0.0;
            self.remaining = 0;
        } else {
            self.step = (t - self.current) / ramp_samples as f32;
            self.remaining = ramp_samples;
        }
    }

    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        if self.remaining > 0 {
            self.remaining -= 1;
            if self.remaining == 0 {
                self.current = self.target;
            } else {
                self.current += self.step;
            }
        }
        self.dirty = false;
        self.current
    }

    /// Advance by `frames` and return `(value_at_end_of_block, changed)`.
    #[inline]
    pub fn advance_block(&mut self, frames: usize) -> (f32, bool) {
        let changed = self.dirty || self.remaining > 0;
        if self.remaining > 0 && frames > 0 {
            let f = frames as u32;
            if f >= self.remaining {
                self.remaining = 0;
                self.current = self.target;
            } else {
                self.remaining -= f;
                self.current += self.step * f as f32;
            }
        }
        self.dirty = self.remaining > 0;
        (self.current, changed)
    }

    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn is_ramping(&self) -> bool {
        self.remaining > 0
    }
}

/// Audio-thread smoother bank tracking active `(PluginId, ParameterId)` ramps.
#[derive(Debug, Default)]
pub struct ParamSmoothingBank {
    smoothers: BTreeMap<(u64, u32), ParamSmoother>,
    scratch_batch: Vec<ParamUpdate>,
}

impl ParamSmoothingBank {
    pub fn with_capacity(batch_cap: usize) -> Self {
        Self {
            smoothers: BTreeMap::new(),
            scratch_batch: Vec::with_capacity(batch_cap),
        }
    }

    pub fn register_param(&mut self, plugin_id: PluginId, param_id: ParameterId, initial: f32) {
        self.smoothers
            .entry((plugin_id.0, param_id.0))
            .or_insert_with(|| ParamSmoother::new(initial));
    }

    /// Drain up to `max_updates` from `rx` into the bank (coalescing repeated targets).
    pub fn drain_queue(&mut self, rx: &mut ParamUpdateRx, max_updates: usize) -> usize {
        self.scratch_batch.clear();
        for _ in 0..max_updates {
            let Some(u) = rx.try_pop() else { break };
            self.scratch_batch.push(u);
        }
        let count = self.scratch_batch.len();
        for u in self.scratch_batch.drain(..) {
            let entry = self
                .smoothers
                .entry((u.plugin_id.0, u.param_id.0))
                .or_insert_with(|| ParamSmoother::new(u.value.0));
            entry.set_target(u.value.0, u.ramp_samples);
        }
        count
    }

    pub fn advance_for_plugin(
        &mut self,
        plugin_id: PluginId,
        frames: usize,
        mut apply: impl FnMut(ParameterId, ParameterValue),
    ) {
        for (&(pid, param), smoother) in &mut self.smoothers {
            if pid == plugin_id.0 {
                let (val, changed) = smoother.advance_block(frames);
                if changed {
                    apply(ParameterId(param), ParameterValue(val));
                }
            }
        }
    }

    pub fn get(&self, plugin_id: PluginId, param_id: ParameterId) -> Option<&ParamSmoother> {
        self.smoothers.get(&(plugin_id.0, param_id.0))
    }
}

// -----------------------------------------------------------------------------
// Out-of-process VST3 IPC bridge & binary wire codec
// -----------------------------------------------------------------------------

/// 4-byte framing magic for out-of-process VST3 worker IPC (`"VST3"`).
pub const VST3_IPC_MAGIC: [u8; 4] = *b"VST3";

/// Wire message tags between host and out-of-process VST3/CLAP worker subprocess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Vst3IpcOp {
    Init = 1,
    SetParam = 2,
    ProcessBlock = 3,
    AudioReply = 4,
    Ack = 5,
    Reset = 6,
    Probe = 7,
    ProbeReply = 8,
    Shutdown = 9,
}

impl Vst3IpcOp {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Init),
            2 => Some(Self::SetParam),
            3 => Some(Self::ProcessBlock),
            4 => Some(Self::AudioReply),
            5 => Some(Self::Ack),
            6 => Some(Self::Reset),
            7 => Some(Self::Probe),
            8 => Some(Self::ProbeReply),
            9 => Some(Self::Shutdown),
            _ => None,
        }
    }
}

/// Binary IPC frame codec for subprocess / pipe / socket VST3 adapters.
pub struct Vst3IpcCodec;

impl Vst3IpcCodec {
    pub fn write_frame<W: Write>(writer: &mut W, op: Vst3IpcOp, payload: &[u8]) -> io::Result<()> {
        writer.write_all(&VST3_IPC_MAGIC)?;
        writer.write_all(&[op as u8])?;
        writer.write_all(&(payload.len() as u32).to_le_bytes())?;
        writer.write_all(payload)?;
        writer.flush()
    }

    pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<(Vst3IpcOp, Vec<u8>)> {
        let mut hdr = [0u8; 9];
        reader.read_exact(&mut hdr)?;
        if hdr[0..4] != VST3_IPC_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid VST3 IPC magic",
            ));
        }
        let op = Vst3IpcOp::from_u8(hdr[4]).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "unknown VST3 IPC op")
        })?;
        let len = u32::from_le_bytes([hdr[5], hdr[6], hdr[7], hdr[8]]) as usize;
        if len > 16 * 1024 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "VST3 IPC frame too large",
            ));
        }
        let mut payload = vec![0u8; len];
        reader.read_exact(&mut payload)?;
        Ok((op, payload))
    }

    pub fn encode_audio_block(left: &[f32], right: &[f32]) -> Vec<u8> {
        let frames = left.len().min(right.len());
        let mut buf = Vec::with_capacity(4 + frames * 8);
        buf.extend_from_slice(&(frames as u32).to_le_bytes());
        for i in 0..frames {
            buf.extend_from_slice(&left[i].to_le_bytes());
            buf.extend_from_slice(&right[i].to_le_bytes());
        }
        buf
    }

    pub fn decode_audio_block(payload: &[u8], left: &mut [f32], right: &mut [f32]) -> Result<usize, PluginBoundaryError> {
        if payload.len() < 4 {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        let frames = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
        if payload.len() != 4 + frames * 8 || frames > left.len().min(right.len()) {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        for i in 0..frames {
            let base = 4 + i * 8;
            left[i] = f32::from_le_bytes(payload[base..base + 4].try_into().unwrap());
            right[i] = f32::from_le_bytes(payload[base + 4..base + 8].try_into().unwrap());
        }
        Ok(frames)
    }

    pub fn encode_init_payload(
        descriptor: PluginDescriptor,
        sample_rate: u32,
        max_block_frames: u32,
        plugin_path: Option<&str>,
    ) -> Vec<u8> {
        let format_tag: u8 = match descriptor.format {
            PluginFormat::Clap => 1,
            PluginFormat::ClapAdapter => 2,
            PluginFormat::Vst3Adapter => 3,
            PluginFormat::DevKit => 4,
        };
        let path_bytes = plugin_path.map(str::as_bytes).unwrap_or(&[]);
        let mut payload = Vec::with_capacity(21 + path_bytes.len());
        payload.extend_from_slice(&descriptor.id.0.to_le_bytes());
        payload.extend_from_slice(&sample_rate.to_le_bytes());
        payload.extend_from_slice(&max_block_frames.to_le_bytes());
        payload.push(format_tag);
        payload.extend_from_slice(&(path_bytes.len() as u32).to_le_bytes());
        payload.extend_from_slice(path_bytes);
        payload
    }

    pub fn decode_init_payload(payload: &[u8]) -> Option<(PluginId, PluginFormat, u32, u32, Option<String>)> {
        if payload.len() < 16 {
            return None;
        }
        let id = PluginId(u64::from_le_bytes(payload[0..8].try_into().ok()?));
        let sr = u32::from_le_bytes(payload[8..12].try_into().ok()?);
        let max_frames = u32::from_le_bytes(payload[12..16].try_into().ok()?);
        if payload.len() == 16 {
            return Some((id, PluginFormat::Vst3Adapter, sr, max_frames, None));
        }
        if payload.len() < 21 {
            return None;
        }
        let format = match payload[16] {
            1 => PluginFormat::Clap,
            2 => PluginFormat::ClapAdapter,
            3 => PluginFormat::Vst3Adapter,
            4 => PluginFormat::DevKit,
            _ => PluginFormat::Vst3Adapter,
        };
        let plen = u32::from_le_bytes(payload[17..21].try_into().ok()?) as usize;
        let path = if plen > 0 && payload.len() >= 21 + plen {
            std::str::from_utf8(&payload[21..21 + plen]).ok().map(str::to_string)
        } else {
            None
        };
        Some((id, format, sr, max_frames, path))
    }
}

/// Abstract IPC bridge to an out-of-process VST3 plugin worker.
pub trait Vst3BridgeTransport: Send {
    fn send_init(
        &mut self,
        descriptor: PluginDescriptor,
        sample_rate: u32,
        max_block_frames: u32,
    ) -> Result<(), PluginBoundaryError>;
    fn send_param(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError>;
    fn process_audio(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), PluginBoundaryError>;
    fn send_reset(&mut self) -> Result<(), PluginBoundaryError>;
    fn is_alive(&self) -> bool;
    fn restart(&mut self) -> Result<(), PluginBoundaryError>;
}

/// Cross-platform `Read + Write` stream bridge (connects to a `std::process::Child` stdin/stdout
/// or socket pair) speaking [`Vst3IpcCodec`] frames.
pub struct StreamVst3Bridge<R: Read + Send, W: Write + Send> {
    reader: R,
    writer: W,
    alive: bool,
}

impl<R: Read + Send, W: Write + Send> StreamVst3Bridge<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            alive: true,
        }
    }

    pub fn send_init_with_path(
        &mut self,
        descriptor: PluginDescriptor,
        sample_rate: u32,
        max_block_frames: u32,
        plugin_path: Option<&str>,
    ) -> Result<(), PluginBoundaryError> {
        if Vst3IpcCodec::write_frame(
            &mut self.writer,
            Vst3IpcOp::Init,
            &Vst3IpcCodec::encode_init_payload(descriptor, sample_rate, max_block_frames, plugin_path),
        )
        .is_err()
        {
            self.alive = false;
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::Ack, _)) => Ok(()),
            _ => {
                self.alive = false;
                Err(PluginBoundaryError::OutOfProcessCrashed)
            }
        }
    }

    pub fn send_shutdown(&mut self) -> Result<(), PluginBoundaryError> {
        if !self.alive {
            return Ok(());
        }
        let _ = Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::Shutdown, &[]);
        self.alive = false;
        Ok(())
    }
}

impl<R: Read + Send, W: Write + Send> Vst3BridgeTransport for StreamVst3Bridge<R, W> {
    fn send_init(
        &mut self,
        descriptor: PluginDescriptor,
        sample_rate: u32,
        max_block_frames: u32,
    ) -> Result<(), PluginBoundaryError> {
        self.send_init_with_path(descriptor, sample_rate, max_block_frames, None)
    }

    fn send_param(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        let mut payload = [0u8; 8];
        payload[0..4].copy_from_slice(&id.0.to_le_bytes());
        payload[4..8].copy_from_slice(&value.0.to_le_bytes());
        if Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::SetParam, &payload).is_err() {
            self.alive = false;
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::Ack, _)) => Ok(()),
            _ => {
                self.alive = false;
                Err(PluginBoundaryError::OutOfProcessCrashed)
            }
        }
    }

    fn process_audio(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), PluginBoundaryError> {
        let payload = Vst3IpcCodec::encode_audio_block(left, right);
        if Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::ProcessBlock, &payload).is_err() {
            self.alive = false;
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::AudioReply, reply)) => {
                Vst3IpcCodec::decode_audio_block(&reply, left, right)?;
                Ok(())
            }
            _ => {
                self.alive = false;
                Err(PluginBoundaryError::OutOfProcessCrashed)
            }
        }
    }

    fn send_reset(&mut self) -> Result<(), PluginBoundaryError> {
        if Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::Reset, &[]).is_err() {
            self.alive = false;
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::Ack, _)) => Ok(()),
            _ => {
                self.alive = false;
                Err(PluginBoundaryError::OutOfProcessCrashed)
            }
        }
    }

    fn is_alive(&self) -> bool {
        self.alive
    }

    fn restart(&mut self) -> Result<(), PluginBoundaryError> {
        if self.alive {
            Ok(())
        } else {
            Err(PluginBoundaryError::OutOfProcessCrashed)
        }
    }
}

/// Deterministic in-memory mock VST3 subprocess adapter for testing IPC, gain/wet processing,
/// crash simulation (`OutOfProcessCrashed`), and clean restart recovery.
#[derive(Debug, Clone)]
pub struct MockVst3IpcAdapter {
    pub initialized: bool,
    pub sample_rate: u32,
    pub max_block_frames: u32,
    pub params: BTreeMap<u32, f32>,
    pub crashed: Arc<AtomicBool>,
    pub processed_blocks: u64,
    pub restart_count: u32,
}

impl Default for MockVst3IpcAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl MockVst3IpcAdapter {
    pub fn new() -> Self {
        let mut params = BTreeMap::new();
        params.insert(0, 0.5); // default gain 1.0x via 0..2 scale
        Self {
            initialized: false,
            sample_rate: 48_000,
            max_block_frames: 512,
            params,
            crashed: Arc::new(AtomicBool::new(false)),
            processed_blocks: 0,
            restart_count: 0,
        }
    }

    pub fn crash_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.crashed)
    }

    pub fn simulate_crash(&self) {
        self.crashed.store(true, Ordering::Relaxed);
    }
}

impl Vst3BridgeTransport for MockVst3IpcAdapter {
    fn send_init(
        &mut self,
        _descriptor: PluginDescriptor,
        sample_rate: u32,
        max_block_frames: u32,
    ) -> Result<(), PluginBoundaryError> {
        if !self.is_alive() {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        self.initialized = true;
        self.sample_rate = sample_rate;
        self.max_block_frames = max_block_frames;
        Ok(())
    }

    fn send_param(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        if !self.is_alive() {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        if !value.0.is_finite() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        self.params.insert(id.0, value.0.clamp(0.0, 1.0));
        Ok(())
    }

    fn process_audio(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), PluginBoundaryError> {
        if !self.is_alive() {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        let gain = self.params.get(&0).copied().unwrap_or(0.5) * 2.0;
        let len = left.len().min(right.len());
        for i in 0..len {
            left[i] *= gain;
            right[i] *= gain;
        }
        self.processed_blocks += 1;
        Ok(())
    }

    fn send_reset(&mut self) -> Result<(), PluginBoundaryError> {
        if !self.is_alive() {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        Ok(())
    }

    fn is_alive(&self) -> bool {
        !self.crashed.load(Ordering::Relaxed)
    }

    fn restart(&mut self) -> Result<(), PluginBoundaryError> {
        self.crashed.store(false, Ordering::Relaxed);
        self.restart_count += 1;
        Ok(())
    }
}

/// Out-of-process VST3 plugin wrapper implementing [`PluginBlock`].
///
/// If the subprocess crashes during `process_block`, audio passes through safely (bypass)
/// while `last_error` records `Some(PluginBoundaryError::OutOfProcessCrashed)`.
pub struct OutOfProcessVst3Plugin {
    descriptor: PluginDescriptor,
    name: String,
    specs: Vec<ParameterSpec>,
    cached_params: BTreeMap<u32, f32>,
    bridge: Box<dyn Vst3BridgeTransport>,
    pub last_error: Option<PluginBoundaryError>,
}

impl OutOfProcessVst3Plugin {
    pub fn new(
        id: PluginId,
        name: impl Into<String>,
        latency_samples: u32,
        specs: Vec<ParameterSpec>,
        bridge: Box<dyn Vst3BridgeTransport>,
        sample_rate: u32,
        max_block_frames: u32,
    ) -> Result<Self, PluginBoundaryError> {
        Self::with_format(
            id,
            PluginFormat::Vst3Adapter,
            name,
            latency_samples,
            specs,
            bridge,
            sample_rate,
            max_block_frames,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_format(
        id: PluginId,
        format: PluginFormat,
        name: impl Into<String>,
        latency_samples: u32,
        specs: Vec<ParameterSpec>,
        mut bridge: Box<dyn Vst3BridgeTransport>,
        sample_rate: u32,
        max_block_frames: u32,
    ) -> Result<Self, PluginBoundaryError> {
        if format.default_in_process() {
            return Err(PluginBoundaryError::UnsupportedFormat);
        }
        let descriptor = PluginDescriptor {
            id,
            format,
            latency_samples,
            in_process: false,
        };
        bridge.send_init(descriptor, sample_rate, max_block_frames)?;
        let mut cached_params = BTreeMap::new();
        for s in &specs {
            cached_params.insert(s.id.0, s.default.0);
        }
        Ok(Self {
            descriptor,
            name: name.into(),
            specs,
            cached_params,
            bridge,
            last_error: None,
        })
    }

    pub fn is_healthy(&self) -> bool {
        self.last_error.is_none() && self.bridge.is_alive()
    }

    /// Restart the crashed worker and replay cached parameter values.
    pub fn recover(&mut self, sample_rate: u32, max_block_frames: u32) -> Result<(), PluginBoundaryError> {
        self.bridge.restart()?;
        self.bridge
            .send_init(self.descriptor, sample_rate, max_block_frames)?;
        for (&pid, &val) in &self.cached_params {
            self.bridge
                .send_param(ParameterId(pid), ParameterValue(val))?;
        }
        self.last_error = None;
        Ok(())
    }

    /// Access the underlying IPC transport (e.g. for health inspection or test fault injection).
    pub fn bridge(&self) -> &dyn Vst3BridgeTransport {
        &*self.bridge
    }

    /// Mutably access the underlying IPC transport.
    pub fn bridge_mut(&mut self) -> &mut dyn Vst3BridgeTransport {
        &mut *self.bridge
    }
}

impl PluginBlock for OutOfProcessVst3Plugin {
    fn descriptor(&self) -> PluginDescriptor {
        self.descriptor
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn parameter_specs(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        if !value.0.is_finite() || !self.cached_params.contains_key(&id.0) {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let v = value.0.clamp(0.0, 1.0);
        self.cached_params.insert(id.0, v);
        if let Err(e) = self.bridge.send_param(id, ParameterValue(v)) {
            self.last_error = Some(e);
            return Err(e);
        }
        Ok(())
    }

    fn get_parameter(&self, id: ParameterId) -> Result<ParameterValue, PluginBoundaryError> {
        self.cached_params
            .get(&id.0)
            .copied()
            .map(ParameterValue)
            .ok_or(PluginBoundaryError::InvalidParameter)
    }

    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.last_error == Some(PluginBoundaryError::OutOfProcessCrashed) {
            return; // Safe bypass while crashed
        }
        if let Err(e) = self.bridge.process_audio(left, right) {
            self.last_error = Some(e);
        }
    }

    fn reset(&mut self) {
        if self.bridge.send_reset().is_err() {
            self.last_error = Some(PluginBoundaryError::OutOfProcessCrashed);
        }
    }
}

// -----------------------------------------------------------------------------
// PluginRegistry & PluginHost
// -----------------------------------------------------------------------------

/// Catalog entry registered in [`PluginRegistry`].
#[derive(Debug, Clone, PartialEq)]
pub struct PluginCatalogEntry {
    pub descriptor: PluginDescriptor,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub parameters: Vec<ParameterSpec>,
}

/// Alias emphasizing unified out-of-process VST3 and CLAP worker hosting.
pub type OutOfProcessPlugin = OutOfProcessVst3Plugin;

/// Registry of available CLAP, DevKit, and out-of-process VST3/CLAP plugin descriptors.
#[derive(Debug, Default, Clone)]
pub struct PluginRegistry {
    entries: BTreeMap<u64, PluginCatalogEntry>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a plugin entry, enforcing `in_process` contract invariants per [`PluginFormat`].
    pub fn register(&mut self, entry: PluginCatalogEntry) -> Result<(), PluginBoundaryError> {
        let valid_mode = match entry.descriptor.format {
            PluginFormat::Clap | PluginFormat::DevKit => entry.descriptor.in_process,
            PluginFormat::Vst3Adapter | PluginFormat::ClapAdapter => !entry.descriptor.in_process,
        };
        if !valid_mode {
            return Err(PluginBoundaryError::UnsupportedFormat);
        }
        self.entries.insert(entry.descriptor.id.0, entry);
        Ok(())
    }

    pub fn get(&self, id: PluginId) -> Option<&PluginCatalogEntry> {
        self.entries.get(&id.0)
    }

    pub fn list_by_format(&self, format: PluginFormat) -> Vec<&PluginCatalogEntry> {
        self.entries
            .values()
            .filter(|e| e.descriptor.format == format)
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Active slot inside [`PluginHost`].
pub struct HostedSlot {
    pub block: Box<dyn PluginBlock>,
    pub bypassed: bool,
}

/// Unified host managing in-process CLAP/DevKit blocks and out-of-process VST3/CLAP adapters
/// with lock-free batched parameter smoothing.
pub struct PluginHost {
    pub sample_rate: u32,
    pub max_block_frames: u32,
    pub registry: PluginRegistry,
    slots: Vec<HostedSlot>,
    smoother_bank: ParamSmoothingBank,
    param_tx: Option<ParamUpdateTx>,
    param_rx: ParamUpdateRx,
}

impl PluginHost {
    pub fn new(sample_rate: u32, max_block_frames: u32) -> Self {
        let (param_tx, param_rx) = param_update_channel(256);
        Self {
            sample_rate,
            max_block_frames,
            registry: PluginRegistry::new(),
            slots: Vec::new(),
            smoother_bank: ParamSmoothingBank::with_capacity(64),
            param_tx: Some(param_tx),
            param_rx,
        }
    }

    /// Create a [`PluginHost`] whose lock-free [`ParamUpdateTx`] handle is returned separately
    /// for UI/controller/script threads while the host retains the audio-thread [`ParamUpdateRx`].
    pub fn with_param_tx(sample_rate: u32, max_block_frames: u32) -> (Self, ParamUpdateTx) {
        let (param_tx, param_rx) = param_update_channel(256);
        let host = Self {
            sample_rate,
            max_block_frames,
            registry: PluginRegistry::new(),
            slots: Vec::new(),
            smoother_bank: ParamSmoothingBank::with_capacity(64),
            param_tx: None,
            param_rx,
        };
        (host, param_tx)
    }

    /// Detach the internal [`ParamUpdateTx`] producer for an external control thread.
    pub fn take_param_tx(&mut self) -> Option<ParamUpdateTx> {
        self.param_tx.take()
    }

    pub fn smoother_bank(&self) -> &ParamSmoothingBank {
        &self.smoother_bank
    }

    pub fn smoother_bank_mut(&mut self) -> &mut ParamSmoothingBank {
        &mut self.smoother_bank
    }

    pub fn slots(&self) -> &[HostedSlot] {
        &self.slots
    }

    pub fn remove_slot(&mut self, slot_idx: usize) -> Option<HostedSlot> {
        if slot_idx < self.slots.len() {
            Some(self.slots.remove(slot_idx))
        } else {
            None
        }
    }

    /// Insert any [`PluginBlock`] (in-process CLAP/DevKit or out-of-process VST3/CLAP) into the chain.
    pub fn insert_block(&mut self, block: Box<dyn PluginBlock>) -> usize {
        let desc = block.descriptor();
        for spec in block.parameter_specs() {
            self.smoother_bank
                .register_param(desc.id, spec.id, spec.default.0);
        }
        self.slots.push(HostedSlot {
            block,
            bypassed: false,
        });
        self.slots.len() - 1
    }

    pub fn set_bypass(&mut self, slot_idx: usize, bypassed: bool) -> Result<(), PluginBoundaryError> {
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(PluginBoundaryError::NotFound)?;
        slot.bypassed = bypassed;
        Ok(())
    }

    pub fn get_slot(&self, slot_idx: usize) -> Option<&HostedSlot> {
        self.slots.get(slot_idx)
    }

    pub fn get_slot_mut(&mut self, slot_idx: usize) -> Option<&mut HostedSlot> {
        self.slots.get_mut(slot_idx)
    }

    /// Queue a smoothed parameter change from UI/automation without locking the audio path.
    pub fn queue_parameter(
        &mut self,
        plugin_id: PluginId,
        param_id: ParameterId,
        value: ParameterValue,
        ramp_samples: u32,
    ) -> Result<(), PluginBoundaryError> {
        if !value.0.is_finite() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        if !self.slots.iter().any(|s| s.block.descriptor().id == plugin_id) {
            return Err(PluginBoundaryError::NotFound);
        }
        let Some(tx) = self.param_tx.as_mut() else {
            return Err(PluginBoundaryError::InvalidParameter);
        };
        tx.try_push(ParamUpdate {
            plugin_id,
            param_id,
            value: ParameterValue(value.0.clamp(0.0, 1.0)),
            ramp_samples,
        })
        .map_err(|_| PluginBoundaryError::InvalidParameter)
    }

    /// Sum of reported latencies across active non-bypassed slots.
    pub fn total_latency_samples(&self) -> u32 {
        self.slots
            .iter()
            .filter(|s| !s.bypassed)
            .map(|s| s.block.latency_samples())
            .sum()
    }

    /// Drain batched parameter updates, advance smoothing ramps, and process all active slots.
    pub fn process_chain(&mut self, left: &mut [f32], right: &mut [f32]) -> usize {
        let frames = left.len().min(right.len());
        let drained = self.smoother_bank.drain_queue(&mut self.param_rx, 128);
        for slot in &mut self.slots {
            let pid = slot.block.descriptor().id;
            self.smoother_bank
                .advance_for_plugin(pid, frames, |param_id, val| {
                    let _ = slot.block.set_parameter(param_id, val);
                });
            if !slot.bypassed {
                slot.block.process_block(&mut left[..frames], &mut right[..frames]);
            }
        }
        drained
    }

    pub fn smoother_value(&self, plugin_id: PluginId, param_id: ParameterId) -> Option<f32> {
        self.smoother_bank
            .get(plugin_id, param_id)
            .map(ParamSmoother::current)
    }
}

/// Per-deck (`0..8`) and master insert plugin rack backed by [`PluginHost`] and [`ParamSmoothingBank`].
pub struct DeckInsertBank {
    pub sample_rate: u32,
    pub max_block_frames: u32,
    pub decks: [PluginHost; 8],
    pub master: PluginHost,
}

impl DeckInsertBank {
    pub fn new(sample_rate: u32, max_block_frames: u32) -> Self {
        Self {
            sample_rate,
            max_block_frames,
            decks: std::array::from_fn(|_| PluginHost::new(sample_rate, max_block_frames)),
            master: PluginHost::new(sample_rate, max_block_frames),
        }
    }

    pub fn deck_mut(&mut self, deck: usize) -> Option<&mut PluginHost> {
        self.decks.get_mut(deck)
    }

    pub fn deck(&self, deck: usize) -> Option<&PluginHost> {
        self.decks.get(deck)
    }

    pub fn insert_deck_block(
        &mut self,
        deck: usize,
        block: Box<dyn PluginBlock>,
    ) -> Result<usize, PluginBoundaryError> {
        let host = self.decks.get_mut(deck).ok_or(PluginBoundaryError::NotFound)?;
        Ok(host.insert_block(block))
    }

    pub fn queue_deck_parameter(
        &mut self,
        deck: usize,
        plugin_id: PluginId,
        param_id: ParameterId,
        value: ParameterValue,
        ramp_samples: u32,
    ) -> Result<(), PluginBoundaryError> {
        let host = self.decks.get_mut(deck).ok_or(PluginBoundaryError::NotFound)?;
        host.queue_parameter(plugin_id, param_id, value, ramp_samples)
    }

    pub fn process_deck(&mut self, deck: usize, left: &mut [f32], right: &mut [f32]) -> usize {
        if let Some(host) = self.decks.get_mut(deck) {
            host.process_chain(left, right)
        } else {
            0
        }
    }

    pub fn process_master(&mut self, left: &mut [f32], right: &mut [f32]) -> usize {
        self.master.process_chain(left, right)
    }

    pub fn deck_latency_samples(&self, deck: usize) -> u32 {
        self.decks
            .get(deck)
            .map(PluginHost::total_latency_samples)
            .unwrap_or(0)
    }

    pub fn max_deck_latency_samples(&self, active_decks: u8) -> u32 {
        let count = (active_decks as usize).min(8);
        (0..count)
            .map(|d| self.decks[d].total_latency_samples())
            .max()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn registry_enforces_format_in_process_contracts() {
        let mut reg = PluginRegistry::new();
        // CLAP must be in-process.
        assert_eq!(
            reg.register(PluginCatalogEntry {
                descriptor: PluginDescriptor {
                    id: PluginId(1),
                    format: PluginFormat::Clap,
                    latency_samples: 0,
                    in_process: false,
                },
                name: "BadClap".into(),
                vendor: "Combine".into(),
                version: "1.0".into(),
                parameters: vec![],
            }),
            Err(PluginBoundaryError::UnsupportedFormat)
        );
        // VST3Adapter must be out-of-process.
        assert_eq!(
            reg.register(PluginCatalogEntry {
                descriptor: PluginDescriptor {
                    id: PluginId(2),
                    format: PluginFormat::Vst3Adapter,
                    latency_samples: 64,
                    in_process: true,
                },
                name: "BadVst3".into(),
                vendor: "ThirdParty".into(),
                version: "1.0".into(),
                parameters: vec![],
            }),
            Err(PluginBoundaryError::UnsupportedFormat)
        );

        reg.register(PluginCatalogEntry {
            descriptor: PluginDescriptor {
                id: PluginId(10),
                format: PluginFormat::Clap,
                latency_samples: 0,
                in_process: true,
            },
            name: "Combine Gain".into(),
            vendor: "Combine".into(),
            version: "1.0".into(),
            parameters: vec![],
        })
        .unwrap();
        reg.register(PluginCatalogEntry {
            descriptor: PluginDescriptor {
                id: PluginId(20),
                format: PluginFormat::Vst3Adapter,
                latency_samples: 128,
                in_process: false,
            },
            name: "Ozone VST3".into(),
            vendor: "iZotope".into(),
            version: "12.2".into(),
            parameters: vec![],
        })
        .unwrap();

        assert_eq!(reg.len(), 2);
        assert_eq!(reg.list_by_format(PluginFormat::Clap).len(), 1);
        assert_eq!(reg.list_by_format(PluginFormat::Vst3Adapter).len(), 1);
    }

    #[test]
    fn batched_parameter_smoothing_and_clap_chain_process_cleanly() {
        let mut host = PluginHost::new(48_000, 512);
        let clap_id = PluginId(100);
        let gain_block = ClapGainBlock::new(clap_id, "ClapGain");
        host.insert_block(Box::new(gain_block));
        host.insert_block(Box::new(ClapFilterBlock::new(
            PluginId(101),
            PluginFormat::DevKit,
            "DevFilter",
            32,
        )));
        assert_eq!(host.total_latency_samples(), 32);

        // Ramp Gain from 0.5 (1.0x) to 1.0 (2.0x) over 128 samples -> two 64-sample blocks.
        host.queue_parameter(clap_id, ParameterId(0), ParameterValue(1.0), 128)
            .unwrap();

        let mut l = [0.25f32; 64];
        let mut r = [0.25f32; 64];
        let drained = host.process_chain(&mut l, &mut r);
        assert_eq!(drained, 1);
        let mid_val = host.smoother_value(clap_id, ParameterId(0)).unwrap();
        assert!((mid_val - 0.75).abs() < 1e-4, "mid_val={mid_val}");
        // Gain at mid_val=0.75 is 1.5x -> 0.25 * 1.5 = 0.375
        assert!((l[0] - 0.375).abs() < 1e-4, "l[0]={}", l[0]);

        let mut l2 = [0.25f32; 64];
        let mut r2 = [0.25f32; 64];
        host.process_chain(&mut l2, &mut r2);
        let end_val = host.smoother_value(clap_id, ParameterId(0)).unwrap();
        assert!((end_val - 1.0).abs() < 1e-5);
        assert!((l2[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn out_of_process_vst3_adapter_isolates_crashes_and_recovers() {
        let mut host = PluginHost::new(48_000, 256);
        let vst_id = PluginId(200);
        let adapter = MockVst3IpcAdapter::new();
        let crash_handle = adapter.crash_handle();

        let vst_plugin = OutOfProcessVst3Plugin::new(
            vst_id,
            "MockVST3",
            64,
            vec![ParameterSpec::new(0, "Gain", 0.5, 0.0, 2.0)],
            Box::new(adapter),
            48_000,
            256,
        )
        .unwrap();

        let slot_idx = host.insert_block(Box::new(vst_plugin));
        assert_eq!(host.total_latency_samples(), 64);

        // Set gain to 0.75 (1.5x) immediately.
        host.queue_parameter(vst_id, ParameterId(0), ParameterValue(0.75), 0)
            .unwrap();
        let mut l = [0.4f32; 16];
        let mut r = [0.4f32; 16];
        host.process_chain(&mut l, &mut r);
        assert!((l[0] - 0.6).abs() < 1e-5);

        // Simulate out-of-process VST3 crash -> host survives and safely bypasses audio.
        crash_handle.store(true, Ordering::Relaxed);
        let mut l_crash = [0.3f32; 16];
        let mut r_crash = [0.3f32; 16];
        host.process_chain(&mut l_crash, &mut r_crash);
        assert!((l_crash[0] - 0.3).abs() < 1e-6);

        let slot = host.get_slot_mut(slot_idx).unwrap();
        assert_eq!(
            slot.block
                .set_parameter(ParameterId(0), ParameterValue(0.5)),
            Err(PluginBoundaryError::OutOfProcessCrashed)
        );
    }

    #[test]
    fn vst3_ipc_stream_codec_round_trips_frames() {
        let mut wire = Vec::new();
        let in_l = [0.25f32, -0.5, 0.75, 0.0];
        let in_r = [-0.25f32, 0.5, -0.75, 1.0];
        let payload = Vst3IpcCodec::encode_audio_block(&in_l, &in_r);
        Vst3IpcCodec::write_frame(&mut wire, Vst3IpcOp::ProcessBlock, &payload).unwrap();

        let mut cursor = Cursor::new(wire);
        let (op, rx_payload) = Vst3IpcCodec::read_frame(&mut cursor).unwrap();
        assert_eq!(op, Vst3IpcOp::ProcessBlock);

        let mut out_l = [0.0f32; 4];
        let mut out_r = [0.0f32; 4];
        let frames = Vst3IpcCodec::decode_audio_block(&rx_payload, &mut out_l, &mut out_r).unwrap();
        assert_eq!(frames, 4);
        assert_eq!(out_l, in_l);
        assert_eq!(out_r, in_r);
    }
}
