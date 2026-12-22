//! Real-time multi-channel audio I/O (`cpal` WASAPI + optional Steinberg ASIO).
//!
//! Opens at most ONE master real-time input stream (+ optional output stream for
//! Virtual Soundcheck / clean LTC output) and fans frames out lock-free over `rtrb`
//! rings with zero heap allocations, zero mutex locks, and zero disk I/O on the
//! real-time audio callback thread.

use combine_engine::multitrack_ring::{
    ChannelPeakMeters, MultitrackPlaybackReader, MultitrackRecordWriter,
};
use combine_engine::timecode::{LtcDecoder, Timecode};
use combine_engine::truepeak::{TruePeakLimiterHelper, TruePeakMeter, TruePeakReading};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    SupportedStreamConfigRange,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_AUDIO_CHANNELS: usize = 64;
const LTC_RING_SECONDS: usize = 2;
const STANDARD_RATES: &[u32] = &[44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
const NO_CHANNEL: usize = usize::MAX;

/// Host-agnostic summary of a discovered audio interface (`WASAPI`, `ASIO`, etc.).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub host_name: String,
    pub is_asio: bool,
    pub max_input_channels: u16,
    pub max_output_channels: u16,
    pub supported_sample_rates: Vec<u32>,
    pub default_sample_rate: u32,
}

pub fn is_virtual_cable_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("vb-audio")
        || l.contains("cable input")
        || l.contains("cable output")
        || l.contains("voicemeeter")
        || l.contains("virtual audio")
        || l.contains("hi-fi cable")
}

pub fn is_bluetooth_device_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("bluetooth")
        || l.contains("hands-free")
        || l.contains("airpods")
        || l.contains("soundcore")
        || l.contains("bose ")
        || l.contains("jbl ")
        || l.contains("beats ")
        || l.contains("buds")
        || l.contains("wh-")
        || l.contains("wf-")
}

/// Configuration for the master hardware audio I/O engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleAudioConfig {
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub sample_rate: u32,
    pub buffer_frames: u32,
    pub input_channels: usize,
    pub output_channels: usize,
    pub ltc_input_channel: Option<usize>,
    pub pt_channel: Option<usize>,
}

impl Default for ConsoleAudioConfig {
    fn default() -> Self {
        Self {
            input_device: None,
            output_device: None,
            sample_rate: 48_000,
            buffer_frames: 256,
            input_channels: 24,
            output_channels: 24,
            ltc_input_channel: Some(5),
            pt_channel: None,
        }
    }
}

/// Live runtime status reported by [`ConsoleAudioEngine`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConsoleAudioStatus {
    pub running: bool,
    pub active_device: Option<String>,
    pub active_host: Option<String>,
    pub sample_rate: u32,
    pub channels: usize,
    pub callbacks: u64,
    pub input_clip: bool,
    pub last_error: Option<String>,
    pub output_running: bool,
    pub output_callbacks: u64,
    pub ltc_peak: f32,
    pub pt_peak: f32,
    pub pt_tone_active: bool,
    pub monitor_true_peak_dbtp: f32,
}

/// Enumerates all available `cpal` audio hosts and devices (including ASIO when
/// compiled with `--features asio`) without panicking on headless systems.
pub fn enumerate_audio_devices() -> Vec<AudioDeviceInfo> {
    let mut out = Vec::new();
    for hid in cpal::available_hosts() {
        let Ok(host) = cpal::host_from_id(hid) else {
            continue;
        };
        let Ok(devices) = host.devices() else {
            continue;
        };
        let host_name = hid.name().to_string();
        let is_asio = host_name.eq_ignore_ascii_case("asio");

        for dev in devices {
            let name = dev
                .description()
                .map(|d| d.name().to_string())
                .unwrap_or_default();
            if name.trim().is_empty() {
                continue;
            }
            let id = dev
                .id()
                .map(|i| i.to_string())
                .unwrap_or_else(|_| format!("{host_name}:{name}"));

            if is_asio {
                // Never load third-party ASIO COM DLLs (e.g. nimc3asio64.dll) just to list
                // installed drivers: loading an idle driver DLL into the UI process causes
                // DllMain/LdrShutdownProcess teardown crashes (0xC0000005) on process exit.
                // Channels and sample rates are queried only when opening the chosen device.
                out.push(AudioDeviceInfo {
                    id,
                    name,
                    host_name: host_name.clone(),
                    is_asio: true,
                    max_input_channels: 0,
                    max_output_channels: 0,
                    supported_sample_rates: STANDARD_RATES.to_vec(),
                    default_sample_rate: 48_000,
                });
                continue;
            }

            let in_ranges: Vec<SupportedStreamConfigRange> = dev
                .supported_input_configs()
                .map(|it| it.collect())
                .unwrap_or_default();
            let out_ranges: Vec<SupportedStreamConfigRange> = dev
                .supported_output_configs()
                .map(|it| it.collect())
                .unwrap_or_default();

            let max_input_channels = in_ranges.iter().map(|r| r.channels()).max().unwrap_or(0);
            let max_output_channels = out_ranges.iter().map(|r| r.channels()).max().unwrap_or(0);

            let def_in_sr = dev
                .default_input_config()
                .map(|c| c.sample_rate())
                .unwrap_or(0);
            let def_out_sr = dev
                .default_output_config()
                .map(|c| c.sample_rate())
                .unwrap_or(0);
            let default_sample_rate = if def_in_sr > 0 {
                def_in_sr
            } else if def_out_sr > 0 {
                def_out_sr
            } else {
                48_000
            };

            let mut rates = Vec::new();
            for &r in STANDARD_RATES {
                let supported = in_ranges
                    .iter()
                    .chain(out_ranges.iter())
                    .any(|cfg| cfg.min_sample_rate() <= r && r <= cfg.max_sample_rate());
                if supported {
                    rates.push(r);
                }
            }
            if default_sample_rate > 0 && !rates.contains(&default_sample_rate) {
                rates.push(default_sample_rate);
            }
            rates.sort_unstable();
            rates.dedup();

            out.push(AudioDeviceInfo {
                id,
                name,
                host_name: host_name.clone(),
                is_asio,
                max_input_channels,
                max_output_channels,
                supported_sample_rates: rates,
                default_sample_rate,
            });
        }
    }

    out.sort_by(|a, b| {
        b.is_asio
            .cmp(&a.is_asio)
            .then_with(|| a.host_name.cmp(&b.host_name))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Shared RT atomic counters & routing controls updated without locks.
struct RtSharedState {
    callbacks: AtomicU64,
    output_callbacks: AtomicU64,
    input_clip: AtomicBool,
    ltc_channel: AtomicUsize,
    pt_channel: AtomicUsize,
    ltc_out_channel: AtomicUsize,
    virtual_soundcheck: AtomicBool,
    ltc_peak_bits: AtomicU32,
    pt_peak_bits: AtomicU32,
    stream_error_flag: AtomicBool,
    stream_error_msg: Mutex<Option<String>>,
}

impl RtSharedState {
    fn new(ltc_ch: Option<usize>, pt_ch: Option<usize>, ltc_out_ch: Option<usize>) -> Self {
        Self {
            callbacks: AtomicU64::new(0),
            output_callbacks: AtomicU64::new(0),
            input_clip: AtomicBool::new(false),
            ltc_channel: AtomicUsize::new(ltc_ch.unwrap_or(NO_CHANNEL)),
            pt_channel: AtomicUsize::new(pt_ch.unwrap_or(NO_CHANNEL)),
            ltc_out_channel: AtomicUsize::new(ltc_out_ch.unwrap_or(NO_CHANNEL)),
            virtual_soundcheck: AtomicBool::new(false),
            ltc_peak_bits: AtomicU32::new(0.0f32.to_bits()),
            pt_peak_bits: AtomicU32::new(0.0f32.to_bits()),
            stream_error_flag: AtomicBool::new(false),
            stream_error_msg: Mutex::new(None),
        }
    }
}

/// Local mock endpoint state used by headless unit tests without physical audio hardware.
#[allow(dead_code)]
struct MockAudioBus {
    active_writer: Option<MultitrackRecordWriter>,
    writer_rx: rtrb::Consumer<MultitrackRecordWriter>,
    writer_ret_tx: rtrb::Producer<MultitrackRecordWriter>,
    ltc_tx: rtrb::Producer<f32>,
    pt_tx: rtrb::Producer<f32>,
    active_reader: Option<MultitrackPlaybackReader>,
    pb_rx: rtrb::Consumer<MultitrackPlaybackReader>,
    pb_ret_tx: rtrb::Producer<MultitrackPlaybackReader>,
    ltc_out_rx: rtrb::Consumer<f32>,
    monitor_tx: rtrb::Producer<u64>,
}

/// Master real-time audio engine driving `ShowRecorderEngine`, `LtcDecoder`, Pilot Tone,
/// and Virtual Soundcheck hardware playback via lock-free SPSC `rtrb` rings.
pub struct ConsoleAudioEngine {
    pub config: ConsoleAudioConfig,
    devices: Vec<AudioDeviceInfo>,
    shared: Arc<RtSharedState>,
    input_peaks: ChannelPeakMeters,
    running: bool,
    output_running: bool,
    active_device: Option<String>,
    active_host: Option<String>,
    active_sample_rate: u32,
    active_channels: usize,
    last_error: Option<String>,
    pt_tone_active: bool,
    ltc_out_channel: Option<usize>,

    input_stream: Option<Stream>,
    output_stream: Option<Stream>,

    // Lock-free SPSC control/swap channels (never lock on RT thread).
    writer_tx: Option<rtrb::Producer<MultitrackRecordWriter>>,
    writer_ret_rx: Option<rtrb::Consumer<MultitrackRecordWriter>>,
    pb_tx: Option<rtrb::Producer<MultitrackPlaybackReader>>,
    pb_ret_rx: Option<rtrb::Consumer<MultitrackPlaybackReader>>,

    ltc_rx: Option<rtrb::Consumer<f32>>,
    pt_rx: Option<rtrb::Consumer<f32>>,
    ltc_out_tx: Option<rtrb::Producer<f32>>,
    monitor_rx: Option<rtrb::Consumer<u64>>,

    ltc_scratch: Vec<f32>,
    pt_scratch: Vec<f32>,
    monitor_tp_meter: TruePeakMeter,
    monitor_tp_limiter: TruePeakLimiterHelper,
    mock_bus: Option<MockAudioBus>,
    demo_active: bool,
    last_cb_count: u64,
    last_cb_time: Option<Instant>,
}

impl Default for ConsoleAudioEngine {
    fn default() -> Self {
        Self::new(ConsoleAudioConfig::default())
    }
}

impl ConsoleAudioEngine {
    pub fn new(config: ConsoleAudioConfig) -> Self {
        let ch = config.input_channels.clamp(1, MAX_AUDIO_CHANNELS);
        let sr = config.sample_rate.max(8_000) as f32;
        let shared = Arc::new(RtSharedState::new(
            config.ltc_input_channel,
            config.pt_channel,
            None,
        ));
        Self {
            config,
            devices: Vec::new(),
            shared,
            input_peaks: ChannelPeakMeters::new(ch),
            running: false,
            output_running: false,
            active_device: None,
            active_host: None,
            active_sample_rate: 48_000,
            active_channels: ch,
            last_error: None,
            pt_tone_active: false,
            ltc_out_channel: None,
            input_stream: None,
            output_stream: None,
            writer_tx: None,
            writer_ret_rx: None,
            pb_tx: None,
            pb_ret_rx: None,
            ltc_rx: None,
            pt_rx: None,
            ltc_out_tx: None,
            monitor_rx: None,
            ltc_scratch: Vec::with_capacity(4096),
            pt_scratch: Vec::with_capacity(4096),
            monitor_tp_meter: TruePeakMeter::new(-1.0),
            monitor_tp_limiter: TruePeakLimiterHelper::new(sr, -1.0, 1.5, 120.0),
            mock_bus: None,
            demo_active: false,
            last_cb_count: 0,
            last_cb_time: None,
        }
    }

    pub fn is_demo(&self) -> bool {
        self.demo_active
    }

    pub fn populate_demo_state(&mut self) {
        self.stop_live_io();
        self.devices = vec![
            AudioDeviceInfo {
                id: "demo-xone-db2-asio".to_string(),
                name: "Xone:DB2 ASIO".to_string(),
                host_name: "ASIO".to_string(),
                is_asio: true,
                max_input_channels: 24,
                max_output_channels: 24,
                supported_sample_rates: vec![44_100, 48_000, 96_000],
                default_sample_rate: 48_000,
            },
            AudioDeviceInfo {
                id: "demo-wasapi-main".to_string(),
                name: "FOH USB Interface".to_string(),
                host_name: "WASAPI".to_string(),
                is_asio: false,
                max_input_channels: 2,
                max_output_channels: 2,
                supported_sample_rates: vec![48_000],
                default_sample_rate: 48_000,
            },
            AudioDeviceInfo {
                id: "demo-vb-cable".to_string(),
                name: "CABLE Input (VB-Audio Virtual Cable)".to_string(),
                host_name: "WASAPI".to_string(),
                is_asio: false,
                max_input_channels: 0,
                max_output_channels: 2,
                supported_sample_rates: vec![48_000],
                default_sample_rate: 48_000,
            },
            AudioDeviceInfo {
                id: "demo-bt-jbl".to_string(),
                name: "Bluetooth JBL Speaker (WASAPI)".to_string(),
                host_name: "WASAPI".to_string(),
                is_asio: false,
                max_input_channels: 0,
                max_output_channels: 2,
                supported_sample_rates: vec![48_000],
                default_sample_rate: 48_000,
            },
        ];
        self.config.input_device = Some("demo-xone-db2-asio".to_string());
        self.config.output_device = Some("demo-xone-db2-asio".to_string());
        self.config.input_channels = 24;
        self.config.output_channels = 24;
        self.config.sample_rate = 48_000;
        self.input_peaks = ChannelPeakMeters::new(24);
        self.shared.callbacks.store(12_840, Ordering::Relaxed);
        self.demo_active = true;
        self.running = true;
        self.output_running = false;
        self.active_device = Some("Xone:DB2 ASIO".to_string());
        self.active_host = Some("ASIO".to_string());
        self.active_sample_rate = 48_000;
        self.active_channels = 24;
        self.last_error = None;
    }

    pub fn rescan_devices(&mut self) -> &[AudioDeviceInfo] {
        self.devices = enumerate_audio_devices();
        &self.devices
    }

    pub fn devices(&self) -> &[AudioDeviceInfo] {
        &self.devices
    }

    pub fn detected_virtual_cables(&self) -> Vec<&AudioDeviceInfo> {
        self.devices
            .iter()
            .filter(|d| d.max_output_channels > 0 && is_virtual_cable_name(&d.name))
            .collect()
    }

    pub fn detected_bluetooth_outputs(&self) -> Vec<&AudioDeviceInfo> {
        self.devices
            .iter()
            .filter(|d| d.max_output_channels > 0 && is_bluetooth_device_name(&d.name))
            .collect()
    }

    pub fn status(&self) -> ConsoleAudioStatus {
        let err_flag = self.shared.stream_error_flag.load(Ordering::Acquire);
        let mut last_error = self.last_error.clone();
        if last_error.is_none() && err_flag {
            let captured = self
                .shared
                .stream_error_msg
                .try_lock()
                .ok()
                .and_then(|g| g.clone());
            last_error = Some(
                captured.unwrap_or_else(|| {
                    "Audio stream reported a driver/callback error (device disconnected)".to_string()
                }),
            );
        }
        ConsoleAudioStatus {
            running: self.running && !err_flag,
            active_device: if err_flag {
                None
            } else {
                self.active_device.clone()
            },
            active_host: if err_flag {
                None
            } else {
                self.active_host.clone()
            },
            sample_rate: self.active_sample_rate,
            channels: self.active_channels,
            callbacks: self.shared.callbacks.load(Ordering::Relaxed),
            input_clip: self.shared.input_clip.load(Ordering::Relaxed),
            last_error,
            output_running: self.output_running && !err_flag,
            output_callbacks: self.shared.output_callbacks.load(Ordering::Relaxed),
            ltc_peak: f32::from_bits(self.shared.ltc_peak_bits.load(Ordering::Relaxed)),
            pt_peak: f32::from_bits(self.shared.pt_peak_bits.load(Ordering::Relaxed)),
            pt_tone_active: self.pt_tone_active,
            monitor_true_peak_dbtp: self.monitor_tp_meter.reading().block_peak_dbtp,
        }
    }

    /// Checks stream error flags, abandoned SPSC rings, and hardware callback stalls.
    /// When an unplug/stream fault occurs, transitions `running = false`, tears down
    /// dead streams, and surfaces the error in `last_error`.
    pub fn poll_stream_health(&mut self) -> bool {
        if !self.running && !self.output_running {
            return false;
        }
        if self.demo_active {
            return self.running;
        }

        if self.shared.stream_error_flag.load(Ordering::Acquire) {
            let msg = self
                .shared
                .stream_error_msg
                .try_lock()
                .ok()
                .and_then(|mut g| g.take())
                .unwrap_or_else(|| {
                    "Audio device disconnected or stream callback error".to_string()
                });
            self.stop_live_io();
            self.last_error = Some(msg);
            return false;
        }

        if self.mock_bus.is_none() {
            let ring_dead = self.monitor_rx.as_ref().is_some_and(|r| r.is_abandoned())
                || self.ltc_rx.as_ref().is_some_and(|r| r.is_abandoned())
                || self.pt_rx.as_ref().is_some_and(|r| r.is_abandoned())
                || (self.output_running
                    && self.ltc_out_tx.as_ref().is_some_and(|t| t.is_abandoned()));
            if ring_dead {
                self.stop_live_io();
                self.last_error =
                    Some("Audio stream disconnected (device unplugged)".to_string());
                return false;
            }

            let cb = self.shared.callbacks.load(Ordering::Relaxed);
            if cb != self.last_cb_count {
                self.last_cb_count = cb;
                self.last_cb_time = Some(Instant::now());
            } else if cb > 0
                && self
                    .last_cb_time
                    .is_some_and(|t| t.elapsed() > Duration::from_secs(3))
            {
                self.stop_live_io();
                self.last_error =
                    Some("Audio device unplugged or stream callbacks stalled".to_string());
                return false;
            }
        }

        self.running
    }

    /// Records a stream/LTC error and transitions `running = false` so callers stop feeding dead buffers.
    #[allow(dead_code)]
    pub fn report_stream_fault(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        if let Ok(mut g) = self.shared.stream_error_msg.try_lock() {
            *g = Some(msg.clone());
        }
        self.shared.stream_error_flag.store(true, Ordering::Release);
        self.stop_live_io();
        self.last_error = Some(msg);
    }

    /// Returns the latest 4x oversampled True Peak reading on the stereo monitor bus (`Ch 1/2`).
    #[allow(dead_code)]
    pub fn monitor_true_peak(&self) -> TruePeakReading {
        self.monitor_tp_meter.reading()
    }

    /// Updates the ceiling threshold (in dBTP) for both monitor True Peak metering and safety limiting.
    #[allow(dead_code)]
    pub fn set_monitor_true_peak_ceiling(&mut self, ceiling_dbtp: f32) {
        self.monitor_tp_meter.set_ceiling_dbtp(ceiling_dbtp);
        self.monitor_tp_limiter.update(ceiling_dbtp, 1.5, 120.0);
    }

    /// Applies the standalone zero-allocation `TruePeakLimiterHelper` ceiling limiter to stereo monitor buffers.
    #[allow(dead_code)]
    pub fn apply_monitor_ceiling_limiter(&mut self, left: &mut [f32], right: &mut [f32]) -> TruePeakReading {
        self.monitor_tp_limiter.process_stereo_block(left, right);
        self.monitor_tp_limiter.output_reading()
    }

    pub fn input_peak(&self, ch: usize) -> f32 {
        self.input_peaks.peak(ch)
    }

    pub fn clear_clip_indicator(&self) {
        self.shared.input_clip.store(false, Ordering::Relaxed);
    }

    pub fn set_ltc_input_channel(&mut self, channel: Option<usize>) {
        self.config.ltc_input_channel = channel;
        self.shared
            .ltc_channel
            .store(channel.unwrap_or(NO_CHANNEL), Ordering::Relaxed);
        self.shared
            .ltc_peak_bits
            .store(0.0f32.to_bits(), Ordering::Relaxed);
    }

    #[allow(dead_code)]
    pub fn set_pt_channel(&mut self, channel: Option<usize>) {
        self.config.pt_channel = channel;
        self.shared
            .pt_channel
            .store(channel.unwrap_or(NO_CHANNEL), Ordering::Relaxed);
        self.shared
            .pt_peak_bits
            .store(0.0f32.to_bits(), Ordering::Relaxed);
    }

    pub fn set_ltc_output_channel(&mut self, channel: Option<usize>) {
        self.ltc_out_channel = channel;
        self.shared
            .ltc_out_channel
            .store(channel.unwrap_or(NO_CHANNEL), Ordering::Relaxed);
        if channel.is_some() && self.running && !self.output_running && self.mock_bus.is_none() {
            let _ = self.ensure_output_stream();
        }
    }

    pub fn ltc_output_channel(&self) -> Option<usize> {
        self.ltc_out_channel
    }

    /// Starts the master real-time `cpal` input stream (and output stream if needed).
    pub fn start_live_io(&mut self, with_output: bool) -> Result<(), String> {
        self.stop_live_io();
        if self.devices.is_empty() {
            self.rescan_devices();
        }

        let (in_dev, in_host, in_info) =
            resolve_cpal_device(self.config.input_device.as_deref(), true)
                .map_err(|e| {
                    self.last_error = Some(e.clone());
                    e
                })?;

        let desired_sr = self.config.sample_rate.max(8_000);
        let desired_ch = self.config.input_channels.clamp(1, MAX_AUDIO_CHANNELS);
        let (in_cfg, in_fmt) =
            select_stream_config(&in_dev, true, desired_sr, desired_ch, self.config.buffer_frames)
                .map_err(|e| {
                    self.last_error = Some(e.clone());
                    e
                })?;

        let actual_sr = in_cfg.sample_rate;
        let actual_ch = in_cfg.channels as usize;
        self.init_rings(actual_sr, actual_ch);

        let (w_tx, w_rx) = rtrb::RingBuffer::new(4);
        let (w_ret_tx, w_ret_rx) = rtrb::RingBuffer::new(4);
        self.writer_tx = Some(w_tx);
        self.writer_ret_rx = Some(w_ret_rx);

        let ltc_cap = (actual_sr as usize * LTC_RING_SECONDS).max(8_192);
        let (ltc_tx, ltc_rx) = rtrb::RingBuffer::new(ltc_cap);
        let (pt_tx, pt_rx) = rtrb::RingBuffer::new(ltc_cap);
        let (mon_tx, mon_rx) = rtrb::RingBuffer::new(ltc_cap);
        self.ltc_rx = Some(ltc_rx);
        self.pt_rx = Some(pt_rx);
        self.monitor_rx = Some(mon_rx);

        let shared = Arc::clone(&self.shared);
        let peaks = self.input_peaks.clone();

        let in_stream = build_input_stream_for_format(
            &in_dev,
            in_cfg,
            in_fmt,
            w_rx,
            w_ret_tx,
            ltc_tx,
            pt_tx,
            mon_tx,
            peaks,
            shared,
        )
        .map_err(|e| {
            self.last_error = Some(e.clone());
            e
        })?;

        if let Err(e) = in_stream.play() {
            let msg = format!("Failed to start input stream: {e}");
            self.last_error = Some(msg.clone());
            return Err(msg);
        }

        self.input_stream = Some(in_stream);
        self.demo_active = false;
        self.running = true;
        self.active_device = Some(in_info.name);
        self.active_host = Some(in_host);
        self.active_sample_rate = actual_sr;
        self.active_channels = actual_ch;
        self.last_error = None;
        self.last_cb_count = 0;
        self.last_cb_time = Some(Instant::now());

        if with_output || self.shared.virtual_soundcheck.load(Ordering::Relaxed) || self.ltc_out_channel.is_some() {
            let _ = self.ensure_output_stream();
        }
        Ok(())
    }

    /// Starts or ensures the optional output stream (used by Virtual Soundcheck & clean LTC out).
    pub fn ensure_output_stream(&mut self) -> Result<(), String> {
        if self.output_running || self.mock_bus.is_some() {
            return Ok(());
        }
        let target_hint = self
            .config
            .output_device
            .as_deref()
            .or(self.config.input_device.as_deref());
        let (out_dev, _host, _info) = resolve_cpal_device(target_hint, false).map_err(|e| {
            self.last_error = Some(e.clone());
            e
        })?;

        let desired_sr = if self.running {
            self.active_sample_rate
        } else {
            self.config.sample_rate.max(8_000)
        };
        let desired_ch = self.config.output_channels.clamp(1, MAX_AUDIO_CHANNELS);
        let (out_cfg, out_fmt) = select_stream_config(
            &out_dev,
            false,
            desired_sr,
            desired_ch,
            self.config.buffer_frames,
        )
        .map_err(|e| {
            self.last_error = Some(e.clone());
            e
        })?;

        let (pb_tx, pb_rx) = rtrb::RingBuffer::new(4);
        let (pb_ret_tx, pb_ret_rx) = rtrb::RingBuffer::new(4);
        let ltc_cap = (out_cfg.sample_rate as usize * LTC_RING_SECONDS).max(8_192);
        let (ltc_out_tx, ltc_out_rx) = rtrb::RingBuffer::new(ltc_cap);

        self.pb_tx = Some(pb_tx);
        self.pb_ret_rx = Some(pb_ret_rx);
        self.ltc_out_tx = Some(ltc_out_tx);

        let stream = build_output_stream_for_format(
            &out_dev,
            out_cfg,
            out_fmt,
            pb_rx,
            pb_ret_tx,
            ltc_out_rx,
            Arc::clone(&self.shared),
        )
        .map_err(|e| {
            self.last_error = Some(e.clone());
            e
        })?;

        stream.play().map_err(|e| {
            let msg = format!("Failed to start output stream: {e}");
            self.last_error = Some(msg.clone());
            msg
        })?;

        self.output_stream = Some(stream);
        self.output_running = true;
        Ok(())
    }

    pub fn stop_live_io(&mut self) {
        if let Some(s) = self.input_stream.take() {
            let _ = s.pause();
            drop(s);
        }
        if let Some(s) = self.output_stream.take() {
            let _ = s.pause();
            drop(s);
        }
        self.running = false;
        self.output_running = false;
        self.demo_active = false;
        self.last_cb_time = None;
        self.active_device = None;
        self.active_host = None;
        self.writer_tx = None;
        self.writer_ret_rx = None;
        self.pb_tx = None;
        self.pb_ret_rx = None;
        self.ltc_rx = None;
        self.pt_rx = None;
        self.ltc_out_tx = None;
        self.monitor_rx = None;
        self.mock_bus = None;
        self.pt_tone_active = false;
    }

    /// Non-RT helper: attaches a new `MultitrackRecordWriter` to the running RT callback lock-free.
    pub fn attach_recorder_writer(&mut self, writer: MultitrackRecordWriter) -> bool {
        self.drain_returned_objects();
        if let Some(ref mut tx) = self.writer_tx {
            tx.push(writer).is_ok()
        } else {
            false
        }
    }

    /// Non-RT helper: attaches a `MultitrackPlaybackReader` and toggles Virtual Soundcheck output.
    pub fn set_virtual_soundcheck(
        &mut self,
        enabled: bool,
        reader: Option<MultitrackPlaybackReader>,
    ) {
        self.drain_returned_objects();
        self.shared
            .virtual_soundcheck
            .store(enabled, Ordering::Release);
        if enabled && self.running && !self.output_running && self.mock_bus.is_none() {
            let _ = self.ensure_output_stream();
        }
        if let Some(r) = reader {
            if let Some(ref mut tx) = self.pb_tx {
                let _ = tx.push(r);
            }
        }
    }

    /// Polls `ShowRecorderEngine` and hands off any newly created RT writer / playback reader
    /// whenever live hardware capture is active (never steals rings when stopped).
    pub fn sync_from_recorder(&mut self, recorder: &crate::show_recorder::ShowRecorderEngine) {
        self.drain_returned_objects();
        if !self.running {
            return;
        }
        if let Some(writer) = recorder.take_rt_writer() {
            let _ = self.attach_recorder_writer(writer);
        }
        let rec_st = recorder.status();
        if rec_st.virtual_soundcheck {
            if let Some(reader) = recorder.take_playback_reader() {
                self.set_virtual_soundcheck(true, Some(reader));
            }
        } else if self.shared.virtual_soundcheck.load(Ordering::Relaxed) {
            self.set_virtual_soundcheck(false, None);
        }
    }

    /// Non-RT drain of LTC input samples from the lock-free `rtrb` ring into [`LtcDecoder`].
    pub fn poll_ltc_into(&mut self, decoder: &mut LtcDecoder) -> Option<Timecode> {
        if !self.poll_stream_health() {
            return None;
        }
        let mut latest = None;
        let Some(ref mut rx) = self.ltc_rx else {
            return None;
        };
        loop {
            let avail = rx.slots();
            if avail == 0 {
                break;
            }
            let take = avail.min(4096);
            self.ltc_scratch.clear();
            if let Ok(chunk) = rx.read_chunk(take) {
                let (a, b) = chunk.as_slices();
                self.ltc_scratch.extend_from_slice(a);
                self.ltc_scratch.extend_from_slice(b);
                chunk.commit_all();
            } else {
                break;
            }
            if !self.ltc_scratch.is_empty() {
                if let Some(tc) = decoder.process_samples(&self.ltc_scratch) {
                    latest = Some(tc);
                }
            }
        }
        latest
    }

    /// Non-RT drain of stereo FOH monitor pair (`Ch 1/2`) from the lock-free `rtrb` ring.
    pub fn drain_monitor_stereo(
        &mut self,
        left_out: &mut Vec<f32>,
        right_out: &mut Vec<f32>,
        max_frames: usize,
    ) -> usize {
        left_out.clear();
        right_out.clear();
        if !self.poll_stream_health() {
            return 0;
        }
        let Some(ref mut rx) = self.monitor_rx else {
            return 0;
        };
        let avail = rx.slots().min(max_frames);
        if avail == 0 {
            return 0;
        }
        let mut count = 0usize;
        if let Ok(chunk) = rx.read_chunk(avail) {
            let (a, b) = chunk.as_slices();
            for &packed in a.iter().chain(b.iter()) {
                left_out.push(f32::from_bits((packed >> 32) as u32));
                right_out.push(f32::from_bits((packed & 0xFFFF_FFFF) as u32));
                count += 1;
            }
            chunk.commit_all();
        }
        if count > 0 {
            self.monitor_tp_meter.process_block(left_out, right_out);
        }
        count
    }

    /// Non-RT drain of Pilot Tone channel samples for presence detection.
    pub fn poll_pilot_tone(&mut self) -> bool {
        if !self.poll_stream_health() {
            self.pt_tone_active = false;
            return false;
        }
        let Some(ref mut rx) = self.pt_rx else {
            self.pt_tone_active = false;
            return false;
        };
        let avail = rx.slots();
        if avail == 0 {
            return self.pt_tone_active;
        }
        let take = avail.min(4096);
        self.pt_scratch.clear();
        if let Ok(chunk) = rx.read_chunk(take) {
            let (a, b) = chunk.as_slices();
            self.pt_scratch.extend_from_slice(a);
            self.pt_scratch.extend_from_slice(b);
            chunk.commit_all();
        }
        if !self.pt_scratch.is_empty() {
            let sum_sq: f32 = self.pt_scratch.iter().map(|&s| s * s).sum();
            let rms = (sum_sq / self.pt_scratch.len() as f32).sqrt();
            self.pt_tone_active = rms >= 0.005;
        }
        self.pt_tone_active
    }

    /// Non-RT enqueue of clean LTC output samples for the RT output callback.
    pub fn push_ltc_output_samples(&mut self, samples: &[f32]) -> usize {
        if !self.poll_stream_health() {
            return 0;
        }
        let Some(ref mut tx) = self.ltc_out_tx else {
            return 0;
        };
        let count = tx.slots().min(samples.len());
        if count == 0 {
            return 0;
        }
        if let Ok(mut chunk) = tx.write_chunk(count) {
            let (a, b) = chunk.as_mut_slices();
            let n1 = a.len();
            a.copy_from_slice(&samples[..n1]);
            let n2 = b.len();
            if n2 > 0 {
                b.copy_from_slice(&samples[n1..n1 + n2]);
            }
            chunk.commit_all();
            n1 + n2
        } else {
            0
        }
    }

    fn drain_returned_objects(&mut self) {
        if let Some(ref mut rx) = self.writer_ret_rx {
            while let Ok(old) = rx.pop() {
                drop(old);
            }
        }
        if let Some(ref mut rx) = self.pb_ret_rx {
            while let Ok(old) = rx.pop() {
                drop(old);
            }
        }
    }

    fn init_rings(&mut self, sample_rate: u32, channels: usize) {
        let ch = channels.clamp(1, MAX_AUDIO_CHANNELS);
        self.input_peaks = ChannelPeakMeters::new(ch);
        self.shared.callbacks.store(0, Ordering::Relaxed);
        self.shared.output_callbacks.store(0, Ordering::Relaxed);
        self.shared.input_clip.store(false, Ordering::Relaxed);
        self.shared.stream_error_flag.store(false, Ordering::Relaxed);
        if let Ok(mut g) = self.shared.stream_error_msg.try_lock() {
            *g = None;
        }
        self.shared
            .ltc_channel
            .store(self.config.ltc_input_channel.unwrap_or(NO_CHANNEL), Ordering::Relaxed);
        self.shared
            .pt_channel
            .store(self.config.pt_channel.unwrap_or(NO_CHANNEL), Ordering::Relaxed);
        self.monitor_tp_meter.reset();
        self.monitor_tp_limiter = TruePeakLimiterHelper::new(sample_rate.max(8_000) as f32, -1.0, 1.5, 120.0);
    }

    /// Enables a deterministic headless mock audio engine for unit tests without hardware.
    #[allow(dead_code)]
    pub fn enable_mock_mode(&mut self, channels: usize, sample_rate: u32) {
        self.stop_live_io();
        let ch = channels.clamp(1, MAX_AUDIO_CHANNELS);
        let sr = sample_rate.max(8_000);
        self.init_rings(sr, ch);

        let (w_tx, w_rx) = rtrb::RingBuffer::new(4);
        let (w_ret_tx, w_ret_rx) = rtrb::RingBuffer::new(4);
        let (pb_tx, pb_rx) = rtrb::RingBuffer::new(4);
        let (pb_ret_tx, pb_ret_rx) = rtrb::RingBuffer::new(4);
        let ltc_cap = (sr as usize * LTC_RING_SECONDS).max(8_192);
        let (ltc_tx, ltc_rx) = rtrb::RingBuffer::new(ltc_cap);
        let (pt_tx, pt_rx) = rtrb::RingBuffer::new(ltc_cap);
        let (ltc_out_tx, ltc_out_rx) = rtrb::RingBuffer::new(ltc_cap);
        let (mon_tx, mon_rx) = rtrb::RingBuffer::new(ltc_cap);

        self.writer_tx = Some(w_tx);
        self.writer_ret_rx = Some(w_ret_rx);
        self.pb_tx = Some(pb_tx);
        self.pb_ret_rx = Some(pb_ret_rx);
        self.ltc_rx = Some(ltc_rx);
        self.pt_rx = Some(pt_rx);
        self.ltc_out_tx = Some(ltc_out_tx);
        self.monitor_rx = Some(mon_rx);

        self.mock_bus = Some(MockAudioBus {
            active_writer: None,
            writer_rx: w_rx,
            writer_ret_tx: w_ret_tx,
            ltc_tx,
            pt_tx,
            active_reader: None,
            pb_rx,
            pb_ret_tx,
            ltc_out_rx,
            monitor_tx: mon_tx,
        });

        self.running = true;
        self.output_running = true;
        self.active_device = Some("Mock ASIO Device".to_string());
        self.active_host = Some("Mock".to_string());
        self.active_sample_rate = sr;
        self.active_channels = ch;
        self.last_error = None;
    }

    /// Injects interleaved `f32` audio frames through the exact RT input callback processor.
    #[allow(dead_code)]
    pub fn inject_mock_input_interleaved(&mut self, interleaved: &[f32], channels: usize) {
        let Some(ref mut bus) = self.mock_bus else {
            return;
        };
        process_input_samples(
            interleaved,
            channels.max(1),
            &mut bus.active_writer,
            &mut bus.writer_rx,
            &mut bus.writer_ret_tx,
            &mut bus.ltc_tx,
            &mut bus.pt_tx,
            &mut bus.monitor_tx,
            &self.input_peaks,
            &self.shared,
        );
    }

    /// Renders interleaved `f32` output frames through the exact RT output callback processor.
    #[allow(dead_code)]
    pub fn render_mock_output_interleaved(&mut self, out: &mut [f32], channels: usize) {
        let Some(ref mut bus) = self.mock_bus else {
            out.fill(0.0);
            return;
        };
        process_output_samples(
            out,
            channels.max(1),
            &mut bus.active_reader,
            &mut bus.pb_rx,
            &mut bus.pb_ret_tx,
            &mut bus.ltc_out_rx,
            &self.shared,
        );
    }
}

impl Drop for ConsoleAudioEngine {
    fn drop(&mut self) {
        self.stop_live_io();
    }
}

/// RT-safe input callback kernel: zero heap allocations, zero mutexes, zero disk I/O.
#[allow(clippy::too_many_arguments)]
#[inline]
fn process_input_samples<T>(
    data: &[T],
    stream_channels: usize,
    active_writer: &mut Option<MultitrackRecordWriter>,
    writer_rx: &mut rtrb::Consumer<MultitrackRecordWriter>,
    writer_ret_tx: &mut rtrb::Producer<MultitrackRecordWriter>,
    ltc_tx: &mut rtrb::Producer<f32>,
    pt_tx: &mut rtrb::Producer<f32>,
    monitor_tx: &mut rtrb::Producer<u64>,
    peaks: &ChannelPeakMeters,
    shared: &RtSharedState,
) where
    T: SizedSample,
    f32: FromSample<T>,
{
    while let Ok(new_writer) = writer_rx.pop() {
        if let Some(old) = active_writer.replace(new_writer) {
            let _ = writer_ret_tx.push(old);
        }
    }

    if stream_channels == 0 || data.is_empty() {
        shared.callbacks.fetch_add(1, Ordering::Relaxed);
        return;
    }

    let copy_ch = stream_channels.min(MAX_AUDIO_CHANNELS);
    let ltc_ch = shared.ltc_channel.load(Ordering::Relaxed);
    let pt_ch = shared.pt_channel.load(Ordering::Relaxed);

    let mut frame_buf = [0.0f32; MAX_AUDIO_CHANNELS];
    let mut clipped = false;
    let mut ltc_peak = 0.0f32;
    let mut pt_peak = 0.0f32;

    for chunk in data.chunks_exact(stream_channels) {
        for c in 0..copy_ch {
            let s = <f32 as FromSample<T>>::from_sample_(chunk[c]);
            frame_buf[c] = s;
            peaks.observe(c, s);
            if s.abs() >= 0.999 {
                clipped = true;
            }
        }
        if ltc_ch < copy_ch {
            let s = frame_buf[ltc_ch];
            ltc_peak = ltc_peak.max(s.abs());
            let _ = ltc_tx.push(s);
        }
        if pt_ch < copy_ch {
            let s = frame_buf[pt_ch];
            pt_peak = pt_peak.max(s.abs());
            let _ = pt_tx.push(s);
        }
        let mon_l = frame_buf[0];
        let mon_r = if copy_ch > 1 { frame_buf[1] } else { mon_l };
        let packed = ((mon_l.to_bits() as u64) << 32) | (mon_r.to_bits() as u64);
        let _ = monitor_tx.push(packed);
        if let Some(writer) = active_writer.as_mut() {
            let w_ch = writer.channels().min(MAX_AUDIO_CHANNELS);
            if w_ch > copy_ch {
                frame_buf[copy_ch..w_ch].fill(0.0);
            }
            writer.push_frame(&frame_buf[..w_ch]);
        }
    }

    if clipped {
        shared.input_clip.store(true, Ordering::Relaxed);
    }
    if ltc_ch < copy_ch {
        shared
            .ltc_peak_bits
            .store(ltc_peak.to_bits(), Ordering::Relaxed);
    }
    if pt_ch < copy_ch {
        shared
            .pt_peak_bits
            .store(pt_peak.to_bits(), Ordering::Relaxed);
    }
    shared.callbacks.fetch_add(1, Ordering::Relaxed);
}

/// RT-safe output callback kernel: zero heap allocations, zero mutexes, zero disk I/O.
#[inline]
fn process_output_samples<T>(
    data: &mut [T],
    stream_channels: usize,
    active_reader: &mut Option<MultitrackPlaybackReader>,
    pb_rx: &mut rtrb::Consumer<MultitrackPlaybackReader>,
    pb_ret_tx: &mut rtrb::Producer<MultitrackPlaybackReader>,
    ltc_out_rx: &mut rtrb::Consumer<f32>,
    shared: &RtSharedState,
) where
    T: SizedSample + FromSample<f32>,
{
    while let Ok(new_reader) = pb_rx.pop() {
        if let Some(old) = active_reader.replace(new_reader) {
            let _ = pb_ret_tx.push(old);
        }
    }

    if stream_channels == 0 || data.is_empty() {
        shared.output_callbacks.fetch_add(1, Ordering::Relaxed);
        return;
    }

    let copy_ch = stream_channels.min(MAX_AUDIO_CHANNELS);
    let vs_enabled = shared.virtual_soundcheck.load(Ordering::Relaxed);
    let ltc_out_ch = shared.ltc_out_channel.load(Ordering::Relaxed);
    let mut frame_buf = [0.0f32; MAX_AUDIO_CHANNELS];

    for chunk in data.chunks_mut(stream_channels) {
        frame_buf[..copy_ch].fill(0.0);
        if vs_enabled {
            if let Some(reader) = active_reader.as_mut() {
                let r_ch = reader.channels().min(copy_ch);
                reader.pop_frame(&mut frame_buf[..r_ch]);
            }
        }
        if ltc_out_ch < copy_ch {
            if let Ok(s) = ltc_out_rx.pop() {
                frame_buf[ltc_out_ch] = s;
            }
        }
        for c in 0..copy_ch {
            chunk[c] = T::from_sample(frame_buf[c]);
        }
        for slot in chunk.iter_mut().skip(copy_ch) {
            *slot = T::from_sample(0.0f32);
        }
    }

    shared.output_callbacks.fetch_add(1, Ordering::Relaxed);
}

fn resolve_cpal_device(
    hint: Option<&str>,
    need_input: bool,
) -> Result<(cpal::Device, String, AudioDeviceInfo), String> {
    let hosts = cpal::available_hosts();
    if hosts.is_empty() {
        return Err("No cpal audio hosts available on this system".to_string());
    }

    let needle = hint.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());

    // First pass: look across all available hosts (ASIO prioritized when no hint is given).
    let mut ordered_hosts = hosts.clone();
    ordered_hosts.sort_by_key(|h| if h.name().eq_ignore_ascii_case("asio") { 0 } else { 1 });

    let mut fallback_candidate: Option<(cpal::Device, String, AudioDeviceInfo)> = None;

    for hid in ordered_hosts {
        let Ok(host) = cpal::host_from_id(hid) else {
            continue;
        };
        let host_name = hid.name().to_string();
        let is_asio = host_name.eq_ignore_ascii_case("asio");
        let Ok(devices) = host.devices() else {
            continue;
        };
        for dev in devices {
            let name = dev
                .description()
                .map(|d| d.name().to_string())
                .unwrap_or_default();
            if name.trim().is_empty() {
                continue;
            }
            let id = dev
                .id()
                .map(|i| i.to_string())
                .unwrap_or_else(|_| format!("{host_name}:{name}"));

            // When a specific device hint is provided, match name/id before probing configs
            // so unrelated ASIO drivers are never DLL-loaded via COM.
            if let Some(ref q) = needle {
                if id.to_ascii_lowercase() != *q && !name.to_ascii_lowercase().contains(q) {
                    continue;
                }
            }

            let max_in = dev
                .supported_input_configs()
                .map(|it| it.map(|r| r.channels()).max().unwrap_or(0))
                .unwrap_or(0);
            let max_out = dev
                .supported_output_configs()
                .map(|it| it.map(|r| r.channels()).max().unwrap_or(0))
                .unwrap_or(0);

            if need_input && max_in == 0 {
                continue;
            }
            if !need_input && max_out == 0 {
                continue;
            }

            let info = AudioDeviceInfo {
                id: id.clone(),
                name: name.clone(),
                host_name: host_name.clone(),
                is_asio,
                max_input_channels: max_in,
                max_output_channels: max_out,
                supported_sample_rates: Vec::new(),
                default_sample_rate: 48_000,
            };

            if let Some(ref q) = needle {
                if id.to_ascii_lowercase() == *q || name.to_ascii_lowercase().contains(q) {
                    return Ok((dev, host_name, info));
                }
            } else if fallback_candidate.is_none() {
                fallback_candidate = Some((dev, host_name.clone(), info));
                if is_asio {
                    return Ok(fallback_candidate.unwrap());
                }
            }
        }
    }

    if needle.is_none() {
        // Also try default host's default device if enumeration yielded nothing usable.
        let def_host = cpal::default_host();
        let def_dev = if need_input {
            def_host.default_input_device()
        } else {
            def_host.default_output_device()
        };
        if let Some(dev) = def_dev {
            let name = dev
                .description()
                .map(|d| d.name().to_string())
                .unwrap_or_else(|_| "Default Audio Device".to_string());
            let id = dev.id().map(|i| i.to_string()).unwrap_or_else(|_| name.clone());
            let host_name = def_host.id().name().to_string();
            let info = AudioDeviceInfo {
                id,
                name,
                host_name: host_name.clone(),
                is_asio: def_host.id().name().eq_ignore_ascii_case("asio"),
                max_input_channels: if need_input { 2 } else { 0 },
                max_output_channels: if !need_input { 2 } else { 0 },
                supported_sample_rates: Vec::new(),
                default_sample_rate: 48_000,
            };
            return Ok((dev, host_name, info));
        }
        if let Some(cand) = fallback_candidate {
            return Ok(cand);
        }
    }

    Err(match hint {
        Some(h) => format!("Audio device '{h}' not found"),
        None => "No suitable audio input/output device found".to_string(),
    })
}

fn select_stream_config(
    dev: &cpal::Device,
    is_input: bool,
    desired_sr: u32,
    desired_ch: usize,
    buffer_frames: u32,
) -> Result<(StreamConfig, SampleFormat), String> {
    let default_cfg = if is_input {
        dev.default_input_config()
    } else {
        dev.default_output_config()
    };
    let ranges: Vec<SupportedStreamConfigRange> = if is_input {
        dev.supported_input_configs()
            .map(|it| it.collect())
            .unwrap_or_default()
    } else {
        dev.supported_output_configs()
            .map(|it| it.collect())
            .unwrap_or_default()
    };

    let want_ch = desired_ch.clamp(1, MAX_AUDIO_CHANNELS) as u16;
    let best = ranges
        .iter()
        .filter(|r| r.min_sample_rate() <= desired_sr && desired_sr <= r.max_sample_rate())
        .max_by_key(|r| {
            let ch_score = if r.channels() == want_ch {
                1000
            } else if r.channels() > want_ch {
                500 - (r.channels() - want_ch) as i32
            } else {
                r.channels() as i32
            };
            let fmt_score = match r.sample_format() {
                SampleFormat::F32 => 40,
                SampleFormat::I32 => 30,
                SampleFormat::I24 => 25,
                SampleFormat::I16 => 20,
                _ => 10,
            };
            (ch_score, fmt_score)
        });

    let (channels, sample_rate, sample_format) = if let Some(r) = best {
        (r.channels().min(want_ch).max(1), desired_sr, r.sample_format())
    } else if let Ok(def) = default_cfg {
        (
            def.channels().min(want_ch).max(1),
            def.sample_rate(),
            def.sample_format(),
        )
    } else {
        return Err("Device exposes no supported stream configurations".to_string());
    };

    let buffer_size = if buffer_frames > 0 {
        BufferSize::Fixed(buffer_frames)
    } else {
        BufferSize::Default
    };

    Ok((
        StreamConfig {
            channels,
            sample_rate,
            buffer_size,
        },
        sample_format,
    ))
}

#[allow(clippy::too_many_arguments)]
fn build_input_stream_for_format(
    dev: &cpal::Device,
    cfg: StreamConfig,
    fmt: SampleFormat,
    writer_rx: rtrb::Consumer<MultitrackRecordWriter>,
    writer_ret_tx: rtrb::Producer<MultitrackRecordWriter>,
    ltc_tx: rtrb::Producer<f32>,
    pt_tx: rtrb::Producer<f32>,
    monitor_tx: rtrb::Producer<u64>,
    peaks: ChannelPeakMeters,
    shared: Arc<RtSharedState>,
) -> Result<Stream, String> {
    fn open_typed<T>(
        dev: &cpal::Device,
        cfg: StreamConfig,
        mut writer_rx: rtrb::Consumer<MultitrackRecordWriter>,
        mut writer_ret_tx: rtrb::Producer<MultitrackRecordWriter>,
        mut ltc_tx: rtrb::Producer<f32>,
        mut pt_tx: rtrb::Producer<f32>,
        mut monitor_tx: rtrb::Producer<u64>,
        peaks: ChannelPeakMeters,
        shared: Arc<RtSharedState>,
    ) -> Result<Stream, String>
    where
        T: SizedSample + Send + 'static,
        f32: FromSample<T>,
    {
        let ch = cfg.channels as usize;
        let mut active_writer: Option<MultitrackRecordWriter> = None;
        let err_shared = Arc::clone(&shared);
        dev.build_input_stream(
            cfg,
            move |data: &[T], _| {
                process_input_samples(
                    data,
                    ch,
                    &mut active_writer,
                    &mut writer_rx,
                    &mut writer_ret_tx,
                    &mut ltc_tx,
                    &mut pt_tx,
                    &mut monitor_tx,
                    &peaks,
                    &shared,
                );
            },
            move |err| {
                if let Ok(mut g) = err_shared.stream_error_msg.try_lock() {
                    if g.is_none() {
                        *g = Some(format!("Audio input stream error: {err}"));
                    }
                }
                err_shared.stream_error_flag.store(true, Ordering::Release);
            },
            None,
        )
        .map_err(|e| format!("build_input_stream failed: {e}"))
    }

    match fmt {
        SampleFormat::F32 => open_typed::<f32>(
            dev, cfg, writer_rx, writer_ret_tx, ltc_tx, pt_tx, monitor_tx, peaks, shared,
        ),
        SampleFormat::F64 => open_typed::<f64>(
            dev, cfg, writer_rx, writer_ret_tx, ltc_tx, pt_tx, monitor_tx, peaks, shared,
        ),
        SampleFormat::I16 => open_typed::<i16>(
            dev, cfg, writer_rx, writer_ret_tx, ltc_tx, pt_tx, monitor_tx, peaks, shared,
        ),
        SampleFormat::I24 => open_typed::<cpal::I24>(
            dev, cfg, writer_rx, writer_ret_tx, ltc_tx, pt_tx, monitor_tx, peaks, shared,
        ),
        SampleFormat::I32 => open_typed::<i32>(
            dev, cfg, writer_rx, writer_ret_tx, ltc_tx, pt_tx, monitor_tx, peaks, shared,
        ),
        SampleFormat::U16 => open_typed::<u16>(
            dev, cfg, writer_rx, writer_ret_tx, ltc_tx, pt_tx, monitor_tx, peaks, shared,
        ),
        other => Err(format!("Unsupported input sample format: {other}")),
    }
}

fn build_output_stream_for_format(
    dev: &cpal::Device,
    cfg: StreamConfig,
    fmt: SampleFormat,
    pb_rx: rtrb::Consumer<MultitrackPlaybackReader>,
    pb_ret_tx: rtrb::Producer<MultitrackPlaybackReader>,
    ltc_out_rx: rtrb::Consumer<f32>,
    shared: Arc<RtSharedState>,
) -> Result<Stream, String> {
    fn open_typed<T>(
        dev: &cpal::Device,
        cfg: StreamConfig,
        mut pb_rx: rtrb::Consumer<MultitrackPlaybackReader>,
        mut pb_ret_tx: rtrb::Producer<MultitrackPlaybackReader>,
        mut ltc_out_rx: rtrb::Consumer<f32>,
        shared: Arc<RtSharedState>,
    ) -> Result<Stream, String>
    where
        T: SizedSample + FromSample<f32> + Send + 'static,
    {
        let ch = cfg.channels as usize;
        let mut active_reader: Option<MultitrackPlaybackReader> = None;
        let err_shared = Arc::clone(&shared);
        dev.build_output_stream(
            cfg,
            move |data: &mut [T], _| {
                process_output_samples(
                    data,
                    ch,
                    &mut active_reader,
                    &mut pb_rx,
                    &mut pb_ret_tx,
                    &mut ltc_out_rx,
                    &shared,
                );
            },
            move |err| {
                if let Ok(mut g) = err_shared.stream_error_msg.try_lock() {
                    if g.is_none() {
                        *g = Some(format!("Audio output stream error: {err}"));
                    }
                }
                err_shared.stream_error_flag.store(true, Ordering::Release);
            },
            None,
        )
        .map_err(|e| format!("build_output_stream failed: {e}"))
    }

    match fmt {
        SampleFormat::F32 => open_typed::<f32>(dev, cfg, pb_rx, pb_ret_tx, ltc_out_rx, shared),
        SampleFormat::F64 => open_typed::<f64>(dev, cfg, pb_rx, pb_ret_tx, ltc_out_rx, shared),
        SampleFormat::I16 => open_typed::<i16>(dev, cfg, pb_rx, pb_ret_tx, ltc_out_rx, shared),
        SampleFormat::I24 => open_typed::<cpal::I24>(dev, cfg, pb_rx, pb_ret_tx, ltc_out_rx, shared),
        SampleFormat::I32 => open_typed::<i32>(dev, cfg, pb_rx, pb_ret_tx, ltc_out_rx, shared),
        SampleFormat::U16 => open_typed::<u16>(dev, cfg, pb_rx, pb_ret_tx, ltc_out_rx, shared),
        other => Err(format!("Unsupported output sample format: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_engine::multitrack_ring::{MultitrackPlaybackPool, MultitrackRecordPool};
    use combine_engine::timecode::{LtcEncoder, TimecodeRate};
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    struct CountingAllocator;

    thread_local! {
        static TRACK_ALLOCS: Cell<bool> = const { Cell::new(false) };
        static ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
    }

    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;

    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            TRACK_ALLOCS.with(|on| {
                if on.get() {
                    ALLOC_COUNT.with(|c| c.set(c.get() + 1));
                }
            });
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    fn count_allocs_on_current_thread<F: FnOnce()>(f: F) -> usize {
        ALLOC_COUNT.with(|c| c.set(0));
        TRACK_ALLOCS.with(|on| on.set(true));
        f();
        TRACK_ALLOCS.with(|on| on.set(false));
        ALLOC_COUNT.with(|c| c.get())
    }

    #[test]
    fn enumerate_audio_devices_is_safe_when_headless() {
        let devices = enumerate_audio_devices();
        for d in &devices {
            assert!(!d.name.is_empty());
            assert!(!d.host_name.is_empty());
            if d.is_asio {
                // ASIO enumeration must stay registry/name-only without loading driver DLLs.
                assert_eq!(d.max_input_channels, 0);
                assert_eq!(d.max_output_channels, 0);
                assert_eq!(d.default_sample_rate, 48_000);
            }
        }
    }

    #[test]
    fn mock_capture_routes_multitrack_and_ltc_and_soundcheck_with_zero_rt_allocations() {
        let sr = 48_000u32;
        let channels = 8usize;
        let ltc_ch = 5usize;

        let mut engine = ConsoleAudioEngine::new(ConsoleAudioConfig {
            sample_rate: sr,
            input_channels: channels,
            output_channels: channels,
            ltc_input_channel: Some(ltc_ch),
            pt_channel: Some(4),
            ..Default::default()
        });
        engine.enable_mock_mode(channels, sr);

        let rec_pool = MultitrackRecordPool::with_seconds(channels, sr, 2.0, 0.5);
        let (writer, mut rec_reader) = rec_pool.split();
        assert!(engine.attach_recorder_writer(writer));

        // Synthesize 6 frames of LTC on channel 5 and sine wave on channel 0 + pilot tone on channel 4.
        let target_tc = Timecode::new(1, 2, 3, 4, TimecodeRate::Fps25).unwrap();
        let mut enc = LtcEncoder::new(sr, target_tc);
        let mut ltc_mono = Vec::new();
        enc.encode_frames(6, &mut ltc_mono);

        let frames = ltc_mono.len();
        let mut interleaved = vec![0.0f32; frames * channels];
        for f in 0..frames {
            interleaved[f * channels] = ((f as f32) * 0.05).sin() * 0.6;
            interleaved[f * channels + 4] = ((f as f32) * 0.3).sin() * 0.2;
            interleaved[f * channels + ltc_ch] = ltc_mono[f];
        }

        // First call swaps in writer, subsequent calls must allocate zero times on the RT path.
        let half = (frames / 2) * channels;
        engine.inject_mock_input_interleaved(&interleaved[..half], channels);
        let allocs_in = count_allocs_on_current_thread(|| {
            engine.inject_mock_input_interleaved(&interleaved[half..], channels);
        });
        assert_eq!(allocs_in, 0, "RT input callback must not heap-allocate");

        let st = engine.status();
        assert!(st.running);
        assert_eq!(st.callbacks, 2);
        assert!(!st.input_clip);
        assert!(engine.input_peak(0) > 0.4);
        assert!(engine.poll_pilot_tone());

        // Drain multitrack record pool for channel 0 & channel 5.
        let mut ch0 = vec![0.0f32; frames];
        let mut ch5 = vec![0.0f32; frames];
        let n0 = rec_reader.drain_channel(0, &mut ch0);
        let n5 = rec_reader.drain_channel(ltc_ch, &mut ch5);
        assert_eq!(n0, frames);
        assert_eq!(n5, frames);
        assert!((ch0[10] - interleaved[10 * channels]).abs() < 1e-6);

        // Drain SPSC LTC ring off-RT into LtcDecoder.
        let mut decoder = LtcDecoder::new(sr);
        let decoded = engine.poll_ltc_into(&mut decoder);
        assert!(decoded.is_some());
        assert_eq!(decoder.telemetry().detected_rate, Some(TimecodeRate::Fps25));

        // Virtual Soundcheck playback framing (zero-alloc RT output).
        let pb_pool = MultitrackPlaybackPool::new(channels, 4096);
        let (mut pb_writer, pb_reader) = pb_pool.split();
        let src_ch0: Vec<f32> = (0..512).map(|i| (i as f32) * 0.001).collect();
        let src_ch2: Vec<f32> = (0..512).map(|i| -(i as f32) * 0.001).collect();
        assert_eq!(pb_writer.fill_channel(0, &src_ch0), 512);
        assert_eq!(pb_writer.fill_channel(2, &src_ch2), 512);
        engine.set_virtual_soundcheck(true, Some(pb_reader));

        let mut out_buf = vec![0.0f32; 256 * channels];
        engine.render_mock_output_interleaved(&mut out_buf, channels);
        let mut out_buf2 = vec![0.0f32; 256 * channels];
        let allocs_out = count_allocs_on_current_thread(|| {
            engine.render_mock_output_interleaved(&mut out_buf2, channels);
        });
        assert_eq!(allocs_out, 0, "RT output callback must not heap-allocate");
        assert!((out_buf[channels] - src_ch0[1]).abs() < 1e-6);
        assert!((out_buf[2 * channels + 2] - src_ch2[2]).abs() < 1e-6);
        assert!((out_buf2[0] - src_ch0[256]).abs() < 1e-6);
    }

    #[test]
    fn monitor_true_peak_meter_and_limiter_helper_clamp_intersample_peaks() {
        let sr = 48_000u32;
        let channels = 2usize;
        let mut engine = ConsoleAudioEngine::new(ConsoleAudioConfig {
            sample_rate: sr,
            input_channels: channels,
            output_channels: channels,
            ..Default::default()
        });
        engine.enable_mock_mode(channels, sr);
        engine.set_monitor_true_peak_ceiling(-1.0);

        // Inter-sample peak > 0 dBTP (quarter-sample-rate 1.2x sine shifted by pi/4).
        let frames = 1024usize;
        let mut interleaved = vec![0.0f32; frames * channels];
        for f in 0..frames {
            let s = 1.2 * (std::f32::consts::FRAC_PI_2 * f as f32 + std::f32::consts::FRAC_PI_4).sin();
            interleaved[f * channels] = s;
            interleaved[f * channels + 1] = s;
        }
        engine.inject_mock_input_interleaved(&interleaved, channels);

        let mut mon_l = Vec::new();
        let mut mon_r = Vec::new();
        let drained = engine.drain_monitor_stereo(&mut mon_l, &mut mon_r, frames);
        assert_eq!(drained, frames);

        let pre_tp = engine.monitor_true_peak();
        assert!(pre_tp.hold_peak_dbtp > 0.0, "expected >0 dBTP before limiting, got {:?}", pre_tp);
        assert!(engine.status().monitor_true_peak_dbtp > 0.0);

        let limited = engine.apply_monitor_ceiling_limiter(&mut mon_l, &mut mon_r);
        assert!(limited.hold_peak_dbtp <= -0.85, "expected <= -0.85 dBTP after limiter, got {:?}", limited);
    }

    #[test]
    fn stream_error_transitions_running_to_false_and_surfaces_last_error() {
        let mut engine = ConsoleAudioEngine::default();
        engine.enable_mock_mode(8, 48_000);
        assert!(engine.status().running);
        assert!(engine.status().last_error.is_none());

        engine.report_stream_fault("ASIO interface unplugged");
        let st = engine.status();
        assert!(!st.running, "stream error must transition running to false");
        assert!(!st.output_running);
        assert_eq!(st.last_error.as_deref(), Some("ASIO interface unplugged"));

        // Re-enabling mock mode clears previous error state.
        engine.enable_mock_mode(8, 48_000);
        assert!(engine.status().running);
        assert!(engine.status().last_error.is_none());

        // Simulating raw RT error callback flag without calling report_stream_fault first.
        engine.shared.stream_error_flag.store(true, Ordering::Release);
        assert!(!engine.status().running, "status() must immediately report running=false on stream_error_flag");
        assert!(!engine.poll_stream_health());
        assert!(!engine.running);
        assert!(engine.status().last_error.is_some());
    }
}
