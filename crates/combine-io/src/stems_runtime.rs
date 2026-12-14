//! Shared stem runtime orchestration, multi-backend discovery (`Photon`, `DecksCli`,
//! `OpenVinoOrt`), SQLite WAL incremental chunk cache, Q8_0 print storage, and
//! playhead-prioritized chunk scheduling for Combine Crate and Combine DECKS.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use combine_engine::stems::{
    ModelDspProfile, StemAlgorithm, collapse_six_stems_to_four, compute_rest_stem,
    extract_blended_range, q8_0_pack, q8_0_unpack,
};
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};

use crate::photon_ipc::{ForcedExecution, PhotonInstall, PhotonSession};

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

/// Run playhead-prioritized, resumable stem separation via the authorized Photon daemon
/// and persist every completed chunk into `StemChunkCache`.
///
/// Automatically downmixes 6-stem `Music6Stems` (`stem5`) output to 4 DJ stems when
/// `collapse_to_four_stems` is true, and guarantees lossless `other` reconstruction via
/// `compute_rest_stem` whenever `other` is omitted or requested cleanly.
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
    mut on_progress: impl FnMut(ChunkJobProgress),
) -> Result<(), String> {
    if channels == 0 || interleaved.is_empty() {
        return Err("cannot separate empty audio buffer".to_string());
    }
    let profile: ModelDspProfile = algorithm.default_profile();
    let total_frames = interleaved.len() / channels;
    cache.upsert_job(
        track_key,
        algorithm,
        sample_rate,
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
        playhead_frame,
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
        let chunk_slice = &interleaved[s_off..e_off];

        let mut res = session.separate_chunk(
            algorithm,
            item.frame_count,
            channels,
            sample_rate,
            chunk_slice,
            ForcedExecution::Auto,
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

/// Separate interleaved stereo audio with the authorized Photon runtime, blend all cached chunks,
/// and atomically write `[drums, bass, vocals, other].flac` + `stems.txt` into `dest_dir`
/// (`<store>/<key>-standard` or `<key>-vocal-model`), matching Combine Crate & DECKS layouts.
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

    let profile = algorithm.default_profile();
    let total_frames = interleaved.len() / 2;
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
        _ => [
            ("drums", "drums"),
            ("bass", "bass"),
            ("vocals", "vocals"),
            ("other", "other"),
        ],
    };

    let tmp_dir = dest_dir.with_extension("photon-tmp");
    if tmp_dir.exists() {
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("create temp stems dir {}: {e}", tmp_dir.display()))?;

    for (out_name, cache_stem) in map_names {
        let stem_pcm = cache.load_blended_stem_range(
            track_key,
            algorithm,
            cache_stem,
            0,
            total_frames,
            2,
            profile.overlap_frames,
        )?;
        let flac_bytes = encode_flac_16bit_stereo(&stem_pcm, sample_rate)?;
        std::fs::write(tmp_dir.join(format!("{out_name}.flac")), flac_bytes)
            .map_err(|e| format!("write {out_name}.flac: {e}"))?;
    }

    let meta = format!(
        "key={track_key}\nengine=photon\nalgorithm={}\nsr={sample_rate}\nformat=flac16\n",
        algorithm.photon_id().unwrap_or("stem1")
    );
    std::fs::write(tmp_dir.join("stems.txt"), meta)
        .map_err(|e| format!("write stems.txt: {e}"))?;

    if dest_dir.exists() {
        std::fs::remove_dir_all(dest_dir)
            .map_err(|e| format!("replace existing stems dir {}: {e}", dest_dir.display()))?;
    }
    std::fs::rename(&tmp_dir, dest_dir)
        .map_err(|e| format!("finalize stems dir {}: {e}", dest_dir.display()))?;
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
}
