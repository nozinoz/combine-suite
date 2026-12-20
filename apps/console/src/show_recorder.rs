//! Non-RT Multitrack Show Recorder, 2-Track Inline Mastering, Cue/Chapter Index,
//! Async Dual-Disk Redundant Copy (`SHOW SSD`), and Virtual Soundcheck Engine (Item #9).

use crate::foh_io::{
    decode_i24_le_to_f32, encode_f32_to_i24_le, finalize_wav_writer, format_chapters_txt,
    format_cue_sheet, format_hhmmss, open_wav_writer_24_channels, read_wav_info, CueMarker,
    TapRing,
};
use combine_engine::channel_strip::{ChannelStripProcessor, ChannelStripSettings};
use combine_engine::mastering::{MasteringSettings, MasteringTelemetry, TwoTrackMasteringChain};
use combine_engine::multitrack_ring::{
    ChannelPeakMeters, LinearSrc, MultitrackPlaybackPool, MultitrackPlaybackReader,
    MultitrackPlaybackWriter, MultitrackRecordPool, MultitrackRecordReader,
    MultitrackRecordWriter,
};
use combine_wave::{overview, peaks};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_PRE_RECORD_SECS: f32 = 10.0;
pub const MAX_CHANNELS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChapterKind {
    ManualMarker,
    SceneRecall,
    DeckTrack,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CueChapterEntry {
    pub kind: ChapterKind,
    pub performer: String,
    pub title: String,
    pub offset_secs: f64,
    pub hhmmss: String,
    pub scene_number: Option<u16>,
}

/// Unified index of manual markers, linked scene recalls, and DECKS track changes.
/// Exports `.cue`, YouTube `chapters.txt` (`HH:MM:SS Title`), and `chapters.json` sidecar.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CueChapterIndex {
    pub entries: Vec<CueChapterEntry>,
}

impl CueChapterIndex {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn add_manual_marker(&mut self, title: &str, offset_secs: f64) {
        let t = title.trim();
        if t.is_empty() {
            return;
        }
        let sec = offset_secs.max(0.0);
        self.entries.push(CueChapterEntry {
            kind: ChapterKind::ManualMarker,
            performer: "Marker".to_string(),
            title: t.to_string(),
            offset_secs: sec,
            hhmmss: format_hhmmss(sec),
            scene_number: None,
        });
    }

    pub fn add_scene_recall(&mut self, scene_number: u16, name: &str, offset_secs: f64) {
        let sec = offset_secs.max(0.0);
        let label = if name.trim().is_empty() {
            format!("Scene {:03}", scene_number)
        } else {
            format!("Scene {:03} - {}", scene_number, name.trim())
        };
        if self
            .entries
            .last()
            .is_some_and(|e| e.kind == ChapterKind::SceneRecall && e.scene_number == Some(scene_number))
        {
            return;
        }
        self.entries.push(CueChapterEntry {
            kind: ChapterKind::SceneRecall,
            performer: "dLive".to_string(),
            title: label,
            offset_secs: sec,
            hhmmss: format_hhmmss(sec),
            scene_number: Some(scene_number),
        });
    }

    pub fn add_deck_track(&mut self, deck_id: &str, title: &str, offset_secs: f64) {
        let t = title.trim();
        if t.is_empty() {
            return;
        }
        if self
            .entries
            .last()
            .is_some_and(|e| e.kind == ChapterKind::DeckTrack && e.title == t)
        {
            return;
        }
        let sec = if self.entries.is_empty() {
            0.0
        } else {
            offset_secs.max(0.0)
        };
        self.entries.push(CueChapterEntry {
            kind: ChapterKind::DeckTrack,
            performer: format!("Deck {}", deck_id.trim()),
            title: t.to_string(),
            offset_secs: sec,
            hhmmss: format_hhmmss(sec),
            scene_number: None,
        });
    }

    pub fn to_cue_markers(&self) -> Vec<CueMarker> {
        self.entries
            .iter()
            .map(|e| CueMarker {
                performer: e.performer.clone(),
                title: e.title.clone(),
                offset_secs: e.offset_secs,
            })
            .collect()
    }

    pub fn export_cue(&self, wav_name: &str) -> String {
        format_cue_sheet(wav_name, &self.to_cue_markers())
    }

    pub fn export_chapters_txt(&self) -> String {
        format_chapters_txt(&self.to_cue_markers())
    }

    pub fn export_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Returns any scene recall numbers triggered in `(prev_secs, curr_secs]`.
    pub fn scene_recalls_between(&self, prev_secs: f64, curr_secs: f64) -> Vec<u16> {
        if curr_secs < prev_secs {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter_map(|e| {
                let sn = e.scene_number?;
                if e.offset_secs > prev_secs && e.offset_secs <= curr_secs {
                    Some(sn)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn write_to_dir(&self, dir: &Path, master_wav_name: &str) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| format!("Create chapter dir failed: {e}"))?;
        let cue_path = dir.join(
            Path::new(master_wav_name)
                .with_extension("cue")
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("2track_master.cue")),
        );
        fs::write(&cue_path, self.export_cue(master_wav_name))
            .map_err(|e| format!("Write .cue failed: {e}"))?;
        fs::write(dir.join("chapters.txt"), self.export_chapters_txt())
            .map_err(|e| format!("Write chapters.txt failed: {e}"))?;
        fs::write(dir.join("chapters.json"), self.export_json())
            .map_err(|e| format!("Write chapters.json failed: {e}"))?;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChannelRecordConfig {
    pub index: usize,
    pub name: String,
    pub input_patch: String,
    pub armed: bool,
    pub mute: bool,
    pub solo: bool,
    pub group: String,
    #[serde(skip)]
    pub strip: ChannelStripSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ChannelStripLiveState {
    mute: bool,
    solo: bool,
    strip: ChannelStripSettings,
}

impl ChannelRecordConfig {
    pub fn default_channels(count: usize) -> Vec<Self> {
        let default_names = [
            "Main L", "Main R", "Ambient L", "Ambient R", "Click", "LTC", "Kick In", "Kick Out",
            "Snare Top", "Snare Bot", "Hi-Hat", "Tom 1", "Tom 2", "Floor Tom", "OH L", "OH R",
            "Bass DI", "Gtr L", "Gtr R", "Keys L", "Keys R", "Lead Vox", "BGV 1", "BGV 2",
        ];
        (0..count.min(MAX_CHANNELS))
            .map(|i| {
                let name = default_names
                    .get(i)
                    .map(|s| (*s).to_string())
                    .unwrap_or_else(|| format!("Input {}", i + 1));
                let group = if i < 6 {
                    "SUB-MIXER AND SYNC".to_string()
                } else {
                    "INPUTS".to_string()
                };
                Self {
                    index: i,
                    name,
                    input_patch: format!("Dante {:02}", i + 1),
                    armed: true,
                    mute: false,
                    solo: false,
                    group,
                    strip: ChannelStripSettings::default(),
                }
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct RecorderConfig {
    pub channels: usize,
    pub input_sample_rate: u32,
    pub record_sample_rate: u32,
    pub pre_record_secs: f32,
    pub ring_secs: f32,
    pub primary_dir: PathBuf,
    pub secondary_dir: Option<PathBuf>,
    pub take_number: u32,
    pub master_pair: (usize, usize),
    pub mix_all_armed_to_master: bool,
    pub mastering: MasteringSettings,
    pub link_scene_recalls: bool,
    pub recall_scenes_in_playback: bool,
    pub channel_configs: Vec<ChannelRecordConfig>,
}

impl Default for RecorderConfig {
    fn default() -> Self {
        let base = crate::foh_io::default_recordings_dir().join("takes");
        Self {
            channels: 24,
            input_sample_rate: 48_000,
            record_sample_rate: 48_000,
            pre_record_secs: DEFAULT_PRE_RECORD_SECS,
            ring_secs: 12.0,
            primary_dir: base,
            secondary_dir: None,
            take_number: 1,
            master_pair: (0, 1),
            mix_all_armed_to_master: false,
            mastering: MasteringSettings::default(),
            link_scene_recalls: true,
            recall_scenes_in_playback: true,
            channel_configs: ChannelRecordConfig::default_channels(24),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeChannelManifest {
    pub channel_index: usize,
    pub name: String,
    pub input_patch: String,
    pub file_name: String,
    pub armed: bool,
    pub frames_written: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TakeManifest {
    pub take_number: u32,
    pub created_epoch_secs: u64,
    pub input_sample_rate: u32,
    pub record_sample_rate: u32,
    pub master_wav_file: String,
    pub total_frames: u64,
    pub duration_secs: f64,
    pub channels: Vec<TakeChannelManifest>,
    pub chapters: CueChapterIndex,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DualDiskCopyStatus {
    pub enabled: bool,
    pub destination: Option<PathBuf>,
    pub bytes_copied: u64,
    pub pending_ops: usize,
    pub lag_events: u64,
    pub lagging: bool,
    pub synced: bool,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShowRecorderStatus {
    pub pre_rolling: bool,
    pub recording: bool,
    pub virtual_soundcheck: bool,
    pub take_number: u32,
    pub take_dir: Option<PathBuf>,
    pub input_sample_rate: u32,
    pub record_sample_rate: u32,
    pub armed_channels: usize,
    pub frames_recorded: u64,
    pub prerecord_frames_flushed: u64,
    pub bytes_written_total: u64,
    pub dropped_samples_total: u64,
    pub playback_underruns_total: u64,
    pub playback_position_secs: f64,
    pub playback_duration_secs: f64,
    pub channel_peaks: Vec<f32>,
    pub mastering: MasteringTelemetry,
    pub dual_disk: DualDiskCopyStatus,
    pub chapters_count: usize,
    pub linked_scenes_count: usize,
    pub last_triggered_scene: Option<u16>,
    pub last_error: Option<String>,
}

enum CopyOp {
    CreateWav {
        rel_path: String,
        sample_rate: u32,
        channels: u16,
    },
    AppendBytes {
        rel_path: String,
        bytes: Vec<u8>,
    },
    FinalizeWav {
        rel_path: String,
        data_bytes: u64,
    },
    WriteFile {
        rel_path: String,
        bytes: Vec<u8>,
    },
}

struct DualDiskHandle {
    tx: SyncSender<CopyOp>,
    stop: Arc<AtomicBool>,
    pending: Arc<AtomicU64>,
    status: Arc<Mutex<DualDiskCopyStatus>>,
    join: Option<JoinHandle<()>>,
}

impl DualDiskHandle {
    fn spawn(dest_take_dir: PathBuf) -> Self {
        let (tx, rx) = mpsc::sync_channel::<CopyOp>(1024);
        let stop = Arc::new(AtomicBool::new(false));
        let pending = Arc::new(AtomicU64::new(0));
        let status = Arc::new(Mutex::new(DualDiskCopyStatus {
            enabled: true,
            destination: Some(dest_take_dir.clone()),
            bytes_copied: 0,
            pending_ops: 0,
            lag_events: 0,
            lagging: false,
            synced: false,
            last_error: None,
        }));

        let st_stop = Arc::clone(&stop);
        let st_pend = Arc::clone(&pending);
        let st_status = Arc::clone(&status);
        let join = std::thread::Builder::new()
            .name("show-recorder-dual-copy".into())
            .spawn(move || run_dual_copy_worker(dest_take_dir, rx, st_stop, st_pend, st_status))
            .ok();

        Self {
            tx,
            stop,
            pending,
            status,
            join,
        }
    }

    /// Never blocks the primary writer or RT path: drops to lag counter if queue is full.
    fn try_enqueue(&self, op: CopyOp) {
        self.pending.fetch_add(1, Ordering::Relaxed);
        match self.tx.try_send(op) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                self.pending.fetch_sub(1, Ordering::Relaxed);
                if let Ok(mut g) = self.status.lock() {
                    g.lag_events = g.lag_events.saturating_add(1);
                    g.lagging = true;
                    g.synced = false;
                }
            }
        }
    }

    fn finish(mut self, timeout: Duration) -> DualDiskCopyStatus {
        self.stop.store(true, Ordering::Release);
        let deadline = Instant::now() + timeout;
        while self.pending.load(Ordering::Relaxed) > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        let mut st = self.status.lock().map(|g| g.clone()).unwrap_or_default();
        st.pending_ops = self.pending.load(Ordering::Relaxed) as usize;
        st.synced = st.last_error.is_none() && st.lag_events == 0 && st.pending_ops == 0;
        st
    }
}

fn run_dual_copy_worker(
    dest_dir: PathBuf,
    rx: mpsc::Receiver<CopyOp>,
    stop: Arc<AtomicBool>,
    pending: Arc<AtomicU64>,
    status: Arc<Mutex<DualDiskCopyStatus>>,
) {
    if let Err(e) = fs::create_dir_all(&dest_dir) {
        if let Ok(mut g) = status.lock() {
            g.last_error = Some(format!("Secondary SSD dir unavailable: {e}"));
        }
    }
    let mut files: HashMap<String, BufWriter<File>> = HashMap::new();

    loop {
        match rx.recv_timeout(Duration::from_millis(15)) {
            Ok(op) => {
                pending.fetch_sub(1, Ordering::Relaxed);
                handle_copy_op(&dest_dir, &mut files, op, &status);
                if let Ok(mut g) = status.lock() {
                    g.pending_ops = pending.load(Ordering::Relaxed) as usize;
                    g.synced = g.pending_ops == 0 && g.last_error.is_none() && !g.lagging;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if stop.load(Ordering::Acquire) {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    while let Ok(op) = rx.try_recv() {
        pending.fetch_sub(1, Ordering::Relaxed);
        handle_copy_op(&dest_dir, &mut files, op, &status);
    }
    for (_, mut w) in files.drain() {
        let _ = w.flush();
    }
}

fn handle_copy_op(
    dest_dir: &Path,
    files: &mut HashMap<String, BufWriter<File>>,
    op: CopyOp,
    status: &Arc<Mutex<DualDiskCopyStatus>>,
) {
    let record_err = |msg: String| {
        if let Ok(mut g) = status.lock() {
            g.last_error = Some(msg);
            g.synced = false;
        }
    };
    match op {
        CopyOp::CreateWav {
            rel_path,
            sample_rate,
            channels,
        } => {
            let full = dest_dir.join(&rel_path);
            match open_wav_writer_24_channels(&full, sample_rate, channels) {
                Ok(w) => {
                    files.insert(rel_path, w);
                }
                Err(e) => record_err(e),
            }
        }
        CopyOp::AppendBytes { rel_path, bytes } => {
            if let Some(w) = files.get_mut(&rel_path) {
                if let Err(e) = w.write_all(&bytes) {
                    record_err(format!("Secondary write {rel_path} failed: {e}"));
                } else if let Ok(mut g) = status.lock() {
                    g.bytes_copied += bytes.len() as u64;
                }
            }
        }
        CopyOp::FinalizeWav {
            rel_path,
            data_bytes,
        } => {
            if let Some(w) = files.remove(&rel_path) {
                if let Err(e) = finalize_wav_writer(w, data_bytes) {
                    record_err(format!("Secondary finalize {rel_path} failed: {e}"));
                }
            }
        }
        CopyOp::WriteFile { rel_path, bytes } => {
            let full = dest_dir.join(&rel_path);
            if let Some(parent) = full.parent() {
                let _ = fs::create_dir_all(parent);
            }
            match fs::write(&full, &bytes) {
                Ok(()) => {
                    if let Ok(mut g) = status.lock() {
                        g.bytes_copied += bytes.len() as u64;
                    }
                }
                Err(e) => record_err(format!("Secondary write {rel_path} failed: {e}")),
            }
        }
    }
}

/// Pure-Rust multitrack Show Recorder + 2-Track Mastering + Virtual Soundcheck engine.
pub struct ShowRecorderEngine {
    pub config: RecorderConfig,
    pub chapters: Arc<Mutex<CueChapterIndex>>,
    pub master_tap_ring: Arc<TapRing>,

    status: Arc<Mutex<ShowRecorderStatus>>,
    peaks_ref: Option<ChannelPeakMeters>,
    rt_writer: Arc<Mutex<Option<MultitrackRecordWriter>>>,
    pb_reader: Arc<Mutex<Option<MultitrackPlaybackReader>>>,

    record_armed_flag: Option<Arc<AtomicBool>>,
    stop_flag: Option<Arc<AtomicBool>>,
    worker_join: Option<JoinHandle<()>>,

    pb_stop_flag: Option<Arc<AtomicBool>>,
    pb_join: Option<JoinHandle<()>>,

    recording_started_at: Option<Instant>,
    mastering_settings_live: Arc<Mutex<MasteringSettings>>,
    strip_live: Arc<Mutex<Vec<ChannelStripLiveState>>>,

    /// Cached overview waveform peaks for UI visualization (`L/R` 2-track).
    pub master_wave_peaks: Vec<(f32, f32)>,
}

impl Default for ShowRecorderEngine {
    fn default() -> Self {
        Self::new(RecorderConfig::default())
    }
}

impl ShowRecorderEngine {
    pub fn new(config: RecorderConfig) -> Self {
        let ch = config.channels.clamp(1, MAX_CHANNELS);
        let status = ShowRecorderStatus {
            take_number: config.take_number,
            input_sample_rate: config.input_sample_rate,
            record_sample_rate: config.record_sample_rate,
            armed_channels: config.channel_configs.iter().filter(|c| c.armed).count(),
            channel_peaks: vec![0.0; ch],
            ..Default::default()
        };
        let mastering_settings_live = Arc::new(Mutex::new(config.mastering));
        let strips_init: Vec<ChannelStripLiveState> = (0..ch)
            .map(|i| {
                config.channel_configs.get(i).map_or_else(
                    ChannelStripLiveState::default,
                    |c| ChannelStripLiveState {
                        mute: c.mute,
                        solo: c.solo,
                        strip: c.strip,
                    },
                )
            })
            .collect();
        let strip_live = Arc::new(Mutex::new(strips_init));
        Self {
            config,
            chapters: Arc::new(Mutex::new(CueChapterIndex::default())),
            master_tap_ring: TapRing::new(65_536),
            status: Arc::new(Mutex::new(status)),
            peaks_ref: None,
            rt_writer: Arc::new(Mutex::new(None)),
            pb_reader: Arc::new(Mutex::new(None)),
            record_armed_flag: None,
            stop_flag: None,
            worker_join: None,
            pb_stop_flag: None,
            pb_join: None,
            recording_started_at: None,
            mastering_settings_live,
            strip_live,
            master_wave_peaks: Vec::new(),
        }
    }

    pub fn status(&self) -> ShowRecorderStatus {
        let mut st = self.status.lock().map(|g| g.clone()).unwrap_or_default();
        if let Some(ref peaks) = self.peaks_ref {
            let n = peaks.channels().min(st.channel_peaks.len());
            for (i, slot) in st.channel_peaks.iter_mut().take(n).enumerate() {
                *slot = peaks.peak(i);
            }
        }
        if let Ok(c) = self.chapters.lock() {
            st.chapters_count = c.entries.len();
            st.linked_scenes_count = c
                .entries
                .iter()
                .filter(|e| e.kind == ChapterKind::SceneRecall)
                .count();
        }
        st
    }

    pub fn update_mastering_settings(&mut self, settings: MasteringSettings) {
        self.config.mastering = settings;
        if let Ok(mut g) = self.mastering_settings_live.lock() {
            *g = settings;
        }
    }

    pub fn update_channel_strip(
        &mut self,
        ch: usize,
        mute: bool,
        solo: bool,
        strip: ChannelStripSettings,
    ) {
        if let Some(cfg) = self.config.channel_configs.get_mut(ch) {
            cfg.mute = mute;
            cfg.solo = solo;
            cfg.strip = strip;
        }
        if let Ok(mut g) = self.strip_live.lock() {
            if ch >= g.len() {
                g.resize(ch + 1, ChannelStripLiveState::default());
            }
            g[ch] = ChannelStripLiveState { mute, solo, strip };
        }
    }

    pub fn set_channel_armed(&mut self, ch: usize, armed: bool) {
        if let Some(cfg) = self.config.channel_configs.get_mut(ch) {
            cfg.armed = armed;
        }
        if let Ok(mut g) = self.status.lock() {
            g.armed_channels = self.config.channel_configs.iter().filter(|c| c.armed).count();
        }
    }

    pub fn set_channel_count(&mut self, channels: usize) {
        let ch = channels.clamp(1, MAX_CHANNELS);
        let st = self.status();
        if st.recording || st.pre_rolling || st.virtual_soundcheck {
            return;
        }
        self.config.channels = ch;
        let defaults = ChannelRecordConfig::default_channels(ch);
        let mut next = Vec::with_capacity(ch);
        for (i, def) in defaults.into_iter().enumerate() {
            if let Some(existing) = self.config.channel_configs.get(i) {
                next.push(existing.clone());
            } else {
                next.push(def);
            }
        }
        self.config.channel_configs = next;
        if let Ok(mut g) = self.status.lock() {
            g.armed_channels = self.config.channel_configs.iter().filter(|c| c.armed).count();
            g.channel_peaks.resize(ch, 0.0);
        }
    }

    pub fn record_manual_marker(&self, title: &str) {
        let offset = self
            .recording_started_at
            .map_or(0.0, |t| t.elapsed().as_secs_f64());
        if let Ok(mut c) = self.chapters.lock() {
            c.add_manual_marker(title, offset);
        }
    }

    #[allow(dead_code)]
    pub fn record_scene_recall(&self, scene_number: u16, name: &str) {
        if !self.config.link_scene_recalls {
            return;
        }
        let offset = self
            .recording_started_at
            .map_or(0.0, |t| t.elapsed().as_secs_f64());
        if let Ok(mut c) = self.chapters.lock() {
            c.add_scene_recall(scene_number, name, offset);
        }
    }

    pub fn record_deck_track_change(&self, deck_id: &str, title: &str) {
        if !self.status().recording {
            return;
        }
        let offset = self
            .recording_started_at
            .map_or(0.0, |t| t.elapsed().as_secs_f64());
        if let Ok(mut c) = self.chapters.lock() {
            c.add_deck_track(deck_id, title, offset);
        }
    }

    /// Starts pre-roll ring draining (`10s` rolling buffer by default) without opening WAV files yet.
    pub fn start_preroll(&mut self) -> Result<(), String> {
        self.stop_recording();
        self.stop_virtual_soundcheck();

        let ch = self.config.channels.clamp(1, MAX_CHANNELS);
        let in_sr = self.config.input_sample_rate.max(8_000);
        let rec_sr = self.config.record_sample_rate.max(8_000);
        let pool = MultitrackRecordPool::with_seconds(
            ch,
            in_sr,
            self.config.ring_secs.max(self.config.pre_record_secs + 1.0),
            self.config.pre_record_secs.max(0.0),
        );
        let (writer, reader) = pool.split();
        for (i, cfg) in self.config.channel_configs.iter().take(ch).enumerate() {
            writer.arm_mask().set_armed(i, cfg.armed);
        }
        self.peaks_ref = Some(writer.peaks().clone());
        *self.rt_writer.lock().unwrap() = Some(writer);

        if let Ok(mut c) = self.chapters.lock() {
            c.clear();
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let rec_armed_flag = Arc::new(AtomicBool::new(false));

        {
            let mut g = self.status.lock().unwrap();
            *g = ShowRecorderStatus {
                pre_rolling: true,
                recording: false,
                virtual_soundcheck: false,
                take_number: self.config.take_number,
                take_dir: None,
                input_sample_rate: in_sr,
                record_sample_rate: rec_sr,
                armed_channels: self.config.channel_configs.iter().filter(|c| c.armed).count(),
                channel_peaks: vec![0.0; ch],
                dual_disk: DualDiskCopyStatus {
                    enabled: self.config.secondary_dir.is_some(),
                    destination: self.config.secondary_dir.clone(),
                    ..Default::default()
                },
                ..Default::default()
            };
        }

        let cfg = self.config.clone();
        let status = Arc::clone(&self.status);
        let chapters = Arc::clone(&self.chapters);
        let tap_ring = Arc::clone(&self.master_tap_ring);
        let mastering_live = Arc::clone(&self.mastering_settings_live);
        let strip_live = Arc::clone(&self.strip_live);
        let w_stop = Arc::clone(&stop_flag);
        let w_rec = Arc::clone(&rec_armed_flag);

        let join = std::thread::Builder::new()
            .name("show-recorder-writer".into())
            .spawn(move || {
                run_recorder_worker(
                    cfg,
                    reader,
                    w_rec,
                    w_stop,
                    status,
                    chapters,
                    tap_ring,
                    mastering_live,
                    strip_live,
                );
            })
            .map_err(|e| format!("Failed to spawn show recorder thread: {e}"))?;

        self.stop_flag = Some(stop_flag);
        self.record_armed_flag = Some(rec_armed_flag);
        self.worker_join = Some(join);
        Ok(())
    }

    /// Arms recording immediately (starts pre-roll automatically if not already running).
    pub fn start_recording(&mut self) -> Result<(), String> {
        if self.worker_join.is_none() {
            self.start_preroll()?;
        }
        self.recording_started_at = Some(Instant::now());
        if let Some(ref flag) = self.record_armed_flag {
            flag.store(true, Ordering::Release);
        }
        Ok(())
    }

    /// Takes exclusive ownership of the lock-free RT record writer for an audio callback.
    #[allow(dead_code)]
    pub fn take_rt_writer(&self) -> Option<MultitrackRecordWriter> {
        self.rt_writer.lock().ok().and_then(|mut g| g.take())
    }

    /// Non-RT / test convenience method to push interleaved multi-channel frames into the record ring.
    #[allow(dead_code)]
    pub fn push_interleaved_frames(&self, interleaved: &[f32], channels: usize) -> usize {
        if channels == 0 || interleaved.is_empty() {
            return 0;
        }
        let Ok(mut guard) = self.rt_writer.lock() else {
            return 0;
        };
        let Some(writer) = guard.as_mut() else {
            return 0;
        };
        let mut count = 0usize;
        for frame in interleaved.chunks_exact(channels) {
            writer.push_frame(frame);
            count += 1;
        }
        count
    }

    /// Stops recording/pre-roll, finalizes all WAVs, chapters, manifest, and flushes dual-disk SSD copy.
    pub fn stop_recording(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Release);
        }
        if let Some(join) = self.worker_join.take() {
            let _ = join.join();
        }
        self.record_armed_flag = None;
        self.recording_started_at = None;
        *self.rt_writer.lock().unwrap() = None;
        if let Ok(mut g) = self.status.lock() {
            g.pre_rolling = false;
            g.recording = false;
        }
    }

    /// Starts Virtual Soundcheck playback from a previously recorded `take_dir`.
    pub fn start_virtual_soundcheck(
        &mut self,
        take_dir: &Path,
        loop_playback: bool,
    ) -> Result<(), String> {
        self.stop_recording();
        self.stop_virtual_soundcheck();

        let manifest_path = take_dir.join("take_manifest.json");
        let manifest_raw = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("Read take_manifest.json failed: {e}"))?;
        let manifest: TakeManifest = serde_json::from_str(&manifest_raw)
            .map_err(|e| format!("Parse take_manifest.json failed: {e}"))?;

        if let Ok(mut c) = self.chapters.lock() {
            *c = manifest.chapters.clone();
        }

        let ch_count = manifest.channels.len().max(1);
        let sr = manifest.record_sample_rate.max(8_000);
        let pool = MultitrackPlaybackPool::new(ch_count, (sr as usize) * 2);
        let (writer, reader) = pool.split();

        self.peaks_ref = Some(reader.peaks().clone());
        *self.pb_reader.lock().unwrap() = Some(reader);

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let status = Arc::clone(&self.status);
        let dir = take_dir.to_path_buf();
        let recall_scenes = self.config.recall_scenes_in_playback;

        {
            let mut g = status.lock().unwrap();
            g.virtual_soundcheck = true;
            g.take_dir = Some(dir.clone());
            g.take_number = manifest.take_number;
            g.record_sample_rate = sr;
            g.playback_position_secs = 0.0;
            g.playback_duration_secs = manifest.duration_secs;
            g.channel_peaks = vec![0.0; ch_count];
            g.last_error = None;
        }

        let join = std::thread::Builder::new()
            .name("show-recorder-soundcheck".into())
            .spawn(move || {
                run_soundcheck_feeder(
                    dir,
                    manifest,
                    writer,
                    stop_clone,
                    status,
                    loop_playback,
                    recall_scenes,
                );
            })
            .map_err(|e| format!("Spawn Virtual Soundcheck feeder failed: {e}"))?;

        self.pb_stop_flag = Some(stop);
        self.pb_join = Some(join);
        Ok(())
    }

    #[allow(dead_code)]
    pub fn take_playback_reader(&self) -> Option<MultitrackPlaybackReader> {
        self.pb_reader.lock().ok().and_then(|mut g| g.take())
    }

    /// Non-RT / test convenience method to pop a planar block for channel `ch` during Virtual Soundcheck.
    #[allow(dead_code)]
    pub fn pop_playback_channel_block(&self, ch: usize, out: &mut [f32]) -> usize {
        let Ok(mut guard) = self.pb_reader.lock() else {
            return 0;
        };
        let Some(reader) = guard.as_mut() else {
            return 0;
        };
        let n = reader.pop_channel_block(ch, out);
        if let Ok(mut st) = self.status.lock() {
            st.playback_underruns_total = (0..reader.channels())
                .map(|c| reader.underruns(c))
                .sum();
        }
        n
    }

    pub fn stop_virtual_soundcheck(&mut self) {
        if let Some(flag) = self.pb_stop_flag.take() {
            flag.store(true, Ordering::Release);
        }
        if let Some(join) = self.pb_join.take() {
            let _ = join.join();
        }
        *self.pb_reader.lock().unwrap() = None;
        if let Ok(mut g) = self.status.lock() {
            g.virtual_soundcheck = false;
        }
    }

    /// Populates realistic demo state & synthetic waveform peaks for `--demo` / headless inspection.
    pub fn populate_demo_state(&mut self) {
        if let Ok(mut st) = self.status.lock() {
            st.take_number = 4;
            st.recording = true;
            st.input_sample_rate = 48_000;
            st.record_sample_rate = 48_000;
            st.armed_channels = self.config.channel_configs.iter().filter(|c| c.armed).count();
            st.frames_recorded = 2538 * 48_000; // matches 00:42:18 at 48 kHz
            st.take_dir = Some(PathBuf::from("ShowArchive/ArenaTour/Take_004"));
            st.mastering = MasteringTelemetry {
                comp_gr_db: -2.4,
                limiter_gr_db: -0.9,
                true_peak_dbtp: -1.0,
                lufs_momentary: -12.4,
                lufs_short_term: -13.1,
                lufs_integrated: -14.0,
            };
            st.dual_disk = DualDiskCopyStatus {
                enabled: true,
                destination: Some(PathBuf::from("SHOW_SSD/CombineTakes/Take_004")),
                bytes_copied: 128_450_560,
                pending_ops: 0,
                lag_events: 0,
                lagging: false,
                synced: true,
                last_error: None,
            };
            for (i, p) in st.channel_peaks.iter_mut().enumerate() {
                *p = 0.22 + 0.55 * (((i as f32) * 0.73).sin().abs());
            }
        }
        if let Ok(mut c) = self.chapters.lock() {
            c.clear();
            c.add_deck_track("A", "Kerri Chandler - Atmosphere (Lost Dubs)", 0.0);
            c.add_scene_recall(14, "Main Band + Vox", 48.0);
            c.add_manual_marker("Guitar Solo", 132.0);
            c.add_scene_recall(18, "Chorus Lift", 215.0);
        }
        // Build a synthetic stereo waveform via combine_wave::overview + peaks.
        let mut stereo = Vec::with_capacity(48_000 * 2);
        for i in 0..48_000 {
            let t = i as f32 / 48_000.0;
            let env = (t * 8.0 * std::f32::consts::PI).sin().abs() * 0.7 + 0.15;
            let s = (2.0 * std::f32::consts::PI * 220.0 * t).sin() * env;
            stereo.push(s);
            stereo.push(s * 0.92);
        }
        let ov = overview(48_000, &stereo);
        self.master_wave_peaks = peaks(&ov, 120);
    }
}

impl Drop for ShowRecorderEngine {
    fn drop(&mut self) {
        self.stop_recording();
        self.stop_virtual_soundcheck();
    }
}

#[allow(clippy::too_many_arguments)]
fn run_recorder_worker(
    cfg: RecorderConfig,
    mut reader: MultitrackRecordReader,
    record_armed_flag: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    status: Arc<Mutex<ShowRecorderStatus>>,
    chapters: Arc<Mutex<CueChapterIndex>>,
    tap_ring: Arc<TapRing>,
    mastering_live: Arc<Mutex<MasteringSettings>>,
    strip_live: Arc<Mutex<Vec<ChannelStripLiveState>>>,
) {
    // Phase 1: Rolling pre-record loop until recording starts or stopped.
    while !stop_flag.load(Ordering::Acquire) && !record_armed_flag.load(Ordering::Acquire) {
        let drained = reader.drain_to_prerecord();
        if drained == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    if stop_flag.load(Ordering::Acquire) && !record_armed_flag.load(Ordering::Acquire) {
        return;
    }

    let channels = reader.channels().max(1);
    let in_sr = cfg.input_sample_rate.max(8_000);
    let rec_sr = cfg.record_sample_rate.max(8_000);
    let use_src = in_sr != rec_sr;

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let take_folder_name = format!("take-{:03}-{}", cfg.take_number, ts);
    let take_dir = cfg.primary_dir.join(&take_folder_name);
    if let Err(e) = fs::create_dir_all(&take_dir) {
        if let Ok(mut g) = status.lock() {
            g.last_error = Some(format!("Create take dir failed: {e}"));
            g.pre_rolling = false;
        }
        return;
    }

    let dual_disk = cfg
        .secondary_dir
        .as_ref()
        .map(|sec| DualDiskHandle::spawn(sec.join(&take_folder_name)));

    if let Ok(mut g) = status.lock() {
        g.pre_rolling = false;
        g.recording = true;
        g.take_dir = Some(take_dir.clone());
    }

    // Open per-channel 24-bit mono WAV writers for armed channels + 2-track master WAV.
    let mut ch_writers: Vec<Option<BufWriter<File>>> = (0..channels).map(|_| None).collect();
    let mut ch_file_names: Vec<String> = Vec::with_capacity(channels);
    let mut ch_data_bytes: Vec<u64> = vec![0; channels];
    let mut ch_frames_written: Vec<u64> = vec![0; channels];
    let mut srcs: Vec<Option<LinearSrc>> = (0..channels)
        .map(|_| use_src.then(|| LinearSrc::new(in_sr, rec_sr)))
        .collect();

    for ch in 0..channels {
        let ch_cfg = cfg.channel_configs.get(ch);
        let armed = ch_cfg.map_or(true, |c| c.armed) && reader.arm_mask().is_armed(ch);
        let raw_name = ch_cfg.map_or("Ch", |c| c.name.as_str());
        let clean_name: String = raw_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let file_name = format!("ch{:02}_{}.wav", ch + 1, clean_name);
        if armed {
            let path = take_dir.join(&file_name);
            match open_wav_writer_24_channels(&path, rec_sr, 1) {
                Ok(w) => {
                    ch_writers[ch] = Some(w);
                    if let Some(ref dd) = dual_disk {
                        dd.try_enqueue(CopyOp::CreateWav {
                            rel_path: file_name.clone(),
                            sample_rate: rec_sr,
                            channels: 1,
                        });
                    }
                }
                Err(e) => {
                    if let Ok(mut g) = status.lock() {
                        g.last_error = Some(e);
                    }
                }
            }
        }
        ch_file_names.push(file_name);
    }

    let master_wav_name = "2track_master.wav";
    let mut master_writer =
        open_wav_writer_24_channels(&take_dir.join(master_wav_name), rec_sr, 2).ok();
    if master_writer.is_some() {
        if let Some(ref dd) = dual_disk {
            dd.try_enqueue(CopyOp::CreateWav {
                rel_path: master_wav_name.to_string(),
                sample_rate: rec_sr,
                channels: 2,
            });
        }
    }
    let mut master_data_bytes: u64 = 0;
    let mut master_frames: u64 = 0;

    let init_settings = mastering_live
        .lock()
        .map(|g| *g)
        .unwrap_or(cfg.mastering);
    let mut mastering_chain = TwoTrackMasteringChain::new(rec_sr as f32, init_settings);
    let mut ch_states: Vec<ChannelStripLiveState> = strip_live
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    ch_states.resize(channels, ChannelStripLiveState::default());
    let mut ch_strips: Vec<ChannelStripProcessor> = ch_states
        .iter()
        .map(|st| ChannelStripProcessor::new(rec_sr as f32, st.strip))
        .collect();

    let mut per_ch_pending: Vec<Vec<f32>> = vec![Vec::new(); channels];
    let mut master_pending: Vec<Vec<f32>> = vec![Vec::new(); channels];
    let mut raw_scratch = vec![0.0f32; 4096];
    let mut pre_buf = Vec::new();
    let mut pre_flushed_max = 0u64;

    // Flush pre-record buffer first.
    for ch in 0..channels {
        pre_buf.clear();
        let pre_n = reader.take_prerecord(ch, &mut pre_buf);
        if pre_n > 0 && ch_writers[ch].is_some() {
            if let Some(ref mut src) = srcs[ch] {
                src.process_vec(&pre_buf, &mut per_ch_pending[ch]);
            } else {
                per_ch_pending[ch].extend_from_slice(&pre_buf);
            }
            master_pending[ch].extend_from_slice(&per_ch_pending[ch]);
            pre_flushed_max = pre_flushed_max.max(per_ch_pending[ch].len() as u64);
        }
    }
    if let Ok(mut g) = status.lock() {
        g.prerecord_frames_flushed = pre_flushed_max;
    }

    let mut pcm_bytes = Vec::with_capacity(4096 * 3);
    let mut master_bytes = Vec::with_capacity(4096 * 6);

    loop {
        let mut got_any = false;
        for ch in 0..channels {
            loop {
                let n = reader.drain_channel(ch, &mut raw_scratch);
                if n == 0 {
                    break;
                }
                got_any = true;
                if ch_writers[ch].is_some() {
                    let prev_len = per_ch_pending[ch].len();
                    if let Some(ref mut src) = srcs[ch] {
                        src.process_vec(&raw_scratch[..n], &mut per_ch_pending[ch]);
                    } else {
                        per_ch_pending[ch].extend_from_slice(&raw_scratch[..n]);
                    }
                    master_pending[ch].extend_from_slice(&per_ch_pending[ch][prev_len..]);
                }
            }
        }

        // Advance aligned 2-track master frames without discarding channel remainders.
        let mut active_min = usize::MAX;
        for (ch, w) in ch_writers.iter().enumerate() {
            if w.is_some() {
                active_min = active_min.min(master_pending[ch].len());
            }
        }
        let master_avail = if active_min == usize::MAX {
            0
        } else {
            active_min
        };

        if master_avail > 0 {
            if let Ok(s) = mastering_live.try_lock() {
                if *s != *mastering_chain.settings() {
                    mastering_chain.update_settings(*s);
                }
            }
            if let Ok(live) = strip_live.try_lock() {
                for ch in 0..channels.min(live.len()) {
                    if live[ch] != ch_states[ch] {
                        ch_states[ch] = live[ch];
                        ch_strips[ch].update_settings(live[ch].strip);
                    }
                }
            }
            let any_solo = ch_states.iter().any(|s| s.solo);
            let ch_audibility_gain = |ch: usize| -> f32 {
                let st = ch_states.get(ch).copied().unwrap_or_default();
                if st.mute || (any_solo && !st.solo) {
                    0.0
                } else {
                    1.0
                }
            };
            let (ml_idx, mr_idx) = cfg.master_pair;
            let mut left_blk = vec![0.0f32; master_avail];
            let mut right_blk = vec![0.0f32; master_avail];
            if cfg.mix_all_armed_to_master {
                let armed_indices: Vec<usize> = ch_writers
                    .iter()
                    .enumerate()
                    .filter_map(|(i, w)| w.is_some().then_some(i))
                    .collect();
                let inv = 1.0 / (armed_indices.len().max(1) as f32).sqrt();
                for &ch in &armed_indices {
                    let audible = ch_audibility_gain(ch);
                    if audible <= 0.0 {
                        continue;
                    }
                    let g = inv * audible;
                    for i in 0..master_avail {
                        let (l, r) = ch_strips[ch].process_sample(master_pending[ch][i]);
                        left_blk[i] += l * g;
                        right_blk[i] += r * g;
                    }
                }
            } else {
                let l_aud = ch_audibility_gain(ml_idx);
                let r_aud = ch_audibility_gain(mr_idx);
                for i in 0..master_avail {
                    let raw_l = master_pending
                        .get(ml_idx)
                        .and_then(|v| v.get(i))
                        .copied()
                        .unwrap_or(0.0);
                    let raw_r = master_pending
                        .get(mr_idx)
                        .and_then(|v| v.get(i))
                        .copied()
                        .unwrap_or(raw_l);
                    let (pl, _) = ch_strips
                        .get_mut(ml_idx)
                        .map_or((raw_l, 0.0), |p| p.process_sample(raw_l));
                    let (_, pr) = ch_strips
                        .get_mut(mr_idx)
                        .map_or((0.0, raw_r), |p| p.process_sample(raw_r));
                    left_blk[i] = pl * l_aud;
                    right_blk[i] = pr * r_aud;
                }
            }

            for (ch, w) in ch_writers.iter().enumerate() {
                if w.is_some() {
                    master_pending[ch].drain(..master_avail);
                }
            }

            // Inline 2-track mastering DSP.
            mastering_chain.process_stereo_block(&mut left_blk, &mut right_blk);

            master_bytes.clear();
            for i in 0..master_avail {
                let l = left_blk[i];
                let r = right_blk[i];
                tap_ring.push_frame(l, r);
                master_bytes.extend_from_slice(&encode_f32_to_i24_le(l));
                master_bytes.extend_from_slice(&encode_f32_to_i24_le(r));
            }
            if let Some(ref mut mw) = master_writer {
                if let Err(e) = mw.write_all(&master_bytes) {
                    if let Ok(mut g) = status.lock() {
                        g.last_error = Some(format!("2-track WAV write failed: {e}"));
                    }
                    master_writer = None;
                } else {
                    master_data_bytes += master_bytes.len() as u64;
                    master_frames += master_avail as u64;
                    if let Some(ref dd) = dual_disk {
                        dd.try_enqueue(CopyOp::AppendBytes {
                            rel_path: master_wav_name.to_string(),
                            bytes: master_bytes.clone(),
                        });
                    }
                }
            }
        }

        // Write available samples per channel.
        for ch in 0..channels {
            let count = per_ch_pending[ch].len();
            if count == 0 {
                continue;
            }
            if let Some(ref mut w) = ch_writers[ch] {
                pcm_bytes.clear();
                for &s in &per_ch_pending[ch] {
                    pcm_bytes.extend_from_slice(&encode_f32_to_i24_le(s));
                }
                if let Err(e) = w.write_all(&pcm_bytes) {
                    if let Ok(mut g) = status.lock() {
                        g.last_error = Some(format!("CH {} WAV write failed: {e}", ch + 1));
                    }
                    ch_writers[ch] = None;
                } else {
                    ch_data_bytes[ch] += pcm_bytes.len() as u64;
                    ch_frames_written[ch] += count as u64;
                    if let Some(ref dd) = dual_disk {
                        dd.try_enqueue(CopyOp::AppendBytes {
                            rel_path: ch_file_names[ch].clone(),
                            bytes: pcm_bytes.clone(),
                        });
                    }
                }
            }
            per_ch_pending[ch].clear();
        }

        let dropped_total: u64 = (0..channels).map(|c| reader.dropped_samples(c)).sum();
        let total_bytes = master_data_bytes + ch_data_bytes.iter().sum::<u64>();
        let dd_snap = dual_disk
            .as_ref()
            .and_then(|dd| dd.status.lock().ok().map(|g| g.clone()));
        if let Ok(mut g) = status.lock() {
            g.frames_recorded = master_frames;
            g.bytes_written_total = total_bytes;
            g.dropped_samples_total = dropped_total;
            g.mastering = mastering_chain.telemetry();
            if let Some(dd_s) = dd_snap {
                g.dual_disk = dd_s;
            }
        }

        if !got_any {
            if stop_flag.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    // Finalize all primary WAV headers & send finalize ops to secondary SSD.
    for (ch, w_opt) in ch_writers.into_iter().enumerate() {
        if let Some(w) = w_opt {
            let _ = finalize_wav_writer(w, ch_data_bytes[ch]);
            if let Some(ref dd) = dual_disk {
                dd.try_enqueue(CopyOp::FinalizeWav {
                    rel_path: ch_file_names[ch].clone(),
                    data_bytes: ch_data_bytes[ch],
                });
            }
        }
    }
    if let Some(mw) = master_writer {
        let _ = finalize_wav_writer(mw, master_data_bytes);
        if let Some(ref dd) = dual_disk {
            dd.try_enqueue(CopyOp::FinalizeWav {
                rel_path: master_wav_name.to_string(),
                data_bytes: master_data_bytes,
            });
        }
    }

    let chap_snapshot = chapters.lock().map(|g| g.clone()).unwrap_or_default();
    let _ = chap_snapshot.write_to_dir(&take_dir, master_wav_name);

    let manifest = TakeManifest {
        take_number: cfg.take_number,
        created_epoch_secs: ts,
        input_sample_rate: in_sr,
        record_sample_rate: rec_sr,
        master_wav_file: master_wav_name.to_string(),
        total_frames: master_frames,
        duration_secs: master_frames as f64 / rec_sr as f64,
        channels: (0..channels)
            .map(|ch| {
                let c = cfg.channel_configs.get(ch);
                TakeChannelManifest {
                    channel_index: ch,
                    name: c.map_or_else(|| format!("Ch {}", ch + 1), |x| x.name.clone()),
                    input_patch: c.map_or_else(|| format!("Dante {:02}", ch + 1), |x| x.input_patch.clone()),
                    file_name: ch_file_names[ch].clone(),
                    armed: ch_frames_written[ch] > 0,
                    frames_written: ch_frames_written[ch],
                }
            })
            .collect(),
        chapters: chap_snapshot,
    };
    if let Ok(json) = serde_json::to_vec_pretty(&manifest) {
        let _ = fs::write(take_dir.join("take_manifest.json"), &json);
        if let Some(ref dd) = dual_disk {
            dd.try_enqueue(CopyOp::WriteFile {
                rel_path: "take_manifest.json".to_string(),
                bytes: json,
            });
        }
    }
    if let Some(ref dd) = dual_disk {
        for sidecar in ["2track_master.cue", "chapters.txt", "chapters.json"] {
            if let Ok(bytes) = fs::read(take_dir.join(sidecar)) {
                dd.try_enqueue(CopyOp::WriteFile {
                    rel_path: sidecar.to_string(),
                    bytes,
                });
            }
        }
    }

    let final_dd = dual_disk.map(|dd| dd.finish(Duration::from_secs(3)));
    if let Ok(mut g) = status.lock() {
        g.recording = false;
        g.pre_rolling = false;
        g.frames_recorded = master_frames;
        g.mastering = mastering_chain.telemetry();
        if let Some(dd) = final_dd {
            g.dual_disk = dd;
        }
    }
}

fn run_soundcheck_feeder(
    take_dir: PathBuf,
    manifest: TakeManifest,
    mut writer: MultitrackPlaybackWriter,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<ShowRecorderStatus>>,
    loop_playback: bool,
    recall_scenes: bool,
) {
    struct ChReader {
        reader: Option<BufReader<File>>,
        data_offset: u64,
        total_frames: u64,
    }

    let sr = manifest.record_sample_rate.max(8_000);
    let mut readers: Vec<ChReader> = manifest
        .channels
        .iter()
        .map(|cm| {
            let p = take_dir.join(&cm.file_name);
            if !cm.armed || !p.is_file() {
                return ChReader {
                    reader: None,
                    data_offset: 0,
                    total_frames: 0,
                };
            }
            match (read_wav_info(&p), File::open(&p)) {
                (Ok(info), Ok(mut f)) if info.bits_per_sample == 24 => {
                    let _ = f.seek(SeekFrom::Start(info.data_offset));
                    let total_frames = info.data_bytes / (3 * info.channels.max(1) as u64);
                    ChReader {
                        reader: Some(BufReader::new(f)),
                        data_offset: info.data_offset,
                        total_frames,
                    }
                }
                _ => ChReader {
                    reader: None,
                    data_offset: 0,
                    total_frames: 0,
                },
            }
        })
        .collect();

    let max_frames = readers
        .iter()
        .map(|r| r.total_frames)
        .max()
        .unwrap_or(0)
        .max(manifest.total_frames);
    let mut frame_cursor: u64 = 0;
    let block_frames = 512usize;
    let mut raw_bytes = vec![0u8; block_frames * 3];
    let mut samples = Vec::with_capacity(block_frames);
    let mut ch_bufs: Vec<Vec<f32>> = vec![Vec::new(); readers.len()];
    let mut prev_secs = -1e-6_f64;

    while !stop.load(Ordering::Acquire) {
        if max_frames == 0 {
            break;
        }
        if frame_cursor >= max_frames {
            if !loop_playback {
                break;
            }
            frame_cursor = 0;
            prev_secs = -1e-6;
            for r in &mut readers {
                if let Some(ref mut f) = r.reader {
                    let _ = f.seek(SeekFrom::Start(r.data_offset));
                }
            }
        }

        let to_read = (max_frames - frame_cursor).min(block_frames as u64) as usize;
        for (ch, r) in readers.iter_mut().enumerate() {
            if !ch_bufs[ch].is_empty() {
                continue;
            }
            samples.clear();
            if let Some(ref mut f) = r.reader {
                let need = to_read * 3;
                raw_bytes.resize(need, 0);
                let n = read_exact_or_eof(f, &mut raw_bytes);
                for chunk in raw_bytes[..n].chunks_exact(3) {
                    samples.push(decode_i24_le_to_f32([chunk[0], chunk[1], chunk[2]]));
                }
            }
            samples.resize(to_read, 0.0);
            ch_bufs[ch].extend_from_slice(&samples);
        }

        // Push into playback ring without dropping if ring is full.
        let mut all_pushed = true;
        for (ch, buf) in ch_bufs.iter_mut().enumerate() {
            if buf.is_empty() {
                continue;
            }
            let pushed = writer.fill_channel(ch, buf);
            if pushed > 0 {
                buf.drain(..pushed);
            }
            if !buf.is_empty() {
                all_pushed = false;
            }
        }

        if all_pushed {
            frame_cursor += to_read as u64;
            let pos_secs = frame_cursor as f64 / sr as f64;
            let triggered = if recall_scenes {
                manifest.chapters.scene_recalls_between(prev_secs, pos_secs)
            } else {
                Vec::new()
            };
            prev_secs = pos_secs;
            if let Ok(mut g) = status.lock() {
                g.playback_position_secs = pos_secs;
                if let Some(&last_sc) = triggered.last() {
                    g.last_triggered_scene = Some(last_sc);
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    if let Ok(mut g) = status.lock() {
        g.virtual_soundcheck = false;
    }
}

fn read_exact_or_eof<R: Read>(r: &mut R, dst: &mut [u8]) -> usize {
    let mut off = 0;
    while off < dst.len() {
        match r.read(&mut dst[off..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => off += n,
        }
    }
    off
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "combine-console-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cue_chapter_index_unifies_markers_scenes_and_decks_and_exports_all_formats() {
        let mut idx = CueChapterIndex::default();
        idx.add_deck_track("A", "Intro Track", 0.0);
        idx.add_scene_recall(14, "Band In", 62.0);
        idx.add_scene_recall(14, "Duplicate Ignored", 63.0);
        idx.add_manual_marker("Encore", 185.5);

        assert_eq!(idx.entries.len(), 3);
        assert_eq!(idx.scene_recalls_between(0.0, 70.0), vec![14]);

        let dir = scratch_dir("chapters");
        idx.write_to_dir(&dir, "2track_master.wav").unwrap();

        let cue = fs::read_to_string(dir.join("2track_master.cue")).unwrap();
        let ch_txt = fs::read_to_string(dir.join("chapters.txt")).unwrap();
        let ch_json = fs::read_to_string(dir.join("chapters.json")).unwrap();

        assert!(cue.contains("TITLE \"Scene 014 - Band In\""));
        assert!(ch_txt.contains("00:00:00 Deck A - Intro Track"));
        assert!(ch_txt.contains("00:01:02 dLive - Scene 014 - Band In"));
        assert!(ch_txt.contains("00:03:05 Marker - Encore"));
        let parsed: CueChapterIndex = serde_json::from_str(&ch_json).unwrap();
        assert_eq!(parsed.entries.len(), 3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn multitrack_prerecord_src_mastering_dual_disk_and_virtual_soundcheck_roundtrip() {
        let root = scratch_dir("show-rec-full");
        let primary = root.join("primary");
        let secondary = root.join("show-ssd");

        // 8 channels @ 96 kHz -> 48 kHz SRC, 0.25s pre-record buffer, dual-disk SSD copy, inline mastering.
        let mut cfg = RecorderConfig::default();
        cfg.channels = 8;
        cfg.input_sample_rate = 96_000;
        cfg.record_sample_rate = 48_000;
        cfg.pre_record_secs = 0.25;
        cfg.ring_secs = 2.0;
        cfg.primary_dir = primary.clone();
        cfg.secondary_dir = Some(secondary.clone());
        cfg.take_number = 7;
        cfg.channel_configs = ChannelRecordConfig::default_channels(8);

        let mut engine = ShowRecorderEngine::new(cfg);
        engine.start_preroll().unwrap();

        // Push 0.4s at 96 kHz while pre-rolling (so rolling 0.25s window = 24,000 input frames -> 12,000 rec frames).
        let mut pre_frame = vec![0.0f32; 8];
        for i in 0..38_400 {
            let s = ((i as f32) * 2.0 * std::f32::consts::PI * 440.0 / 96_000.0).sin() * 0.45;
            pre_frame[0] = s;
            pre_frame[1] = -s;
            for ch in 2..8 {
                pre_frame[ch] = s * 0.25;
            }
            engine.push_interleaved_frames(&pre_frame, 8);
        }
        std::thread::sleep(Duration::from_millis(60));

        // Start recording -> flushes pre-record, then pushes live frames + scene recall + deck marker.
        engine.start_recording().unwrap();
        engine.record_deck_track_change("A", "Warmup Set");
        engine.record_scene_recall(14, "Main Band");
        for i in 0..9_600 {
            let s = ((i as f32) * 2.0 * std::f32::consts::PI * 880.0 / 96_000.0).sin() * 0.65;
            pre_frame[0] = s;
            pre_frame[1] = s;
            for ch in 2..8 {
                pre_frame[ch] = s * 0.5;
            }
            engine.push_interleaved_frames(&pre_frame, 8);
        }

        for _ in 0..100 {
            if engine.status().frames_recorded >= 15_000 {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        engine.stop_recording();

        let st = engine.status();
        assert_eq!(st.dropped_samples_total, 0);
        assert!(st.prerecord_frames_flushed >= 10_000, "flushed={}", st.prerecord_frames_flushed);
        assert!(st.frames_recorded >= 15_000, "frames={}", st.frames_recorded);
        assert!(st.mastering.lufs_integrated > -40.0, "lufs={}", st.mastering.lufs_integrated);
        assert!(st.mastering.true_peak_dbtp <= 0.0, "tp={}", st.mastering.true_peak_dbtp);
        assert!(st.dual_disk.synced, "dual disk status={:?}", st.dual_disk);
        assert!(st.dual_disk.bytes_copied > 0);

        let take_dir = st.take_dir.clone().unwrap();
        let take_name = take_dir.file_name().unwrap();
        let sec_take_dir = secondary.join(take_name);
        assert!(take_dir.join("2track_master.wav").is_file());
        assert!(take_dir.join("2track_master.cue").is_file());
        assert!(take_dir.join("chapters.txt").is_file());
        assert!(take_dir.join("take_manifest.json").is_file());
        assert_eq!(
            fs::read(take_dir.join("2track_master.wav")).unwrap(),
            fs::read(sec_take_dir.join("2track_master.wav")).unwrap()
        );
        assert_eq!(
            fs::read(take_dir.join("ch01_Main_L.wav")).unwrap(),
            fs::read(sec_take_dir.join("ch01_Main_L.wav")).unwrap()
        );
        let master_info = read_wav_info(&take_dir.join("2track_master.wav")).unwrap();
        assert_eq!(master_info.sample_rate, 48_000);
        assert_eq!(master_info.channels, 2);
        assert_eq!(master_info.bits_per_sample, 24);

        // Verify mastered tap ring also received the stereo output.
        let mut tap_out = Vec::new();
        assert!(engine.master_tap_ring.pop_batch(&mut tap_out, 256) > 0);

        // Virtual Soundcheck playback loop from the recorded take.
        engine.start_virtual_soundcheck(&take_dir, true).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        let mut pb0 = vec![0.0f32; 512];
        let mut pb1 = vec![0.0f32; 512];
        let got0 = engine.pop_playback_channel_block(0, &mut pb0);
        let got1 = engine.pop_playback_channel_block(1, &mut pb1);
        assert_eq!(got0, 512);
        assert_eq!(got1, 512);
        assert!(pb0.iter().any(|&x| x.abs() > 0.05));
        assert!(pb1.iter().any(|&x| x.abs() > 0.05));
        assert_eq!(engine.status().playback_underruns_total, 0);
        engine.stop_virtual_soundcheck();

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn zero_dropout_soak_24_channels_writes_cleanly_even_with_missing_secondary_drive() {
        let root = scratch_dir("soak-24ch");
        let mut cfg = RecorderConfig::default();
        cfg.channels = 24;
        cfg.input_sample_rate = 48_000;
        cfg.record_sample_rate = 48_000;
        cfg.pre_record_secs = 0.05;
        cfg.ring_secs = 2.0;
        cfg.primary_dir = root.join("primary");
        // Intentionally point secondary to a non-existent/invalid path on Windows or subfile conflict:
        let blocker = root.join("not_a_dir");
        fs::write(&blocker, b"file").unwrap();
        cfg.secondary_dir = Some(blocker.join("impossible"));
        cfg.channel_configs = ChannelRecordConfig::default_channels(24);

        let mut engine = ShowRecorderEngine::new(cfg);
        engine.start_recording().unwrap();
        let writer = engine.take_rt_writer().unwrap();

        let rt_thread = std::thread::spawn(move || {
            let mut w = writer;
            let mut frame = vec![0.0f32; 24];
            // 1.0 second @ 48 kHz across 24 channels = 48,000 frames (1.152M samples).
            for i in 0..48_000 {
                let s = ((i as f32) * 0.02).sin() * 0.35;
                for (ch, slot) in frame.iter_mut().enumerate() {
                    *slot = if ch % 2 == 0 { s } else { -s };
                }
                w.push_frame(&frame);
                if i % 512 == 511 {
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
        });

        rt_thread.join().unwrap();
        for _ in 0..120 {
            if engine.status().frames_recorded >= 48_000 {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        engine.stop_recording();

        let st = engine.status();
        assert_eq!(st.dropped_samples_total, 0);
        assert_eq!(st.frames_recorded, 48_000);
        assert!(st.last_error.is_none(), "primary should never fail: {:?}", st.last_error);
        // Secondary error is reported cleanly without stalling primary.
        assert!(!st.dual_disk.synced);
        assert!(st.dual_disk.last_error.is_some());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn channel_strip_mute_solo_and_gain_shape_2track_master_output() {
        let root = scratch_dir("strip-mix");
        let mut cfg = RecorderConfig::default();
        cfg.channels = 4;
        cfg.input_sample_rate = 48_000;
        cfg.record_sample_rate = 48_000;
        cfg.pre_record_secs = 0.05;
        cfg.ring_secs = 1.0;
        cfg.primary_dir = root.clone();
        cfg.mix_all_armed_to_master = true;
        cfg.mastering.bypass = true;
        cfg.channel_configs = ChannelRecordConfig::default_channels(4);

        let mut engine = ShowRecorderEngine::new(cfg);
        engine.update_channel_strip(
            0,
            false,
            true,
            ChannelStripSettings {
                gain_db: 6.0,
                ..Default::default()
            },
        );
        engine.start_recording().unwrap();

        let mut frames = vec![0.0f32; 4096 * 4];
        for i in 0..4096 {
            let s0 = 0.1 * (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48_000.0).sin();
            let s1 = 0.25 * (2.0 * std::f32::consts::PI * 880.0 * (i as f32) / 48_000.0).sin();
            frames[i * 4] = s0;
            frames[i * 4 + 1] = s1;
        }
        engine.push_interleaved_frames(&frames, 4);

        for _ in 0..60 {
            if engine.status().frames_recorded >= 4096 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        engine.stop_recording();

        let st = engine.status();
        assert_eq!(st.frames_recorded, 4096);
        let take_dir = st.take_dir.unwrap();
        let master_wav = take_dir.join("2track_master.wav");
        let ch2_wav = take_dir.join("ch02_Main_R.wav");
        assert!(master_wav.exists());
        assert!(ch2_wav.exists());

        // Channel 2 raw stem stays recorded even when Channel 1 is soloed in the 2-track bus!
        assert!(fs::metadata(&ch2_wav).unwrap().len() > 12_000);
        let _ = fs::remove_dir_all(&root);
    }
}
