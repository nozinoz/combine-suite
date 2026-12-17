//! Non-RT FOH Mix Recording (24-bit WAV + `.cue`) & Broadcast Offload worker (`Scope::Observe`).
//! Consumes live conditioned stereo `f32` PCM frames from `\\.\pipe\combine-pcm-tap`
//! (`COMBINE_PCM_TAP_PIPE`) or a lock-free `TapRing` on a dedicated background thread
//! without ever touching DECKS audio threads.

use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_PCM_TAP_PIPE: &str = r"\\.\pipe\combine-pcm-tap";
pub const ENV_PCM_TAP_PIPE: &str = "COMBINE_PCM_TAP_PIPE";
const DEFAULT_RING_FRAMES: usize = 65_536;

pub fn pcm_tap_pipe_name() -> String {
    std::env::var(ENV_PCM_TAP_PIPE)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PCM_TAP_PIPE.to_string())
}

/// Lock-free, zero-`unsafe` SPSC stereo PCM ring buffer packing `(l: f32, r: f32)` into `AtomicU64`.
pub struct TapRing {
    slots: Vec<AtomicU64>,
    capacity: usize,
    head: AtomicUsize,
    tail: AtomicUsize,
    dropped: AtomicU64,
}

impl TapRing {
    pub fn new(capacity: usize) -> Arc<Self> {
        let cap = capacity.max(64);
        let mut slots = Vec::with_capacity(cap);
        for _ in 0..cap {
            slots.push(AtomicU64::new(0));
        }
        Arc::new(Self {
            slots,
            capacity: cap,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            dropped: AtomicU64::new(0),
        })
    }

    pub fn push_frame(&self, left: f32, right: f32) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        let next = (head + 1) % self.capacity;
        if next == tail {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let packed = ((left.to_bits() as u64) << 32) | (right.to_bits() as u64);
        self.slots[head].store(packed, Ordering::Relaxed);
        self.head.store(next, Ordering::Release);
        true
    }

    #[allow(dead_code)]
    pub fn push_slice(&self, frames: &[(f32, f32)]) -> usize {
        let mut pushed = 0;
        for &(l, r) in frames {
            if self.push_frame(l, r) {
                pushed += 1;
            }
        }
        pushed
    }

    pub fn pop_batch(&self, out: &mut Vec<(f32, f32)>, max_frames: usize) -> usize {
        let mut tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        let mut count = 0;
        while tail != head && count < max_frames {
            let packed = self.slots[tail].load(Ordering::Relaxed);
            let left = f32::from_bits((packed >> 32) as u32);
            let right = f32::from_bits((packed & 0xFFFF_FFFF) as u32);
            out.push((left, right));
            tail = (tail + 1) % self.capacity;
            count += 1;
        }
        if count > 0 {
            self.tail.store(tail, Ordering::Release);
        }
        count
    }

    pub fn dropped_frames(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CueMarker {
    pub performer: String,
    pub title: String,
    pub offset_secs: f64,
}

/// Formats a standard `.cue` sheet with `MM:SS:FF` (75 frames/sec) track timestamps.
pub fn format_cue_sheet(wav_file_name: &str, markers: &[CueMarker]) -> String {
    let mut out = String::new();
    out.push_str("PERFORMER \"Combine FOH\"\n");
    out.push_str("TITLE \"FOH Mix Recording\"\n");
    out.push_str(&format!("FILE \"{}\" WAVE\n", wav_file_name.replace('"', "'")));
    let list: Vec<CueMarker> = if markers.is_empty() {
        vec![CueMarker {
            performer: "Combine FOH".to_string(),
            title: "Live Mix".to_string(),
            offset_secs: 0.0,
        }]
    } else {
        markers.to_vec()
    };
    for (idx, m) in list.iter().enumerate() {
        let total_frames = (m.offset_secs.max(0.0) * 75.0).round() as u64;
        let ff = total_frames % 75;
        let total_secs = total_frames / 75;
        let ss = total_secs % 60;
        let mm = total_secs / 60;
        out.push_str(&format!("  TRACK {:02} AUDIO\n", idx + 1));
        out.push_str(&format!(
            "    TITLE \"{}\"\n",
            m.title.replace('"', "'")
        ));
        if !m.performer.trim().is_empty() {
            out.push_str(&format!(
                "    PERFORMER \"{}\"\n",
                m.performer.replace('"', "'")
            ));
        }
        out.push_str(&format!("    INDEX 01 {mm:02}:{ss:02}:{ff:02}\n"));
    }
    out
}

/// Formats seconds as `HH:MM:SS` for YouTube / VOD chapter timestamps.
pub fn format_hhmmss(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Formats markers into YouTube-compatible `HH:MM:SS Title` chapters text.
pub fn format_chapters_txt(markers: &[CueMarker]) -> String {
    if markers.is_empty() {
        return "00:00:00 Live Mix\n".to_string();
    }
    let mut sorted = markers.to_vec();
    sorted.sort_by(|a, b| a.offset_secs.total_cmp(&b.offset_secs));
    let mut out = String::new();
    if sorted[0].offset_secs >= 1.0 {
        out.push_str("00:00:00 Intro\n");
    }
    for m in &sorted {
        let title = if m.performer.trim().is_empty() {
            m.title.trim().to_string()
        } else {
            format!("{} - {}", m.performer.trim(), m.title.trim())
        };
        out.push_str(&format!("{} {}\n", format_hhmmss(m.offset_secs), title));
    }
    out
}

/// Encodes one normalized `f32` PCM sample into signed 24-bit little-endian bytes.
#[inline]
pub fn encode_f32_to_i24_le(sample: f32) -> [u8; 3] {
    let clamped = if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let s = (clamped * 8_388_607.0).round() as i32;
    let le = s.to_le_bytes();
    [le[0], le[1], le[2]]
}

/// Decodes one signed 24-bit little-endian sample into normalized `f32`.
#[inline]
pub fn decode_i24_le_to_f32(bytes: [u8; 3]) -> f32 {
    let sign = if (bytes[2] & 0x80) != 0 { 0xFF } else { 0x00 };
    let val = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], sign]);
    (val as f32) / 8_388_608.0
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FohStatus {
    pub active: bool,
    pub recording: bool,
    pub broadcasting: bool,
    pub pipe_connected: bool,
    pub sample_rate: u32,
    pub frames_captured: u64,
    pub bytes_written: u64,
    pub dropped_frames: u64,
    pub peak_l: f32,
    pub peak_r: f32,
    pub output_path: Option<PathBuf>,
    pub cue_path: Option<PathBuf>,
    pub broadcast_target: Option<String>,
    pub pipe_name: Option<String>,
    pub last_error: Option<String>,
}

pub fn default_recordings_dir() -> PathBuf {
    if let Ok(p) = std::env::var("COMBINE_FOH_DIR") {
        let t = p.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    crate::telemetry::combine_data_dir().join("foh-recordings")
}

pub fn generate_wav_path() -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    default_recordings_dir().join(format!("foh-{ts}.wav"))
}

#[derive(Clone, Debug)]
pub struct FohJobConfig {
    pub wav_path: Option<PathBuf>,
    pub cue_path: Option<PathBuf>,
    pub broadcast_addr: Option<SocketAddr>,
    pub pipe_name: Option<String>,
    pub sample_rate: u32,
}

pub struct FohWorker {
    ring: Arc<TapRing>,
    status: Arc<Mutex<FohStatus>>,
    cues: Arc<Mutex<Vec<CueMarker>>>,
    started_at: Option<Instant>,
    stop_flag: Option<Arc<AtomicBool>>,
    writer_handle: Option<JoinHandle<()>>,
    pipe_handle: Option<JoinHandle<()>>,
}

impl Default for FohWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl FohWorker {
    pub fn new() -> Self {
        Self {
            ring: TapRing::new(DEFAULT_RING_FRAMES),
            status: Arc::new(Mutex::new(FohStatus::default())),
            cues: Arc::new(Mutex::new(Vec::new())),
            started_at: None,
            stop_flag: None,
            writer_handle: None,
            pipe_handle: None,
        }
    }

    #[allow(dead_code)]
    pub fn ring(&self) -> Arc<TapRing> {
        Arc::clone(&self.ring)
    }

    pub fn status(&self) -> FohStatus {
        let mut st = self.status.lock().map(|g| g.clone()).unwrap_or_default();
        st.dropped_frames = self.ring.dropped_frames();
        st
    }

    /// Records a track marker in the companion `.cue` sheet (deduplicating identical consecutive titles).
    pub fn record_cue_marker(&self, performer: &str, title: &str) {
        let t = title.trim();
        if t.is_empty() {
            return;
        }
        let elapsed = self
            .started_at
            .map_or(0.0, |st| st.elapsed().as_secs_f64());
        if let Ok(mut g) = self.cues.lock() {
            if g.last().is_some_and(|last| last.title == t) {
                return;
            }
            let offset_secs = if g.is_empty() { 0.0 } else { elapsed };
            g.push(CueMarker {
                performer: performer.trim().to_string(),
                title: t.to_string(),
                offset_secs,
            });
        }
    }

    pub fn start(&mut self, cfg: FohJobConfig) -> Result<(), String> {
        self.stop();

        if cfg.wav_path.is_none() && cfg.broadcast_addr.is_none() {
            return Err("Select 24-bit WAV recording or broadcast target before starting FOH I/O".into());
        }

        let cue_path = cfg.cue_path.clone().or_else(|| {
            cfg.wav_path
                .as_ref()
                .map(|p| p.with_extension("cue"))
        });

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_writer = Arc::clone(&stop_flag);
        let ring = Arc::clone(&self.ring);
        let status = Arc::clone(&self.status);
        let cues = Arc::clone(&self.cues);
        if let Ok(mut c) = cues.lock() {
            c.clear();
        }
        self.started_at = Some(Instant::now());

        {
            let mut g = status.lock().unwrap();
            *g = FohStatus {
                active: true,
                recording: cfg.wav_path.is_some(),
                broadcasting: cfg.broadcast_addr.is_some(),
                pipe_connected: false,
                sample_rate: cfg.sample_rate.max(8_000),
                output_path: cfg.wav_path.clone(),
                cue_path: cue_path.clone(),
                broadcast_target: cfg.broadcast_addr.map(|a| a.to_string()),
                pipe_name: cfg.pipe_name.clone(),
                ..Default::default()
            };
        }

        if let Some(ref pipe_name) = cfg.pipe_name {
            let p_name = pipe_name.clone();
            let p_ring = Arc::clone(&self.ring);
            let p_status = Arc::clone(&self.status);
            let p_stop = Arc::clone(&stop_flag);
            let p_handle = std::thread::Builder::new()
                .name("console-pcm-tap-rx".into())
                .spawn(move || run_pcm_pipe_reader(&p_name, p_ring, p_status, p_stop))
                .map_err(|e| format!("Could not spawn PCM tap reader: {e}"))?;
            self.pipe_handle = Some(p_handle);
        }

        let mut cfg_with_cue = cfg;
        cfg_with_cue.cue_path = cue_path;
        let writer_handle = std::thread::Builder::new()
            .name("console-foh-io".into())
            .spawn(move || run_foh_worker(ring, status, cues, stop_writer, cfg_with_cue))
            .map_err(|e| format!("Could not spawn FOH worker: {e}"))?;

        self.stop_flag = Some(stop_flag);
        self.writer_handle = Some(writer_handle);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(handle) = self.pipe_handle.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.writer_handle.take() {
            let _ = handle.join();
        }
        if let Ok(mut g) = self.status.lock() {
            g.active = false;
            g.recording = false;
            g.broadcasting = false;
            g.pipe_connected = false;
        }
    }
}

impl Drop for FohWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_pcm_pipe_reader(
    pipe_name: &str,
    ring: Arc<TapRing>,
    status: Arc<Mutex<FohStatus>>,
    stop: Arc<AtomicBool>,
) {
    let mut carry = Vec::<u8>::with_capacity(8);
    let mut buf = [0u8; 4096];

    while !stop.load(Ordering::Acquire) {
        match OpenOptions::new().read(true).open(pipe_name) {
            Ok(mut file) => {
                if let Ok(mut g) = status.lock() {
                    g.pipe_connected = true;
                }
                carry.clear();
                while !stop.load(Ordering::Acquire) {
                    match file.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            carry.extend_from_slice(&buf[..n]);
                            let aligned = (carry.len() / 8) * 8;
                            for chunk in carry[..aligned].chunks_exact(8) {
                                let l = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                                let r = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
                                ring.push_frame(l, r);
                            }
                            if aligned > 0 {
                                carry.drain(..aligned);
                            }
                        }
                        Err(_) => break,
                    }
                }
                if let Ok(mut g) = status.lock() {
                    g.pipe_connected = false;
                }
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn run_foh_worker(
    ring: Arc<TapRing>,
    status: Arc<Mutex<FohStatus>>,
    cues: Arc<Mutex<Vec<CueMarker>>>,
    stop: Arc<AtomicBool>,
    cfg: FohJobConfig,
) {
    let sr = cfg.sample_rate.max(8_000);
    let mut wav_writer = match cfg.wav_path.as_ref() {
        Some(path) => match open_wav_writer_24(path, sr) {
            Ok(w) => Some(w),
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(e);
                    g.recording = false;
                }
                None
            }
        },
        None => None,
    };

    let mut tcp_sink = match cfg.broadcast_addr {
        Some(addr) => match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
            Ok(s) => {
                let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
                Some(s)
            }
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(format!("Broadcast connect failed: {e}"));
                    g.broadcasting = false;
                }
                None
            }
        },
        None => None,
    };

    let mut batch = Vec::with_capacity(2048);
    let mut pcm_bytes = Vec::with_capacity(2048 * 6);
    let mut data_bytes: u64 = 0;

    loop {
        batch.clear();
        let popped = ring.pop_batch(&mut batch, 2048);
        if popped > 0 {
            pcm_bytes.clear();
            let mut pk_l = 0.0_f32;
            let mut pk_r = 0.0_f32;
            for &(l, r) in &batch {
                pk_l = pk_l.max(l.abs());
                pk_r = pk_r.max(r.abs());
                // 24-bit signed little-endian PCM
                pcm_bytes.extend_from_slice(&encode_f32_to_i24_le(l));
                pcm_bytes.extend_from_slice(&encode_f32_to_i24_le(r));
            }

            if let Some(w) = wav_writer.as_mut() {
                if let Err(e) = w.write_all(&pcm_bytes) {
                    if let Ok(mut g) = status.lock() {
                        g.last_error = Some(format!("WAV write failed: {e}"));
                    }
                    wav_writer = None;
                }
            }

            if let Some(sock) = tcp_sink.as_mut() {
                if let Err(e) = sock.write_all(&pcm_bytes) {
                    if let Ok(mut g) = status.lock() {
                        g.last_error = Some(format!("Broadcast write failed: {e}"));
                        g.broadcasting = false;
                    }
                    tcp_sink = None;
                }
            }

            data_bytes += pcm_bytes.len() as u64;
            if let Ok(mut g) = status.lock() {
                g.frames_captured += popped as u64;
                g.bytes_written = data_bytes;
                g.peak_l = pk_l;
                g.peak_r = pk_r;
            }
        } else {
            if stop.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    if let Some(w) = wav_writer {
        if let Err(e) = finalize_wav_writer(w, data_bytes) {
            if let Ok(mut g) = status.lock() {
                g.last_error = Some(e);
            }
        } else if let (Some(wav_p), Some(cue_p)) = (cfg.wav_path.as_ref(), cfg.cue_path.as_ref()) {
            let wav_name = wav_p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("foh.wav");
            let marker_list = cues.lock().map(|g| g.clone()).unwrap_or_default();
            let cue_text = format_cue_sheet(wav_name, &marker_list);
            let _ = fs::write(cue_p, cue_text);
        }
    }
    if let Some(mut sock) = tcp_sink {
        let _ = sock.flush();
    }
    if let Ok(mut g) = status.lock() {
        g.active = false;
        g.recording = false;
        g.broadcasting = false;
    }
}

pub fn open_wav_writer_24(path: &Path, sample_rate: u32) -> Result<BufWriter<File>, String> {
    open_wav_writer_24_channels(path, sample_rate, 2)
}

pub fn open_wav_writer_24_channels(
    path: &Path,
    sample_rate: u32,
    channels: u16,
) -> Result<BufWriter<File>, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create WAV dir: {e}"))?;
        }
    }
    let file =
        File::create(path).map_err(|e| format!("Could not create {}: {e}", path.display()))?;
    let mut w = BufWriter::new(file);
    let header = build_wav_header_24_channels(sample_rate, channels, 0);
    w.write_all(&header)
        .map_err(|e| format!("WAV header write failed: {e}"))?;
    Ok(w)
}

pub fn finalize_wav_writer(mut w: BufWriter<File>, data_bytes: u64) -> Result<(), String> {
    w.flush().map_err(|e| format!("WAV flush failed: {e}"))?;
    let mut file = w.into_inner().map_err(|e| format!("WAV unwrap failed: {e}"))?;
    let clamped_data = data_bytes.min(u32::MAX as u64 - 36) as u32;
    let riff_size = clamped_data + 36;
    file.seek(SeekFrom::Start(4))
        .map_err(|e| format!("WAV seek failed: {e}"))?;
    file.write_all(&riff_size.to_le_bytes())
        .map_err(|e| format!("WAV RIFF patch failed: {e}"))?;
    file.seek(SeekFrom::Start(40))
        .map_err(|e| format!("WAV seek failed: {e}"))?;
    file.write_all(&clamped_data.to_le_bytes())
        .map_err(|e| format!("WAV data patch failed: {e}"))?;
    file.flush().map_err(|e| format!("WAV flush failed: {e}"))?;
    Ok(())
}

/// Builds a standard 44-byte stereo 24-bit PCM RIFF/WAVE header.
#[allow(dead_code)]
pub fn build_wav_header_24(sample_rate: u32, data_bytes: u32) -> [u8; 44] {
    build_wav_header_24_channels(sample_rate, 2, data_bytes)
}

/// Builds a standard 44-byte `channels`-channel 24-bit PCM RIFF/WAVE header.
pub fn build_wav_header_24_channels(sample_rate: u32, channels: u16, data_bytes: u32) -> [u8; 44] {
    let ch = channels.max(1);
    let bits_per_sample: u16 = 24;
    let block_align: u16 = ch * (bits_per_sample / 8);
    let byte_rate: u32 = sample_rate * block_align as u32;
    let riff_size: u32 = 36 + data_bytes;

    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&riff_size.to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&ch.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&block_align.to_le_bytes());
    h[34..36].copy_from_slice(&bits_per_sample.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    h
}

/// Parsed RIFF/WAVE header summary `(sample_rate, channels, bits_per_sample, data_offset, data_bytes)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavFileInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub data_offset: u64,
    pub data_bytes: u64,
}

/// Reads RIFF/WAVE `fmt ` and `data` chunk metadata from `path`.
pub fn read_wav_info(path: &Path) -> Result<WavFileInfo, String> {
    let mut f = File::open(path).map_err(|e| format!("Open WAV {} failed: {e}", path.display()))?;
    let mut riff = [0u8; 12];
    f.read_exact(&mut riff)
        .map_err(|e| format!("Read RIFF header failed: {e}"))?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        return Err(format!("{} is not a RIFF/WAVE file", path.display()));
    }
    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits_per_sample = 0u16;
    let mut data_offset = None;
    let mut data_bytes = 0u64;

    loop {
        let mut hdr = [0u8; 8];
        if f.read_exact(&mut hdr).is_err() {
            break;
        }
        let chunk_id = &hdr[0..4];
        let chunk_len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64;
        if chunk_id == b"fmt " {
            if chunk_len < 16 {
                return Err("Invalid WAV fmt chunk".into());
            }
            let mut fmt = [0u8; 16];
            f.read_exact(&mut fmt)
                .map_err(|e| format!("Read fmt chunk failed: {e}"))?;
            let audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            if audio_format != 1 {
                return Err(format!("Unsupported WAV format tag {audio_format} (expected PCM)"));
            }
            channels = u16::from_le_bytes([fmt[2], fmt[3]]);
            sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
            let rem = chunk_len - 16;
            if rem > 0 {
                f.seek(SeekFrom::Current(rem as i64))
                    .map_err(|e| format!("Seek fmt remainder failed: {e}"))?;
            }
        } else if chunk_id == b"data" {
            data_offset = Some(f.stream_position().map_err(|e| e.to_string())?);
            data_bytes = chunk_len;
            break;
        } else {
            let skip = chunk_len + (chunk_len % 2);
            f.seek(SeekFrom::Current(skip as i64))
                .map_err(|e| format!("Seek chunk failed: {e}"))?;
        }
    }

    let Some(offset) = data_offset else {
        return Err(format!("WAV {} has no data chunk", path.display()));
    };
    if sample_rate == 0 || channels == 0 || bits_per_sample == 0 {
        return Err(format!("WAV {} missing fmt metadata", path.display()));
    }
    Ok(WavFileInfo {
        sample_rate,
        channels,
        bits_per_sample,
        data_offset: offset,
        data_bytes,
    })
}

/// Non-blocking / safe Windows outbound PCM tap named-pipe server helper (`\\.\pipe\combine-pcm-tap`).
#[cfg(windows)]
#[allow(dead_code)]
pub struct PcmTapPipeServer {
    handle: isize,
}

#[cfg(windows)]
#[allow(dead_code)]
impl PcmTapPipeServer {
    /// Creates an outbound byte-stream named pipe instance supporting multiple sequential/concurrent clients.
    pub fn create(pipe_name: &str, max_instances: u32) -> Result<Self, String> {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;

        const INVALID_HANDLE: isize = -1;
        const PIPE_ACCESS_OUTBOUND: u32 = 0x0000_0002;
        const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
        const PIPE_WAIT: u32 = 0x0000_0000;

        unsafe extern "system" {
            fn CreateNamedPipeW(
                name: *const u16,
                open_mode: u32,
                pipe_mode: u32,
                max_instances: u32,
                out_buf: u32,
                in_buf: u32,
                default_timeout: u32,
                sec_attrs: *mut c_void,
            ) -> *mut c_void;
        }

        let wname: Vec<u16> = std::ffi::OsStr::new(pipe_name)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let h = unsafe {
            CreateNamedPipeW(
                wname.as_ptr(),
                PIPE_ACCESS_OUTBOUND,
                PIPE_TYPE_BYTE | PIPE_WAIT,
                max_instances.clamp(1, 255),
                65_536,
                16_384,
                0,
                std::ptr::null_mut(),
            )
        };
        if (h as isize) == INVALID_HANDLE {
            return Err(format!(
                "CreateNamedPipeW({pipe_name}) failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self { handle: h as isize })
    }

    /// Blocks until a client connects and returns a writable `File` owning the pipe handle.
    pub fn accept(self) -> Result<File, String> {
        use std::ffi::c_void;
        use std::os::windows::io::FromRawHandle;

        unsafe extern "system" {
            fn ConnectNamedPipe(pipe: *mut c_void, overlapped: *mut c_void) -> i32;
            fn CloseHandle(h: *mut c_void) -> i32;
        }

        let h = self.handle as *mut c_void;
        std::mem::forget(self);
        let connected = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) };
        if connected == 0 {
            let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            // ERROR_PIPE_CONNECTED (535) means the client connected before ConnectNamedPipe was called.
            if err != 535 {
                unsafe { CloseHandle(h) };
                return Err(format!("ConnectNamedPipe failed (os error {err})"));
            }
        }
        Ok(unsafe { File::from_raw_handle(h) })
    }
}

#[cfg(windows)]
#[allow(dead_code)]
impl Drop for PcmTapPipeServer {
    fn drop(&mut self) {
        use std::ffi::c_void;
        unsafe extern "system" {
            fn CloseHandle(h: *mut c_void) -> i32;
        }
        if self.handle != -1 {
            unsafe {
                CloseHandle(self.handle as *mut c_void);
            }
            self.handle = -1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn tap_ring_transfers_pcm_frames_lock_free() {
        let ring = TapRing::new(128);
        let input = vec![(0.25_f32, -0.5_f32), (0.75, 0.125), (-1.0, 1.0)];
        assert_eq!(ring.push_slice(&input), 3);
        let mut out = Vec::new();
        assert_eq!(ring.pop_batch(&mut out, 10), 3);
        assert_eq!(out, input);
        assert_eq!(ring.dropped_frames(), 0);
    }

    #[test]
    fn cue_sheet_formats_mm_ss_ff_timestamps() {
        let cue = format_cue_sheet(
            "foh-set.wav",
            &[
                CueMarker {
                    performer: "Artist A".into(),
                    title: "Opener".into(),
                    offset_secs: 0.0,
                },
                CueMarker {
                    performer: "Artist B".into(),
                    title: "Peak".into(),
                    offset_secs: 65.5,
                },
            ],
        );
        assert!(cue.contains("FILE \"foh-set.wav\" WAVE"));
        assert!(cue.contains("TRACK 01 AUDIO"));
        assert!(cue.contains("INDEX 01 00:00:00"));
        assert!(cue.contains("TRACK 02 AUDIO"));
        assert!(cue.contains("INDEX 01 01:05:38"));
    }

    #[test]
    fn foh_worker_records_24bit_wav_cue_and_streams_broadcast_offload() {
        let dir = std::env::temp_dir().join(format!("console-foh-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("test-mix.wav");
        let cue_path = dir.join("test-mix.cue");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let rx_handle = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut total = 0usize;
            let mut buf = [0u8; 4096];
            while let Ok(n) = sock.read(&mut buf) {
                if n == 0 {
                    break;
                }
                total += n;
            }
            total
        });

        let mut worker = FohWorker::new();
        let ring = worker.ring();
        worker
            .start(FohJobConfig {
                wav_path: Some(wav_path.clone()),
                cue_path: Some(cue_path.clone()),
                broadcast_addr: Some(addr),
                pipe_name: None,
                sample_rate: 48_000,
            })
            .unwrap();
        worker.record_cue_marker("DJ Test", "Intro Track");

        let frames: Vec<(f32, f32)> = (0..480)
            .map(|i| {
                let s = (i as f32 * 0.05).sin() * 0.5;
                (s, -s)
            })
            .collect();
        assert_eq!(ring.push_slice(&frames), 480);

        for _ in 0..50 {
            if worker.status().frames_captured >= 480 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        worker.stop();

        let st = worker.status();
        assert_eq!(st.frames_captured, 480);
        assert_eq!(st.bytes_written, 480 * 6);
        assert!(st.last_error.is_none(), "unexpected error: {:?}", st.last_error);

        let wav_bytes = fs::read(&wav_path).unwrap();
        assert_eq!(wav_bytes.len(), 44 + 480 * 6);
        assert_eq!(&wav_bytes[0..4], b"RIFF");
        assert_eq!(&wav_bytes[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes(wav_bytes[34..36].try_into().unwrap()), 24);
        assert_eq!(
            u32::from_le_bytes(wav_bytes[4..8].try_into().unwrap()),
            36 + 480 * 6
        );
        assert_eq!(
            u32::from_le_bytes(wav_bytes[40..44].try_into().unwrap()),
            480 * 6
        );

        let cue_text = fs::read_to_string(&cue_path).unwrap();
        assert!(cue_text.contains("FILE \"test-mix.wav\" WAVE"));
        assert!(cue_text.contains("TITLE \"Intro Track\""));

        let streamed = rx_handle.join().unwrap();
        assert_eq!(streamed, 480 * 6);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn foh_worker_consumes_live_pcm_from_windows_named_pipe_loopback() {
        let pipe_name = format!(r"\\.\pipe\combine-pcm-tap-test-{}", std::process::id());
        let server = PcmTapPipeServer::create(&pipe_name, 4).unwrap();

        let dir = std::env::temp_dir().join(format!("console-pcm-pipe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("pipe-capture.wav");

        let server_thread = std::thread::spawn(move || {
            let Ok(mut pipe_file) = server.accept() else {
                return;
            };
            let mut payload = Vec::with_capacity(240 * 8);
            for i in 0..240 {
                let s = (i as f32 * 0.04).sin() * 0.4;
                payload.extend_from_slice(&s.to_le_bytes());
                payload.extend_from_slice(&(-s).to_le_bytes());
            }
            let _ = pipe_file.write_all(&payload);
            let _ = pipe_file.flush();
            // Dropping pipe_file closes handle and sends EOF
        });

        let mut worker = FohWorker::new();
        worker
            .start(FohJobConfig {
                wav_path: Some(wav_path.clone()),
                cue_path: None,
                broadcast_addr: None,
                pipe_name: Some(pipe_name),
                sample_rate: 48_000,
            })
            .unwrap();

        for _ in 0..80 {
            if worker.status().frames_captured >= 240 {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        worker.stop();
        server_thread.join().unwrap();

        assert_eq!(worker.status().frames_captured, 240);
        let wav = fs::read(&wav_path).unwrap();
        assert_eq!(wav.len(), 44 + 240 * 6);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 24);
        let info = read_wav_info(&wav_path).unwrap();
        assert_eq!(info.sample_rate, 48_000);
        assert_eq!(info.channels, 2);
        assert_eq!(info.bits_per_sample, 24);
        assert_eq!(info.data_bytes, 240 * 6);
        assert!(dir.join("pipe-capture.cue").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn chapters_txt_formats_youtube_timestamps_with_zero_intro() {
        let txt = format_chapters_txt(&[
            CueMarker {
                performer: "DJ A".into(),
                title: "Drop".into(),
                offset_secs: 75.0,
            },
            CueMarker {
                performer: "".into(),
                title: "Encore".into(),
                offset_secs: 3665.0,
            },
        ]);
        assert!(txt.starts_with("00:00:00 Intro\n"));
        assert!(txt.contains("00:01:15 DJ A - Drop\n"));
        assert!(txt.contains("01:01:05 Encore\n"));
    }
}
