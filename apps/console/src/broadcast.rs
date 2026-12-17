//! Non-RT Live Stream (`YouTube` / `Twitch` / `RTMP` / `RTMPS` / `SRT` via `ffmpeg` + raw TCP fallback)
//! and VOD Archive Offload (`vod_master_24bit.wav` + `chapters.txt` + `.json` sidecar) consuming the
//! mastered 2-track `TapRing` (Item #10).

use crate::foh_io::{
    encode_f32_to_i24_le, finalize_wav_writer, open_wav_writer_24_channels, TapRing,
};
use crate::show_recorder::CueChapterIndex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamPlatform {
    YouTube,
    Twitch,
    CustomRtmp,
    Rtmps,
    Srt,
    TcpRawOnly,
}

impl StreamPlatform {
    pub const ALL: &'static [Self] = &[
        Self::YouTube,
        Self::Twitch,
        Self::CustomRtmp,
        Self::Rtmps,
        Self::Srt,
        Self::TcpRawOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube Live",
            Self::Twitch => "Twitch",
            Self::CustomRtmp => "RTMP",
            Self::Rtmps => "RTMPS",
            Self::Srt => "SRT",
            Self::TcpRawOnly => "Raw TCP",
        }
    }

    pub fn default_ingest_url(self) -> &'static str {
        match self {
            Self::YouTube => "rtmp://a.rtmp.youtube.com/live2",
            Self::Twitch => "rtmp://live.twitch.tv/app",
            Self::CustomRtmp => "rtmp://127.0.0.1:1935/live",
            Self::Rtmps => "rtmps://a.rtmp.youtube.com/live2",
            Self::Srt => "srt://127.0.0.1:9000?mode=caller",
            Self::TcpRawOnly => "",
        }
    }

    pub fn ffmpeg_muxer(self) -> &'static str {
        match self {
            Self::Srt => "mpegts",
            _ => "flv",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BroadcastConfig {
    pub platform: StreamPlatform,
    pub ingest_url: String,
    pub stream_key: String,
    pub tcp_fallback_addr: Option<SocketAddr>,
    pub enable_ffmpeg: bool,
    pub ffmpeg_path: PathBuf,
    pub vod_dir: Option<PathBuf>,
    pub session_title: String,
    pub sample_rate: u32,
    pub audio_bitrate_kbps: u32,
}

impl Default for BroadcastConfig {
    fn default() -> Self {
        Self {
            platform: StreamPlatform::YouTube,
            ingest_url: StreamPlatform::YouTube.default_ingest_url().to_string(),
            stream_key: String::new(),
            tcp_fallback_addr: None,
            enable_ffmpeg: false,
            ffmpeg_path: PathBuf::from("ffmpeg"),
            vod_dir: Some(crate::foh_io::default_recordings_dir().join("vod-archives")),
            session_title: "Combine Console Live Set".to_string(),
            sample_rate: 48_000,
            audio_bitrate_kbps: 256,
        }
    }
}

impl BroadcastConfig {
    pub fn full_target_url(&self) -> String {
        let base = self.ingest_url.trim().trim_end_matches('/');
        let key = self.stream_key.trim();
        if key.is_empty() || matches!(self.platform, StreamPlatform::Srt | StreamPlatform::TcpRawOnly) {
            base.to_string()
        } else {
            format!("{base}/{key}")
        }
    }

    pub fn redacted_target_url(&self) -> String {
        let base = self.ingest_url.trim().trim_end_matches('/');
        let key = self.stream_key.trim();
        if key.is_empty() || matches!(self.platform, StreamPlatform::Srt | StreamPlatform::TcpRawOnly) {
            base.to_string()
        } else {
            format!("{base}/***")
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BroadcastStatus {
    pub active: bool,
    pub streaming_ffmpeg: bool,
    pub streaming_tcp: bool,
    pub archiving_vod: bool,
    pub ffmpeg_available: bool,
    pub frames_processed: u64,
    pub bytes_streamed: u64,
    pub bytes_archived: u64,
    pub vod_wav_path: Option<PathBuf>,
    pub chapters_path: Option<PathBuf>,
    pub metadata_path: Option<PathBuf>,
    pub status_note: String,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VodMetadataSidecar {
    pub session_title: String,
    pub platform: String,
    pub target_redacted: String,
    pub created_epoch_secs: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub total_frames: u64,
    pub duration_secs: f64,
    pub wav_file: String,
    pub chapters_txt_file: String,
    pub chapters: CueChapterIndex,
}

/// Checks whether an `ffmpeg` executable is callable without blocking UI.
pub fn probe_ffmpeg_available(ffmpeg_path: &std::path::Path) -> bool {
    let mut cmd = Command::new(ffmpeg_path);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.status().is_ok_and(|s| s.success())
}

pub struct BroadcastWorker {
    pub config: BroadcastConfig,
    status: Arc<Mutex<BroadcastStatus>>,
    chapters_src: Arc<Mutex<CueChapterIndex>>,
    stop_flag: Option<Arc<AtomicBool>>,
    join: Option<JoinHandle<()>>,
}

impl BroadcastWorker {
    pub fn new(chapters_src: Arc<Mutex<CueChapterIndex>>) -> Self {
        let cfg = BroadcastConfig::default();
        let ffmpeg_ok = probe_ffmpeg_available(&cfg.ffmpeg_path);
        Self {
            config: cfg,
            status: Arc::new(Mutex::new(BroadcastStatus {
                ffmpeg_available: ffmpeg_ok,
                status_note: if ffmpeg_ok {
                    "Standby — ffmpeg ready".to_string()
                } else {
                    "Standby — ffmpeg not found (VOD + TCP fallback available)".to_string()
                },
                ..Default::default()
            })),
            chapters_src,
            stop_flag: None,
            join: None,
        }
    }

    #[allow(dead_code)]
    pub fn refresh_ffmpeg_probe(&self) {
        let ok = probe_ffmpeg_available(&self.config.ffmpeg_path);
        if let Ok(mut g) = self.status.lock() {
            g.ffmpeg_available = ok;
        }
    }

    pub fn status(&self) -> BroadcastStatus {
        self.status.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Exports current timestamped chapters (`chapters.txt` + `vod_metadata.json`) on demand.
    pub fn export_chapters_manifest(&self, out_dir: &std::path::Path) -> Result<(PathBuf, PathBuf), String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("Failed creating VOD manifest dir {}: {e}", out_dir.display()))?;
        let chap = self.chapters_src.lock().map(|g| g.clone()).unwrap_or_default();
        let chapters_txt_path = out_dir.join("chapters.txt");
        let metadata_path = out_dir.join("vod_metadata.json");
        fs::write(&chapters_txt_path, chap.export_chapters_txt())
            .map_err(|e| format!("Failed writing {}: {e}", chapters_txt_path.display()))?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let meta = VodMetadataSidecar {
            session_title: self.config.session_title.clone(),
            platform: self.config.platform.label().to_string(),
            target_redacted: self.config.redacted_target_url(),
            created_epoch_secs: ts,
            sample_rate: self.config.sample_rate.max(8_000),
            channels: 2,
            bits_per_sample: 24,
            total_frames: 0,
            duration_secs: 0.0,
            wav_file: "vod_master_24bit.wav".to_string(),
            chapters_txt_file: "chapters.txt".to_string(),
            chapters: chap,
        };
        let json = serde_json::to_string_pretty(&meta)
            .map_err(|e| format!("Failed serializing VOD metadata: {e}"))?;
        fs::write(&metadata_path, json)
            .map_err(|e| format!("Failed writing {}: {e}", metadata_path.display()))?;
        if let Ok(mut g) = self.status.lock() {
            g.chapters_path = Some(chapters_txt_path.clone());
            g.metadata_path = Some(metadata_path.clone());
        }
        Ok((chapters_txt_path, metadata_path))
    }

    pub fn start(&mut self, mastered_ring: Arc<TapRing>) -> Result<(), String> {
        self.stop();

        let cfg = self.config.clone();
        if cfg.vod_dir.is_none() && cfg.tcp_fallback_addr.is_none() && !cfg.enable_ffmpeg {
            return Err("Enable VOD archive, TCP fallback, or ffmpeg stream target".into());
        }

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let status = Arc::clone(&self.status);
        let chapters_src = Arc::clone(&self.chapters_src);

        {
            let mut g = status.lock().unwrap();
            g.active = true;
            g.frames_processed = 0;
            g.bytes_streamed = 0;
            g.bytes_archived = 0;
            g.last_error = None;
            g.status_note = "Starting broadcast & VOD offload…".to_string();
        }

        let join = std::thread::Builder::new()
            .name("console-broadcast-vod".into())
            .spawn(move || run_broadcast_worker(cfg, mastered_ring, chapters_src, stop_clone, status))
            .map_err(|e| format!("Failed to spawn broadcast worker: {e}"))?;

        self.stop_flag = Some(stop);
        self.join = Some(join);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Release);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        if let Ok(mut g) = self.status.lock() {
            g.active = false;
            g.streaming_ffmpeg = false;
            g.streaming_tcp = false;
            g.archiving_vod = false;
        }
    }
}

impl Drop for BroadcastWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn spawn_ffmpeg_audio_stream(cfg: &BroadcastConfig) -> Result<(Child, ChildStdin), String> {
    if matches!(cfg.platform, StreamPlatform::TcpRawOnly) {
        return Err("Platform set to Raw TCP only".into());
    }
    let target = cfg.full_target_url();
    if target.is_empty() {
        return Err("Ingest URL is empty".into());
    }
    let sr_str = cfg.sample_rate.max(8_000).to_string();
    let bitrate_str = format!("{}k", cfg.audio_bitrate_kbps.clamp(64, 512));
    let mut cmd = Command::new(&cfg.ffmpeg_path);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "s24le",
        "-ar",
        &sr_str,
        "-ac",
        "2",
        "-i",
        "pipe:0",
        "-c:a",
        "aac",
        "-b:a",
        &bitrate_str,
        "-f",
        cfg.platform.ffmpeg_muxer(),
        &target,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("ffmpeg spawn failed ({}): {e}", cfg.ffmpeg_path.display()))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;
    Ok((child, stdin))
}

fn run_broadcast_worker(
    cfg: BroadcastConfig,
    ring: Arc<TapRing>,
    chapters_src: Arc<Mutex<CueChapterIndex>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<BroadcastStatus>>,
) {
    let sr = cfg.sample_rate.max(8_000);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    // 1. Optional VOD Archive writer.
    let session_dir = cfg
        .vod_dir
        .as_ref()
        .map(|base| base.join(format!("vod-{ts}")));
    let vod_wav_path = session_dir
        .as_ref()
        .map(|d| d.join("vod_master_24bit.wav"));
    let mut vod_writer = match vod_wav_path.as_ref() {
        Some(p) => match open_wav_writer_24_channels(p, sr, 2) {
            Ok(w) => Some(w),
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(e);
                }
                None
            }
        },
        None => None,
    };

    // 2. Optional ffmpeg stream child.
    let ffmpeg_avail = probe_ffmpeg_available(&cfg.ffmpeg_path);
    let mut ffmpeg_proc: Option<(Child, ChildStdin)> = if cfg.enable_ffmpeg {
        match spawn_ffmpeg_audio_stream(&cfg) {
            Ok(pair) => Some(pair),
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(format!("ffmpeg offline/absent — fallback active: {e}"));
                }
                None
            }
        }
    } else {
        None
    };

    // 3. Optional raw TCP fallback sink.
    let mut tcp_sink = match cfg.tcp_fallback_addr {
        Some(addr) => match TcpStream::connect_timeout(&addr, Duration::from_millis(800)) {
            Ok(s) => {
                let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
                Some(s)
            }
            Err(e) => {
                if let Ok(mut g) = status.lock() {
                    g.last_error = Some(format!("TCP broadcast connect failed: {e}"));
                }
                None
            }
        },
        None => None,
    };

    {
        let mut g = status.lock().unwrap();
        g.ffmpeg_available = ffmpeg_avail;
        g.streaming_ffmpeg = ffmpeg_proc.is_some();
        g.streaming_tcp = tcp_sink.is_some();
        g.archiving_vod = vod_writer.is_some();
        g.vod_wav_path = vod_wav_path.clone();
        g.status_note = match (g.streaming_ffmpeg, g.streaming_tcp, g.archiving_vod) {
            (true, _, true) => format!("Streaming {} + archiving VOD", cfg.platform.label()),
            (true, _, false) => format!("Streaming {} live", cfg.platform.label()),
            (false, true, true) => "Raw TCP offload + archiving VOD".to_string(),
            (false, true, false) => "Raw TCP offload active".to_string(),
            (false, false, true) => "Archiving VOD locally (stream offline)".to_string(),
            (false, false, false) => "Idle — no active sink".to_string(),
        };
    }

    let mut batch = Vec::with_capacity(2048);
    let mut pcm_bytes = Vec::with_capacity(2048 * 6);
    let mut total_frames: u64 = 0;
    let mut bytes_archived: u64 = 0;
    let mut bytes_streamed: u64 = 0;

    loop {
        batch.clear();
        let popped = ring.pop_batch(&mut batch, 2048);
        if popped > 0 {
            pcm_bytes.clear();
            for &(l, r) in &batch {
                pcm_bytes.extend_from_slice(&encode_f32_to_i24_le(l));
                pcm_bytes.extend_from_slice(&encode_f32_to_i24_le(r));
            }
            total_frames += popped as u64;

            if let Some(ref mut w) = vod_writer {
                if let Err(e) = w.write_all(&pcm_bytes) {
                    if let Ok(mut g) = status.lock() {
                        g.last_error = Some(format!("VOD write failed: {e}"));
                        g.archiving_vod = false;
                    }
                    vod_writer = None;
                } else {
                    bytes_archived += pcm_bytes.len() as u64;
                }
            }

            let mut streamed_this_batch = false;
            if let Some((ref mut child, ref mut stdin)) = ffmpeg_proc {
                if let Err(e) = stdin.write_all(&pcm_bytes) {
                    let _ = child.kill();
                    let _ = child.wait();
                    ffmpeg_proc = None;
                    if let Ok(mut g) = status.lock() {
                        g.streaming_ffmpeg = false;
                        g.last_error = Some(format!("ffmpeg pipe closed: {e}"));
                    }
                } else {
                    streamed_this_batch = true;
                }
            }

            if let Some(ref mut sock) = tcp_sink {
                if let Err(e) = sock.write_all(&pcm_bytes) {
                    tcp_sink = None;
                    if let Ok(mut g) = status.lock() {
                        g.streaming_tcp = false;
                        g.last_error = Some(format!("TCP stream write failed: {e}"));
                    }
                } else {
                    streamed_this_batch = true;
                }
            }

            if streamed_this_batch {
                bytes_streamed += pcm_bytes.len() as u64;
            }

            if let Ok(mut g) = status.lock() {
                g.frames_processed = total_frames;
                g.bytes_archived = bytes_archived;
                g.bytes_streamed = bytes_streamed;
            }
        } else {
            if stop.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(6));
        }
    }

    if let Some((mut child, stdin)) = ffmpeg_proc.take() {
        drop(stdin);
        let _ = child.wait();
    }
    if let Some(mut sock) = tcp_sink.take() {
        let _ = sock.flush();
    }

    if let Some(w) = vod_writer.take() {
        if let Err(e) = finalize_wav_writer(w, bytes_archived) {
            if let Ok(mut g) = status.lock() {
                g.last_error = Some(e);
            }
        } else if let Some(ref dir) = session_dir {
            let chap = chapters_src.lock().map(|g| g.clone()).unwrap_or_default();
            let chapters_txt_path = dir.join("chapters.txt");
            let metadata_path = dir.join("vod_metadata.json");
            let _ = fs::write(&chapters_txt_path, chap.export_chapters_txt());

            let meta = VodMetadataSidecar {
                session_title: cfg.session_title.clone(),
                platform: cfg.platform.label().to_string(),
                target_redacted: cfg.redacted_target_url(),
                created_epoch_secs: ts,
                sample_rate: sr,
                channels: 2,
                bits_per_sample: 24,
                total_frames,
                duration_secs: total_frames as f64 / sr as f64,
                wav_file: "vod_master_24bit.wav".to_string(),
                chapters_txt_file: "chapters.txt".to_string(),
                chapters: chap,
            };
            if let Ok(json) = serde_json::to_string_pretty(&meta) {
                let _ = fs::write(&metadata_path, json);
            }
            if let Ok(mut g) = status.lock() {
                g.chapters_path = Some(chapters_txt_path);
                g.metadata_path = Some(metadata_path);
            }
        }
    }

    if let Ok(mut g) = status.lock() {
        g.active = false;
        g.streaming_ffmpeg = false;
        g.streaming_tcp = false;
        g.archiving_vod = false;
        g.status_note = "Stopped — VOD archive & chapters saved".to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foh_io::read_wav_info;
    use std::io::Read;
    use std::net::TcpListener;

    #[test]
    fn vod_archive_exports_wav_chapters_json_and_streams_tcp_even_without_ffmpeg() {
        let dir = std::env::temp_dir().join(format!("console-broadcast-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let chapters = Arc::new(Mutex::new(CueChapterIndex::default()));
        {
            let mut c = chapters.lock().unwrap();
            c.add_deck_track("A", "Set Opener", 0.0);
            c.add_scene_recall(14, "Band Drop", 64.0);
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let rx_thread = std::thread::spawn(move || {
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

        let ring = TapRing::new(8192);
        let mut worker = BroadcastWorker::new(Arc::clone(&chapters));
        worker.config.platform = StreamPlatform::YouTube;
        worker.config.stream_key = "secret-live-key-123".to_string();
        worker.config.enable_ffmpeg = true;
        worker.config.ffmpeg_path = dir.join("nonexistent-ffmpeg-binary");
        worker.config.tcp_fallback_addr = Some(addr);
        worker.config.vod_dir = Some(dir.join("vod"));
        worker.config.sample_rate = 48_000;

        assert!(worker.config.redacted_target_url().ends_with("/***"));
        worker.start(Arc::clone(&ring)).unwrap();

        for i in 0..960 {
            let s = (i as f32 * 0.03).sin() * 0.5;
            assert!(ring.push_frame(s, -s));
        }
        for _ in 0..80 {
            if worker.status().frames_processed >= 960 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        worker.stop();

        let st = worker.status();
        assert_eq!(st.frames_processed, 960);
        assert_eq!(st.bytes_archived, 960 * 6);
        assert_eq!(st.bytes_streamed, 960 * 6);
        assert!(!st.ffmpeg_available);
        // Missing ffmpeg reported cleanly without failing VOD or TCP offload.
        assert!(st.last_error.as_deref().unwrap_or("").contains("ffmpeg"));

        let wav_p = st.vod_wav_path.unwrap();
        let chap_p = st.chapters_path.unwrap();
        let meta_p = st.metadata_path.unwrap();
        assert!(wav_p.is_file());
        assert!(chap_p.is_file());
        assert!(meta_p.is_file());

        let info = read_wav_info(&wav_p).unwrap();
        assert_eq!(info.sample_rate, 48_000);
        assert_eq!(info.channels, 2);
        assert_eq!(info.bits_per_sample, 24);
        assert_eq!(info.data_bytes, 960 * 6);

        let chap_txt = fs::read_to_string(&chap_p).unwrap();
        assert!(chap_txt.contains("00:00:00 Deck A - Set Opener"));
        assert!(chap_txt.contains("00:01:04 dLive - Scene 014 - Band Drop"));

        let meta_json = fs::read_to_string(&meta_p).unwrap();
        let meta: VodMetadataSidecar = serde_json::from_str(&meta_json).unwrap();
        assert_eq!(meta.total_frames, 960);
        assert!(!meta.target_redacted.contains("secret-live-key-123"));

        let tcp_bytes = rx_thread.join().unwrap();
        assert_eq!(tcp_bytes, 960 * 6);

        let _ = fs::remove_dir_all(&dir);
    }
}
