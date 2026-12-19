//! Authorized BorisFX / iZotope Photon runtime discovery, `dsp-settings-v1:` canonical
//! serializer, MessagePack wire framing, and Windows shared-memory IPC client for
//! `photon_inference.exe --serve`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use combine_engine::stems::{
    StemAlgorithm, collapse_six_stems_to_four, compute_rest_stem,
};
use serde::{Deserialize, Serialize};

use crate::msgpack::Value;

/// Photon shared-memory protocol version verified against `iZotope Photon 2027.exe`.
pub const PHOTON_PROTOCOL_VERSION: u64 = 2;
/// Photon v2 wire envelope version string (`["v2", {"generation", "operation", "message"}]`).
pub const PHOTON_PROTOCOL_VERSION_TAG: &str = "v2";
/// Win32 shared-memory section name for the Photon inference server registry.
pub const PHOTON_REGISTRY_SHM_NAME: &str = "Local\\photon-inference-v2-339739968-2";
pub const PHOTON_LOCK_PREFIX: &str = "photon-inference-v2-339739968-2";

/// Registry layout constants (`0x18 + 64 * 0x118 = 0x4618`).
pub const PHOTON_REGISTRY_HEADER_BYTES: usize = 0x18;
pub const PHOTON_REGISTRY_SEQ_OFFSET: usize = 0x10;
pub const PHOTON_REGISTRY_SLOTS: usize = 64;
pub const PHOTON_REGISTRY_SLOT_STRIDE: usize = 0x118;
pub const PHOTON_REGISTRY_TOTAL_BYTES: usize =
    PHOTON_REGISTRY_HEADER_BYTES + PHOTON_REGISTRY_SLOTS * PHOTON_REGISTRY_SLOT_STRIDE;
pub const PHOTON_REGISTRY_MAX_NAME_U16: usize = 0x80;

/// Channel shared-memory layout constants (`0x1440_0540` bytes = ~340 MiB virtual).
pub const PHOTON_CLIENT_HEARTBEAT_OFFSET: usize = 0x00;
pub const PHOTON_SERVER_HEARTBEAT_OFFSET: usize = 0x04;
pub const PHOTON_CLIENT_STATE_OFFSET: usize = 0x410;
pub const PHOTON_HEARTBEAT_OFFSET: usize = 0x418;
pub const PHOTON_DOORBELL_OP_OFFSET: usize = 0x418;
pub const PHOTON_DOORBELL_SUBMIT_LEN_OFFSET: usize = 0x420;
pub const PHOTON_DOORBELL_PRIORITY_OFFSET: usize = 0x424;
pub const PHOTON_DOORBELL_RESERVED_OFFSET: usize = 0x428;
pub const PHOTON_DOORBELL_RESULT_LEN_OFFSET: usize = 0x42C;
pub const PHOTON_DOORBELL_IDLE: u32 = 0;
pub const PHOTON_DOORBELL_SUBMIT_PENDING: u32 = 1;
pub const PHOTON_DOORBELL_RESULT_READY: u32 = 3;
pub const PHOTON_C2S_RING_OFFSET: usize = 0x440;
pub const PHOTON_S2C_RING_OFFSET: usize = 0x20_04c0;
pub const PHOTON_SUBMIT_BULK_OFFSET: usize = 0x40_0540;
pub const PHOTON_SUBMIT_BULK_BYTES: usize = 0x0400_0000;
pub const PHOTON_RESULT_BULK_OFFSET: usize = 0x440_0540;
pub const PHOTON_RESULT_BULK_BYTES: usize = 0x1000_0000;
pub const PHOTON_CHANNEL_TOTAL_BYTES: usize =
    PHOTON_RESULT_BULK_OFFSET + PHOTON_RESULT_BULK_BYTES;

/// Lock-free 8-slot control ring constants (`8 * 0x40004` + 2 cachelined indices).
pub const RING_SLOTS: usize = 8;
pub const RING_READ_IDX_OFFSET: usize = 0x40;
pub const RING_DATA_OFFSET: usize = 0x44;
pub const RING_MAX_PAYLOAD_BYTES: usize = 0x4_0000;
pub const RING_SLOT_STRIDE: usize = 4 + RING_MAX_PAYLOAD_BYTES;
pub const RING_TOTAL_BYTES: usize = RING_DATA_OFFSET + RING_SLOTS * RING_SLOT_STRIDE;

/// Registry slot states (`u32`).
pub const REG_SLOT_FREE: u32 = 0;
pub const REG_SLOT_CLAIMING: u32 = 1;
pub const REG_SLOT_PENDING: u32 = 2;

/// Default authorized install & model store directories on Windows.
pub const DEFAULT_PHOTON_APP_DIR: &str = r"C:\Program Files\Common Files\BorisFX\iZotope\Photon";
pub const LEGACY_PHOTON_APP_DIR: &str = r"C:\Program Files\BorisFX\iZotope\Photon";
pub const DEFAULT_PHOTON_DATA_DIR: &str = r"C:\Users\Public\Documents\BorisFX\iZotope";
pub const LEGACY_PHOTON_DATA_DIR: &str = r"C:\ProgramData\iZotope\Photon";

/// Metadata parsed from `photon-models.json` when available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotonCatalogEntry {
    pub id: String,
    #[serde(default)]
    pub algorithm: String,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub package_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub badges: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub stem_count: Option<usize>,
}

impl PhotonCatalogEntry {
    /// Resolve the matching [`StemAlgorithm`] from `id` or `algorithm` when known.
    pub fn resolve_algorithm(&self) -> Option<StemAlgorithm> {
        StemAlgorithm::from_id(&self.id).or_else(|| StemAlgorithm::from_id(&self.algorithm))
    }
}

/// Parse model package entries from a `photon-models.json` JSON string.
pub fn parse_catalog_models_str(json: &str) -> Vec<PhotonCatalogEntry> {
    #[derive(Deserialize)]
    struct RawReq {
        #[serde(default)]
        files: Vec<String>,
    }
    #[derive(Deserialize)]
    struct RawPkg {
        id: String,
        #[serde(default)]
        algorithm: String,
        #[serde(default)]
        backend: String,
        #[serde(default, rename = "preferredBackend")]
        preferred_backend: Option<String>,
        #[serde(default)]
        version: Option<String>,
        #[serde(default)]
        major: Option<u32>,
        #[serde(default)]
        minor: Option<u32>,
        #[serde(default)]
        package_name: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        badges: Vec<String>,
        #[serde(default)]
        files: Vec<String>,
        #[serde(default)]
        requirements: Vec<RawReq>,
        #[serde(default)]
        stem_count: Option<usize>,
    }
    #[derive(Deserialize)]
    struct RawCatalog {
        #[serde(default)]
        packages: Vec<RawPkg>,
    }

    let Ok(parsed) = serde_json::from_str::<RawCatalog>(json) else {
        return Vec::new();
    };

    parsed
        .packages
        .into_iter()
        .map(|pkg| {
            let version = pkg.version.or_else(|| match (pkg.major, pkg.minor) {
                (Some(maj), Some(min)) => Some(format!("{maj}.{min}")),
                _ => None,
            });
            let backend = if !pkg.backend.is_empty() {
                pkg.backend
            } else {
                pkg.preferred_backend.unwrap_or_default()
            };
            let mut files = pkg.files;
            for req in pkg.requirements {
                for f in req.files {
                    if !files.contains(&f) {
                        files.push(f);
                    }
                }
            }
            let stem_count = pkg.stem_count.or_else(|| {
                StemAlgorithm::from_id(&pkg.id)
                    .or_else(|| StemAlgorithm::from_id(&pkg.algorithm))
                    .map(StemAlgorithm::catalog_stem_count)
                    .or_else(|| parse_stem_count_badge(&pkg.badges))
            });
            PhotonCatalogEntry {
                id: pkg.id,
                algorithm: pkg.algorithm,
                backend,
                version,
                package_name: pkg.package_name,
                description: pkg.description,
                badges: pkg.badges,
                files,
                stem_count,
            }
        })
        .collect()
}

fn parse_stem_count_badge(badges: &[String]) -> Option<usize> {
    for badge in badges {
        let lower = badge.trim().to_ascii_lowercase();
        if let Some(num_str) = lower
            .strip_suffix("stems")
            .or_else(|| lower.strip_suffix("stem"))
            && let Ok(n) = num_str.trim().parse::<usize>()
        {
            return Some(n);
        }
    }
    None
}

/// Load and parse model package entries from `photon-models.json` at `path`.
pub fn load_catalog_models(path: &Path) -> Vec<PhotonCatalogEntry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_catalog_models_str(&text)
}

/// Discovered local installation of BorisFX / iZotope Photon inference engine and model store.
#[derive(Debug, Clone)]
pub struct PhotonInstall {
    pub inference_exe: PathBuf,
    pub models_dir: PathBuf,
    pub database_path: PathBuf,
    pub catalog_json: Option<PathBuf>,
    pub model_file_count: usize,
    pub available_backends: Vec<String>,
}

impl PhotonInstall {
    /// Discover the authorized local Photon installation using env overrides first
    /// (`COMBINE_PHOTON_DIR` / `PHOTON_DIR`, `PHOTON_MODELS_DIR`), then default system paths.
    pub fn discover() -> Option<Self> {
        let mut app_candidates: Vec<PathBuf> = Vec::new();
        for key in ["COMBINE_PHOTON_DIR", "PHOTON_DIR"] {
            if let Ok(val) = std::env::var(key)
                && !val.trim().is_empty()
            {
                app_candidates.push(PathBuf::from(val));
            }
        }
        app_candidates.push(PathBuf::from(DEFAULT_PHOTON_APP_DIR));
        app_candidates.push(PathBuf::from(LEGACY_PHOTON_APP_DIR));

        let inference_exe = app_candidates
            .iter()
            .map(|dir| dir.join("photon_inference.exe"))
            .find(|p| p.is_file())?;

        let app_dir = inference_exe.parent()?.to_path_buf();

        let mut data_candidates: Vec<PathBuf> = Vec::new();
        if let Ok(val) = std::env::var("PHOTON_MODELS_DIR")
            && !val.trim().is_empty()
        {
            data_candidates.push(PathBuf::from(val));
        }
        data_candidates.push(PathBuf::from(DEFAULT_PHOTON_DATA_DIR).join("models"));
        data_candidates.push(PathBuf::from(LEGACY_PHOTON_DATA_DIR).join("models"));
        data_candidates.push(app_dir.join("models"));

        let models_dir = data_candidates
            .iter()
            .find(|p| p.is_dir())
            .cloned()
            .unwrap_or_else(|| PathBuf::from(DEFAULT_PHOTON_DATA_DIR).join("models"));

        let data_root = models_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_PHOTON_DATA_DIR));

        let db_candidates = [
            data_root.join("model_manager.sqlite3"),
            models_dir.join("model_manager.sqlite3"),
            app_dir.join("model_manager.sqlite3"),
        ];
        let database_path = db_candidates
            .iter()
            .find(|p| p.is_file())
            .cloned()
            .unwrap_or_else(|| data_root.join("model_manager.sqlite3"));

        let catalog_candidates = [
            app_dir.join("photon-models.json"),
            data_root.join("photon-models.json"),
        ];
        let catalog_json = catalog_candidates.into_iter().find(|p| p.is_file());

        let model_file_count = count_model4_files(&models_dir);
        let available_backends = detect_photon_runtime_dlls(&app_dir);

        Some(Self {
            inference_exe,
            models_dir,
            database_path,
            catalog_json,
            model_file_count,
            available_backends,
        })
    }

    /// True if `models_dir` contains `.model4` model artifacts ready for separation.
    pub fn has_models(&self) -> bool {
        self.model_file_count > 0
    }

    /// Load parsed model catalog entries from `catalog_json` (`photon-models.json`), if present.
    pub fn catalog_models(&self) -> Vec<PhotonCatalogEntry> {
        self.catalog_json
            .as_deref()
            .map(load_catalog_models)
            .unwrap_or_default()
    }
}

fn count_model4_files(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_model4_files(&path);
        } else if path.extension().and_then(|e| e.to_str()) == Some("model4") {
            count += 1;
        }
    }
    count
}

fn detect_photon_runtime_dlls(app_dir: &Path) -> Vec<String> {
    let mut out = vec!["GGML Vulkan (built-in)".to_string()];
    let probes = [
        ("onnxruntime_providers_nv_tensorrt_rtx.dll", "TensorRT-RTX"),
        ("onnxruntime_providers_tensorrt_rtx.dll", "TensorRT-RTX"),
        ("cudart64_12.dll", "CUDA"),
        ("onnxruntime_providers_cuda.dll", "CUDA"),
        ("DirectML.dll", "DirectML"),
        ("onnxruntime.dll", "ONNX Runtime"),
    ];
    for (dll, label) in probes {
        if app_dir.join(dll).is_file() && !out.iter().any(|x| x == label) {
            out.push(label.to_string());
        }
    }
    out
}

/// Optional execution mode hint serialized in Photon `Submit` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForcedExecution {
    Auto,
    Cpu,
    Gpu,
}

impl ForcedExecution {
    pub const fn wire_str(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Cpu => "Cpu",
            Self::Gpu => "Gpu",
        }
    }
}

/// Optional per-algorithm DSP settings and conditioning inputs passed to Photon `Submit`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PhotonDspOptions {
    /// `DrumSep` (`stem4`) input mix mode (defaults to `"full-dirty-mix"` when `None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drum_input: Option<String>,
    /// `VoiceEnhance` (`ve`) environment preset (`"indoor"`, `"outdoor"`, `"indoor-noisy"`,
    /// `"outdoor-traffic"`, `"outdoor-wind"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_enhance_preset: Option<String>,
    /// `VoiceRestore` (`vehq`) / `VoiceEnhanceDesign` (`vehq-design`) mic color control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_color: Option<f32>,
    /// `VoiceRestore` / `VoiceEnhanceDesign` output level control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<f32>,
    /// `VoiceRestore` / `VoiceEnhanceDesign` room / dereverb removal control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<f32>,
    /// `VoiceRestore` / `VoiceEnhanceDesign` noise removal control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise: Option<f32>,
    /// Optional `VoiceSeparator` (`stem6`) speaker print key in `StemChunkCache`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker_print_key: Option<String>,
    /// Optional raw little-endian speaker print conditioning bytes for `VoiceSeparator` (`stem6`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker_print_bytes: Option<Vec<u8>>,
    /// Optional additional `algorithm.fields` string overrides serialized into `dsp-settings-v1:`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_fields: BTreeMap<String, String>,
}

impl PhotonDspOptions {
    pub fn with_drum_input(mut self, input: impl Into<String>) -> Self {
        self.drum_input = Some(input.into());
        self
    }

    pub fn with_voice_enhance_preset(mut self, preset: impl Into<String>) -> Self {
        self.voice_enhance_preset = Some(preset.into());
        self
    }

    pub fn with_voice_restore(
        mut self,
        mic_color: Option<f32>,
        level: Option<f32>,
        room: Option<f32>,
        noise: Option<f32>,
    ) -> Self {
        self.mic_color = mic_color;
        self.level = level;
        self.room = room;
        self.noise = noise;
        self
    }

    pub fn with_speaker_print_key(mut self, key: impl Into<String>) -> Self {
        self.speaker_print_key = Some(key.into());
        self
    }

    /// Encode an `f32` speaker embedding as little-endian bytes for `VoiceSeparator` conditioning.
    pub fn with_speaker_print_embedding(mut self, embedding: &[f32]) -> Self {
        let mut bytes = Vec::with_capacity(embedding.len() * 4);
        for &v in embedding {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        self.speaker_print_bytes = Some(bytes);
        self
    }
}

fn format_dsp_scalar(v: f32) -> String {
    let rounded = (v * 10_000.0).round() / 10_000.0;
    if rounded == 0.0 {
        "0".to_string()
    } else {
        format!("{rounded}")
    }
}

/// Encode canonical Photon `dsp-settings-v1:` binary field used inside `Submit.settings`.
///
/// Format observed in `iZotope Photon 2027.exe` (`0x1407a95e0`):
/// `b"dsp-settings-v1:"` + `o2:s9:algorithm<algo_obj>s9:inference<inference_obj>`,
/// where strings encode as `s<len>:<utf8>` and ordered maps as `o<count>:<k><v>...`.
pub fn encode_dsp_settings_v1(
    algorithm: StemAlgorithm,
    drum_input: Option<&str>,
    model_version: Option<&str>,
) -> Result<Vec<u8>, String> {
    let mut opts = PhotonDspOptions::default();
    if let Some(input) = drum_input {
        opts.drum_input = Some(input.to_string());
    }
    encode_dsp_settings_v1_with_options(algorithm, &opts, model_version)
}

/// Encode canonical Photon `dsp-settings-v1:` binary field with full [`PhotonDspOptions`]
/// (`DrumSep`, `VoiceEnhance`, `VoiceRestore`, `VoiceSeparator` speaker conditioning, etc.).
pub fn encode_dsp_settings_v1_with_options(
    algorithm: StemAlgorithm,
    options: &PhotonDspOptions,
    model_version: Option<&str>,
) -> Result<Vec<u8>, String> {
    let algo_id = algorithm.photon_id().ok_or_else(|| {
        format!(
            "algorithm '{}' is a local ONNX fallback and has no Photon algorithm ID",
            algorithm.label()
        )
    })?;

    let mut algo_fields: BTreeMap<String, String> = BTreeMap::new();
    match algorithm {
        StemAlgorithm::DrumSep => {
            algo_fields.insert(
                "input".to_string(),
                options
                    .drum_input
                    .clone()
                    .unwrap_or_else(|| "full-dirty-mix".to_string()),
            );
        }
        StemAlgorithm::VoiceEnhance => {
            if let Some(ref preset) = options.voice_enhance_preset {
                algo_fields.insert("preset".to_string(), preset.clone());
            }
        }
        StemAlgorithm::VoiceRestore | StemAlgorithm::VoiceEnhanceDesign => {
            if let Some(v) = options.mic_color.filter(|x| x.is_finite()) {
                algo_fields.insert("micColor".to_string(), format_dsp_scalar(v));
            }
            if let Some(v) = options.level.filter(|x| x.is_finite()) {
                algo_fields.insert("level".to_string(), format_dsp_scalar(v));
            }
            if let Some(v) = options.room.filter(|x| x.is_finite()) {
                algo_fields.insert("room".to_string(), format_dsp_scalar(v));
            }
            if let Some(v) = options.noise.filter(|x| x.is_finite()) {
                algo_fields.insert("noise".to_string(), format_dsp_scalar(v));
            }
        }
        StemAlgorithm::VoiceSeparator => {
            if options
                .speaker_print_bytes
                .as_ref()
                .is_some_and(|b| !b.is_empty())
                || options.speaker_print_key.is_some()
            {
                algo_fields.insert("speakerPrintMode".to_string(), "conditioned".to_string());
            }
            if let Some(ref key) = options.speaker_print_key {
                algo_fields.insert("speakerPrintKey".to_string(), key.clone());
            }
        }
        _ => {}
    }

    for (k, v) in &options.extra_fields {
        algo_fields.insert(k.clone(), v.clone());
    }

    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(b"dsp-settings-v1:");
    out.extend_from_slice(b"o2:");
    write_tagged_str(&mut out, "algorithm");
    out.extend_from_slice(b"o2:");
    write_tagged_str(&mut out, "fields");
    write_str_map(&mut out, &algo_fields);
    write_tagged_str(&mut out, "id");
    write_tagged_str(&mut out, algo_id);

    write_tagged_str(&mut out, "inference");
    if let Some(ver) = model_version {
        out.extend_from_slice(b"o1:");
        write_tagged_str(&mut out, "version");
        write_tagged_str(&mut out, ver);
    } else {
        out.extend_from_slice(b"o0:");
    }
    Ok(out)
}

fn write_tagged_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(format!("s{}:{s}", s.len()).as_bytes());
}

fn write_str_map(out: &mut Vec<u8>, entries: &BTreeMap<String, String>) {
    out.extend_from_slice(format!("o{}:", entries.len()).as_bytes());
    for (k, v) in entries {
        write_tagged_str(out, k);
        write_tagged_str(out, v);
    }
}

/// Build the MessagePack `Submit` wire envelope with canonical `dsp-settings-v1:` settings
/// and optional `speakerPrint` conditioning bytes.
#[allow(clippy::too_many_arguments)]
pub fn build_submit_message(
    generation: u64,
    operation: u64,
    algorithm: StemAlgorithm,
    model_version: Option<&str>,
    win_frames: usize,
    win_channels: usize,
    sample_rate: u32,
    input_samples: &[f32],
    forced: ForcedExecution,
    options: &PhotonDspOptions,
) -> Result<Vec<u8>, String> {
    let settings = encode_dsp_settings_v1_with_options(algorithm, options, model_version)?;
    let audio_val = encode_audio_variant(win_frames, win_channels, sample_rate, input_samples);
    let mut entries = vec![
        ("settings", Value::Bin(settings)),
        ("input", audio_val),
        ("forcedExecution", Value::Str(forced.wire_str().to_string())),
        ("priority", Value::Int(0)),
    ];
    if let Some(ref print_bytes) = options.speaker_print_bytes
        && !print_bytes.is_empty()
    {
        entries.push(("speakerPrint", Value::Bin(print_bytes.clone())));
    }
    let submit_payload = Value::map(entries);
    Ok(encode_wire_envelope(generation, operation, "Submit", submit_payload))
}

/// Encode Photon v2 outer envelope:
/// `["v2", {"generation": generation, "operation": operation, "message": [tag, payload]}]`.
pub fn encode_wire_envelope(generation: u64, operation: u64, tag: &str, payload: Value) -> Vec<u8> {
    Value::Array(vec![
        Value::Str(PHOTON_PROTOCOL_VERSION_TAG.to_string()),
        Value::map(vec![
            ("generation", Value::UInt(generation)),
            ("operation", Value::UInt(operation)),
            ("message", Value::variant(tag, payload)),
        ]),
    ])
    .to_vec()
}

/// Decoded Photon v2 control or terminal message.
#[derive(Debug, Clone, PartialEq)]
pub struct WireEnvelope {
    pub generation: u64,
    pub operation: u64,
    pub tag: String,
    pub payload: Value,
}

impl WireEnvelope {
    /// Decode a Photon v2 MessagePack envelope.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let val = Value::from_slice(bytes).map_err(|e| e.to_string())?;
        let arr = val
            .as_array()
            .ok_or_else(|| "expected outer [version, body] array".to_string())?;
        if arr.len() != 2 {
            return Err(format!("expected 2-element outer envelope, got {}", arr.len()));
        }
        let version_ok = arr[0].as_str() == Some(PHOTON_PROTOCOL_VERSION_TAG)
            || arr[0].as_u64() == Some(PHOTON_PROTOCOL_VERSION);
        if !version_ok {
            return Err(format!(
                "protocol version mismatch: expected '{PHOTON_PROTOCOL_VERSION_TAG}', got {:?}",
                arr[0]
            ));
        }
        let generation = arr[1]
            .get("generation")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let operation = arr[1]
            .get("operation")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let (tag, payload) = arr[1]
            .get("message")
            .and_then(Value::as_variant)
            .ok_or_else(|| "missing [tag, payload] message variant".to_string())?;
        Ok(Self {
            generation,
            operation,
            tag: tag.to_string(),
            payload: payload.clone(),
        })
    }
}

/// Return the exact interleaved host window `(frames, channels)` required by `photon_inference.exe` (`0x14005ebd0`).
pub fn photon_host_window(algorithm: StemAlgorithm, sample_rate: u32) -> Result<(usize, usize), String> {
    if sample_rate == 0 {
        return Err("sample_rate must be positive".to_string());
    }
    let sr = sample_rate as u64;
    match algorithm {
        StemAlgorithm::Music4Stems | StemAlgorithm::Music4Ultra => {
            Ok((((sr * 486_400) / 44_100) as usize, 2))
        }
        StemAlgorithm::Voice2Stems
        | StemAlgorithm::Cinema4Stems
        | StemAlgorithm::DrumSep
        | StemAlgorithm::Music6Stems
        | StemAlgorithm::VoiceSeparator
        | StemAlgorithm::VoiceEnhance
        | StemAlgorithm::VoiceRestore
        | StemAlgorithm::VoiceEnhanceDesign => Ok(((sr * 8) as usize, 2)),
        StemAlgorithm::HtDemucs4 => {
            Err("HT-Demucs fallback does not use Photon host windowing".to_string())
        }
    }
}

/// Default `major.minor` package version expected in `dsp-settings-v1:` when omitted from catalog JSON.
pub const fn default_photon_model_version(algorithm: StemAlgorithm) -> &'static str {
    match algorithm {
        StemAlgorithm::DrumSep => "1.3",
        StemAlgorithm::VoiceSeparator | StemAlgorithm::VoiceRestore => "1.2",
        StemAlgorithm::Music4Stems
        | StemAlgorithm::Music4Ultra
        | StemAlgorithm::Voice2Stems
        | StemAlgorithm::Cinema4Stems
        | StemAlgorithm::Music6Stems
        | StemAlgorithm::VoiceEnhance
        | StemAlgorithm::VoiceEnhanceDesign
        | StemAlgorithm::HtDemucs4 => "1.1",
    }
}

/// Ordered stereo stem names per output channel pair from `photon-models.json`.
pub fn photon_stem_names_for_channels(algorithm: StemAlgorithm, out_channels: usize) -> Vec<String> {
    let pairs = (out_channels / 2).max(1);
    let fixed: &[&str] = match (algorithm, pairs) {
        (StemAlgorithm::Music4Stems, 4)
        | (StemAlgorithm::Music4Ultra, 4)
        | (StemAlgorithm::Music6Stems, 4) => &["drums", "bass", "vocals", "other"],
        (StemAlgorithm::Music6Stems, 6) => &["vocals", "drums", "bass", "guitar", "piano", "other"],
        (StemAlgorithm::Voice2Stems, 2) => &["voice", "instrumental"],
        (StemAlgorithm::Cinema4Stems, 4) => &["dialogue", "music", "effects", "other"],
        (StemAlgorithm::DrumSep, 5) => &["kick", "snare", "toms", "hihat", "cymbals"],
        (StemAlgorithm::VoiceSeparator, 3) => &["voice", "speaker2", "background"],
        (StemAlgorithm::VoiceSeparator, 2) => &["voice", "background"],
        (StemAlgorithm::VoiceEnhance, 1 | 2) => &["voice", "noise"],
        (StemAlgorithm::VoiceEnhance, _) | (StemAlgorithm::VoiceRestore, _) => {
            &["voice", "reverb", "room", "ambience", "residual", "noise"]
        }
        (StemAlgorithm::VoiceEnhanceDesign, _) => {
            &["voice", "reverb", "room", "ambience", "residual", "design", "noise"]
        }
        _ => algorithm.stem_names(),
    };
    (0..pairs)
        .map(|i| {
            fixed
                .get(i)
                .map(|s| (*s).to_string())
                .unwrap_or_else(|| format!("stem_{i}"))
        })
        .collect()
}

fn load_catalog_versions(catalog_json: Option<&Path>) -> BTreeMap<String, String> {
    let mut versions = BTreeMap::new();
    let Some(path) = catalog_json else {
        return versions;
    };
    for entry in load_catalog_models(path) {
        if !entry.algorithm.is_empty()
            && let Some(ver) = entry.version
        {
            versions.entry(entry.algorithm).or_insert(ver);
        }
    }
    versions
}

/// Build the `Hello` handshake payload sent over the Client -> Server control ring.
pub fn build_hello_message(
    install: &PhotonInstall,
    generation: u64,
    operation: u64,
    _residency: &str,
) -> Vec<u8> {
    let residency_map = Value::map(vec![
        ("hostBudget", Value::UInt(0x5_0000_0000)),
        ("applicationHeadroom", Value::UInt(0x8000_0000)),
        ("deviceHeadroom", Value::UInt(0x2000_0000)),
        ("unknownHostPerModel", Value::UInt(0x2000_0000)),
        ("acquisitionSlackPerModel", Value::UInt(0x2000_0000)),
        (
            "retention",
            Value::map(vec![
                ("cpu", Value::map(vec![("freeFraction", Value::F64(0.25))])),
                ("gpu", Value::map(vec![("freeFraction", Value::F64(0.25))])),
            ]),
        ),
    ]);
    // `libraryFolder` is the binary directory containing `onnxruntime.dll`.
    let library_folder = install
        .inference_exe
        .parent()
        .or_else(|| install.models_dir.parent())
        .unwrap_or(&install.models_dir)
        .to_string_lossy()
        .to_string();
    let payload = Value::map(vec![
        ("libraryFolder", Value::Str(library_folder)),
        ("residency", residency_map),
        (
            "database",
            Value::Str(install.database_path.to_string_lossy().to_string()),
        ),
        (
            "models",
            Value::Str(install.models_dir.to_string_lossy().to_string()),
        ),
    ]);
    encode_wire_envelope(generation, operation, "Hello", payload)
}

/// Encode stereo/multi-channel interleaved `f32` audio into Photon's MessagePack `Audio` variant.
pub fn encode_audio_variant(frames: usize, channels: usize, sample_rate_hz: u32, samples: &[f32]) -> Value {
    let mut bytes = Vec::with_capacity(samples.len() * 4);
    for &s in samples {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    Value::variant(
        "Audio",
        Value::map(vec![
            ("frames", Value::UInt(frames as u64)),
            ("channels", Value::UInt(channels as u64)),
            ("sampleRateHz", Value::UInt(sample_rate_hz as u64)),
            ("samples", Value::Bin(bytes)),
        ]),
    )
}

/// Decode Photon's `["Audio", {"frames", "channels", "sampleRateHz", "samples": bin}]` variant.
pub fn decode_audio_variant(val: &Value) -> Result<(usize, usize, u32, Vec<f32>), String> {
    let (tag, inner) = val
        .as_variant()
        .ok_or_else(|| "expected Audio variant".to_string())?;
    if tag != "Audio" {
        return Err(format!("expected Audio tag, got {tag}"));
    }
    let frames = inner
        .get("frames")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing Audio.frames".to_string())? as usize;
    let channels = inner
        .get("channels")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing Audio.channels".to_string())? as usize;
    let sample_rate = inner
        .get("sampleRateHz")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing Audio.sampleRateHz".to_string())? as u32;
    let raw = inner
        .get("samples")
        .and_then(Value::as_bytes)
        .ok_or_else(|| "missing Audio.samples bin".to_string())?;
    if !raw.len().is_multiple_of(4) {
        return Err(format!("Audio.samples byte count {} is not multiple of 4", raw.len()));
    }
    let mut out = Vec::with_capacity(raw.len() / 4);
    for chunk in raw.chunks_exact(4) {
        out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok((frames, channels, sample_rate, out))
}

/// Single-producer / single-consumer lock-free ring buffer accessor operating over a mapped byte slice.
///
/// Matches Photon's `0x14016ea90` (read) and `0x14016ec00` (write) semantics:
/// - `write_idx` at offset `0x00`
/// - `read_idx` at offset `0x40`
/// - `8` slots starting at `0x44`, stride `0x40004` (`u32 len` + `u8[0x40000]`).
pub fn ring_try_write(ring_bytes: &mut [u8], payload: &[u8]) -> Result<bool, String> {
    if ring_bytes.len() < RING_TOTAL_BYTES {
        return Err("ring slice smaller than RING_TOTAL_BYTES".to_string());
    }
    if payload.len() > RING_MAX_PAYLOAD_BYTES {
        return Err(format!(
            "control message ({} bytes) exceeds 256 KiB slot",
            payload.len()
        ));
    }

    // SAFETY: `ring_bytes` is bounds-checked >= RING_TOTAL_BYTES and 4-byte aligned SHM or aligned buffer.
    let write_idx = unsafe { &*(ring_bytes.as_ptr() as *const AtomicU32) };
    let read_idx = unsafe { &*(ring_bytes.as_ptr().add(RING_READ_IDX_OFFSET) as *const AtomicU32) };

    let w = write_idx.load(Ordering::Relaxed);
    let r = read_idx.load(Ordering::Acquire);
    if w.wrapping_sub(r) >= RING_SLOTS as u32 {
        return Ok(false);
    }

    let slot_idx = (w as usize) & (RING_SLOTS - 1);
    let slot_base = RING_DATA_OFFSET + slot_idx * RING_SLOT_STRIDE;
    let len_bytes = (payload.len() as u32).to_le_bytes();
    ring_bytes[slot_base..slot_base + 4].copy_from_slice(&len_bytes);
    ring_bytes[slot_base + 4..slot_base + 4 + payload.len()].copy_from_slice(payload);

    write_idx.store(w.wrapping_add(1), Ordering::Release);
    Ok(true)
}

/// Try to pop the next message from an 8-slot lock-free ring buffer slice.
pub fn ring_try_read(ring_bytes: &mut [u8]) -> Result<Option<Vec<u8>>, String> {
    if ring_bytes.len() < RING_TOTAL_BYTES {
        return Err("ring slice smaller than RING_TOTAL_BYTES".to_string());
    }
    let write_idx = unsafe { &*(ring_bytes.as_ptr() as *const AtomicU32) };
    let read_idx = unsafe { &*(ring_bytes.as_ptr().add(RING_READ_IDX_OFFSET) as *const AtomicU32) };

    let r = read_idx.load(Ordering::Relaxed);
    let w = write_idx.load(Ordering::Acquire);
    if w == r {
        return Ok(None);
    }
    if w.wrapping_sub(r) > RING_SLOTS as u32 {
        return Err("invalid inference channel indices".to_string());
    }

    let slot_idx = (r as usize) & (RING_SLOTS - 1);
    let slot_base = RING_DATA_OFFSET + slot_idx * RING_SLOT_STRIDE;
    let len = u32::from_le_bytes([
        ring_bytes[slot_base],
        ring_bytes[slot_base + 1],
        ring_bytes[slot_base + 2],
        ring_bytes[slot_base + 3],
    ]) as usize;
    if len > RING_MAX_PAYLOAD_BYTES {
        return Err(format!("invalid inference frame length: {len}"));
    }
    let out = ring_bytes[slot_base + 4..slot_base + 4 + len].to_vec();
    read_idx.store(r.wrapping_add(1), Ordering::Release);
    Ok(Some(out))
}

/// Progress reported by the Photon server during a stem separation request.
#[derive(Debug, Clone)]
pub struct PhotonProgress {
    pub stage: String,
    pub fraction: f64,
}

/// Separated output stems returned by a single Photon `Submit` call.
#[derive(Debug, Clone)]
pub struct PhotonSeparationResult {
    pub frames: usize,
    pub channels: usize,
    pub sample_rate: u32,
    /// Map of normalized lowercase stem name (`"vocals"`, `"drums"`, etc.) -> interleaved `f32` audio.
    pub stems: BTreeMap<String, Vec<f32>>,
}

/// Claim one of the 64 Photon registry slots (`Local\photon-inference-v2-339739968-2` layout)
/// via atomic CAS `REG_SLOT_FREE (0) -> REG_SLOT_CLAIMING (1)`, write UTF-16 channel name and
/// sequence number, and publish `REG_SLOT_PENDING (2)`.
pub fn registry_claim_slot(
    registry_bytes: &mut [u8],
    channel_name: &str,
) -> Result<(usize, u64), String> {
    if registry_bytes.len() < PHOTON_REGISTRY_TOTAL_BYTES {
        return Err("registry buffer smaller than PHOTON_REGISTRY_TOTAL_BYTES".to_string());
    }
    let name_wide: Vec<u16> = channel_name.encode_utf16().chain(std::iter::once(0)).collect();
    if name_wide.len() > PHOTON_REGISTRY_MAX_NAME_U16 {
        return Err("inference channel name exceeds 128 wchar limit".to_string());
    }

    unsafe {
        let base = registry_bytes.as_mut_ptr();
        let seq_gen = &*(base.add(PHOTON_REGISTRY_SEQ_OFFSET) as *const AtomicU64);
        for idx in 0..PHOTON_REGISTRY_SLOTS {
            let slot_ptr = base.add(PHOTON_REGISTRY_HEADER_BYTES + idx * PHOTON_REGISTRY_SLOT_STRIDE);
            let state = &*(slot_ptr as *const AtomicU32);
            if state
                .compare_exchange(
                    REG_SLOT_FREE,
                    REG_SLOT_CLAIMING,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
            {
                let slot_name = slot_ptr.add(0x18) as *mut u16;
                std::ptr::write_bytes(slot_name, 0, PHOTON_REGISTRY_MAX_NAME_U16);
                std::ptr::copy_nonoverlapping(name_wide.as_ptr(), slot_name, name_wide.len());
                let seq = seq_gen.fetch_add(1, Ordering::AcqRel) + 1;
                *(slot_ptr.add(0x08) as *mut u64) = seq;
                state.store(REG_SLOT_PENDING, Ordering::Release);
                return Ok((idx, seq));
            }
        }
    }
    Err("Photon inference server registry is full (64 slots)".to_string())
}

/// Poll whether the Photon inference server has ACKed `slot_index` at `slot + 0x10 == slot_seq`.
pub fn registry_poll_ack(
    registry_bytes: &[u8],
    slot_index: usize,
    slot_seq: u64,
) -> Result<bool, String> {
    if registry_bytes.len() < PHOTON_REGISTRY_TOTAL_BYTES || slot_index >= PHOTON_REGISTRY_SLOTS {
        return Err("invalid registry slice or slot_index".to_string());
    }
    let ack = unsafe {
        let slot_ptr = registry_bytes
            .as_ptr()
            .add(PHOTON_REGISTRY_HEADER_BYTES + slot_index * PHOTON_REGISTRY_SLOT_STRIDE);
        *(slot_ptr.add(0x10) as *const u64)
    };
    Ok(ack == slot_seq)
}

/// Server-side / loopback helper: if `slot_index` is `REG_SLOT_PENDING`, read its channel name,
/// write `slot + 0x10 = seq`, and return `Some((seq, channel_name))`.
pub fn registry_ack_pending_slot(
    registry_bytes: &mut [u8],
    slot_index: usize,
) -> Result<Option<(u64, String)>, String> {
    if registry_bytes.len() < PHOTON_REGISTRY_TOTAL_BYTES || slot_index >= PHOTON_REGISTRY_SLOTS {
        return Err("invalid registry slice or slot_index".to_string());
    }
    unsafe {
        let slot_ptr = registry_bytes
            .as_mut_ptr()
            .add(PHOTON_REGISTRY_HEADER_BYTES + slot_index * PHOTON_REGISTRY_SLOT_STRIDE);
        let state = &*(slot_ptr as *const AtomicU32);
        if state.load(Ordering::Acquire) != REG_SLOT_PENDING {
            return Ok(None);
        }
        let seq = *(slot_ptr.add(0x08) as *const u64);
        let slot_name = slot_ptr.add(0x18) as *const u16;
        let name_slice = std::slice::from_raw_parts(slot_name, PHOTON_REGISTRY_MAX_NAME_U16);
        let nul_pos = name_slice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(PHOTON_REGISTRY_MAX_NAME_U16);
        let channel_name = String::from_utf16_lossy(&name_slice[..nul_pos]);
        *(slot_ptr.add(0x10) as *mut u64) = seq;
        Ok(Some((seq, channel_name)))
    }
}

/// Release a previously claimed registry slot back to `REG_SLOT_FREE` if its sequence still matches.
pub fn registry_release_slot(registry_bytes: &mut [u8], slot_index: usize, slot_seq: u64) {
    if registry_bytes.len() < PHOTON_REGISTRY_TOTAL_BYTES || slot_index >= PHOTON_REGISTRY_SLOTS {
        return;
    }
    unsafe {
        let slot_ptr = registry_bytes
            .as_mut_ptr()
            .add(PHOTON_REGISTRY_HEADER_BYTES + slot_index * PHOTON_REGISTRY_SLOT_STRIDE);
        let cur_seq = *(slot_ptr.add(0x08) as *const u64);
        if cur_seq == slot_seq {
            let state = &*(slot_ptr as *const AtomicU32);
            let _ = state.compare_exchange(
                REG_SLOT_PENDING,
                REG_SLOT_FREE,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }
}

/// Safe, non-spawning diagnostic snapshot of the local Photon installation and SHM registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotonIpcProbe {
    pub registry_shm_name: String,
    pub registry_shm_active: bool,
    pub exe_present: bool,
    pub models_present: bool,
    pub model_file_count: usize,
}

/// Safely probe `Local\photon-inference-v2-339739968-2` / user-SID SHM registry and `photon_inference.exe`
/// without spawning any child process or mutating system state (safe on dev/CI machines).
pub fn probe_photon_ipc() -> PhotonIpcProbe {
    let install = PhotonInstall::discover();
    let exe_present = install.as_ref().is_some_and(|i| i.inference_exe.is_file());
    let model_file_count = install.as_ref().map_or(0, |i| i.model_file_count);
    let models_present = model_file_count > 0;

    #[cfg(windows)]
    let (registry_shm_name, registry_shm_active) = {
        let name = win_transport::photon_registry_shm_name()
            .unwrap_or_else(|_| PHOTON_REGISTRY_SHM_NAME.to_string());
        let active = win_transport::probe_shm_exists(&name)
            || win_transport::probe_shm_exists(PHOTON_REGISTRY_SHM_NAME);
        (name, active)
    };
    #[cfg(not(windows))]
    let (registry_shm_name, registry_shm_active) = (PHOTON_REGISTRY_SHM_NAME.to_string(), false);

    PhotonIpcProbe {
        registry_shm_name,
        registry_shm_active,
        exe_present,
        models_present,
        model_file_count,
    }
}

#[cfg(windows)]
mod win_transport {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::process::{Child, Command};
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, HLOCAL, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE,
        UnmapViewOfFile,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
    };
    use std::os::windows::process::CommandExt;

    fn current_user_sid() -> Result<String, String> {
        let mut token: HANDLE = std::ptr::null_mut();
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if ok == 0 || token.is_null() {
            return Err(format!("OpenProcessToken failed ({})", unsafe { GetLastError() }));
        }
        let mut needed: u32 = 0;
        unsafe {
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed);
        }
        if needed == 0 {
            let err = unsafe { GetLastError() };
            unsafe { CloseHandle(token) };
            return Err(format!("GetTokenInformation size query failed ({err})"));
        }
        let mut buf = vec![0u8; needed as usize];
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        };
        unsafe { CloseHandle(token) };
        if ok == 0 {
            return Err(format!("GetTokenInformation failed ({})", unsafe { GetLastError() }));
        }
        let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
        let mut sid_w: *mut u16 = std::ptr::null_mut();
        let ok = unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_w) };
        if ok == 0 || sid_w.is_null() {
            return Err(format!("ConvertSidToStringSidW failed ({})", unsafe {
                GetLastError()
            }));
        }
        let mut len = 0usize;
        unsafe {
            while *sid_w.add(len) != 0 {
                len += 1;
            }
        }
        let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(sid_w, len) });
        unsafe { LocalFree(sid_w as HLOCAL) };
        Ok(sid)
    }

    /// Build the user-SID-scoped Win32 registry SHM section name verified in `photon_inference.exe` (`0x14016ecd0`).
    pub fn photon_registry_shm_name() -> Result<String, String> {
        let sid = current_user_sid()?;
        Ok(format!("Local\\photon-inference-{sid}-v2-339739968-2"))
    }

    pub fn probe_shm_exists(name: &str) -> bool {
        let wide = to_wide_null(name);
        let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr()) };
        if handle.is_null() {
            false
        } else {
            unsafe { CloseHandle(handle) };
            true
        }
    }

    static CHANNEL_SEQ: AtomicU64 = AtomicU64::new(1);

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    struct MappedRegion {
        handle: HANDLE,
        ptr: *mut u8,
        len: usize,
    }

    // SAFETY: The mapped SHM view outlives `&mut` access through owned `PhotonSession`.
    unsafe impl Send for MappedRegion {}

    impl MappedRegion {
        fn open_existing(name: &str, len: usize) -> Result<Self, String> {
            let wide = to_wide_null(name);
            let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr()) };
            if handle.is_null() {
                return Err(format!(
                    "OpenFileMappingW({name}) failed (win32 err {})",
                    unsafe { GetLastError() }
                ));
            }
            let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value
                as *mut u8;
            if ptr.is_null() {
                let err = unsafe { GetLastError() };
                unsafe { CloseHandle(handle) };
                return Err(format!("MapViewOfFile({name}) failed (win32 err {err})"));
            }
            Ok(Self { handle, ptr, len })
        }

        fn create_new(name: &str, len: usize) -> Result<Self, String> {
            let wide = to_wide_null(name);
            let hi = ((len as u64) >> 32) as u32;
            let lo = (len as u64 & 0xffff_ffff) as u32;
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    hi,
                    lo,
                    wide.as_ptr(),
                )
            };
            if handle.is_null() {
                return Err(format!(
                    "CreateFileMappingW({name}) failed (win32 err {})",
                    unsafe { GetLastError() }
                ));
            }
            let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value
                as *mut u8;
            if ptr.is_null() {
                let err = unsafe { GetLastError() };
                unsafe { CloseHandle(handle) };
                return Err(format!("MapViewOfFile({name}) failed (win32 err {err})"));
            }
            Ok(Self { handle, ptr, len })
        }

        unsafe fn as_mut_slice(&mut self, offset: usize, len: usize) -> &mut [u8] {
            debug_assert!(offset + len <= self.len);
            unsafe { std::slice::from_raw_parts_mut(self.ptr.add(offset), len) }
        }
    }

    impl Drop for MappedRegion {
        fn drop(&mut self) {
            unsafe {
                if !self.ptr.is_null() {
                    let view = windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: self.ptr as *mut _,
                    };
                    UnmapViewOfFile(view);
                }
                if !self.handle.is_null() {
                    CloseHandle(self.handle);
                }
            }
        }
    }

    struct OwnedJob(HANDLE);
    unsafe impl Send for OwnedJob {}

    impl OwnedJob {
        fn new_kill_on_close() -> Result<Self, String> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(format!("CreateJobObjectW failed ({})", unsafe { GetLastError() }));
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                unsafe { CloseHandle(handle) };
                return Err(format!("SetInformationJobObject failed ({err})"));
            }
            Ok(Self(handle))
        }

        fn assign(&self, child: &Child) {
            use std::os::windows::io::AsRawHandle;
            let raw = child.as_raw_handle() as HANDLE;
            unsafe {
                AssignProcessToJobObject(self.0, raw);
            }
        }
    }

    impl Drop for OwnedJob {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    /// Active Win32 SHM session connected to an authorized `photon_inference.exe --serve` daemon.
    pub struct PhotonSession {
        channel: MappedRegion,
        registry: MappedRegion,
        slot_index: usize,
        slot_seq: u64,
        generation: u64,
        next_operation: u64,
        client_heartbeat: u32,
        catalog_versions: BTreeMap<String, String>,
        _child: Option<Child>,
        _job: Option<OwnedJob>,
    }

    impl PhotonSession {
        /// Connect to an existing Photon shared inference server or spawn `photon_inference.exe --serve`
        /// under a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
        pub fn connect_or_spawn(install: &PhotonInstall, timeout: Duration) -> Result<Self, String> {
            let deadline = Instant::now() + timeout;
            let mut spawned_child: Option<Child> = None;
            let mut owned_job: Option<OwnedJob> = None;
            let registry_name = photon_registry_shm_name()?;

            let mut registry = match MappedRegion::open_existing(
                &registry_name,
                PHOTON_REGISTRY_TOTAL_BYTES,
            ) {
                Ok(reg) => reg,
                Err(_) => {
                    if !install.inference_exe.is_file() {
                        return Err(format!(
                            "Photon inference executable not found at {}",
                            install.inference_exe.display()
                        ));
                    }
                    let job = OwnedJob::new_kill_on_close()?;
                    let mut cmd = Command::new(&install.inference_exe);
                    cmd.arg("--serve")
                        .arg(&install.database_path)
                        .arg(&install.models_dir)
                        .creation_flags(CREATE_NO_WINDOW);
                    if let Some(dir) = install.inference_exe.parent() {
                        cmd.current_dir(dir);
                    }
                    let child = cmd.spawn().map_err(|e| {
                        format!(
                            "failed to spawn {}: {e}",
                            install.inference_exe.display()
                        )
                    })?;
                    job.assign(&child);
                    spawned_child = Some(child);
                    owned_job = Some(job);

                    loop {
                        if let Ok(reg) = MappedRegion::open_existing(
                            &registry_name,
                            PHOTON_REGISTRY_TOTAL_BYTES,
                        ) {
                            break reg;
                        }
                        if Instant::now() >= deadline {
                            return Err(format!(
                                "timed out waiting for Photon inference registry SHM '{registry_name}'"
                            ));
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }
            };

            let seq_num = CHANNEL_SEQ.fetch_add(1, AtomicOrdering::Relaxed);
            let tick = unsafe { GetTickCount64() };
            let pid = unsafe { GetCurrentProcessId() };
            let chan_name =
                format!("Local\\photon-inference-{tick}-{seq_num}-{pid}-channel-v2-339739968-2");

            let channel = MappedRegion::create_new(&chan_name, PHOTON_CHANNEL_TOTAL_BYTES)?;
            unsafe {
                std::ptr::write_bytes(channel.ptr, 0, PHOTON_S2C_RING_OFFSET + RING_TOTAL_BYTES);
                // Client heartbeat at +0x00 starts at 1; bulk doorbell at +0x410 MUST stay 0 (idle).
                let hb = &*(channel.ptr.add(PHOTON_CLIENT_HEARTBEAT_OFFSET) as *const AtomicU32);
                hb.store(1, AtomicOrdering::Release);
            }

            // Claim one of the 64 registry slots via CAS `0 -> 1`, copy channel name + seq, publish `2`.
            let (slot_index, slot_seq) = unsafe {
                let reg_slice = registry.as_mut_slice(0, PHOTON_REGISTRY_TOTAL_BYTES);
                registry_claim_slot(reg_slice, &chan_name)?
            };

            // Wait for server ACK at `slot + 0x10 == slot_seq`.
            loop {
                let acked = unsafe {
                    let reg_slice = std::slice::from_raw_parts(
                        registry.ptr as *const u8,
                        PHOTON_REGISTRY_TOTAL_BYTES,
                    );
                    registry_poll_ack(reg_slice, slot_index, slot_seq)?
                };
                if acked {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err("timed out waiting for Photon inference server ACK".to_string());
                }
                std::thread::sleep(Duration::from_millis(10));
            }

            let mut session = Self {
                channel,
                registry,
                slot_index,
                slot_seq,
                generation: 1,
                next_operation: 1,
                client_heartbeat: 1,
                catalog_versions: load_catalog_versions(install.catalog_json.as_deref()),
                _child: spawned_child,
                _job: owned_job,
            };

            // Exchange `Hello` / `HelloReply`.
            let op = session.alloc_op();
            let hello = build_hello_message(install, session.generation, op, "Auto");
            session.write_c2s(&hello)?;
            loop {
                if let Some(env) = session.try_read_s2c()? {
                    match env.tag.as_str() {
                        "HelloReply" => break,
                        "Terminal" => {
                            return Err(format!("Photon Hello failed: {:?}", env.payload));
                        }
                        other => {
                            eprintln!("[photon_ipc] Hello S2C message ({other}): {:?}", env.payload);
                        }
                    }
                }
                if let Some(child) = session._child.as_mut()
                    && let Ok(Some(status)) = child.try_wait()
                {
                    return Err(format!("Photon daemon exited during Hello with {status}"));
                }
                if Instant::now() >= deadline {
                    return Err("timed out waiting for Photon HelloReply".to_string());
                }
                std::thread::sleep(Duration::from_millis(10));
            }

            Ok(session)
        }

        fn alloc_op(&mut self) -> u64 {
            let op = self.next_operation;
            self.next_operation += 1;
            op
        }

        fn write_c2s(&mut self, msg: &[u8]) -> Result<(), String> {
            let slice = unsafe { self.channel.as_mut_slice(PHOTON_C2S_RING_OFFSET, RING_TOTAL_BYTES) };
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if ring_try_write(slice, msg)? {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    return Err("Photon C2S control ring full timeout".to_string());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn try_read_s2c(&mut self) -> Result<Option<WireEnvelope>, String> {
            let slice = unsafe { self.channel.as_mut_slice(PHOTON_S2C_RING_OFFSET, RING_TOTAL_BYTES) };
            let Some(bytes) = ring_try_read(slice)? else {
                return Ok(None);
            };
            WireEnvelope::decode(&bytes).map(Some)
        }

        fn bump_heartbeat(&mut self) {
            self.client_heartbeat = self.client_heartbeat.wrapping_add(1).max(1);
            unsafe {
                let hb = &*(self.channel.ptr.add(PHOTON_CLIENT_HEARTBEAT_OFFSET) as *const AtomicU32);
                hb.store(self.client_heartbeat, AtomicOrdering::Release);
            }
        }

        /// Submit an interleaved `f32` audio chunk to Photon for stem separation and await completion.
        pub fn separate_chunk(
            &mut self,
            algorithm: StemAlgorithm,
            frames: usize,
            channels: usize,
            sample_rate: u32,
            interleaved: &[f32],
            forced: ForcedExecution,
            on_progress: impl FnMut(PhotonProgress),
        ) -> Result<PhotonSeparationResult, String> {
            self.separate_chunk_with_options(
                algorithm,
                frames,
                channels,
                sample_rate,
                interleaved,
                forced,
                &PhotonDspOptions::default(),
                on_progress,
            )
        }

        /// Submit an interleaved `f32` audio chunk with explicit [`PhotonDspOptions`] to Photon
        /// for stem separation and await completion.
        #[allow(clippy::too_many_arguments)]
        pub fn separate_chunk_with_options(
            &mut self,
            algorithm: StemAlgorithm,
            frames: usize,
            channels: usize,
            sample_rate: u32,
            interleaved: &[f32],
            forced: ForcedExecution,
            options: &PhotonDspOptions,
            mut on_progress: impl FnMut(PhotonProgress),
        ) -> Result<PhotonSeparationResult, String> {
            if channels == 0 || frames == 0 || interleaved.len() < frames * channels {
                return Err("separate_chunk received empty or truncated interleaved audio".to_string());
            }
            let algo_id = algorithm.photon_id().ok_or_else(|| {
                format!(
                    "algorithm '{}' is a local ONNX fallback and has no Photon algorithm ID",
                    algorithm.label()
                )
            })?;
            let model_ver = self
                .catalog_versions
                .get(algo_id)
                .cloned()
                .unwrap_or_else(|| default_photon_model_version(algorithm).to_string());

            let (win_frames, win_channels) = photon_host_window(algorithm, sample_rate)?;
            if frames > win_frames {
                return Err(format!(
                    "separate_chunk frames ({frames}) exceeds Photon host window ({win_frames}) for {}",
                    algorithm.label()
                ));
            }
            let mut padded = vec![0.0f32; win_frames * win_channels];
            for f in 0..frames {
                let src_base = f * channels;
                let dst_base = f * win_channels;
                if win_channels == 2 && channels == 1 {
                    let mono = interleaved[src_base];
                    padded[dst_base] = mono;
                    padded[dst_base + 1] = mono;
                } else {
                    for c in 0..win_channels.min(channels) {
                        padded[dst_base + c] = interleaved[src_base + c];
                    }
                }
            }

            let op = self.alloc_op();
            let submit_frame = build_submit_message(
                self.generation,
                op,
                algorithm,
                Some(model_ver.as_str()),
                win_frames,
                win_channels,
                sample_rate,
                &padded,
                forced,
                options,
            )?;
            if submit_frame.len() > PHOTON_SUBMIT_BULK_BYTES {
                return Err(format!(
                    "Submit frame ({} bytes) exceeds 64 MiB SHM bulk region",
                    submit_frame.len()
                ));
            }
            unsafe {
                let bulk = self
                    .channel
                    .as_mut_slice(PHOTON_SUBMIT_BULK_OFFSET, PHOTON_SUBMIT_BULK_BYTES);
                bulk[..submit_frame.len()].copy_from_slice(&submit_frame);

                *(self.channel.ptr.add(PHOTON_DOORBELL_OP_OFFSET) as *mut u64) = op;
                *(self.channel.ptr.add(PHOTON_DOORBELL_SUBMIT_LEN_OFFSET) as *mut u32) =
                    submit_frame.len() as u32;
                *(self.channel.ptr.add(PHOTON_DOORBELL_PRIORITY_OFFSET) as *mut i32) = 0;
                *(self.channel.ptr.add(PHOTON_DOORBELL_RESERVED_OFFSET) as *mut u64) = 0;
                *(self.channel.ptr.add(PHOTON_DOORBELL_RESULT_LEN_OFFSET) as *mut u32) = 0;

                let doorbell =
                    &*(self.channel.ptr.add(PHOTON_CLIENT_STATE_OFFSET) as *const AtomicU32);
                doorbell.store(PHOTON_DOORBELL_SUBMIT_PENDING, AtomicOrdering::Release);
            }
            self.bump_heartbeat();

            let deadline = Instant::now() + Duration::from_secs(120);
            loop {
                self.bump_heartbeat();
                while let Some(env) = self.try_read_s2c()? {
                    if env.operation != op {
                        continue;
                    }
                    match env.tag.as_str() {
                        "Progress" => {
                            let stage = env
                                .payload
                                .get("stage")
                                .and_then(Value::as_str)
                                .unwrap_or("Processing")
                                .to_string();
                            let fraction = env
                                .payload
                                .get("fraction")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0);
                            on_progress(PhotonProgress { stage, fraction });
                        }
                        "Terminal" => {
                            return handle_terminal_variant(
                                &self.channel,
                                &env.payload,
                                algorithm,
                                frames,
                                channels,
                                sample_rate,
                            );
                        }
                        _ => {}
                    }
                }

                let (doorbell_val, res_op, res_len) = unsafe {
                    let doorbell =
                        &*(self.channel.ptr.add(PHOTON_CLIENT_STATE_OFFSET) as *const AtomicU32);
                    let val = doorbell.load(AtomicOrdering::Acquire);
                    let rop = *(self.channel.ptr.add(PHOTON_DOORBELL_OP_OFFSET) as *const u64);
                    let rlen =
                        *(self.channel.ptr.add(PHOTON_DOORBELL_RESULT_LEN_OFFSET) as *const u32);
                    (val, rop, rlen)
                };
                if doorbell_val == PHOTON_DOORBELL_RESULT_READY && res_op == op && res_len > 0 {
                    let n = (res_len as usize).min(PHOTON_RESULT_BULK_BYTES);
                    let slice = unsafe {
                        std::slice::from_raw_parts(
                            self.channel.ptr.add(PHOTON_RESULT_BULK_OFFSET),
                            n,
                        )
                    };
                    let env = WireEnvelope::decode(slice)?;
                    unsafe {
                        let doorbell = &*(self.channel.ptr.add(PHOTON_CLIENT_STATE_OFFSET)
                            as *const AtomicU32);
                        doorbell.store(PHOTON_DOORBELL_IDLE, AtomicOrdering::Release);
                    }
                    if env.tag == "Terminal" {
                        return handle_terminal_variant(
                            &self.channel,
                            &env.payload,
                            algorithm,
                            frames,
                            channels,
                            sample_rate,
                        );
                    }
                    return Err(format!("unexpected bulk doorbell message tag '{}'", env.tag));
                }

                if let Some(child) = self._child.as_mut()
                    && let Ok(Some(status)) = child.try_wait()
                {
                    return Err(format!(
                        "Photon daemon exited unexpectedly during Submit with {status}"
                    ));
                }
                if Instant::now() >= deadline {
                    return Err("timed out waiting for Photon inference Result".to_string());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    impl Drop for PhotonSession {
        fn drop(&mut self) {
            unsafe {
                let hb = &*(self.channel.ptr.add(PHOTON_CLIENT_HEARTBEAT_OFFSET) as *const AtomicU32);
                hb.store(0, AtomicOrdering::Release);
                let doorbell =
                    &*(self.channel.ptr.add(PHOTON_CLIENT_STATE_OFFSET) as *const AtomicU32);
                doorbell.store(PHOTON_DOORBELL_IDLE, AtomicOrdering::Release);
                let reg_slice = self.registry.as_mut_slice(0, PHOTON_REGISTRY_TOTAL_BYTES);
                registry_release_slot(reg_slice, self.slot_index, self.slot_seq);
            }
        }
    }

    fn handle_terminal_variant(
        channel: &MappedRegion,
        payload: &Value,
        algorithm: StemAlgorithm,
        requested_frames: usize,
        requested_channels: usize,
        default_sr: u32,
    ) -> Result<PhotonSeparationResult, String> {
        let Some((t_tag, t_payload)) = payload.as_variant() else {
            return Err("malformed Terminal payload".to_string());
        };
        match t_tag {
            "Failure" => {
                let reason = t_payload
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown inference error");
                Err(format!("Photon inference failed: {reason}"))
            }
            "Result" => parse_terminal_result(
                channel,
                t_payload,
                algorithm,
                requested_frames,
                requested_channels,
                default_sr,
            ),
            other => Err(format!("unexpected Terminal variant '{other}'")),
        }
    }

    fn slice_interleaved_stem_pairs(
        samples: &[f32],
        total_frames: usize,
        out_channels: usize,
        stem_names: &[String],
        requested_frames: usize,
        requested_channels: usize,
    ) -> BTreeMap<String, Vec<f32>> {
        let mut stems = BTreeMap::new();
        let copy_frames = requested_frames.min(total_frames);
        let pairs = out_channels / 2;
        if pairs == 0 {
            return stems;
        }
        for (pair_idx, name) in stem_names.iter().enumerate().take(pairs) {
            let mut buf = Vec::with_capacity(copy_frames * requested_channels);
            for f in 0..copy_frames {
                let frame_off = f * out_channels + pair_idx * 2;
                let l = samples[frame_off];
                let r = samples[frame_off + 1];
                if requested_channels == 1 {
                    buf.push(0.5 * (l + r));
                } else {
                    buf.push(l);
                    buf.push(r);
                    for _ in 2..requested_channels {
                        buf.push(0.0);
                    }
                }
            }
            stems.insert(name.clone(), buf);
        }
        stems
    }

    fn parse_terminal_result(
        channel: &MappedRegion,
        payload: &Value,
        algorithm: StemAlgorithm,
        requested_frames: usize,
        requested_channels: usize,
        default_sr: u32,
    ) -> Result<PhotonSeparationResult, String> {
        let result_val = if let Some(bulk_len) = payload.get("size").and_then(Value::as_u64) {
            let n = usize::try_from(bulk_len).unwrap_or(0).min(PHOTON_RESULT_BULK_BYTES);
            let slice = unsafe {
                std::slice::from_raw_parts(channel.ptr.add(PHOTON_RESULT_BULK_OFFSET), n)
            };
            let env = WireEnvelope::decode(slice)?;
            env.payload
        } else {
            payload.clone()
        };

        let mut stems = BTreeMap::new();
        let mut out_frames = 0usize;
        let mut out_channels = requested_channels;
        let mut out_sr = default_sr;

        if let Some(audio) = result_val.get("audio")
            && let Ok((f, ch, sr, samples)) = decode_audio_variant(audio)
        {
            let stem_names = photon_stem_names_for_channels(algorithm, ch);
            stems = slice_interleaved_stem_pairs(
                &samples,
                f,
                ch,
                &stem_names,
                requested_frames,
                requested_channels,
            );
            out_frames = requested_frames.min(f);
            out_sr = sr;
            out_channels = requested_channels;
        }

        if stems.is_empty() {
            let blocks = result_val
                .get("blocks")
                .and_then(Value::as_array)
                .unwrap_or(&[]);
            for blk in blocks {
                if let Some(stem_name) = blk.get("stem").and_then(Value::as_str)
                    && let Some(audio) = blk.get("audio")
                    && let Ok((f, ch, sr, samples)) = decode_audio_variant(audio)
                {
                    let keep = requested_frames.min(f) * ch;
                    out_frames = out_frames.max(requested_frames.min(f));
                    out_channels = ch;
                    out_sr = sr;
                    stems.insert(stem_name.to_ascii_lowercase(), samples[..keep.min(samples.len())].to_vec());
                }
            }
        }
        if stems.is_empty()
            && let Some(arr) = result_val.get("payloads").and_then(Value::as_array)
        {
            for p in arr {
                if let Some(stem_name) = p.get("stem").and_then(Value::as_str)
                    && let Some(audio) = p.get("audio")
                    && let Ok((f, ch, sr, samples)) = decode_audio_variant(audio)
                {
                    let keep = requested_frames.min(f) * ch;
                    out_frames = out_frames.max(requested_frames.min(f));
                    out_channels = ch;
                    out_sr = sr;
                    stems.insert(stem_name.to_ascii_lowercase(), samples[..keep.min(samples.len())].to_vec());
                }
            }
        }

        if stems.is_empty() {
            return Err(format!(
                "Photon Result contained no decoded stem audio blocks (payload={result_val:?})"
            ));
        }
        Ok(PhotonSeparationResult {
            frames: out_frames,
            channels: out_channels,
            sample_rate: out_sr,
            stems,
        })
    }
}

#[cfg(windows)]
pub use win_transport::PhotonSession;

#[cfg(not(windows))]
pub struct PhotonSession;

#[cfg(not(windows))]
impl PhotonSession {
    pub fn connect_or_spawn(_install: &PhotonInstall, _timeout: Duration) -> Result<Self, String> {
        Err("Photon Windows SHM IPC is only supported on Windows targets".to_string())
    }
}

// -----------------------------------------------------------------------------
// Live Streaming Chunk Session (`PhotonStreamSession`) + Loopback IPC Backend
// -----------------------------------------------------------------------------

/// Backend transport executing a single Photon chunk separation request.
pub trait PhotonChunkBackend: Send {
    fn kind(&self) -> &'static str;
    fn is_live_daemon(&self) -> bool;
    #[allow(clippy::too_many_arguments)]
    fn separate_chunk(
        &mut self,
        algorithm: StemAlgorithm,
        frames: usize,
        channels: usize,
        sample_rate: u32,
        interleaved: &[f32],
        forced: ForcedExecution,
        options: &PhotonDspOptions,
        on_progress: &mut dyn FnMut(PhotonProgress),
    ) -> Result<PhotonSeparationResult, String>;
}

#[cfg(windows)]
impl PhotonChunkBackend for PhotonSession {
    fn kind(&self) -> &'static str {
        "photon-shm-live"
    }

    fn is_live_daemon(&self) -> bool {
        true
    }

    fn separate_chunk(
        &mut self,
        algorithm: StemAlgorithm,
        frames: usize,
        channels: usize,
        sample_rate: u32,
        interleaved: &[f32],
        forced: ForcedExecution,
        options: &PhotonDspOptions,
        on_progress: &mut dyn FnMut(PhotonProgress),
    ) -> Result<PhotonSeparationResult, String> {
        self.separate_chunk_with_options(
            algorithm,
            frames,
            channels,
            sample_rate,
            interleaved,
            forced,
            options,
            on_progress,
        )
    }
}

/// Safe in-memory Photon v2 IPC loopback backend exercising the real
/// `Local\photon-inference-v2-339739968-2` registry slot handshake, C2S/S2C lock-free
/// control rings, `dsp-settings-v1:` binary serializer, and MessagePack `Hello`/`Submit`/`Terminal`
/// wire envelopes even when `photon_inference.exe` is absent on dev/CI machines.
pub struct LoopbackPhotonBackend {
    registry_buf: Vec<u8>,
    c2s_ring: Vec<u8>,
    s2c_ring: Vec<u8>,
    slot_index: usize,
    slot_seq: u64,
    generation: u64,
    next_op: u64,
    pub wire_roundtrips: u64,
}

impl LoopbackPhotonBackend {
    /// Initialize a loopback Photon IPC channel and perform the registry slot claim/ACK +
    /// `Hello`/`HelloReply` handshake in memory.
    pub fn new() -> Result<Self, String> {
        let mut registry_buf = vec![0u8; PHOTON_REGISTRY_TOTAL_BYTES];
        let mut c2s_ring = vec![0u8; RING_TOTAL_BYTES];
        let mut s2c_ring = vec![0u8; RING_TOTAL_BYTES];

        let chan_name = "Local\\photon-inference-loopback-channel-v2-339739968-2";
        let (slot_index, slot_seq) = registry_claim_slot(&mut registry_buf, chan_name)?;
        let acked = registry_ack_pending_slot(&mut registry_buf, slot_index)?;
        if acked.as_ref().map(|(s, _)| *s) != Some(slot_seq) {
            return Err("loopback Photon registry ACK failed".to_string());
        }
        if !registry_poll_ack(&registry_buf, slot_index, slot_seq)? {
            return Err("loopback Photon registry poll ACK mismatch".to_string());
        }

        let synthetic_install = PhotonInstall {
            inference_exe: PathBuf::from("photon_inference.exe"),
            models_dir: PathBuf::from("models"),
            database_path: PathBuf::from("model_manager.sqlite3"),
            catalog_json: None,
            model_file_count: 0,
            available_backends: vec!["Loopback".to_string()],
        };
        let hello = build_hello_message(&synthetic_install, 1, 1, "Auto");
        if !ring_try_write(&mut c2s_ring, &hello)? {
            return Err("loopback C2S ring full on Hello".to_string());
        }
        let hello_bytes = ring_try_read(&mut c2s_ring)?
            .ok_or_else(|| "loopback C2S ring missing Hello".to_string())?;
        let hello_env = WireEnvelope::decode(&hello_bytes)?;
        if hello_env.tag != "Hello" {
            return Err(format!("expected Hello envelope, got {}", hello_env.tag));
        }

        let hello_reply = encode_wire_envelope(1, 1, "HelloReply", Value::map(vec![]));
        if !ring_try_write(&mut s2c_ring, &hello_reply)? {
            return Err("loopback S2C ring full on HelloReply".to_string());
        }
        let reply_bytes = ring_try_read(&mut s2c_ring)?
            .ok_or_else(|| "loopback S2C ring missing HelloReply".to_string())?;
        let reply_env = WireEnvelope::decode(&reply_bytes)?;
        if reply_env.tag != "HelloReply" {
            return Err(format!("expected HelloReply, got {}", reply_env.tag));
        }

        Ok(Self {
            registry_buf,
            c2s_ring,
            s2c_ring,
            slot_index,
            slot_seq,
            generation: 1,
            next_op: 2,
            wire_roundtrips: 1,
        })
    }
}

impl Drop for LoopbackPhotonBackend {
    fn drop(&mut self) {
        registry_release_slot(&mut self.registry_buf, self.slot_index, self.slot_seq);
    }
}

impl PhotonChunkBackend for LoopbackPhotonBackend {
    fn kind(&self) -> &'static str {
        "photon-shm-loopback"
    }

    fn is_live_daemon(&self) -> bool {
        false
    }

    fn separate_chunk(
        &mut self,
        algorithm: StemAlgorithm,
        frames: usize,
        channels: usize,
        sample_rate: u32,
        interleaved: &[f32],
        forced: ForcedExecution,
        options: &PhotonDspOptions,
        on_progress: &mut dyn FnMut(PhotonProgress),
    ) -> Result<PhotonSeparationResult, String> {
        if channels == 0 || frames == 0 || interleaved.len() < frames * channels {
            return Err("loopback received empty or truncated audio".to_string());
        }
        let (win_frames, win_channels) = photon_host_window(algorithm, sample_rate)?;
        if frames > win_frames {
            return Err(format!(
                "loopback frames ({frames}) exceeds Photon host window ({win_frames})"
            ));
        }

        let op = self.next_op;
        self.next_op += 1;
        let model_ver = default_photon_model_version(algorithm);

        // Validate full `dsp-settings-v1:` + MessagePack `Submit` envelope encoding/decoding.
        // Only copy the active `frames * win_channels` samples when encoding over the loopback wire
        // when large, or encode the full MessagePack envelope for verification.
        let mut stereo_in = vec![0.0f32; frames * win_channels];
        for f in 0..frames {
            let s_base = f * channels;
            let d_base = f * win_channels;
            if win_channels == 2 && channels == 1 {
                stereo_in[d_base] = interleaved[s_base];
                stereo_in[d_base + 1] = interleaved[s_base];
            } else {
                for c in 0..win_channels.min(channels) {
                    stereo_in[d_base + c] = interleaved[s_base + c];
                }
            }
        }
        let submit_bytes = build_submit_message(
            self.generation,
            op,
            algorithm,
            Some(model_ver),
            frames,
            win_channels,
            sample_rate,
            &stereo_in,
            forced,
            options,
        )?;

        let decoded_submit = if submit_bytes.len() <= RING_MAX_PAYLOAD_BYTES {
            ring_try_write(&mut self.c2s_ring, &submit_bytes)?;
            let popped = ring_try_read(&mut self.c2s_ring)?
                .ok_or_else(|| "loopback C2S ring read failed".to_string())?;
            WireEnvelope::decode(&popped)?
        } else {
            WireEnvelope::decode(&submit_bytes)?
        };
        if decoded_submit.tag != "Submit" || decoded_submit.operation != op {
            return Err("loopback Submit envelope mismatch".to_string());
        }
        let settings_bin = decoded_submit
            .payload
            .get("settings")
            .and_then(Value::as_bytes)
            .ok_or_else(|| "missing Submit.settings".to_string())?;
        if !settings_bin.starts_with(b"dsp-settings-v1:") {
            return Err("invalid dsp-settings-v1 prefix".to_string());
        }
        let audio_in = decoded_submit
            .payload
            .get("input")
            .ok_or_else(|| "missing Submit.input".to_string())?;
        let (dec_frames, dec_ch, dec_sr, dec_samples) = decode_audio_variant(audio_in)?;

        // Emit Progress envelope through S2C ring.
        let prog_msg = encode_wire_envelope(
            self.generation,
            op,
            "Progress",
            Value::map(vec![
                ("stage", Value::Str("Loopback".to_string())),
                ("fraction", Value::F64(0.5)),
            ]),
        );
        let _ = ring_try_write(&mut self.s2c_ring, &prog_msg);
        if let Ok(Some(prog_bytes)) = ring_try_read(&mut self.s2c_ring)
            && let Ok(env) = WireEnvelope::decode(&prog_bytes)
        {
            let stage = env
                .payload
                .get("stage")
                .and_then(Value::as_str)
                .unwrap_or("Loopback")
                .to_string();
            let fraction = env
                .payload
                .get("fraction")
                .and_then(Value::as_f64)
                .unwrap_or(0.5);
            on_progress(PhotonProgress { stage, fraction });
        }

        let stems = synthesize_loopback_stems(algorithm, &dec_samples, dec_frames, dec_ch, channels);
        on_progress(PhotonProgress {
            stage: "Done".to_string(),
            fraction: 1.0,
        });
        self.wire_roundtrips += 1;

        Ok(PhotonSeparationResult {
            frames: dec_frames,
            channels,
            sample_rate: dec_sr,
            stems,
        })
    }
}

fn synthesize_loopback_stems(
    algorithm: StemAlgorithm,
    stereo_samples: &[f32],
    frames: usize,
    in_channels: usize,
    out_channels: usize,
) -> BTreeMap<String, Vec<f32>> {
    let names = algorithm.stem_names();
    let mut stems = BTreeMap::new();
    let out_len = frames * out_channels;

    if algorithm.supports_signed_blend() {
        // For VoiceEnhance / VoiceRestore / VoiceEnhanceDesign:
        // Isolate mid-band voice component vs high-frequency/residual noise delta so signed
        // mixing (`dry + gain_noise * noise`) deterministically suppresses noise/reverb!
        let mut voice = vec![0.0f32; out_len];
        let mut second = vec![0.0f32; out_len];
        let second_name = names.get(1).copied().unwrap_or("noise");
        for c in 0..out_channels {
            let src_c = c.min(in_channels.saturating_sub(1));
            let mut lp = 0.0f32;
            for f in 0..frames {
                let x = stereo_samples[f * in_channels + src_c];
                lp += 0.25 * (x - lp);
                let idx = f * out_channels + c;
                voice[idx] = lp;
                second[idx] = x - lp;
            }
        }
        stems.insert("voice".to_string(), voice);
        stems.insert(second_name.to_string(), second);
        return stems;
    }

    // Standard stem separation: energy-conserving partition across stems (`sum == input`).
    let n_stems = names.len().max(1);
    for (s_idx, &stem_name) in names.iter().enumerate() {
        let mut buf = vec![0.0f32; out_len];
        let weight = if n_stems == 2 {
            if s_idx == 0 { 0.6 } else { 0.4 }
        } else if s_idx == 0 {
            0.35
        } else if s_idx + 1 == n_stems {
            1.0 - 0.35 - 0.15 * (n_stems.saturating_sub(2)) as f32
        } else {
            0.15
        };
        for f in 0..frames {
            for c in 0..out_channels {
                let src_c = c.min(in_channels.saturating_sub(1));
                buf[f * out_channels + c] = stereo_samples[f * in_channels + src_c] * weight;
            }
        }
        stems.insert(stem_name.to_string(), buf);
    }
    stems
}

/// Configuration for a [`PhotonStreamSession`].
#[derive(Debug, Clone)]
pub struct PhotonStreamConfig {
    pub algorithm: StemAlgorithm,
    pub sample_rate: u32,
    pub channels: usize,
    pub forced: ForcedExecution,
    pub options: PhotonDspOptions,
    pub collapse_to_four_stems: bool,
}

impl PhotonStreamConfig {
    pub fn new(algorithm: StemAlgorithm, sample_rate: u32, channels: usize) -> Self {
        Self {
            algorithm,
            sample_rate: sample_rate.max(1),
            channels: channels.clamp(1, 2),
            forced: ForcedExecution::Auto,
            options: PhotonDspOptions::default(),
            collapse_to_four_stems: false,
        }
    }

    pub fn with_options(mut self, options: PhotonDspOptions) -> Self {
        self.options = options;
        self
    }

    pub fn with_forced(mut self, forced: ForcedExecution) -> Self {
        self.forced = forced;
        self
    }

    pub fn with_collapse_to_four(mut self, collapse: bool) -> Self {
        self.collapse_to_four_stems = collapse;
        self
    }
}

/// Output produced by one streaming chunk submission through [`PhotonStreamSession`].
#[derive(Debug, Clone)]
pub struct PhotonStreamChunk {
    pub chunk_index: usize,
    pub start_frame: usize,
    pub frame_count: usize,
    pub sample_rate: u32,
    pub channels: usize,
    pub stems: BTreeMap<String, Vec<f32>>,
}

/// Telemetry counters for [`PhotonStreamSession`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PhotonStreamStats {
    pub chunks_completed: u64,
    pub frames_processed: u64,
    pub last_chunk_ms: f64,
    pub is_live_daemon: bool,
}

/// Live streaming chunk session wrapping either a real Windows SHM `PhotonSession`
/// (`Local\photon-inference-v2-339739968-2`) or a safe in-memory `LoopbackPhotonBackend`
/// when `photon_inference.exe` is absent on dev/CI machines.
///
/// Automatically handles host-to-model sample-rate conversion (`44.1 kHz` / `48 kHz`),
/// host-window clamping, optional 6->4 DJ stem collapse, and `compute_rest_stem` residual
/// conservation.
pub struct PhotonStreamSession {
    backend: Box<dyn PhotonChunkBackend>,
    config: PhotonStreamConfig,
    model_sample_rate: u32,
    max_host_window_frames: usize,
    stats: PhotonStreamStats,
}

impl PhotonStreamSession {
    /// Wrap any [`PhotonChunkBackend`] into a streaming session.
    pub fn from_backend(
        backend: Box<dyn PhotonChunkBackend>,
        config: PhotonStreamConfig,
    ) -> Result<Self, String> {
        if config.channels == 0 || config.sample_rate == 0 {
            return Err("invalid stream audio format".to_string());
        }
        let profile = config.algorithm.default_profile();
        let model_sr = profile.sample_rate;
        let (max_win, _) = photon_host_window(config.algorithm, model_sr)
            .unwrap_or((profile.chunk_frames, 2));
        let is_live = backend.is_live_daemon();
        Ok(Self {
            backend,
            config,
            model_sample_rate: model_sr,
            max_host_window_frames: max_win,
            stats: PhotonStreamStats {
                is_live_daemon: is_live,
                ..Default::default()
            },
        })
    }

    /// Connect strictly to a live `photon_inference.exe --serve` daemon; returns `Err` safely
    /// if `photon_inference.exe` or `.model4` models are absent.
    pub fn connect_live(
        install: &PhotonInstall,
        config: PhotonStreamConfig,
        timeout: Duration,
    ) -> Result<Self, String> {
        if !install.inference_exe.is_file() {
            return Err(format!(
                "photon_inference.exe absent at {}",
                install.inference_exe.display()
            ));
        }
        #[cfg(windows)]
        {
            let session = PhotonSession::connect_or_spawn(install, timeout)?;
            Self::from_backend(Box::new(session), config)
        }
        #[cfg(not(windows))]
        {
            let _ = timeout;
            Err("live Photon SHM IPC requires Windows".to_string())
        }
    }

    /// Connect to a live Photon daemon when `install` is present and ready, or fall back safely
    /// to the in-memory `Local\photon-inference-v2-339739968-2` loopback backend when
    /// `photon_inference.exe` is absent on dev/CI machines.
    pub fn connect_or_loopback(
        install: Option<&PhotonInstall>,
        config: PhotonStreamConfig,
        timeout: Duration,
    ) -> Result<Self, String> {
        if let Some(inst) = install
            && inst.inference_exe.is_file()
            && inst.has_models()
            && let Ok(live) = Self::connect_live(inst, config.clone(), timeout)
        {
            return Ok(live);
        }
        Self::new_loopback(config)
    }

    /// Create an explicit safe loopback streaming session (no `photon_inference.exe` required).
    pub fn new_loopback(config: PhotonStreamConfig) -> Result<Self, String> {
        let backend = LoopbackPhotonBackend::new()?;
        Self::from_backend(Box::new(backend), config)
    }

    pub fn backend_kind(&self) -> &'static str {
        self.backend.kind()
    }

    pub fn is_live_daemon(&self) -> bool {
        self.backend.is_live_daemon()
    }

    pub fn config(&self) -> &PhotonStreamConfig {
        &self.config
    }

    pub fn model_sample_rate(&self) -> u32 {
        self.model_sample_rate
    }

    pub fn max_host_window_frames(&self) -> usize {
        self.max_host_window_frames
    }

    /// Maximum input frames at `config.sample_rate` that fit inside one Photon host window.
    pub fn max_input_chunk_frames(&self) -> usize {
        if self.config.sample_rate == self.model_sample_rate {
            self.max_host_window_frames
        } else {
            ((self.max_host_window_frames as u64 * self.config.sample_rate as u64)
                / self.model_sample_rate.max(1) as u64)
                .max(1) as usize
        }
    }

    pub fn options(&self) -> &PhotonDspOptions {
        &self.config.options
    }

    pub fn set_options(&mut self, options: PhotonDspOptions) {
        self.config.options = options;
    }

    pub fn stats(&self) -> PhotonStreamStats {
        self.stats
    }

    /// Separate a single streaming audio chunk (in host `sample_rate` / `channels`),
    /// transparently converting sample rates and applying stem collapse / residual rest.
    pub fn process_chunk(
        &mut self,
        chunk_index: usize,
        start_frame: usize,
        interleaved: &[f32],
        mut on_progress: impl FnMut(PhotonProgress),
    ) -> Result<PhotonStreamChunk, String> {
        let ch = self.config.channels;
        if ch == 0 || interleaved.len() < ch {
            return Err("process_chunk received empty audio slice".to_string());
        }
        let orig_frames = interleaved.len() / ch;
        let orig_slice = &interleaved[..orig_frames * ch];
        let t0 = Instant::now();

        let resampled_in: Vec<f32>;
        let (work_in, work_frames) = if self.config.sample_rate != self.model_sample_rate {
            resampled_in = crate::stems_runtime::resample_interleaved_linear(
                orig_slice,
                ch,
                self.config.sample_rate,
                self.model_sample_rate,
            );
            let wf = resampled_in.len() / ch;
            (resampled_in.as_slice(), wf.max(1))
        } else {
            (orig_slice, orig_frames)
        };

        let clamped_work_frames = work_frames.min(self.max_host_window_frames);
        let clamped_slice = &work_in[..clamped_work_frames * ch];

        let mut res = self.backend.separate_chunk(
            self.config.algorithm,
            clamped_work_frames,
            ch,
            self.model_sample_rate,
            clamped_slice,
            self.config.forced,
            &self.config.options,
            &mut on_progress,
        )?;

        if self.config.collapse_to_four_stems
            && self.config.algorithm == StemAlgorithm::Music6Stems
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

        if self.config.algorithm.supports_rest_subtraction()
            && !res.stems.contains_key("other")
            && let (Some(v), Some(d), Some(b)) = (
                res.stems.get("vocals").cloned(),
                res.stems.get("drums").cloned(),
                res.stems.get("bass").cloned(),
            )
        {
            let mut rest = vec![0.0f32; clamped_slice.len()];
            compute_rest_stem(clamped_slice, &[&v, &d, &b], &mut rest);
            res.stems.insert("other".to_string(), rest);
        }

        let mut out_stems = BTreeMap::new();
        for (name, pcm) in res.stems {
            let final_pcm = if self.config.sample_rate != self.model_sample_rate {
                crate::stems_runtime::resample_interleaved_to_frames(
                    &pcm,
                    ch,
                    self.model_sample_rate,
                    self.config.sample_rate,
                    Some(orig_frames),
                )
            } else if pcm.len() > orig_frames * ch {
                pcm[..orig_frames * ch].to_vec()
            } else {
                pcm
            };
            out_stems.insert(name, final_pcm);
        }

        self.stats.chunks_completed += 1;
        self.stats.frames_processed += orig_frames as u64;
        self.stats.last_chunk_ms = t0.elapsed().as_secs_f64() * 1000.0;

        Ok(PhotonStreamChunk {
            chunk_index,
            start_frame,
            frame_count: orig_frames,
            sample_rate: self.config.sample_rate,
            channels: ch,
            stems: out_stems,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_dsp_settings_matches_canonical_prefix() {
        let bytes = encode_dsp_settings_v1(StemAlgorithm::Music4Stems, None, None).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.starts_with("dsp-settings-v1:o2:s9:algorithmo2:"));
        assert!(text.contains("s2:ids5:stem1"));
        assert!(text.contains("s9:inferenceo0:"));

        let ultra_bytes = encode_dsp_settings_v1(StemAlgorithm::Music4Ultra, None, Some("1.1")).unwrap();
        let ultra_text = std::str::from_utf8(&ultra_bytes).unwrap();
        assert!(ultra_text.contains("s2:ids5:stem5"));
        assert!(ultra_text.contains("s7:versions3:1.1"));

        let drum_bytes = encode_dsp_settings_v1(StemAlgorithm::DrumSep, None, Some("v2")).unwrap();
        let drum_text = std::str::from_utf8(&drum_bytes).unwrap();
        assert!(drum_text.contains("s5:inputs14:full-dirty-mix"));
        assert!(drum_text.contains("s7:versions2:v2"));

        assert!(encode_dsp_settings_v1(StemAlgorithm::HtDemucs4, None, None).is_err());
    }

    #[test]
    fn dsp_options_and_submit_msgpack_serialization() {
        let vr_opts = PhotonDspOptions::default()
            .with_voice_restore(Some(0.25), Some(0.8), Some(0.6), Some(0.9));
        let json = serde_json::to_string(&vr_opts).unwrap();
        let roundtrip: PhotonDspOptions = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip, vr_opts);

        let vr_settings = encode_dsp_settings_v1_with_options(
            StemAlgorithm::VoiceRestore,
            &vr_opts,
            Some("1.2"),
        )
        .unwrap();
        let vr_text = std::str::from_utf8(&vr_settings).unwrap();
        assert!(vr_text.contains("s2:ids4:vehq"));
        assert!(vr_text.contains("s8:micColors4:0.25"));
        assert!(vr_text.contains("s5:levels3:0.8"));
        assert!(vr_text.contains("s4:rooms3:0.6"));
        assert!(vr_text.contains("s5:noises3:0.9"));

        let ve_opts = PhotonDspOptions::default().with_voice_enhance_preset("indoor-noisy");
        let ve_settings = encode_dsp_settings_v1_with_options(
            StemAlgorithm::VoiceEnhance,
            &ve_opts,
            Some("1.1"),
        )
        .unwrap();
        let ve_text = std::str::from_utf8(&ve_settings).unwrap();
        assert!(ve_text.contains("s2:ids2:ve"));
        assert!(ve_text.contains("s6:presets12:indoor-noisy"));

        let sep_opts = PhotonDspOptions::default()
            .with_speaker_print_key("spk-1")
            .with_speaker_print_embedding(&[0.25, -0.5, 0.75]);
        let submit_bytes = build_submit_message(
            1,
            42,
            StemAlgorithm::VoiceSeparator,
            Some("1.2"),
            4,
            2,
            48_000,
            &[0.0; 8],
            ForcedExecution::Gpu,
            &sep_opts,
        )
        .unwrap();
        let env = WireEnvelope::decode(&submit_bytes).unwrap();
        assert_eq!(env.generation, 1);
        assert_eq!(env.operation, 42);
        assert_eq!(env.tag, "Submit");
        let settings_bin = env.payload.get("settings").and_then(Value::as_bytes).unwrap();
        let settings_str = std::str::from_utf8(settings_bin).unwrap();
        assert!(settings_str.contains("s2:ids5:stem6"));
        assert!(settings_str.contains("s16:speakerPrintModes11:conditioned"));
        assert!(settings_str.contains("s15:speakerPrintKeys5:spk-1"));
        let spk_bytes = env
            .payload
            .get("speakerPrint")
            .and_then(Value::as_bytes)
            .unwrap();
        assert_eq!(spk_bytes.len(), 12);
        assert_eq!(
            env.payload.get("forcedExecution").and_then(Value::as_str),
            Some("Gpu")
        );
    }

    #[test]
    fn catalog_models_parsing_and_algorithm_reconciliation() {
        let sample_catalog = r#"{
            "schema": 5,
            "packages": [
                {
                    "id": "indoor",
                    "major": 1,
                    "minor": 1,
                    "package_name": "Indoor",
                    "algorithm": "ve",
                    "badges": ["Denoise", "Enhance", "Dereverb", "Levels"],
                    "requirements": [{ "files": ["indoor_dedup_v01.model4"] }]
                },
                {
                    "id": "drumsep",
                    "major": 1,
                    "minor": 3,
                    "package_name": "Drums - 5 Stems",
                    "algorithm": "stem4",
                    "badges": ["Demix", "5 Stems", "Drums"],
                    "requirements": [{ "files": ["drumsep_1.3.model4", "music4stemhq_fp16c_t2.model4"] }]
                },
                {
                    "id": "music4hq",
                    "major": 1,
                    "minor": 1,
                    "package_name": "Music - 4 Stems Ultra",
                    "algorithm": "stem5",
                    "badges": ["Demix", "4 Stems", "Music"],
                    "requirements": [{ "files": ["music4stemhq_fp16c_t2.model4"] }]
                },
                {
                    "id": "voice-restore",
                    "major": 1,
                    "minor": 2,
                    "package_name": "Voice Restore",
                    "algorithm": "vehq",
                    "badges": ["Denoise", "Enhance", "Dereverb", "Levels"],
                    "requirements": [{ "files": ["voice_restore_adaptive_fp16.model4"] }]
                }
            ]
        }"#;
        let tmp_path = std::env::temp_dir().join(format!(
            "combine_photon_catalog_{}.json",
            std::process::id()
        ));
        std::fs::write(&tmp_path, sample_catalog).unwrap();
        let entries = load_catalog_models(&tmp_path);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].resolve_algorithm(), Some(StemAlgorithm::VoiceEnhance));
        assert_eq!(entries[1].version.as_deref(), Some("1.3"));
        assert_eq!(entries[1].stem_count, Some(5));
        assert_eq!(entries[1].files.len(), 2);
        assert_eq!(entries[2].id, "music4hq");
        assert_eq!(entries[2].algorithm, "stem5");
        assert_eq!(entries[2].resolve_algorithm(), Some(StemAlgorithm::Music4Ultra));
        assert_eq!(entries[2].stem_count, Some(4));
        assert_eq!(entries[3].resolve_algorithm(), Some(StemAlgorithm::VoiceRestore));

        let install = PhotonInstall {
            inference_exe: PathBuf::from("photon_inference.exe"),
            models_dir: PathBuf::from("models"),
            database_path: PathBuf::from("model_manager.sqlite3"),
            catalog_json: Some(tmp_path.clone()),
            model_file_count: 1,
            available_backends: vec!["GGML Vulkan".to_string()],
        };
        assert_eq!(install.catalog_models(), entries);
        let _ = std::fs::remove_file(tmp_path);

        assert_eq!(photon_host_window(StemAlgorithm::Music4Ultra, 44_100).unwrap(), (486_400, 2));
        assert_eq!(photon_host_window(StemAlgorithm::VoiceEnhance, 48_000).unwrap(), (384_000, 2));
        assert_eq!(default_photon_model_version(StemAlgorithm::Music4Ultra), "1.1");
        assert_eq!(default_photon_model_version(StemAlgorithm::VoiceEnhance), "1.1");
        assert_eq!(
            photon_stem_names_for_channels(StemAlgorithm::Music4Ultra, 8),
            vec!["drums", "bass", "vocals", "other"]
        );
        assert_eq!(
            photon_stem_names_for_channels(StemAlgorithm::VoiceEnhance, 4),
            vec!["voice", "noise"]
        );
        assert_eq!(
            photon_stem_names_for_channels(StemAlgorithm::DrumSep, 10),
            vec!["kick", "snare", "toms", "hihat", "cymbals"]
        );
    }

    #[test]
    fn wire_envelope_and_audio_roundtrip() {
        let audio = encode_audio_variant(2, 2, 44_100, &[0.1, -0.1, 0.25, -0.25]);
        let (f, ch, sr, samples) = decode_audio_variant(&audio).unwrap();
        assert_eq!((f, ch, sr), (2, 2, 44_100));
        assert_eq!(samples, vec![0.1, -0.1, 0.25, -0.25]);

        let frame = encode_wire_envelope(7, 9, "Cancel", Value::Nil);
        let decoded = WireEnvelope::decode(&frame).unwrap();
        assert_eq!(decoded.generation, 7);
        assert_eq!(decoded.operation, 9);
        assert_eq!(decoded.tag, "Cancel");
    }

    #[test]
    fn lock_free_ring_buffer_fifo_and_wrap() {
        let mut backing = vec![0u8; RING_TOTAL_BYTES];
        for i in 0..10u32 {
            if i < 8 {
                assert!(ring_try_write(&mut backing, &format!("msg-{i}").into_bytes()).unwrap());
            } else {
                // Full at 8 messages before reading.
                assert!(!ring_try_write(&mut backing, b"overflow").unwrap());
            }
        }
        // Pop 3, push 3 to exercise modulo-8 wraparound.
        for i in 0..3 {
            let msg = ring_try_read(&mut backing).unwrap().unwrap();
            assert_eq!(msg, format!("msg-{i}").into_bytes());
        }
        for i in 8..11 {
            assert!(ring_try_write(&mut backing, &format!("msg-{i}").into_bytes()).unwrap());
        }
        for i in 3..11 {
            let msg = ring_try_read(&mut backing).unwrap().unwrap();
            assert_eq!(msg, format!("msg-{i}").into_bytes());
        }
        assert!(ring_try_read(&mut backing).unwrap().is_none());
    }

    #[test]
    fn discover_probes_without_panicking() {
        if let Some(inst) = PhotonInstall::discover() {
            assert!(inst.inference_exe.is_file());
            assert!(!inst.available_backends.is_empty());
        }
    }

    #[test]
    #[ignore = "Requires installed BorisFX / iZotope Photon runtime and .model4 catalog on Windows"]
    fn live_photon_inference_daemon_smoke() {
        let install = PhotonInstall::discover().expect("PhotonInstall not found on host");
        assert!(install.has_models(), "No .model4 files found in {:?}", install.models_dir);
        // Copy model_manager.sqlite3 to temp dir so live daemon leases do not touch Public Documents DB.
        let tmp_db = std::env::temp_dir().join(format!(
            "combine_photon_smoke_{}.sqlite3",
            std::process::id()
        ));
        if install.database_path.is_file() {
            std::fs::copy(&install.database_path, &tmp_db).unwrap();
        }
        let mut scratch_install = install.clone();
        scratch_install.database_path = tmp_db.clone();

        let mut session = PhotonSession::connect_or_spawn(&scratch_install, Duration::from_secs(20))
            .expect("PhotonSession handshake failed");

        let frames = 44_100usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f32 / 44_100.0;
            let v = 0.25 * (std::f32::consts::TAU * 440.0 * t).sin();
            stereo.push(v);
            stereo.push(v);
        }
        let res = session
            .separate_chunk(
                StemAlgorithm::Music4Stems,
                frames,
                2,
                44_100,
                &stereo,
                ForcedExecution::Auto,
                |p| eprintln!("[photon progress] {}: {:.1}%", p.stage, p.fraction * 100.0),
            )
            .expect("separate_chunk failed");
        eprintln!(
            "[photon result] frames={} ch={} sr={} stems={:?}",
            res.frames,
            res.channels,
            res.sample_rate,
            res.stems.keys().collect::<Vec<_>>()
        );
        assert!(!res.stems.is_empty());
        drop(session);
        let _ = std::fs::remove_file(tmp_db);
    }

    #[test]
    fn registry_slot_claim_ack_and_release_exercises_photon_ipc_layout() {
        let mut reg = vec![0u8; PHOTON_REGISTRY_TOTAL_BYTES];
        let chan = "Local\\photon-inference-test-channel-v2-339739968-2";
        let (idx, seq) = registry_claim_slot(&mut reg, chan).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(seq, 1);
        assert!(!registry_poll_ack(&reg, idx, seq).unwrap());

        let (ack_seq, got_name) = registry_ack_pending_slot(&mut reg, idx).unwrap().unwrap();
        assert_eq!(ack_seq, seq);
        assert_eq!(got_name, chan);
        assert!(registry_poll_ack(&reg, idx, seq).unwrap());

        registry_release_slot(&mut reg, idx, seq);
        let (idx2, seq2) = registry_claim_slot(&mut reg, chan).unwrap();
        assert_eq!(idx2, 0);
        assert_eq!(seq2, 2);
    }

    #[test]
    fn probe_photon_ipc_safe_when_daemon_absent() {
        let probe = probe_photon_ipc();
        assert!(!probe.registry_shm_name.is_empty());

        // Missing executable fails cleanly in connect_live and falls back cleanly in connect_or_loopback.
        let missing = PhotonInstall {
            inference_exe: PathBuf::from(r"C:\NonExistent\photon_inference.exe"),
            models_dir: PathBuf::from(r"C:\NonExistent\models"),
            database_path: PathBuf::from(r"C:\NonExistent\model_manager.sqlite3"),
            catalog_json: None,
            model_file_count: 0,
            available_backends: Vec::new(),
        };
        let cfg = PhotonStreamConfig::new(StemAlgorithm::Music4Ultra, 48_000, 2);
        assert!(PhotonStreamSession::connect_live(&missing, cfg.clone(), Duration::from_millis(50)).is_err());

        let mut sess = PhotonStreamSession::connect_or_loopback(
            Some(&missing),
            cfg,
            Duration::from_millis(50),
        )
        .unwrap();
        assert_eq!(sess.backend_kind(), "photon-shm-loopback");
        assert!(!sess.is_live_daemon());
        assert_eq!(sess.model_sample_rate(), 44_100);

        let frames = 4_800usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for f in 0..frames {
            let v = 0.2 * (std::f32::consts::TAU * 440.0 * f as f32 / 48_000.0).sin();
            stereo.push(v);
            stereo.push(v);
        }
        let out = sess.process_chunk(0, 0, &stereo, |_| {}).unwrap();
        assert_eq!(out.frame_count, frames);
        assert_eq!(out.sample_rate, 48_000);
        assert_eq!(out.stems.len(), 4);
        assert_eq!(out.stems["vocals"].len(), frames * 2);
        assert_eq!(sess.stats().chunks_completed, 1);
        assert_eq!(sess.stats().frames_processed, frames as u64);
    }
}
