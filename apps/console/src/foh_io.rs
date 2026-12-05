//! Non-RT FOH Mix Recording & Broadcast Offload worker (`Scope::Observe`).
//! Reads conditioned stereo PCM frames from a lock-free `TapRing` (or optional tap pipe)
//! on a dedicated background worker thread without ever touching DECKS audio threads.

use std::fs::{self, File};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_RING_FRAMES: usize = 65_536;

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

    #[allow(dead_code)]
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FohStatus {
    pub active: bool,
    pub recording: bool,
    pub broadcasting: bool,
    pub sample_rate: u32,
    pub frames_captured: u64,
    pub bytes_written: u64,
    pub dropped_frames: u64,
    pub peak_l: f32,
    pub peak_r: f32,
    pub output_path: Option<PathBuf>,
    pub broadcast_target: Option<String>,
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
    pub broadcast_addr: Option<SocketAddr>,
    pub sample_rate: u32,
}

pub struct FohWorker {
    ring: Arc<TapRing>,
    status: Arc<Mutex<FohStatus>>,
    stop_flag: Option<Arc<AtomicBool>>,
    handle: Option<JoinHandle<()>>,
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
            stop_flag: None,
            handle: None,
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

    pub fn start(&mut self, cfg: FohJobConfig) -> Result<(), String> {
        self.stop();

        if cfg.wav_path.is_none() && cfg.broadcast_addr.is_none() {
            return Err("Select WAV recording or broadcast target before starting FOH I/O".into());
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let ring = Arc::clone(&self.ring);
        let status = Arc::clone(&self.status);

        {
            let mut g = status.lock().unwrap();
            *g = FohStatus {
                active: true,
                recording: cfg.wav_path.is_some(),
                broadcasting: cfg.broadcast_addr.is_some(),
                sample_rate: cfg.sample_rate.max(8_000),
                output_path: cfg.wav_path.clone(),
                broadcast_target: cfg.broadcast_addr.map(|a| a.to_string()),
                ..Default::default()
            };
        }

        let handle = std::thread::Builder::new()
            .name("console-foh-io".into())
            .spawn(move || run_foh_worker(ring, status, stop_clone, cfg))
            .map_err(|e| format!("Could not spawn FOH worker: {e}"))?;

        self.stop_flag = Some(stop_flag);
        self.handle = Some(handle);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        if let Ok(mut g) = self.status.lock() {
            g.active = false;
            g.recording = false;
            g.broadcasting = false;
        }
    }
}

impl Drop for FohWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_foh_worker(
    ring: Arc<TapRing>,
    status: Arc<Mutex<FohStatus>>,
    stop: Arc<AtomicBool>,
    cfg: FohJobConfig,
) {
    let sr = cfg.sample_rate.max(8_000);
    let mut wav_writer = match cfg.wav_path.as_ref() {
        Some(path) => match open_wav_writer(path, sr) {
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
    let mut pcm_bytes = Vec::with_capacity(2048 * 4);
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
                let il = (l.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                let ir = (r.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                pcm_bytes.extend_from_slice(&il.to_le_bytes());
                pcm_bytes.extend_from_slice(&ir.to_le_bytes());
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

fn open_wav_writer(path: &Path, sample_rate: u32) -> Result<BufWriter<File>, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create FOH dir: {e}"))?;
    }
    let file = File::create(path).map_err(|e| format!("Could not create {}: {e}", path.display()))?;
    let mut w = BufWriter::new(file);
    let header = build_wav_header(sample_rate, 0);
    w.write_all(&header)
        .map_err(|e| format!("WAV header write failed: {e}"))?;
    Ok(w)
}

fn finalize_wav_writer(mut w: BufWriter<File>, data_bytes: u64) -> Result<(), String> {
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

/// Builds a standard 44-byte stereo 16-bit PCM RIFF/WAVE header.
pub fn build_wav_header(sample_rate: u32, data_bytes: u32) -> [u8; 44] {
    let channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let block_align: u16 = channels * (bits_per_sample / 8);
    let byte_rate: u32 = sample_rate * block_align as u32;
    let riff_size: u32 = 36 + data_bytes;

    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&riff_size.to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM format
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&block_align.to_le_bytes());
    h[34..36].copy_from_slice(&bits_per_sample.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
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
    fn foh_worker_records_valid_wav_and_streams_broadcast_offload() {
        let dir = std::env::temp_dir().join(format!("console-foh-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("test-mix.wav");

        // Local TCP listener simulating broadcast offload receiver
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
                broadcast_addr: Some(addr),
                sample_rate: 48_000,
            })
            .unwrap();

        let frames: Vec<(f32, f32)> = (0..480)
            .map(|i| {
                let s = (i as f32 * 0.05).sin() * 0.5;
                (s, -s)
            })
            .collect();
        assert_eq!(ring.push_slice(&frames), 480);

        // Give worker thread a moment to drain ring before stop
        for _ in 0..50 {
            if worker.status().frames_captured >= 480 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        worker.stop();

        let st = worker.status();
        assert_eq!(st.frames_captured, 480);
        assert_eq!(st.bytes_written, 480 * 4);
        assert!(st.last_error.is_none(), "unexpected error: {:?}", st.last_error);

        let wav_bytes = fs::read(&wav_path).unwrap();
        assert_eq!(wav_bytes.len(), 44 + 480 * 4);
        assert_eq!(&wav_bytes[0..4], b"RIFF");
        assert_eq!(&wav_bytes[8..12], b"WAVE");
        assert_eq!(
            u32::from_le_bytes(wav_bytes[4..8].try_into().unwrap()),
            36 + 480 * 4
        );
        assert_eq!(
            u32::from_le_bytes(wav_bytes[40..44].try_into().unwrap()),
            480 * 4
        );

        let streamed = rx_handle.join().unwrap();
        assert_eq!(streamed, 480 * 4);

        let _ = fs::remove_dir_all(&dir);
    }
}
