//! Shared stem runtime orchestration, multi-backend discovery (`Photon`, `DecksCli`,
//! `OpenVinoOrt`), SQLite WAL incremental chunk cache, Q8_0 print storage, and
//! playhead-prioritized chunk scheduling for Combine Crate and Combine DECKS.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use combine_engine::multitrack_ring::LinearSrc;
use combine_engine::stems::{
    ModelDspProfile, StemAlgorithm, collapse_six_stems_to_four, complementary_cosine_fade,
    compute_rest_stem, extract_blended_range, mix_signed_stems_clamped, q8_0_pack, q8_0_unpack,
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::photon_ipc::{
    ForcedExecution, PhotonDspOptions, PhotonInstall, PhotonSession, PhotonStreamChunk,
    PhotonStreamSession,
};

/// Execution backend selected for stem separation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StemBackendKind {
    /// Authorized BorisFX / iZotope Photon runtime (`photon_inference.exe --serve`,
    /// GGML Vulkan / TensorRT-RTX / CUDA / CPU).
    Photon,
    /// Combine DECKS / `harvesta_pro.exe --separate` CLI child runtime.
    DecksCli,
    /// Embedded OpenVINO / ONNX Runtime HT-Demucs 4-stem fallback.
    OpenVinoOrt,
}

impl StemBackendKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Photon => "Photon (BS-Roformer / GGML Vulkan / TensorRT-RTX)",
            Self::DecksCli => "Combine DECKS CLI (--separate)",
            Self::OpenVinoOrt => "OpenVINO / ONNX Runtime (HT-Demucs)",
        }
    }
}

/// Complete host detection snapshot across all installed stem engines & model catalogs.
#[derive(Debug, Clone)]
pub struct BackendDetection {
    pub photon: Option<PhotonInstall>,
    pub decks_cli: Option<PathBuf>,
    pub ort_models_dir: PathBuf,
    pub has_ort_dll: bool,
    pub has_htdemucs_onnx: bool,
}

impl BackendDetection {
    /// Return backends currently ready to run on this machine, ordered by preference.
    pub fn available_backends(&self) -> Vec<StemBackendKind> {
        let mut out = Vec::new();
        if let Some(ref ph) = self.photon
            && ph.has_models()
        {
            out.push(StemBackendKind::Photon);
        }
        if self.decks_cli.is_some() && (self.has_ort_dll || self.has_htdemucs_onnx) {
            out.push(StemBackendKind::DecksCli);
        }
        if self.has_ort_dll && self.has_htdemucs_onnx {
            out.push(StemBackendKind::OpenVinoOrt);
        }
        out
    }

    /// Preferred backend when any runnable stem runtime is installed.
    pub fn preferred_backend(&self) -> Option<StemBackendKind> {
        self.available_backends().into_iter().next()
    }

    /// True when Photon runtime binaries and `.model4` catalog are present.
    pub fn has_photon(&self) -> bool {
        self.photon.as_ref().is_some_and(PhotonInstall::has_models)
    }

    /// Concise status line suitable for UI toolbars & diagnostics.
    pub fn summary(&self) -> String {
        if let Some(ref ph) = self.photon {
            let gpu = if ph.available_backends.is_empty() {
                "CPU".to_string()
            } else {
                ph.available_backends.join(", ")
            };
            if ph.has_models() {
                return format!(
                    "Photon ready ({} models, {})",
                    ph.model_file_count, gpu
                );
            }
            return format!(
                "Photon runtime found ({gpu}), awaiting models in {}",
                ph.models_dir.display()
            );
        }
        if self.decks_cli.is_some() && self.has_htdemucs_onnx {
            return "Ready via Combine DECKS (--separate)".to_string();
        }
        if self.has_ort_dll && self.has_htdemucs_onnx {
            return "Ready via OpenVINO ONNX Runtime".to_string();
        }
        format!(
            "No stem engine ready (checked {})",
            self.ort_models_dir.display()
        )
    }
}

/// Inspect installed Photon runtime, DECKS CLI, and OpenVINO ONNX models without mutating
/// any user folders or opening any live music library.
pub fn detect_backends(explicit_decks_exe: Option<&Path>, explicit_models_dir: Option<&Path>) -> BackendDetection {
    let photon = PhotonInstall::discover();
    let decks_cli = explicit_decks_exe
        .filter(|p| p.is_file())
        .map(Path::to_path_buf)
        .or_else(discover_decks_cli_exe);

    let ort_models_dir = resolve_ort_models_dir(explicit_models_dir);
    let has_ort_dll = find_ort_dll_near(decks_cli.as_deref(), &ort_models_dir);
    let has_htdemucs_onnx = ort_models_dir.join("htdemucs_4s.onnx").is_file();

    BackendDetection {
        photon,
        decks_cli,
        ort_models_dir,
        has_ort_dll,
        has_htdemucs_onnx,
    }
}

fn discover_decks_cli_exe() -> Option<PathBuf> {
    if let Ok(env_exe) = std::env::var("COMBINE_DECKS_EXE")
        && !env_exe.trim().is_empty()
    {
        let p = PathBuf::from(env_exe);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("decks.exe"));
        candidates.push(dir.join("harvesta_pro.exe"));
        candidates.push(dir.join("decks-app.exe"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local).join("Combine");
        candidates.push(base.join("DECKS").join("decks.exe"));
        candidates.push(base.join("decks.exe"));
        candidates.push(base.join("harvesta_pro.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Resolve the standard Combine / DECKS ONNX stem models directory.
pub fn resolve_ort_models_dir(override_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = override_dir {
        return dir.to_path_buf();
    }
    if let Ok(env) = std::env::var("COMBINE_STEMS_MODELS_DIR")
        && !env.trim().is_empty()
    {
        return PathBuf::from(env);
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let harvesta = PathBuf::from(&local).join("Harvesta").join("stems");
        if harvesta.is_dir() {
            return harvesta;
        }
        return PathBuf::from(local)
            .join("Combine")
            .join("Crate")
            .join("stems_models");
    }
    PathBuf::from(r"C:\ProgramData\Combine\stems")
}

fn find_ort_dll_near(decks_cli: Option<&Path>, models_dir: &Path) -> bool {
    let mut probe_dirs = vec![models_dir.to_path_buf()];
    if let Some(exe) = decks_cli
        && let Some(dir) = exe.parent()
    {
        probe_dirs.push(dir.to_path_buf());
    }
    if let Ok(cur) = std::env::current_exe()
        && let Some(dir) = cur.parent()
    {
        probe_dirs.push(dir.to_path_buf());
    }
    probe_dirs
        .into_iter()
        .any(|d| d.join("onnxruntime.dll").is_file() || d.join("libonnxruntime.so").is_file())
}

/// Descriptor for a single chunk in a separation schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkPlanItem {
    pub chunk_index: usize,
    pub start_frame: usize,
    pub frame_count: usize,
}

/// Build an ordered list of overlapping chunks covering `[0 .. total_frames)` sorted by distance
/// from `playhead_frame`, skipping any `chunk_index` already present in `cached_indices`.
pub fn plan_chunks_around_playhead(
    total_frames: usize,
    chunk_frames: usize,
    overlap_frames: usize,
    playhead_frame: usize,
    cached_indices: &HashSet<usize>,
) -> Vec<ChunkPlanItem> {
    if total_frames == 0 || chunk_frames == 0 {
        return Vec::new();
    }
    let stride = chunk_frames.saturating_sub(overlap_frames).max(1);
    let mut items = Vec::new();
    let mut start = 0usize;
    let mut idx = 0usize;
    while start < total_frames {
        let count = chunk_frames.min(total_frames - start);
        if !cached_indices.contains(&idx) {
            items.push(ChunkPlanItem {
                chunk_index: idx,
                start_frame: start,
                frame_count: count,
            });
        }
        if start + count >= total_frames {
            break;
        }
        start = start.saturating_add(stride);
        idx += 1;
    }

    items.sort_by_key(|item| {
        let center = item.start_frame + item.frame_count / 2;
        (center.abs_diff(playhead_frame), item.chunk_index)
    });
    items
}

/// Persisted metadata for an active or completed stem job in [`StemChunkCache`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemJobInfo {
    pub sample_rate: u32,
    pub channels: usize,
    pub total_frames: usize,
    pub chunk_frames: usize,
    pub overlap_frames: usize,
}

/// Resample interleaved multi-channel `f32` audio from `in_rate` to `out_rate` using
/// `combine_engine::multitrack_ring::LinearSrc` per channel.
pub fn resample_interleaved_linear(
    interleaved: &[f32],
    channels: usize,
    in_rate: u32,
    out_rate: u32,
) -> Vec<f32> {
    if channels == 0 || interleaved.is_empty() {
        return Vec::new();
    }
    let frames = interleaved.len() / channels;
    if frames == 0 {
        return Vec::new();
    }
    if in_rate == out_rate || in_rate == 0 || out_rate == 0 {
        return interleaved[..frames * channels].to_vec();
    }
    let mut planar_out: Vec<Vec<f32>> = Vec::with_capacity(channels);
    let mut planar_in = Vec::with_capacity(frames);
    let mut min_out_frames = usize::MAX;
    for ch in 0..channels {
        planar_in.clear();
        for f in 0..frames {
            planar_in.push(interleaved[f * channels + ch]);
        }
        let mut out_ch = Vec::new();
        let mut src = LinearSrc::new(in_rate, out_rate);
        src.process_vec(&planar_in, &mut out_ch);
        min_out_frames = min_out_frames.min(out_ch.len());
        planar_out.push(out_ch);
    }
    if min_out_frames == usize::MAX || min_out_frames == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(min_out_frames * channels);
    for f in 0..min_out_frames {
        for ch_buf in &planar_out {
            out.push(ch_buf[f]);
        }
    }
    out
}

/// Resample interleaved `f32` audio from `in_rate` to `out_rate`, optionally clamping or
/// edge-extending the output frame count to `target_frames` so round-trip conversions match
/// the source track's exact length.
pub fn resample_interleaved_to_frames(
    interleaved: &[f32],
    channels: usize,
    in_rate: u32,
    out_rate: u32,
    target_frames: Option<usize>,
) -> Vec<f32> {
    if channels == 0 || interleaved.is_empty() {
        return Vec::new();
    }
    let mut out = resample_interleaved_linear(interleaved, channels, in_rate, out_rate);
    if let Some(want_frames) = target_frames {
        let want_samples = want_frames.saturating_mul(channels);
        if out.len() > want_samples {
            out.truncate(want_samples);
        } else if out.len() < want_samples && out.len() >= channels {
            let last_frame = out[out.len() - channels..].to_vec();
            while out.len() < want_samples {
                out.extend_from_slice(&last_frame);
            }
        } else if out.len() < want_samples {
            out.resize(want_samples, 0.0);
        }
    }
    out
}

/// Persistent SQLite WAL chunk cache & `Q8_0` print store for resumable, seek-prioritized
/// stem separation.
pub struct StemChunkCache {
    conn: Connection,
}

impl StemChunkCache {
    /// Open or initialize the SQLite stem chunk cache at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create cache dir {}: {e}", parent.display()))?;
        }
        let conn = Connection::open(db_path)
            .map_err(|e| format!("failed to open stem cache {}: {e}", db_path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS stem_jobs (
                 track_key      TEXT NOT NULL,
                 algorithm      TEXT NOT NULL,
                 sample_rate    INTEGER NOT NULL,
                 channels       INTEGER NOT NULL,
                 total_frames   INTEGER NOT NULL,
                 chunk_frames   INTEGER NOT NULL,
                 overlap_frames INTEGER NOT NULL,
                 updated_utc    INTEGER NOT NULL,
                 PRIMARY KEY (track_key, algorithm)
             );
             CREATE TABLE IF NOT EXISTS stem_chunks (
                 track_key   TEXT NOT NULL,
                 algorithm   TEXT NOT NULL,
                 chunk_index INTEGER NOT NULL,
                 start_frame INTEGER NOT NULL,
                 frame_count INTEGER NOT NULL,
                 channels    INTEGER NOT NULL,
                 stem_name   TEXT NOT NULL,
                 pcm_blob    BLOB NOT NULL,
                 PRIMARY KEY (track_key, algorithm, chunk_index, stem_name)
             );
             CREATE TABLE IF NOT EXISTS stem_prints (
                 print_key   TEXT PRIMARY KEY,
                 algorithm   TEXT NOT NULL,
                 q8_blob     BLOB NOT NULL,
                 scalar_len  INTEGER NOT NULL,
                 created_utc INTEGER NOT NULL
             );",
        )
        .map_err(|e| format!("failed to initialize stem cache schema: {e}"))?;
        Ok(Self { conn })
    }

    /// Compute a deterministic SHA-256 track content key from path/byte-size/sample-rate metadata.
    pub fn track_content_key(path_hint: &str, byte_len: u64, sample_rate: u32) -> String {
        let mut h = Sha256::new();
        h.update(path_hint.to_ascii_lowercase().as_bytes());
        h.update(b"|");
        h.update(byte_len.to_le_bytes());
        h.update(b"|");
        h.update(sample_rate.to_le_bytes());
        let digest = h.finalize();
        format!("{digest:x}")
    }

    /// Record or update track job metadata cleanly before queuing chunks.
    pub fn upsert_job(
        &self,
        track_key: &str,
        algorithm: StemAlgorithm,
        sample_rate: u32,
        channels: usize,
        total_frames: usize,
        chunk_frames: usize,
        overlap_frames: usize,
    ) -> Result<(), String> {
        let algo = algo_cache_key(algorithm);
        self.conn
            .execute(
                "INSERT INTO stem_jobs
                    (track_key, algorithm, sample_rate, channels, total_frames, chunk_frames, overlap_frames, updated_utc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(track_key, algorithm) DO UPDATE SET
                    sample_rate = excluded.sample_rate,
                    channels = excluded.channels,
                    total_frames = excluded.total_frames,
                    chunk_frames = excluded.chunk_frames,
                    overlap_frames = excluded.overlap_frames,
                    updated_utc = excluded.updated_utc",
                params![
                    track_key,
                    algo,
                    sample_rate as i64,
                    channels as i64,
                    total_frames as i64,
                    chunk_frames as i64,
                    overlap_frames as i64,
                    now_unix_secs() as i64,
                ],
            )
            .map(|_| ())
            .map_err(|e| format!("upsert_job error: {e}"))
    }

    /// Return the set of already-completed `chunk_index` values for `(track_key, algorithm)`.
    pub fn cached_chunk_indices(
        &self,
        track_key: &str,
        algorithm: StemAlgorithm,
    ) -> Result<HashSet<usize>, String> {
        let algo = algo_cache_key(algorithm);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT chunk_index FROM stem_chunks WHERE track_key = ?1 AND algorithm = ?2",
            )
            .map_err(|e| format!("cached_chunk_indices prepare: {e}"))?;
        let rows = stmt
            .query_map(params![track_key, algo], |r| r.get::<_, i64>(0))
            .map_err(|e| format!("cached_chunk_indices query: {e}"))?;
        let mut out = HashSet::new();
        for idx in rows.flatten() {
            if idx >= 0 {
                out.insert(idx as usize);
            }
        }
        Ok(out)
    }

    /// Return stored job metadata (`sample_rate`, `total_frames`, etc.) for `(track_key, algorithm)`.
    pub fn job_info(
        &self,
        track_key: &str,
        algorithm: StemAlgorithm,
    ) -> Result<Option<StemJobInfo>, String> {
        let algo = algo_cache_key(algorithm);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT sample_rate, channels, total_frames, chunk_frames, overlap_frames
                 FROM stem_jobs WHERE track_key = ?1 AND algorithm = ?2",
            )
            .map_err(|e| format!("job_info prepare: {e}"))?;
        let mut rows = stmt
            .query(params![track_key, algo])
            .map_err(|e| format!("job_info query: {e}"))?;
        let Some(row) = rows.next().map_err(|e| format!("job_info next: {e}"))? else {
            return Ok(None);
        };
        Ok(Some(StemJobInfo {
            sample_rate: row.get::<_, i64>(0).map_err(|e| e.to_string())?.max(0) as u32,
            channels: row.get::<_, i64>(1).map_err(|e| e.to_string())?.max(0) as usize,
            total_frames: row.get::<_, i64>(2).map_err(|e| e.to_string())?.max(0) as usize,
            chunk_frames: row.get::<_, i64>(3).map_err(|e| e.to_string())?.max(0) as usize,
            overlap_frames: row.get::<_, i64>(4).map_err(|e| e.to_string())?.max(0) as usize,
        }))
    }

    /// Return the ordered list of distinct stem names stored for `(track_key, algorithm)`.
    pub fn cached_stem_names(
        &self,
        track_key: &str,
        algorithm: StemAlgorithm,
    ) -> Result<Vec<String>, String> {
        let algo = algo_cache_key(algorithm);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT stem_name FROM stem_chunks WHERE track_key = ?1 AND algorithm = ?2",
            )
            .map_err(|e| format!("cached_stem_names prepare: {e}"))?;
        let rows = stmt
            .query_map(params![track_key, algo], |r| r.get::<_, String>(0))
            .map_err(|e| format!("cached_stem_names query: {e}"))?;
        let mut found = Vec::new();
        for name in rows.flatten() {
            found.push(name);
        }
        // Order canonical stems first (matching catalog / algorithm expectations), then any extras.
        let mut preferred: Vec<&str> = match algorithm {
            StemAlgorithm::DrumSep => vec!["kick", "snare", "toms", "hihat", "cymbals", "other"],
            StemAlgorithm::Music4Stems | StemAlgorithm::Music4Ultra => {
                vec!["drums", "bass", "vocals", "other"]
            }
            StemAlgorithm::Cinema4Stems => vec!["dialogue", "music", "effects", "other"],
            _ => algorithm.stem_names().to_vec(),
        };
        for &n in algorithm.stem_names() {
            if !preferred.contains(&n) {
                preferred.push(n);
            }
        }
        let mut ordered = Vec::with_capacity(found.len());
        for canon in preferred {
            if let Some(pos) = found.iter().position(|x| x == canon) {
                ordered.push(found.remove(pos));
            }
        }
        found.sort();
        ordered.extend(found);
        Ok(ordered)
    }

    /// Persist all separated stem PCM buffers for a single chunk atomically in one transaction.
    pub fn store_chunk_stems(
        &mut self,
        track_key: &str,
        algorithm: StemAlgorithm,
        chunk_index: usize,
        start_frame: usize,
        frame_count: usize,
        channels: usize,
        stems: &BTreeMap<String, Vec<f32>>,
    ) -> Result<(), String> {
        let algo = algo_cache_key(algorithm);
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("begin chunk tx: {e}"))?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO stem_chunks
                        (track_key, algorithm, chunk_index, start_frame, frame_count, channels, stem_name, pcm_blob)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(track_key, algorithm, chunk_index, stem_name) DO UPDATE SET
                        start_frame = excluded.start_frame,
                        frame_count = excluded.frame_count,
                        channels = excluded.channels,
                        pcm_blob = excluded.pcm_blob",
                )
                .map_err(|e| format!("prepare chunk insert: {e}"))?;
            for (name, samples) in stems {
                let mut blob = Vec::with_capacity(samples.len() * 4);
                for &s in samples {
                    blob.extend_from_slice(&s.to_le_bytes());
                }
                stmt.execute(params![
                    track_key,
                    algo,
                    chunk_index as i64,
                    start_frame as i64,
                    frame_count as i64,
                    channels as i64,
                    name,
                    blob,
                ])
                .map_err(|e| format!("insert chunk stem '{name}': {e}"))?;
            }
        }
        tx.commit().map_err(|e| format!("commit chunk tx: {e}"))
    }

    /// Load and cosine-blend all overlapping chunks covering `[range_start_frame .. range_start_frame + range_frames)`
    /// for a given `stem_name`.
    pub fn load_blended_stem_range(
        &self,
        track_key: &str,
        algorithm: StemAlgorithm,
        stem_name: &str,
        range_start_frame: usize,
        range_frames: usize,
        channels: usize,
        overlap_frames: usize,
    ) -> Result<Vec<f32>, String> {
        let algo = algo_cache_key(algorithm);
        let range_end = range_start_frame.saturating_add(range_frames);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT start_frame, pcm_blob FROM stem_chunks
                 WHERE track_key = ?1
                   AND algorithm = ?2
                   AND stem_name = ?3
                   AND (start_frame + frame_count) > ?4
                   AND start_frame < ?5
                 ORDER BY start_frame ASC",
            )
            .map_err(|e| format!("load_blended_stem_range prepare: {e}"))?;

        let rows = stmt
            .query_map(
                params![
                    track_key,
                    algo,
                    stem_name,
                    range_start_frame as i64,
                    range_end as i64
                ],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)),
            )
            .map_err(|e| format!("load_blended_stem_range query: {e}"))?;

        let mut decoded_chunks: Vec<(usize, Vec<f32>)> = Vec::new();
        for row in rows {
            let (start_i64, blob) = row.map_err(|e| format!("read chunk row: {e}"))?;
            if start_i64 < 0 || !blob.len().is_multiple_of(4) {
                continue;
            }
            let mut floats = Vec::with_capacity(blob.len() / 4);
            for b in blob.chunks_exact(4) {
                floats.push(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
            decoded_chunks.push((start_i64 as usize, floats));
        }

        let refs: Vec<(usize, &[f32])> = decoded_chunks
            .iter()
            .map(|(s, v)| (*s, v.as_slice()))
            .collect();
        Ok(extract_blended_range(
            &refs,
            range_start_frame,
            range_frames,
            channels,
            overlap_frames,
        ))
    }

    /// Store a speaker/vocal print vector compressed in GGML `Q8_0` format (34 bytes per 32 floats).
    pub fn put_print(
        &self,
        print_key: &str,
        algorithm: StemAlgorithm,
        embedding: &[f32],
    ) -> Result<(), String> {
        let packed = q8_0_pack(embedding);
        self.conn
            .execute(
                "INSERT INTO stem_prints (print_key, algorithm, q8_blob, scalar_len, created_utc)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(print_key) DO UPDATE SET
                    algorithm = excluded.algorithm,
                    q8_blob = excluded.q8_blob,
                    scalar_len = excluded.scalar_len,
                    created_utc = excluded.created_utc",
                params![
                    print_key,
                    algo_cache_key(algorithm),
                    packed,
                    embedding.len() as i64,
                    now_unix_secs() as i64,
                ],
            )
            .map(|_| ())
            .map_err(|e| format!("put_print error: {e}"))
    }

    /// Load and unpack a previously stored `Q8_0` speaker/vocal print vector.
    pub fn get_print(&self, print_key: &str) -> Result<Option<Vec<f32>>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT q8_blob, scalar_len FROM stem_prints WHERE print_key = ?1")
            .map_err(|e| format!("get_print prepare: {e}"))?;
        let mut rows = stmt
            .query(params![print_key])
            .map_err(|e| format!("get_print query: {e}"))?;
        let Some(row) = rows.next().map_err(|e| format!("get_print next: {e}"))? else {
            return Ok(None);
        };
        let blob: Vec<u8> = row.get(0).map_err(|e| format!("get_print blob: {e}"))?;
        let scalar_len: i64 = row.get(1).map_err(|e| format!("get_print len: {e}"))?;
        let decoded = q8_0_unpack(&blob, usize::try_from(scalar_len).ok())
            .map_err(str::to_string)?;
        Ok(Some(decoded))
    }
}

fn algo_cache_key(algo: StemAlgorithm) -> &'static str {
    algo.photon_id().unwrap_or("htdemucs")
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Progress update emitted while separating a full track into the SQLite chunk cache.
#[derive(Debug, Clone)]
pub struct ChunkJobProgress {
    pub completed_chunks: usize,
    pub total_chunks: usize,
    pub stage: String,
    pub chunk_fraction: f64,
}

/// Resolve `options.speaker_print_key` via [`StemChunkCache::get_print`] when
/// `options.speaker_print_bytes` is not already populated.
pub fn resolve_dsp_options_with_cache(
    cache: &StemChunkCache,
    options: &PhotonDspOptions,
) -> Result<PhotonDspOptions, String> {
    let mut resolved = options.clone();
    if resolved.speaker_print_bytes.is_none()
        && let Some(ref key) = resolved.speaker_print_key
    {
        let embedding = cache
            .get_print(key)?
            .ok_or_else(|| format!("speaker print '{key}' not found in stem cache"))?;
        resolved = resolved.with_speaker_print_embedding(&embedding);
    }
    Ok(resolved)
}

/// Run playhead-prioritized, resumable stem separation via the authorized Photon daemon
/// and persist every completed chunk into `StemChunkCache`.
///
/// Automatically resamples input audio to `ModelDspProfile::for_algorithm(algorithm).sample_rate`
/// when needed, downmixes 6-stem `Music6Stems` output to 4 DJ stems when `collapse_to_four_stems`
/// is true, and guarantees lossless `other` reconstruction via `compute_rest_stem` whenever
/// `other` is omitted.
#[allow(clippy::too_many_arguments)]
pub fn separate_track_with_photon(
    install: &PhotonInstall,
    cache: &mut StemChunkCache,
    track_key: &str,
    algorithm: StemAlgorithm,
    interleaved: &[f32],
    channels: usize,
    sample_rate: u32,
    playhead_frame: usize,
    collapse_to_four_stems: bool,
    cancel: &AtomicBool,
    on_progress: impl FnMut(ChunkJobProgress),
) -> Result<(), String> {
    separate_track_with_photon_options(
        install,
        cache,
        track_key,
        algorithm,
        interleaved,
        channels,
        sample_rate,
        playhead_frame,
        collapse_to_four_stems,
        &PhotonDspOptions::default(),
        cancel,
        on_progress,
    )
}

/// Same as [`separate_track_with_photon`], with explicit [`PhotonDspOptions`] and automatic
/// `StemChunkCache` speaker-print lookup.
#[allow(clippy::too_many_arguments)]
pub fn separate_track_with_photon_options(
    install: &PhotonInstall,
    cache: &mut StemChunkCache,
    track_key: &str,
    algorithm: StemAlgorithm,
    interleaved: &[f32],
    channels: usize,
    sample_rate: u32,
    playhead_frame: usize,
    collapse_to_four_stems: bool,
    options: &PhotonDspOptions,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(ChunkJobProgress),
) -> Result<(), String> {
    if channels == 0 || sample_rate == 0 || interleaved.is_empty() {
        return Err("cannot separate empty audio buffer".to_string());
    }
    let resolved_options = resolve_dsp_options_with_cache(cache, options)?;
    let profile: ModelDspProfile = algorithm.default_profile();
    let model_sr = profile.sample_rate;

    let resampled_buf: Vec<f32>;
    let (work_audio, work_sr, work_playhead) = if sample_rate != model_sr {
        resampled_buf = resample_interleaved_linear(interleaved, channels, sample_rate, model_sr);
        let scaled_playhead = ((playhead_frame as u64).saturating_mul(model_sr as u64)
            / sample_rate.max(1) as u64) as usize;
        (resampled_buf.as_slice(), model_sr, scaled_playhead)
    } else {
        (interleaved, sample_rate, playhead_frame)
    };

    let total_frames = work_audio.len() / channels;
    if total_frames == 0 {
        return Err("cannot separate zero-frame audio buffer".to_string());
    }

    cache.upsert_job(
        track_key,
        algorithm,
        work_sr,
        channels,
        total_frames,
        profile.chunk_frames,
        profile.overlap_frames,
    )?;

    let cached = cache.cached_chunk_indices(track_key, algorithm)?;
    let pending = plan_chunks_around_playhead(
        total_frames,
        profile.chunk_frames,
        profile.overlap_frames,
        work_playhead,
        &cached,
    );
    let total_chunks = cached.len() + pending.len();
    if pending.is_empty() {
        on_progress(ChunkJobProgress {
            completed_chunks: total_chunks,
            total_chunks,
            stage: "Cached".to_string(),
            chunk_fraction: 1.0,
        });
        return Ok(());
    }

    let mut session = PhotonSession::connect_or_spawn(install, Duration::from_secs(20))?;
    let mut done_so_far = cached.len();

    for item in pending {
        if cancel.load(Ordering::Acquire) {
            return Err("cancelled by caller".to_string());
        }
        let s_off = item.start_frame * channels;
        let e_off = (item.start_frame + item.frame_count) * channels;
        let chunk_slice = &work_audio[s_off..e_off];

        let mut res = session.separate_chunk_with_options(
            algorithm,
            item.frame_count,
            channels,
            work_sr,
            chunk_slice,
            ForcedExecution::Auto,
            &resolved_options,
            |p| {
                on_progress(ChunkJobProgress {
                    completed_chunks: done_so_far,
                    total_chunks,
                    stage: p.stage,
                    chunk_fraction: p.fraction,
                });
            },
        )?;

        if collapse_to_four_stems
            && algorithm == StemAlgorithm::Music6Stems
            && let (Some(v), Some(d), Some(b), Some(g), Some(p), Some(o)) = (
                res.stems.get("vocals"),
                res.stems.get("drums"),
                res.stems.get("bass"),
                res.stems.get("guitar"),
                res.stems.get("piano"),
                res.stems.get("other"),
            )
        {
            let [c_v, c_d, c_b, c_o] = collapse_six_stems_to_four([v, d, b, g, p, o]);
            res.stems.clear();
            res.stems.insert("vocals".to_string(), c_v);
            res.stems.insert("drums".to_string(), c_d);
            res.stems.insert("bass".to_string(), c_b);
            res.stems.insert("other".to_string(), c_o);
        }

        if algorithm.supports_rest_subtraction()
            && !res.stems.contains_key("other")
            && let (Some(v), Some(d), Some(b)) = (
                res.stems.get("vocals").cloned(),
                res.stems.get("drums").cloned(),
                res.stems.get("bass").cloned(),
            )
        {
            let mut rest = vec![0.0f32; chunk_slice.len()];
            compute_rest_stem(chunk_slice, &[&v, &d, &b], &mut rest);
            res.stems.insert("other".to_string(), rest);
        }

        cache.store_chunk_stems(
            track_key,
            algorithm,
            item.chunk_index,
            item.start_frame,
            item.frame_count,
            channels,
            &res.stems,
        )?;
        done_so_far += 1;
        on_progress(ChunkJobProgress {
            completed_chunks: done_so_far,
            total_chunks,
            stage: "Completed chunk".to_string(),
            chunk_fraction: 1.0,
        });
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// Rolling Lookahead Bar-Chunk Scheduler & Live VoiceEnhance Streaming Helper
// -----------------------------------------------------------------------------

/// Configuration for bar-aligned rolling lookahead stem scheduling around a live playhead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarChunkSchedulerConfig {
    pub sample_rate: u32,
    pub bpm: f64,
    pub beats_per_bar: usize,
    pub bars_per_chunk: usize,
    pub overlap_bars: usize,
    pub lookahead_bars: usize,
    pub behind_bars: usize,
    pub total_frames: usize,
    pub max_chunk_frames: usize,
    pub background_fill_all: bool,
}

impl BarChunkSchedulerConfig {
    pub fn new(sample_rate: u32, bpm: f64, total_frames: usize, max_chunk_frames: usize) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            bpm: bpm.clamp(20.0, 300.0),
            beats_per_bar: 4,
            bars_per_chunk: 4,
            overlap_bars: 1,
            lookahead_bars: 16,
            behind_bars: 2,
            total_frames,
            max_chunk_frames: max_chunk_frames.max(64),
            background_fill_all: false,
        }
    }

    pub fn frames_per_bar(&self) -> usize {
        let bpm = self.bpm.clamp(20.0, 300.0);
        let beats = self.beats_per_bar.max(1) as f64;
        ((self.sample_rate as f64 * 60.0 / bpm) * beats).round().max(1.0) as usize
    }
}

/// Bar-aligned chunk descriptor emitted by [`RollingLookaheadBarScheduler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledBarChunk {
    pub chunk_index: usize,
    pub start_frame: usize,
    pub frame_count: usize,
    pub start_bar: usize,
    pub end_bar: usize,
    /// `0` = playhead chunk, `1` = ahead lookahead, `2` = behind safety window, `3` = background.
    pub priority_tier: u8,
}

/// Readiness and lookahead telemetry snapshot for [`RollingLookaheadBarScheduler`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookaheadSchedulerStats {
    pub total_chunks: usize,
    pub completed_chunks: usize,
    pub pending_lookahead_chunks: usize,
    pub ready_horizon_frame: usize,
    pub lookahead_coverage_bars: f64,
}

/// Rolling lookahead bar-chunk scheduler prioritizing playhead-immediate and upcoming bar
/// chunks for live DJ stem playback via [`PhotonStreamSession`].
#[derive(Debug, Clone)]
pub struct RollingLookaheadBarScheduler {
    config: BarChunkSchedulerConfig,
    frames_per_bar: usize,
    chunk_frames: usize,
    overlap_frames: usize,
    chunks: Vec<ScheduledBarChunk>,
    completed: HashSet<usize>,
    last_playhead_frame: usize,
}

impl RollingLookaheadBarScheduler {
    pub fn new(config: BarChunkSchedulerConfig) -> Self {
        let frames_per_bar = config.frames_per_bar();
        let raw_chunk_frames = frames_per_bar.saturating_mul(config.bars_per_chunk.max(1));
        let chunk_frames = raw_chunk_frames.min(config.max_chunk_frames).max(64);
        let raw_overlap = frames_per_bar.saturating_mul(config.overlap_bars);
        let overlap_frames = raw_overlap.min(chunk_frames / 2);
        let stride = chunk_frames.saturating_sub(overlap_frames).max(1);

        let mut chunks = Vec::new();
        if config.total_frames > 0 {
            let mut start = 0usize;
            let mut idx = 0usize;
            while start < config.total_frames {
                let count = chunk_frames.min(config.total_frames - start);
                let start_bar = start / frames_per_bar;
                let end_bar = (start + count).div_ceil(frames_per_bar);
                chunks.push(ScheduledBarChunk {
                    chunk_index: idx,
                    start_frame: start,
                    frame_count: count,
                    start_bar,
                    end_bar,
                    priority_tier: 3,
                });
                if start + count >= config.total_frames {
                    break;
                }
                start = start.saturating_add(stride);
                idx += 1;
            }
        }

        Self {
            config,
            frames_per_bar,
            chunk_frames,
            overlap_frames,
            chunks,
            completed: HashSet::new(),
            last_playhead_frame: 0,
        }
    }

    pub fn chunk_frames(&self) -> usize {
        self.chunk_frames
    }

    pub fn overlap_frames(&self) -> usize {
        self.overlap_frames
    }

    pub fn frames_per_bar(&self) -> usize {
        self.frames_per_bar
    }

    pub fn all_chunks(&self) -> &[ScheduledBarChunk] {
        &self.chunks
    }

    pub fn seed_cached_indices(&mut self, cached: &HashSet<usize>) {
        self.completed.extend(cached.iter().copied());
    }

    pub fn mark_completed(&mut self, chunk_index: usize) {
        if chunk_index < self.chunks.len() {
            self.completed.insert(chunk_index);
        }
    }

    pub fn on_seek(&mut self, playhead_frame: usize) {
        self.last_playhead_frame = playhead_frame.min(self.config.total_frames);
    }

    /// Return pending uncompleted chunks prioritized around `playhead_frame`:
    /// playhead chunk first (`tier 0`), chronological lookahead window (`tier 1`),
    /// behind safety window (`tier 2`), and optional background remainder (`tier 3`).
    pub fn plan_window(&self, playhead_frame: usize) -> Vec<ScheduledBarChunk> {
        let playhead = playhead_frame.min(self.config.total_frames);
        let ahead_end = playhead.saturating_add(
            self.frames_per_bar
                .saturating_mul(self.config.lookahead_bars.max(1)),
        );
        let behind_start = playhead.saturating_sub(
            self.frames_per_bar
                .saturating_mul(self.config.behind_bars),
        );

        let mut planned: Vec<(u8, usize, ScheduledBarChunk)> = Vec::new();
        for &c in &self.chunks {
            if self.completed.contains(&c.chunk_index) {
                continue;
            }
            let c_end = c.start_frame + c.frame_count;
            let (tier, key) = if playhead >= c.start_frame && playhead < c_end {
                (0u8, 0usize)
            } else if c.start_frame < ahead_end && c_end > playhead {
                (1u8, c.start_frame)
            } else if c_end > behind_start && c.start_frame < playhead {
                (2u8, playhead.saturating_sub(c_end))
            } else if self.config.background_fill_all {
                let center = c.start_frame + c.frame_count / 2;
                (3u8, center.abs_diff(playhead))
            } else {
                continue;
            };
            let mut item = c;
            item.priority_tier = tier;
            planned.push((tier, key, item));
        }

        planned.sort_by_key(|(tier, key, item)| (*tier, *key, item.chunk_index));
        planned.into_iter().map(|(_, _, item)| item).collect()
    }

    /// Compute the furthest frame contiguous with `playhead_frame` that has zero uncompleted gaps.
    pub fn ready_horizon_frame(&self, playhead_frame: usize) -> usize {
        let mut horizon = playhead_frame.min(self.config.total_frames);
        let mut ordered: Vec<&ScheduledBarChunk> = self
            .chunks
            .iter()
            .filter(|c| self.completed.contains(&c.chunk_index))
            .collect();
        ordered.sort_by_key(|c| c.start_frame);
        for c in ordered {
            let end = c.start_frame + c.frame_count;
            if c.start_frame <= horizon && end > horizon {
                horizon = end;
            }
        }
        horizon
    }

    pub fn stats(&self, playhead_frame: usize) -> LookaheadSchedulerStats {
        let pending = self.plan_window(playhead_frame);
        let pending_lookahead_chunks = pending
            .iter()
            .filter(|c| c.priority_tier <= 1)
            .count();
        let horizon = self.ready_horizon_frame(playhead_frame);
        let ahead_frames = horizon.saturating_sub(playhead_frame);
        let lookahead_coverage_bars = ahead_frames as f64 / self.frames_per_bar.max(1) as f64;
        LookaheadSchedulerStats {
            total_chunks: self.chunks.len(),
            completed_chunks: self.completed.len(),
            pending_lookahead_chunks,
            ready_horizon_frame: horizon,
            lookahead_coverage_bars,
        }
    }

    /// Advance up to `max_chunks` lookahead bar chunks through `session`, persisting completed
    /// chunks to `cache` when provided.
    #[allow(clippy::too_many_arguments)]
    pub fn advance_lookahead(
        &mut self,
        session: &mut PhotonStreamSession,
        mut cache: Option<&mut StemChunkCache>,
        track_key: &str,
        interleaved: &[f32],
        channels: usize,
        playhead_frame: usize,
        max_chunks: usize,
        cancel: &AtomicBool,
        mut on_progress: impl FnMut(ChunkJobProgress),
    ) -> Result<Vec<PhotonStreamChunk>, String> {
        if channels == 0 || interleaved.is_empty() || max_chunks == 0 {
            return Ok(Vec::new());
        }
        self.on_seek(playhead_frame);
        let algo = session.config().algorithm;
        let sr = session.config().sample_rate;

        if let Some(ref c) = cache {
            let cached = c.cached_chunk_indices(track_key, algo)?;
            self.seed_cached_indices(&cached);
        }

        let plan = self.plan_window(playhead_frame);
        if plan.is_empty() {
            return Ok(Vec::new());
        }

        if let Some(ref c) = cache {
            c.upsert_job(
                track_key,
                algo,
                sr,
                channels,
                self.config.total_frames,
                self.chunk_frames,
                self.overlap_frames,
            )?;
        }

        let total_chunks = self.chunks.len();
        let mut produced = Vec::new();
        for item in plan.into_iter().take(max_chunks) {
            if cancel.load(Ordering::Acquire) {
                return Err("cancelled by caller".to_string());
            }
            let s_off = item.start_frame * channels;
            let e_off = (item.start_frame + item.frame_count) * channels;
            if e_off > interleaved.len() {
                return Err("interleaved audio shorter than scheduled chunk bounds".to_string());
            }
            let done_before = self.completed.len();
            let chunk = session.process_chunk(
                item.chunk_index,
                item.start_frame,
                &interleaved[s_off..e_off],
                |p| {
                    on_progress(ChunkJobProgress {
                        completed_chunks: done_before,
                        total_chunks,
                        stage: p.stage,
                        chunk_fraction: p.fraction,
                    });
                },
            )?;
            if let Some(ref mut c) = cache {
                c.store_chunk_stems(
                    track_key,
                    algo,
                    chunk.chunk_index,
                    chunk.start_frame,
                    chunk.frame_count,
                    channels,
                    &chunk.stems,
                )?;
            }
            self.completed.insert(chunk.chunk_index);
            on_progress(ChunkJobProgress {
                completed_chunks: self.completed.len(),
                total_chunks,
                stage: "Lookahead bar chunk ready".to_string(),
                chunk_fraction: 1.0,
            });
            produced.push(chunk);
        }
        Ok(produced)
    }
}

/// Live parameters controlling [`VoiceEnhanceStreamer`] signed stem mixing.
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceEnhanceParams {
    /// Signed delta gain applied to the isolated `"voice"` stem (`-1.0..=2.0`, `0.0` = neutral).
    pub voice_delta_gain: f32,
    /// Signed delta gain applied to `"noise"` / `"reverb"` (`-1.0..=1.0`, `-0.85` attenuates 85%).
    pub suppression_delta_gain: f32,
    /// Dry/wet crossfade (`0.0` = dry, `1.0` = fully processed).
    pub wet_mix: f32,
    pub bypass: bool,
    pub dsp_options: PhotonDspOptions,
}

impl Default for VoiceEnhanceParams {
    fn default() -> Self {
        Self {
            voice_delta_gain: 0.15,
            suppression_delta_gain: -0.85,
            wet_mix: 1.0,
            bypass: false,
            dsp_options: PhotonDspOptions::default().with_voice_enhance_preset("indoor-noisy"),
        }
    }
}

/// Configuration for [`VoiceEnhanceStreamer`].
#[derive(Debug, Clone)]
pub struct VoiceEnhanceStreamConfig {
    pub algorithm: StemAlgorithm,
    pub sample_rate: u32,
    pub channels: usize,
    pub chunk_frames: usize,
    pub overlap_frames: usize,
}

impl VoiceEnhanceStreamConfig {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let sr = sample_rate.max(1);
        let chunk_frames = ((sr as usize) / 10).max(256); // 100 ms live chunk
        let overlap_frames = (chunk_frames / 5).max(32); // 20 ms overlap
        Self {
            algorithm: StemAlgorithm::VoiceEnhance,
            sample_rate: sr,
            channels: channels.clamp(1, 2),
            chunk_frames,
            overlap_frames,
        }
    }

    pub fn with_algorithm(mut self, algorithm: StemAlgorithm) -> Self {
        self.algorithm = algorithm;
        self
    }

    pub fn with_window(mut self, chunk_frames: usize, overlap_frames: usize) -> Self {
        let cf = chunk_frames.max(64);
        let of = overlap_frames.min(cf / 2);
        self.chunk_frames = cf;
        self.overlap_frames = of;
        self
    }
}

/// Real-time / streaming `VoiceEnhance` (`ve` / `vehq` / `vehq-design`) processor using rolling
/// overlap-add chunks over a [`PhotonStreamSession`] (live daemon or safe loopback fallback).
pub struct VoiceEnhanceStreamer {
    config: VoiceEnhanceStreamConfig,
    params: VoiceEnhanceParams,
    input_ring: Vec<f32>,
    prev_tail: Vec<f32>,
    output_ring: VecDeque<f32>,
    next_chunk_index: usize,
    frames_processed: u64,
}

impl VoiceEnhanceStreamer {
    pub fn new(config: VoiceEnhanceStreamConfig, params: VoiceEnhanceParams) -> Result<Self, String> {
        if !config.algorithm.supports_signed_blend() {
            return Err(format!(
                "algorithm '{}' does not support signed VoiceEnhance streaming",
                config.algorithm.label()
            ));
        }
        if config.channels == 0 || config.sample_rate == 0 {
            return Err("invalid VoiceEnhanceStreamer format".to_string());
        }
        Ok(Self {
            config,
            params,
            input_ring: Vec::new(),
            prev_tail: Vec::new(),
            output_ring: VecDeque::new(),
            next_chunk_index: 0,
            frames_processed: 0,
        })
    }

    pub fn params(&self) -> &VoiceEnhanceParams {
        &self.params
    }

    pub fn set_params(&mut self, params: VoiceEnhanceParams) {
        self.params = params;
    }

    pub fn latency_frames(&self) -> usize {
        self.config.chunk_frames
    }

    pub fn available_output_frames(&self) -> usize {
        self.output_ring.len() / self.config.channels
    }

    pub fn frames_processed(&self) -> u64 {
        self.frames_processed
    }

    pub fn reset(&mut self) {
        self.input_ring.clear();
        self.prev_tail.clear();
        self.output_ring.clear();
        self.next_chunk_index = 0;
    }

    /// Push interleaved `f32` audio frames into the streaming input buffer.
    pub fn push_interleaved(&mut self, interleaved: &[f32]) {
        let ch = self.config.channels;
        let usable = (interleaved.len() / ch) * ch;
        self.input_ring.extend_from_slice(&interleaved[..usable]);
    }

    /// Process all full rolling chunks currently buffered in `input_ring` through `session`,
    /// applying signed VoiceEnhance stem blending + cosine overlap-add, and return newly
    /// available output frame count.
    pub fn process_available(&mut self, session: &mut PhotonStreamSession) -> Result<usize, String> {
        let ch = self.config.channels;
        let chunk_frames = self.config.chunk_frames;
        let overlap_frames = self.config.overlap_frames;
        let stride_frames = chunk_frames.saturating_sub(overlap_frames).max(1);
        let chunk_samples = chunk_frames * ch;
        let stride_samples = stride_frames * ch;
        let mut produced_frames = 0usize;

        while self.input_ring.len() >= chunk_samples {
            let chunk_dry = self.input_ring[..chunk_samples].to_vec();
            let enhanced = self.enhance_window(session, &chunk_dry, chunk_frames)?;
            produced_frames += self.emit_overlap_added(&enhanced, chunk_frames, stride_frames);
            self.input_ring.drain(..stride_samples);
        }
        Ok(produced_frames)
    }

    /// Flush any remaining buffered frames (< `chunk_frames`) at end-of-stream.
    pub fn flush(&mut self, session: &mut PhotonStreamSession) -> Result<usize, String> {
        let ch = self.config.channels;
        let rem_frames = self.input_ring.len() / ch;
        if rem_frames == 0 && self.prev_tail.is_empty() {
            self.input_ring.clear();
            return Ok(0);
        }
        let mut produced = 0usize;
        if rem_frames > 0 {
            let dry = self.input_ring.clone();
            let enhanced = self.enhance_window(session, &dry, rem_frames)?;
            let overlap_s = (self.config.overlap_frames * ch)
                .min(enhanced.len())
                .min(self.prev_tail.len());
            let mut out_buf = enhanced;
            if overlap_s > 0 {
                let ov_f = overlap_s / ch;
                let (fade_in, fade_out) = complementary_cosine_fade(ov_f);
                for f in 0..ov_f {
                    let wi = fade_in[f];
                    let wo = fade_out[f];
                    for c in 0..ch {
                        let idx = f * ch + c;
                        out_buf[idx] = self.prev_tail[idx] * wo + out_buf[idx] * wi;
                    }
                }
                self.prev_tail.clear();
            }
            for s in out_buf {
                self.output_ring.push_back(s);
            }
            produced += rem_frames;
            self.frames_processed += rem_frames as u64;
            self.input_ring.clear();
        } else if !self.prev_tail.is_empty() {
            let tail_frames = self.prev_tail.len() / ch;
            for s in self.prev_tail.drain(..) {
                self.output_ring.push_back(s);
            }
            produced += tail_frames;
            self.frames_processed += tail_frames as u64;
        }
        Ok(produced)
    }

    /// Pop up to `out.len() / channels` finalized enhanced frames into `out`, returning the
    /// number of frames popped.
    pub fn pop_interleaved(&mut self, out: &mut [f32]) -> usize {
        let ch = self.config.channels;
        let max_frames = out.len() / ch;
        let avail_frames = self.available_output_frames();
        let take_frames = max_frames.min(avail_frames);
        let take_samples = take_frames * ch;
        for slot in out.iter_mut().take(take_samples) {
            *slot = self.output_ring.pop_front().unwrap_or(0.0);
        }
        take_frames
    }

    fn enhance_window(
        &mut self,
        session: &mut PhotonStreamSession,
        dry: &[f32],
        frames: usize,
    ) -> Result<Vec<f32>, String> {
        if self.params.bypass {
            return Ok(dry.to_vec());
        }
        session.set_options(self.params.dsp_options.clone());
        let idx = self.next_chunk_index;
        self.next_chunk_index += 1;
        let chunk = session.process_chunk(idx, idx * frames, dry, |_| {})?;

        let voice = chunk.stems.get("voice").map(Vec::as_slice);
        let second = chunk
            .stems
            .get("noise")
            .or_else(|| chunk.stems.get("reverb"))
            .map(Vec::as_slice);

        let mut enhanced = vec![0.0f32; dry.len()];
        match (voice, second) {
            (Some(v), Some(s)) => {
                mix_signed_stems_clamped(
                    dry,
                    &[v, s],
                    &[
                        self.params.voice_delta_gain,
                        self.params.suppression_delta_gain,
                    ],
                    &mut enhanced,
                );
            }
            (Some(v), None) => {
                mix_signed_stems_clamped(dry, &[v], &[self.params.voice_delta_gain], &mut enhanced);
            }
            (None, Some(s)) => {
                mix_signed_stems_clamped(
                    dry,
                    &[s],
                    &[self.params.suppression_delta_gain],
                    &mut enhanced,
                );
            }
            (None, None) => enhanced.copy_from_slice(dry),
        }

        let wet = self.params.wet_mix.clamp(0.0, 1.0);
        if (wet - 1.0).abs() > 1e-6 {
            let dry_g = 1.0 - wet;
            for i in 0..enhanced.len() {
                enhanced[i] = dry[i] * dry_g + enhanced[i] * wet;
            }
        }
        Ok(enhanced)
    }

    fn emit_overlap_added(
        &mut self,
        enhanced: &[f32],
        chunk_frames: usize,
        stride_frames: usize,
    ) -> usize {
        let ch = self.config.channels;
        let overlap_frames = chunk_frames.saturating_sub(stride_frames);
        let mut blended = enhanced.to_vec();

        if !self.prev_tail.is_empty() && overlap_frames > 0 {
            let ov = overlap_frames.min(self.prev_tail.len() / ch).min(chunk_frames);
            let (fade_in, fade_out) = complementary_cosine_fade(ov);
            for f in 0..ov {
                let wi = fade_in[f];
                let wo = fade_out[f];
                for c in 0..ch {
                    let idx = f * ch + c;
                    blended[idx] = self.prev_tail[idx] * wo + blended[idx] * wi;
                }
            }
        }

        let emit_samples = stride_frames * ch;
        for &s in &blended[..emit_samples] {
            self.output_ring.push_back(s);
        }
        self.prev_tail.clear();
        self.prev_tail.extend_from_slice(&blended[emit_samples..]);
        self.frames_processed += stride_frames as u64;
        stride_frames
    }
}

/// Encode interleaved stereo `f32` audio into 16-bit FLAC bytes.
#[cfg(any(feature = "flac", feature = "stems"))]
pub fn encode_flac_16bit_stereo(interleaved: &[f32], sample_rate: u32) -> Result<Vec<u8>, String> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;

    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| format!("flac config error: {e:?}"))?;
    let mut samples: Vec<i32> = interleaved
        .iter()
        .map(|&v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i32)
        .collect();
    let padded_frames = (samples.len() / 2)
        .div_ceil(config.block_size)
        .max(1)
        * config.block_size;
    samples.resize(padded_frames * 2, 0);

    let source = flacenc::source::MemSource::from_samples(&samples, 2, 16, sample_rate as usize);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|e| format!("flac encode error: {e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|e| format!("flac stream write error: {e:?}"))?;
    Ok(sink.as_slice().to_vec())
}

/// Metadata manifest written as `stems.json` inside multi-stem FLAC store entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StemStoreManifest {
    pub schema: u32,
    pub key: String,
    pub engine: String,
    pub algorithm: String,
    pub sample_rate: u32,
    pub model_sample_rate: u32,
    pub channels: usize,
    pub frames: usize,
    pub format: String,
    pub stems: Vec<String>,
}

/// Blend cached stem chunks from `cache`, resample back to `sample_rate` if separated at a
/// different `ModelDspProfile::sample_rate`, encode `<stem>.flac` files, and atomically write
/// `stems.json` + `stems.txt` into `dest_dir`.
///
/// When `stem_map` is `None`, exports every cached stem (`2`, `4`, `5`, `6`, etc.) natively as
/// `<stem>.flac`.
#[cfg(any(feature = "flac", feature = "stems"))]
pub fn export_stem_flac_store_from_cache(
    cache: &StemChunkCache,
    dest_dir: &Path,
    track_key: &str,
    algorithm: StemAlgorithm,
    sample_rate: u32,
    orig_total_frames: usize,
    stem_map: Option<&[(&str, &str)]>,
) -> Result<StemStoreManifest, String> {
    let profile = algorithm.default_profile();
    let job = cache.job_info(track_key, algorithm)?;
    let (model_sr, model_frames, overlap_frames) = match job {
        Some(j) => (j.sample_rate.max(1), j.total_frames, j.overlap_frames),
        None => (profile.sample_rate, orig_total_frames, profile.overlap_frames),
    };

    let pairs: Vec<(String, String)> = match stem_map {
        Some(map) => map
            .iter()
            .map(|(out_n, cache_n)| ((*out_n).to_string(), (*cache_n).to_string()))
            .collect(),
        None => {
            let mut names = cache.cached_stem_names(track_key, algorithm)?;
            if names.is_empty() {
                names = algorithm
                    .stem_names()
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect();
            }
            names.into_iter().map(|n| (n.clone(), n)).collect()
        }
    };
    if pairs.is_empty() {
        return Err("no stems available to export".to_string());
    }

    let tmp_dir = dest_dir.with_extension("photon-tmp");
    if tmp_dir.exists() {
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("create temp stems dir {}: {e}", tmp_dir.display()))?;

    let mut exported_stems = Vec::with_capacity(pairs.len());
    for (out_name, cache_stem) in &pairs {
        let mut stem_pcm = cache.load_blended_stem_range(
            track_key,
            algorithm,
            cache_stem,
            0,
            model_frames,
            2,
            overlap_frames,
        )?;
        if model_sr != sample_rate {
            stem_pcm = resample_interleaved_to_frames(
                &stem_pcm,
                2,
                model_sr,
                sample_rate,
                Some(orig_total_frames),
            );
        }
        let flac_bytes = encode_flac_16bit_stereo(&stem_pcm, sample_rate)?;
        std::fs::write(tmp_dir.join(format!("{out_name}.flac")), flac_bytes)
            .map_err(|e| format!("write {out_name}.flac: {e}"))?;
        exported_stems.push(out_name.clone());
    }

    let algo_id = algorithm.photon_id().unwrap_or("htdemucs").to_string();
    let manifest = StemStoreManifest {
        schema: 1,
        key: track_key.to_string(),
        engine: "photon".to_string(),
        algorithm: algo_id.clone(),
        sample_rate,
        model_sample_rate: model_sr,
        channels: 2,
        frames: orig_total_frames,
        format: "flac16".to_string(),
        stems: exported_stems.clone(),
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("serialize stems.json: {e}"))?;
    std::fs::write(tmp_dir.join("stems.json"), manifest_json)
        .map_err(|e| format!("write stems.json: {e}"))?;

    let stem_list = exported_stems.join(",");
    let meta = format!(
        "key={track_key}\nengine=photon\nalgorithm={algo_id}\nsr={sample_rate}\nmodel_sr={model_sr}\nframes={orig_total_frames}\nstems={stem_list}\nformat=flac16\n",
    );
    std::fs::write(tmp_dir.join("stems.txt"), meta)
        .map_err(|e| format!("write stems.txt: {e}"))?;

    if dest_dir.exists() {
        std::fs::remove_dir_all(dest_dir)
            .map_err(|e| format!("replace existing stems dir {}: {e}", dest_dir.display()))?;
    }
    std::fs::rename(&tmp_dir, dest_dir)
        .map_err(|e| format!("finalize stems dir {}: {e}", dest_dir.display()))?;
    Ok(manifest)
}

/// Separate interleaved stereo audio with the authorized Photon runtime (supporting variable
/// stem counts `2`, `4`, `5`, `6` and automatic sample-rate conversion), blend all cached chunks,
/// and atomically write `<stem>.flac` files + `stems.json` + `stems.txt` into `dest_dir`.
#[cfg(any(feature = "flac", feature = "stems"))]
#[allow(clippy::too_many_arguments)]
pub fn separate_to_stem_flac_store(
    install: &PhotonInstall,
    cache_db_path: &Path,
    dest_dir: &Path,
    track_key: &str,
    algorithm: StemAlgorithm,
    interleaved: &[f32],
    sample_rate: u32,
    playhead_frame: usize,
    cancel: &AtomicBool,
    on_progress: impl FnMut(ChunkJobProgress),
) -> Result<StemStoreManifest, String> {
    separate_to_stem_flac_store_with_options(
        install,
        cache_db_path,
        dest_dir,
        track_key,
        algorithm,
        interleaved,
        sample_rate,
        playhead_frame,
        &PhotonDspOptions::default(),
        cancel,
        on_progress,
    )
}

/// Same as [`separate_to_stem_flac_store`], with explicit [`PhotonDspOptions`].
#[cfg(any(feature = "flac", feature = "stems"))]
#[allow(clippy::too_many_arguments)]
pub fn separate_to_stem_flac_store_with_options(
    install: &PhotonInstall,
    cache_db_path: &Path,
    dest_dir: &Path,
    track_key: &str,
    algorithm: StemAlgorithm,
    interleaved: &[f32],
    sample_rate: u32,
    playhead_frame: usize,
    options: &PhotonDspOptions,
    cancel: &AtomicBool,
    on_progress: impl FnMut(ChunkJobProgress),
) -> Result<StemStoreManifest, String> {
    let mut cache = StemChunkCache::open(cache_db_path)?;
    separate_track_with_photon_options(
        install,
        &mut cache,
        track_key,
        algorithm,
        interleaved,
        2,
        sample_rate,
        playhead_frame,
        false,
        options,
        cancel,
        on_progress,
    )?;
    let orig_frames = interleaved.len() / 2;
    export_stem_flac_store_from_cache(
        &cache,
        dest_dir,
        track_key,
        algorithm,
        sample_rate,
        orig_frames,
        None,
    )
}

/// Separate interleaved stereo audio with the authorized Photon runtime, blend all cached chunks,
/// and atomically write `[drums, bass, vocals, other].flac` + `stems.txt` + `stems.json` into
/// `dest_dir` (`<store>/<key>-standard` or `<key>-vocal-model`), matching Combine Crate & DECKS layouts.
#[cfg(any(feature = "flac", feature = "stems"))]
#[allow(clippy::too_many_arguments)]
pub fn separate_to_four_stem_flac_store(
    install: &PhotonInstall,
    cache_db_path: &Path,
    dest_dir: &Path,
    track_key: &str,
    algorithm: StemAlgorithm,
    interleaved: &[f32],
    sample_rate: u32,
    playhead_frame: usize,
    cancel: &AtomicBool,
    on_progress: impl FnMut(ChunkJobProgress),
) -> Result<(), String> {
    let mut cache = StemChunkCache::open(cache_db_path)?;
    separate_track_with_photon(
        install,
        &mut cache,
        track_key,
        algorithm,
        interleaved,
        2,
        sample_rate,
        playhead_frame,
        true,
        cancel,
        on_progress,
    )?;

    let orig_frames = interleaved.len() / 2;
    let map_names = match algorithm {
        StemAlgorithm::Voice2Stems => [
            ("drums", "instrumental"),
            ("bass", "instrumental"),
            ("vocals", "voice"),
            ("other", "instrumental"),
        ],
        StemAlgorithm::Cinema4Stems => [
            ("drums", "effects"),
            ("bass", "music"),
            ("vocals", "dialogue"),
            ("other", "other"),
        ],
        StemAlgorithm::VoiceSeparator => [
            ("drums", "background"),
            ("bass", "background"),
            ("vocals", "voice"),
            ("other", "background"),
        ],
        _ => [
            ("drums", "drums"),
            ("bass", "bass"),
            ("vocals", "vocals"),
            ("other", "other"),
        ],
    };

    export_stem_flac_store_from_cache(
        &cache,
        dest_dir,
        track_key,
        algorithm,
        sample_rate,
        orig_frames,
        Some(&map_names),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_cache_path(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        p.push(format!("combine_io_test_{name}_{nanos}.sqlite3"));
        p
    }

    #[test]
    fn playhead_prioritized_chunk_planning_skips_cached() {
        let mut cached = HashSet::new();
        cached.insert(2);
        let plan = plan_chunks_around_playhead(1000, 300, 50, 750, &cached);
        // Stride = 250 -> starts at 0 (c=150), 250 (c=400), 500 [cached], 750 (c=875)
        assert_eq!(plan.len(), 3);
        // Closest to playhead 750 is chunk 3 (start 750, center 875, dist 125), then chunk 1 (dist 350), then chunk 0.
        assert_eq!(plan[0].chunk_index, 3);
        assert_eq!(plan[1].chunk_index, 1);
        assert_eq!(plan[2].chunk_index, 0);
    }

    #[test]
    fn sqlite_chunk_cache_roundtrip_and_blend() {
        let db = temp_cache_path("chunks");
        let mut cache = StemChunkCache::open(&db).unwrap();
        let key = StemChunkCache::track_content_key("demo/song.flac", 123456, 44_100);
        cache
            .upsert_job(&key, StemAlgorithm::Music4Stems, 44_100, 2, 160, 100, 40)
            .unwrap();

        let mut s0 = BTreeMap::new();
        s0.insert("vocals".to_string(), vec![0.4f32; 200]);
        cache
            .store_chunk_stems(&key, StemAlgorithm::Music4Stems, 0, 0, 100, 2, &s0)
            .unwrap();

        let mut s1 = BTreeMap::new();
        s1.insert("vocals".to_string(), vec![0.4f32; 200]);
        cache
            .store_chunk_stems(&key, StemAlgorithm::Music4Stems, 1, 60, 100, 2, &s1)
            .unwrap();

        let done = cache
            .cached_chunk_indices(&key, StemAlgorithm::Music4Stems)
            .unwrap();
        assert_eq!(done.len(), 2);

        let blended = cache
            .load_blended_stem_range(&key, StemAlgorithm::Music4Stems, "vocals", 0, 160, 2, 40)
            .unwrap();
        assert_eq!(blended.len(), 320);
        for &v in &blended {
            assert!((v - 0.4).abs() < 1e-6);
        }

        let emb = vec![0.25f32; 64];
        cache
            .put_print("voice-print-1", StemAlgorithm::VoiceSeparator, &emb)
            .unwrap();
        let loaded = cache.get_print("voice-print-1").unwrap().unwrap();
        assert_eq!(loaded.len(), 64);
        assert!((loaded[0] - 0.25).abs() < 0.01);

        drop(cache);
        let _ = std::fs::remove_file(db);
    }

    #[test]
    fn resolve_dsp_options_loads_speaker_print_from_cache() {
        let db = temp_cache_path("print_lookup");
        let cache = StemChunkCache::open(&db).unwrap();
        let emb = vec![0.5f32, -0.25, 0.75, 0.125];
        cache
            .put_print("speaker-a", StemAlgorithm::VoiceSeparator, &emb)
            .unwrap();

        let opts = PhotonDspOptions::default().with_speaker_print_key("speaker-a");
        let resolved = resolve_dsp_options_with_cache(&cache, &opts).unwrap();
        let bytes = resolved.speaker_print_bytes.as_ref().unwrap();
        assert_eq!(bytes.len(), emb.len() * 4);
        for (i, chunk) in bytes.chunks_exact(4).enumerate() {
            let v = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            assert!((v - emb[i]).abs() < 0.02);
        }

        let missing = PhotonDspOptions::default().with_speaker_print_key("missing");
        assert!(resolve_dsp_options_with_cache(&cache, &missing).is_err());

        drop(cache);
        let _ = std::fs::remove_file(db);
    }

    #[test]
    fn linear_src_stereo_roundtrip_preserves_phase_and_frame_count() {
        let orig_sr = 48_000u32;
        let model_sr = StemAlgorithm::Music4Ultra.default_profile().sample_rate;
        assert_eq!(model_sr, 44_100);

        let orig_frames = 4_800usize; // 100 ms @ 48 kHz
        let mut stereo = Vec::with_capacity(orig_frames * 2);
        for f in 0..orig_frames {
            let t = f as f32 / orig_sr as f32;
            stereo.push(0.5 * (std::f32::consts::TAU * 440.0 * t).sin());
            stereo.push(0.3 * (std::f32::consts::TAU * 880.0 * t).cos());
        }

        let down = resample_interleaved_linear(&stereo, 2, orig_sr, model_sr);
        let down_frames = down.len() / 2;
        assert!((down_frames as isize - 4_410).abs() <= 2);

        let back = resample_interleaved_to_frames(&down, 2, model_sr, orig_sr, Some(orig_frames));
        assert_eq!(back.len(), orig_frames * 2);

        // Interior samples (skipping edge interpolation boundary) must closely match the original waveform.
        let mut max_err = 0.0f32;
        for i in 20..(orig_frames - 20) * 2 {
            max_err = max_err.max((back[i] - stereo[i]).abs());
        }
        assert!(max_err < 0.02, "SRC round-trip error too high: {max_err}");

        // Upward round-trip (44.1 kHz -> 48 kHz -> 44.1 kHz for VoiceRestore/DrumSep).
        let up = resample_interleaved_linear(&down, 2, 44_100, 48_000);
        let up_back = resample_interleaved_to_frames(&up, 2, 48_000, 44_100, Some(down_frames));
        assert_eq!(up_back.len(), down_frames * 2);
    }

    #[cfg(any(feature = "flac", feature = "stems"))]
    #[test]
    fn multi_stem_flac_store_exports_variable_stem_counts_and_manifest() {
        let cases: &[(StemAlgorithm, &[&str], u32)] = &[
            (StemAlgorithm::Voice2Stems, &["voice", "instrumental"], 44_100),
            (
                StemAlgorithm::Music4Ultra,
                &["drums", "bass", "vocals", "other"],
                48_000,
            ),
            (
                StemAlgorithm::DrumSep,
                &["kick", "snare", "toms", "hihat", "cymbals"],
                44_100,
            ),
            (
                StemAlgorithm::Music6Stems,
                &["vocals", "drums", "bass", "guitar", "piano", "other"],
                44_100,
            ),
        ];

        for (idx, &(algo, stem_names, track_sr)) in cases.iter().enumerate() {
            let db = temp_cache_path(&format!("multistem_{idx}"));
            let dest_dir = std::env::temp_dir().join(format!(
                "combine_io_multistem_out_{idx}_{}",
                std::process::id()
            ));
            if dest_dir.exists() {
                let _ = std::fs::remove_dir_all(&dest_dir);
            }

            let mut cache = StemChunkCache::open(&db).unwrap();
            let profile = algo.default_profile();
            let model_sr = profile.sample_rate;
            let model_frames = 256usize;
            let orig_frames =
                ((model_frames as u64 * track_sr as u64) / model_sr as u64) as usize;
            let key = format!("track-key-{idx}");

            cache
                .upsert_job(&key, algo, model_sr, 2, model_frames, model_frames, 0)
                .unwrap();

            let mut chunk = BTreeMap::new();
            for (s_i, &name) in stem_names.iter().enumerate() {
                let amp = 0.05 * (s_i as f32 + 1.0);
                chunk.insert(name.to_string(), vec![amp; model_frames * 2]);
            }
            cache
                .store_chunk_stems(&key, algo, 0, 0, model_frames, 2, &chunk)
                .unwrap();

            let manifest = export_stem_flac_store_from_cache(
                &cache,
                &dest_dir,
                &key,
                algo,
                track_sr,
                orig_frames,
                None,
            )
            .unwrap();

            assert_eq!(manifest.stems.len(), stem_names.len());
            assert_eq!(manifest.sample_rate, track_sr);
            assert_eq!(manifest.model_sample_rate, model_sr);
            assert_eq!(manifest.frames, orig_frames);

            for &name in stem_names {
                let flac_path = dest_dir.join(format!("{name}.flac"));
                assert!(flac_path.is_file(), "missing {}", flac_path.display());
                let bytes = std::fs::read(&flac_path).unwrap();
                assert!(bytes.starts_with(b"fLaC"), "invalid FLAC header in {name}.flac");
            }
            let json_text = std::fs::read_to_string(dest_dir.join("stems.json")).unwrap();
            let parsed_manifest: StemStoreManifest = serde_json::from_str(&json_text).unwrap();
            assert_eq!(parsed_manifest, manifest);

            let txt = std::fs::read_to_string(dest_dir.join("stems.txt")).unwrap();
            assert!(txt.contains(&format!("key={key}\n")));
            assert!(txt.contains(&format!("sr={track_sr}\n")));
            assert!(txt.contains(&format!("frames={orig_frames}\n")));

            drop(cache);
            let _ = std::fs::remove_file(db);
            let _ = std::fs::remove_dir_all(dest_dir);
        }
    }

    #[test]
    fn rolling_lookahead_bar_scheduler_prioritizes_playhead_and_handles_seek() {
        use crate::photon_ipc::PhotonStreamConfig;

        // 120 BPM @ 44.1 kHz => 22,050 frames/beat => 88,200 frames/bar (4/4).
        let total_bars = 24usize;
        let sr = 44_100u32;
        let frames_per_bar = 88_200usize;
        let total_frames = total_bars * frames_per_bar;
        let mut cfg = BarChunkSchedulerConfig::new(sr, 120.0, total_frames, 486_400);
        cfg.bars_per_chunk = 4;
        cfg.overlap_bars = 1;
        cfg.lookahead_bars = 8;
        cfg.behind_bars = 2;

        let mut sched = RollingLookaheadBarScheduler::new(cfg);
        assert_eq!(sched.frames_per_bar(), frames_per_bar);
        assert_eq!(sched.chunk_frames(), 4 * frames_per_bar);
        assert_eq!(sched.overlap_frames(), frames_per_bar);

        // Playhead at bar 4 (frame 352,800):
        // Chunk 0: bars 0..4, Chunk 1: bars 3..7 (contains bar 4!), Chunk 2: bars 6..10, Chunk 3: bars 9..13
        let playhead_bar4 = 4 * frames_per_bar;
        let plan = sched.plan_window(playhead_bar4);
        assert!(!plan.is_empty());
        assert_eq!(plan[0].priority_tier, 0);
        assert_eq!(plan[0].chunk_index, 1);
        assert_eq!(plan[1].priority_tier, 1);
        assert_eq!(plan[1].chunk_index, 2);

        // Advance 2 lookahead chunks via safe loopback PhotonStreamSession (no photon_inference.exe needed)
        // and persist into scratch StemChunkCache.
        let db = temp_cache_path("lookahead_bar");
        let mut cache = StemChunkCache::open(&db).unwrap();
        let mut session = PhotonStreamSession::connect_or_loopback(
            None,
            PhotonStreamConfig::new(StemAlgorithm::Music4Stems, sr, 2),
            Duration::from_millis(50),
        )
        .unwrap();
        let pcm = vec![0.15f32; total_frames * 2];
        let cancel = AtomicBool::new(false);
        let chunks = sched
            .advance_lookahead(
                &mut session,
                Some(&mut cache),
                "track-lookahead",
                &pcm,
                2,
                playhead_bar4,
                2,
                &cancel,
                |_| {},
            )
            .unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].chunk_index, 1);
        assert_eq!(chunks[1].chunk_index, 2);

        let stats = sched.stats(playhead_bar4);
        assert_eq!(stats.completed_chunks, 2);
        assert!(stats.ready_horizon_frame >= 10 * frames_per_bar);
        assert!(stats.lookahead_coverage_bars >= 6.0);

        // Seek forward to bar 15 -> skips already-cached chunks, prioritizes chunk covering bar 15.
        let playhead_bar15 = 15 * frames_per_bar;
        sched.on_seek(playhead_bar15);
        let seek_plan = sched.plan_window(playhead_bar15);
        assert_eq!(seek_plan[0].priority_tier, 0);
        assert!(seek_plan[0].start_frame <= playhead_bar15);
        assert!(seek_plan[0].start_frame + seek_plan[0].frame_count > playhead_bar15);

        drop(cache);
        let _ = std::fs::remove_file(db);
    }

    #[test]
    fn voice_enhance_streamer_reduces_hf_noise_and_crossfades_chunks() {
        use crate::photon_ipc::PhotonStreamConfig;

        let sr = 48_000u32;
        let stream_cfg = VoiceEnhanceStreamConfig::new(sr, 2).with_window(2048, 512);
        let mut streamer =
            VoiceEnhanceStreamer::new(stream_cfg, VoiceEnhanceParams::default()).unwrap();
        let mut session = PhotonStreamSession::connect_or_loopback(
            None,
            PhotonStreamConfig::new(StemAlgorithm::VoiceEnhance, sr, 2),
            Duration::from_millis(50),
        )
        .unwrap();

        // Feed 6,144 frames of low-freq "voice" (180 Hz) + high-freq "noise" (14 kHz).
        let total_frames = 6_144usize;
        let mut input = Vec::with_capacity(total_frames * 2);
        let mut dry_hf_energy = 0.0f64;
        for f in 0..total_frames {
            let t = f as f32 / sr as f32;
            let voice = 0.35 * (std::f32::consts::TAU * 180.0 * t).sin();
            let noise = 0.35 * (std::f32::consts::TAU * 14_000.0 * t).sin();
            let s = voice + noise;
            dry_hf_energy += (noise * noise) as f64;
            input.push(s);
            input.push(s);
        }
        let _ = dry_hf_energy;

        streamer.push_interleaved(&input);
        let produced = streamer.process_available(&mut session).unwrap();
        assert!(produced >= 3_072);
        let flushed = streamer.flush(&mut session).unwrap();
        assert!(produced + flushed == total_frames);

        let mut output = vec![0.0f32; total_frames * 2];
        let popped = streamer.pop_interleaved(&mut output);
        assert_eq!(popped, total_frames);

        // Verify enhanced output attenuates total HF hiss energy relative to input while preserving
        // finite audio without NaNs/clipping.
        let mut in_diff_energy = 0.0f64;
        let mut out_diff_energy = 0.0f64;
        for f in 1..total_frames {
            let dl_in = input[f * 2] - input[(f - 1) * 2];
            let dl_out = output[f * 2] - output[(f - 1) * 2];
            in_diff_energy += (dl_in * dl_in) as f64;
            out_diff_energy += (dl_out * dl_out) as f64;
        }
        assert!(
            out_diff_energy < in_diff_energy * 0.6,
            "expected VoiceEnhanceStreamer to attenuate HF noise: in={in_diff_energy}, out={out_diff_energy}"
        );
    }
}
