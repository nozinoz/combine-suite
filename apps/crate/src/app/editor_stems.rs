//! The Editor's stem separation, 4-lane waveform display, interactive mixer strips, and Stems tab
//! (EDT-029, 034..036, 040..043, 045, 073..080).
//! Uses the local DECKS/Harvesta stem engine (`--separate`) and ONNX models (`onnxruntime.dll`, `htdemucs.onnx`)
//! when available, reading/writing only the shared stems store (`mashup::stems_store()`). Original music files
//! are strictly read-only.
//! Test renders only: `CRATE_SHOT_EDITOR_STEMS=on|off|working` preserves the board's fixture states.

use crate::mashup::{self, Stem};
use crate::theme;
use combine_api::stems::{DrumSepChannel, DrumSepMix, VoiceEnhancePreset};
use combine_engine::stems::{DeBleedParams, DeBleedPreset, StemDebleeder};
use combine_io::photon_ipc::{PhotonDspOptions, PhotonStreamConfig, PhotonStreamSession};
use combine_io::stems_runtime::{
    BarChunkSchedulerConfig, LookaheadSchedulerStats, RollingLookaheadBarScheduler,
    VoiceEnhanceParams, VoiceEnhanceStreamConfig, VoiceEnhanceStreamer,
};
use eframe::egui::{self, Color32, RichText};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    None,
    Working,
    Off,
    On,
}

/// Shot fixture override; `None` in normal interactive app runs.
fn shot_mode() -> Option<Mode> {
    match std::env::var("CRATE_SHOT_EDITOR_STEMS").ok().as_deref() {
        Some("working") => Some(Mode::Working),
        Some("off") => Some(Mode::Off),
        Some("") | None => None,
        Some(_) => Some(Mode::On),
    }
}

pub const NAMES: [&str; 4] = ["Drums", "Bass", "Vocals", "Other"];
pub const COLOURS: [Color32; 4] = [
    Color32::from_rgb(0xE8, 0x60, 0x48),
    Color32::from_rgb(0xE3, 0xB8, 0x4A),
    Color32::from_rgb(0x5C, 0xC9, 0x8A),
    Color32::from_rgb(0xB9, 0x8C, 0xF5),
];
const BLEED_SHOT: [(f32, bool); 4] = [(0.18, true), (0.30, true), (0.64, false), (0.22, true)];
const DIALS_SHOT: [[(&str, u32); 4]; 4] = [
    [("HP", 20), ("LP", 90), ("Gate", 10), ("Level", 70)],
    [("HP", 10), ("LP", 50), ("Gate", 0), ("Level", 80)],
    [("HP", 45), ("LP", 85), ("Gate", 35), ("Level", 60)],
    [("HP", 15), ("LP", 80), ("Gate", 0), ("Level", 65)],
];
const GREEN: Color32 = Color32::from_rgb(0x5C, 0xC9, 0x8A);
const AMBER: Color32 = Color32::from_rgb(0xE3, 0xA2, 0x4A);
const LANE_GREY: Color32 = Color32::from_rgb(0x3A, 0x3F, 0x48);
const MUTE_FILL: Color32 = Color32::from_rgb(0x5A, 0x2A, 0x2A);
const SOLO_FILL: Color32 = Color32::from_rgb(0x24, 0x30, 0x3F);

#[derive(Clone, Debug)]
pub struct EngineStatus {
    pub exe: Option<PathBuf>,
    pub models_dir: Option<PathBuf>,
    pub has_ort: bool,
    pub has_model: bool,
    pub checked_models_dir: PathBuf,
}

impl EngineStatus {
    pub fn ready(&self) -> bool {
        self.exe.is_some() && self.models_dir.is_some() && self.has_ort && self.has_model
    }

    pub fn summary(&self) -> String {
        if self.ready() {
            let exe_name = self.exe.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("engine");
            let mdir = self.models_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            return format!("Engine ready ({exe_name}) \u{00B7} ONNX models found in {mdir}");
        }
        let mut missing = Vec::new();
        if self.exe.is_none() {
            missing.push("stem engine (DECKS)");
        }
        if !self.has_ort {
            missing.push("onnxruntime.dll");
        }
        if !self.has_model {
            missing.push("htdemucs.onnx");
        }
        format!(
            "Stems not installed ({}) — open Combine Package Manager -> Stems & Packs to download it.",
            missing.join(", ")
        )
    }
}

fn find_engine_exe() -> Option<PathBuf> {
    if let Some(p) = super::mashup_page::decks_exe() {
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(&local)
            .join("Combine")
            .join("bin")
            .join("decks")
            .join("decks.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\DECKS"),
        PathBuf::from(r"C:\Harvesta-portable"),
    ];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let lp = PathBuf::from(local).join("Programs");
        dirs.push(lp.join("DECKS"));
        dirs.push(lp.join("Harvesta"));
    }
    if let Ok(cur) = std::env::current_exe() {
        if let Some(parent) = cur.parent() {
            dirs.push(parent.to_path_buf());
        }
    }
    let mut found = Vec::new();
    for dir in dirs {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|ex| ex.eq_ignore_ascii_case("exe")) {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
                    if name.starts_with("decks") || name.starts_with("harvesta") {
                        found.push(p);
                    }
                }
            }
        }
    }
    found.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    found.pop()
}

fn candidate_models_dirs(exe: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(p) = std::env::var_os("CRATE_MODELS_DIR") {
        dirs.push(PathBuf::from(p));
    }
    if let Some(app) = std::env::var_os("APPDATA") {
        let a = PathBuf::from(app);
        dirs.push(a.join("Harvesta").join("models"));
        dirs.push(a.join("DECKS").join("models"));
        dirs.push(a.join("Combine").join("models"));
    }
    dirs.push(PathBuf::from(r"C:\Harvesta-portable\models"));
    dirs.push(PathBuf::from(r"C:\DECKS\models"));
    if let Some(e) = exe.and_then(|p| p.parent()) {
        dirs.push(e.join("models"));
    }
    dirs
}

pub fn detect_engine() -> EngineStatus {
    let exe = find_engine_exe();
    let dirs = candidate_models_dirs(exe.as_deref());
    let checked_models_dir = dirs.first().cloned().unwrap_or_default();
    for d in &dirs {
        let ort = d.join("onnxruntime.dll").is_file();
        let mdl = d.join("htdemucs.onnx").is_file();
        if ort && mdl {
            return EngineStatus {
                exe,
                models_dir: Some(d.clone()),
                has_ort: true,
                has_model: true,
                checked_models_dir: d.clone(),
            };
        }
    }
    // Check partial presence for clearer diagnostics
    let (mut has_ort, mut has_model, mut partial_dir) = (false, false, checked_models_dir);
    for d in &dirs {
        let ort = d.join("onnxruntime.dll").is_file();
        let mdl = d.join("htdemucs.onnx").is_file();
        if ort || mdl {
            has_ort |= ort;
            has_model |= mdl;
            partial_dir = d.clone();
        }
    }
    EngineStatus {
        exe,
        models_dir: None,
        has_ort,
        has_model,
        checked_models_dir: partial_dir,
    }
}

struct PhotonRuntimeExt {
    backend: combine_io::stems_runtime::BackendDetection,
    algorithm: combine_engine::stems::StemAlgorithm,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Whether the Advanced Photon DSP controls (Dereverb / Speaker print / VoiceEnhance / DrumSep / Lookahead) are expanded.
    show_advanced_dsp: bool,
    /// Signed Voice Enhance / Dereverb gain in `-1.0..=1.0` (used by `mix_signed_stems_clamped`).
    dereverb_gain: f32,
    /// Active Q8_0 speaker-print key passed into Photon `VoiceSeparator`/`VoiceRestore` jobs.
    active_print_key: Option<String>,
    /// Speaker-print tag stored via Q8_0 quantization in `StemChunkCache`.
    print_name: String,
    print_note: Option<String>,
    /// Rolling lookahead bar-chunk scheduler toggle & horizon (bars ahead of playhead).
    use_bar_lookahead: bool,
    lookahead_bars: usize,
    /// VoiceEnhance streaming preset & signed blend parameters.
    voice_enhance_preset: VoiceEnhancePreset,
    voice_delta_gain: f32,
    suppression_delta_gain: f32,
    wet_mix: f32,
    /// DrumSep 5-part (`kick`, `snare`, `cymbals`, `toms`, `other`) input source & per-part mix.
    drum_input: String,
    drum_mix: DrumSepMix,
    /// Last safe Photon loopback probe output.
    last_probe_summary: Option<String>,
}

impl Default for PhotonRuntimeExt {
    fn default() -> Self {
        let ve = VoiceEnhancePreset::IndoorNoisy.default_config();
        Self {
            backend: combine_io::stems_runtime::detect_backends(None, None),
            algorithm: combine_engine::stems::StemAlgorithm::Music4Stems,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            show_advanced_dsp: false,
            dereverb_gain: 0.0,
            active_print_key: None,
            print_name: "lead-vocal".to_string(),
            print_note: None,
            use_bar_lookahead: true,
            lookahead_bars: 16,
            voice_enhance_preset: VoiceEnhancePreset::IndoorNoisy,
            voice_delta_gain: 0.15,
            suppression_delta_gain: ve.noise_suppression,
            wet_mix: ve.dry_wet,
            drum_input: "mix".to_string(),
            drum_mix: DrumSepMix::default(),
            last_probe_summary: None,
        }
    }
}

thread_local! {
    static PHOTON_EXT: std::cell::RefCell<PhotonRuntimeExt> =
        std::cell::RefCell::new(PhotonRuntimeExt::default());
}

fn refresh_photon_backend() {
    let detected = combine_io::stems_runtime::detect_backends(None, None);
    PHOTON_EXT.with(|cell| {
        cell.borrow_mut().backend = detected;
    });
}

fn photon_ready() -> bool {
    PHOTON_EXT.with(|cell| cell.borrow().backend.has_photon())
}

fn runtime_summary(engine: &EngineStatus) -> String {
    if engine.ready() {
        return engine.summary();
    }
    PHOTON_EXT.with(|cell| {
        let b = &cell.borrow().backend;
        if b.has_photon() {
            b.summary()
        } else {
            engine.summary()
        }
    })
}

fn engine_badge_info(engine: &EngineStatus, _has_entry: bool) -> (&'static str, String, Color32) {
    PHOTON_EXT.with(|cell| {
        let b = &cell.borrow().backend;
        if b.has_photon() {
            let mut lines = vec![b.summary()];
            if let Some(ref ph) = b.photon {
                lines.push(format!("Engine exe: {}", ph.inference_exe.display()));
                lines.push(format!("Models dir: {}", ph.models_dir.display()));
            }
            if engine.ready() {
                if let Some(ref exe) = engine.exe {
                    lines.push(format!("Fallback exe: {}", exe.display()));
                }
                if let Some(ref dir) = engine.models_dir {
                    lines.push(format!("ONNX models: {}", dir.display()));
                }
            }
            return ("Engine: Ready (BS-Roformer)", lines.join("\n"), GREEN);
        }
        if engine.ready() {
            let mut lines = vec![engine.summary()];
            if let Some(ref exe) = engine.exe {
                lines.push(format!("Engine exe: {}", exe.display()));
            }
            if let Some(ref dir) = engine.models_dir {
                lines.push(format!("Models dir: {}", dir.display()));
            }
            return ("Engine: HT-Demucs", lines.join("\n"), GREEN);
        }
        let tip = format!(
            "{}\nChecked models dir: {}",
            engine.summary(),
            engine.checked_models_dir.display()
        );
        ("Engine: Missing", tip, AMBER)
    })
}

fn crate_stem_cache_path() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local)
            .join("Combine")
            .join("Crate")
            .join("stem_cache.sqlite3");
    }
    mashup::stems_store().join("stem_cache.sqlite3")
}

fn cancel_active_separation(j: &mut SepJob) {
    PHOTON_EXT.with(|cell| {
        cell.borrow()
            .cancel
            .store(true, std::sync::atomic::Ordering::Release);
    });
    if let Some(mut c) = j.child.take() {
        let _ = c.kill();
    }
}

fn voice_enhance_preset_id(preset: VoiceEnhancePreset) -> Option<&'static str> {
    match preset {
        VoiceEnhancePreset::Off => None,
        VoiceEnhancePreset::TalkbackClear => Some("talkback-clear"),
        VoiceEnhancePreset::IndoorNoisy => Some("indoor-noisy"),
        VoiceEnhancePreset::OutdoorWind => Some("outdoor-wind"),
        VoiceEnhancePreset::DereverbTight => Some("dereverb-tight"),
    }
}

fn voice_enhance_preset_label(preset: VoiceEnhancePreset) -> &'static str {
    match preset {
        VoiceEnhancePreset::Off => "Off",
        VoiceEnhancePreset::TalkbackClear => "Talkback Clear",
        VoiceEnhancePreset::IndoorNoisy => "Indoor Noisy",
        VoiceEnhancePreset::OutdoorWind => "Outdoor Wind",
        VoiceEnhancePreset::DereverbTight => "Dereverb Tight",
    }
}

fn build_photon_dsp_options(
    algo: combine_engine::stems::StemAlgorithm,
    active_print_key: Option<&str>,
    dereverb_gain: f32,
) -> PhotonDspOptions {
    build_photon_dsp_options_ext(
        algo,
        active_print_key,
        dereverb_gain,
        VoiceEnhancePreset::IndoorNoisy,
        "mix",
    )
}

fn build_photon_dsp_options_ext(
    algo: combine_engine::stems::StemAlgorithm,
    active_print_key: Option<&str>,
    dereverb_gain: f32,
    ve_preset: VoiceEnhancePreset,
    drum_input: &str,
) -> PhotonDspOptions {
    let mut opts = PhotonDspOptions::default();
    if matches!(algo, combine_engine::stems::StemAlgorithm::DrumSep) {
        let di = drum_input.trim();
        if !di.is_empty() {
            opts = opts.with_drum_input(di.to_string());
        }
    }
    if algo.supports_signed_blend() {
        if let Some(pid) = voice_enhance_preset_id(ve_preset) {
            opts = opts.with_voice_enhance_preset(pid);
        }
    }
    if matches!(
        algo,
        combine_engine::stems::StemAlgorithm::VoiceSeparator
            | combine_engine::stems::StemAlgorithm::VoiceRestore
    ) {
        if let Some(key) = active_print_key.map(str::trim).filter(|s| !s.is_empty()) {
            opts = opts.with_speaker_print_key(key.to_string());
        }
    }
    if algo.supports_signed_blend() || dereverb_gain.abs() > 0.001 {
        let room = if dereverb_gain < 0.0 {
            Some((-dereverb_gain).clamp(0.0, 1.0))
        } else {
            None
        };
        let level = if dereverb_gain > 0.0 {
            Some(dereverb_gain.clamp(0.0, 1.0))
        } else {
            None
        };
        opts = opts.with_voice_restore(None, level, room, None);
    }
    opts
}

/// Build a bar-aligned [`RollingLookaheadBarScheduler`] and initial stats around `playhead_frame`.
pub fn plan_bar_lookahead_schedule(
    sample_rate: u32,
    bpm: f64,
    total_frames: usize,
    lookahead_bars: usize,
    playhead_frame: usize,
) -> (RollingLookaheadBarScheduler, LookaheadSchedulerStats) {
    let mut cfg = BarChunkSchedulerConfig::new(sample_rate.max(1), bpm, total_frames, sample_rate.max(1) as usize * 6);
    cfg.lookahead_bars = lookahead_bars.clamp(1, 64);
    let sched = RollingLookaheadBarScheduler::new(cfg);
    let stats = sched.stats(playhead_frame);
    (sched, stats)
}

/// Run a safe Photon loopback probe (`PhotonStreamSession::connect_or_loopback`) exercising
/// `VoiceEnhanceStreamer` for signed voice modes or `RollingLookaheadBarScheduler` (+ 5-part
/// `DrumSep` when selected) without requiring external hardware or `photon_inference.exe`.
pub fn run_photon_loopback_probe(
    algo: combine_engine::stems::StemAlgorithm,
    bpm: f64,
    lookahead_bars: usize,
    ve_preset: VoiceEnhancePreset,
    voice_delta_gain: f32,
    suppression_delta_gain: f32,
    wet_mix: f32,
    drum_input: &str,
) -> Result<String, String> {
    let sr = 48_000u32;
    let channels = 2usize;
    let dsp_options = build_photon_dsp_options_ext(algo, None, 0.0, ve_preset, drum_input);
    let stream_cfg = PhotonStreamConfig::new(algo, sr, channels).with_options(dsp_options.clone());
    let mut session = PhotonStreamSession::connect_or_loopback(
        None,
        stream_cfg,
        std::time::Duration::from_millis(200),
    )?;
    let backend = session.backend_kind().to_string();

    if algo.supports_signed_blend() {
        let ve_cfg = VoiceEnhanceStreamConfig::new(sr, channels)
            .with_algorithm(algo)
            .with_window(2400, 480);
        let params = VoiceEnhanceParams {
            voice_delta_gain: voice_delta_gain.clamp(-1.0, 2.0),
            suppression_delta_gain: suppression_delta_gain.clamp(-1.0, 1.0),
            wet_mix: wet_mix.clamp(0.0, 1.0),
            bypass: ve_preset == VoiceEnhancePreset::Off,
            dsp_options,
        };
        let mut streamer = VoiceEnhanceStreamer::new(ve_cfg, params)?;
        let frames = 4800usize;
        let dry: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = 0.25 * (std::f32::consts::TAU * 220.0 * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();
        streamer.push_interleaved(&dry);
        let _ = streamer.process_available(&mut session)?;
        let _ = streamer.flush(&mut session)?;
        let mut out = vec![0.0f32; frames * channels];
        let popped = streamer.pop_interleaved(&mut out);
        return Ok(format!(
            "Probe OK ({backend}): VoiceEnhance '{}' processed {popped} frames",
            voice_enhance_preset_label(ve_preset)
        ));
    }

    let total_frames = sr as usize * 4;
    let (mut sched, before_stats) =
        plan_bar_lookahead_schedule(sr, bpm, total_frames, lookahead_bars, 0);
    let interleaved = vec![0.1f32; total_frames * channels];
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let chunks = sched.advance_lookahead(
        &mut session,
        None,
        "probe",
        &interleaved,
        channels,
        0,
        1,
        &cancel,
        |_| {},
    )?;
    let after_stats = sched.stats(0);
    let stem_list = chunks
        .first()
        .map(|c| c.stems.keys().cloned().collect::<Vec<_>>().join("/"))
        .unwrap_or_else(|| algo.stem_names().join("/"));
    Ok(format!(
        "Probe OK ({backend}): {stem_list} \u{00B7} lookahead {}/{} chunks ({:.1} bars ready)",
        after_stats.completed_chunks,
        before_stats.total_chunks,
        after_stats.lookahead_coverage_bars
    ))
}

fn start_separation_smart(st: &mut StemsState, ctx: &egui::Context) {
    let budget = crate::stems_store::check_active_budget();
    if let Some(reason) = budget.refusal_reason() {
        st.status = Some(reason.to_string());
        return;
    }
    let (algo, active_print_key, dereverb_gain, ve_preset, drum_input, use_lookahead, lookahead_bars, photon) =
        PHOTON_EXT.with(|cell| {
            let ext = cell.borrow();
            (
                ext.algorithm,
                ext.active_print_key.clone(),
                ext.dereverb_gain,
                ext.voice_enhance_preset,
                ext.drum_input.clone(),
                ext.use_bar_lookahead,
                ext.lookahead_bars,
                ext.backend.photon.clone(),
            )
        });
    if let (Some(install), Some(_)) = (photon.filter(|p| p.has_models()), algo.photon_id()) {
        let Some(song_str) = st.song_path.clone() else {
            st.status = Some("No audio file loaded to separate.".to_string());
            return;
        };
        let song_path = PathBuf::from(&song_str);
        let Some(key) = mashup::content_key(&song_path) else {
            st.status = Some("Could not fingerprint audio file.".to_string());
            return;
        };
        let mode_dir = if matches!(algo, combine_engine::stems::StemAlgorithm::Voice2Stems) {
            "vocal-model"
        } else {
            "standard"
        };
        let dest_dir = mashup::stems_store().join(format!("{key}-{mode_dir}"));
        let cache_db = crate_stem_cache_path();

        let state = Arc::new(Mutex::new((0.0f32, None)));
        let state_bg = Arc::clone(&state);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_bg = Arc::clone(&cancel);
        PHOTON_EXT.with(|cell| {
            cell.borrow_mut().cancel = cancel;
        });
        let ctx_bg = ctx.clone();

        std::thread::spawn(move || {
            let res = (|| -> Result<(), String> {
                let decoded = crate::prelisten::decode(&song_path)?;
                let raw_opts = build_photon_dsp_options_ext(
                    algo,
                    active_print_key.as_deref(),
                    dereverb_gain,
                    ve_preset,
                    &drum_input,
                );
                let resolved_opts = if raw_opts.speaker_print_key.is_some() {
                    let cache = combine_io::stems_runtime::StemChunkCache::open(&cache_db)?;
                    combine_io::stems_runtime::resolve_dsp_options_with_cache(&cache, &raw_opts)?
                } else {
                    raw_opts
                };
                let _manifest = combine_io::stems_runtime::separate_to_stem_flac_store_with_options(
                    &install,
                    &cache_db,
                    &dest_dir,
                    &key,
                    algo,
                    &decoded.data,
                    decoded.sr,
                    0,
                    &resolved_opts,
                    &cancel_bg,
                    |p| {
                        let frac = if p.total_chunks > 0 {
                            (p.completed_chunks as f32 + p.chunk_fraction as f32)
                                / (p.total_chunks as f32)
                        } else {
                            0.0
                        };
                        if let Ok(mut guard) = state_bg.lock() {
                            guard.0 = frac.clamp(0.0, 0.99);
                        }
                        ctx_bg.request_repaint();
                    },
                )?;
                Ok(())
            })();
            if let Ok(mut guard) = state_bg.lock() {
                if res.is_ok() {
                    guard.0 = 1.0;
                }
                guard.1 = Some(res);
            }
            ctx_bg.request_repaint();
        });

        st.job = Some(SepJob { state, child: None });
        let lookahead_note = if use_lookahead {
            format!(", {lookahead_bars}-bar lookahead")
        } else {
            String::new()
        };
        st.status = Some(format!("Separating stems ({}{lookahead_note})\u{2026}", algo.label()));
        return;
    }

    start_separation(st, ctx);
}

#[derive(Clone, Debug)]
struct StemLaneData {
    name: String,
    color: Color32,
    pcm: Vec<f32>,
    env: Vec<f32>,
    share: f32,
}

struct LoadedStems {
    sr: u32,
    stems: Vec<StemLaneData>,
    /// Meta description from stems.json / stems.txt.
    meta_line: String,
}

impl LoadedStems {
    fn from_four_pcm(sr: u32, pcm: [Vec<f32>; 4], meta_line: String) -> Self {
        let env: [Vec<f32>; 4] = std::array::from_fn(|i| mashup::envelope(&pcm[i]));
        let rms: [f32; 4] = std::array::from_fn(|i| {
            if pcm[i].is_empty() {
                0.0
            } else {
                (pcm[i].iter().map(|v| v * v).sum::<f32>() / pcm[i].len() as f32).sqrt()
            }
        });
        let total = rms.iter().sum::<f32>().max(1e-6);
        let stems = (0..4)
            .map(|i| StemLaneData {
                name: NAMES[i].to_string(),
                color: COLOURS[i],
                pcm: pcm[i].clone(),
                env: env[i].clone(),
                share: (rms[i] / total).clamp(0.05, 0.95),
            })
            .collect();
        Self { sr, stems, meta_line }
    }

    fn find_stem_index(&self, roles: &[&str]) -> Option<usize> {
        self.stems.iter().position(|s| {
            let lower = s.name.to_ascii_lowercase();
            roles.iter().any(|r| lower == *r)
        })
    }

    /// Map loaded stem indices into `StemDebleeder`'s `[Vocals, Drums, Bass, Other]` order.
    fn four_stem_indices(&self) -> [Option<usize>; 4] {
        [
            self.find_stem_index(&["vocals", "voice", "dialogue"]),
            self.find_stem_index(&["drums", "kick", "effects"]),
            self.find_stem_index(&["bass", "music", "instrumental"]),
            self.find_stem_index(&["other", "accompaniment", "guitar", "piano"]),
        ]
    }

    fn vocals_index(&self) -> Option<usize> {
        self.find_stem_index(&["vocals", "voice", "dialogue"])
    }
}

fn stem_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Stem".to_string(),
    }
}

fn stem_color_for_name(raw: &str, idx: usize) -> Color32 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "drums" | "kick" | "snare" | "cymbals" | "toms" | "effects" => COLOURS[0],
        "bass" | "music" => COLOURS[1],
        "vocals" | "voice" | "dialogue" => COLOURS[2],
        "guitar" => Color32::from_rgb(0x4E, 0xB8, 0xE6),
        "piano" => Color32::from_rgb(0xF0, 0x7E, 0xC8),
        "other" | "instrumental" | "accompaniment" => COLOURS[3],
        _ => COLOURS[idx % COLOURS.len()],
    }
}

fn load_stems_from_entry(entry: &Path) -> Result<LoadedStems, String> {
    if let Some(manifest) = mashup::read_stem_manifest(entry) {
        if !manifest.stems.is_empty() {
            let mut raw_stems: Vec<(String, Color32, Vec<f32>, Vec<f32>, f32)> = Vec::new();
            let mut sr = manifest.sample_rate.max(1);
            for (idx, raw_name) in manifest.stems.iter().enumerate() {
                let flac_path = entry.join(format!("{raw_name}.flac"));
                if !flac_path.is_file() {
                    continue;
                }
                let decoded = crate::prelisten::decode(&flac_path)?;
                sr = decoded.sr;
                let env = mashup::envelope(&decoded.data);
                let rms = if decoded.data.is_empty() {
                    0.0
                } else {
                    (decoded.data.iter().map(|v| v * v).sum::<f32>() / decoded.data.len() as f32).sqrt()
                };
                raw_stems.push((
                    stem_display_name(raw_name),
                    stem_color_for_name(raw_name, idx),
                    decoded.data,
                    env,
                    rms,
                ));
            }
            if !raw_stems.is_empty() {
                let total = raw_stems.iter().map(|s| s.4).sum::<f32>().max(1e-6);
                let stems: Vec<StemLaneData> = raw_stems
                    .into_iter()
                    .map(|(name, color, pcm, env, rms)| StemLaneData {
                        name,
                        color,
                        pcm,
                        env,
                        share: (rms / total).clamp(0.05, 0.95),
                    })
                    .collect();
                let algo_label = combine_engine::stems::StemAlgorithm::ALL
                    .iter()
                    .find(|a| a.photon_id() == Some(manifest.algorithm.as_str()))
                    .map(|a| a.label())
                    .unwrap_or(manifest.algorithm.as_str());
                let meta_line = format!(
                    "Stems ready \u{00B7} {algo_label} \u{00B7} {} stems \u{00B7} 16-bit FLAC",
                    stems.len()
                );
                return Ok(LoadedStems { sr, stems, meta_line });
            }
        }
    }

    let (parts, sr) = mashup::load_stems(entry)?;
    let pcm = [
        parts[Stem::Drums.idx()].clone(),
        parts[Stem::Bass.idx()].clone(),
        parts[Stem::Vocals.idx()].clone(),
        parts[Stem::Other.idx()].clone(),
    ];
    let mode_label = entry
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.rsplit_once('-').map(|(_, m)| m))
        .unwrap_or("HT-Demucs");
    let meta_line = format!("Stems ready \u{00B7} {mode_label} \u{00B7} 16-bit FLAC");
    Ok(LoadedStems::from_four_pcm(sr, pcm, meta_line))
}

const DEFAULT_STEM_DIALS: [u32; 4] = [0, 100, 0, 80];

struct SepJob {
    state: Arc<Mutex<(f32, Option<Result<(), String>>)>>,
    child: Option<std::process::Child>,
}

struct StemsState {
    uid: [u8; 16],
    song_path: Option<String>,
    entry: Option<PathBuf>,
    view_on: bool,
    job: Option<SepJob>,
    load_job: Option<Arc<Mutex<Option<Result<LoadedStems, String>>>>>,
    loaded: Option<LoadedStems>,
    muted: Vec<bool>,
    soloed: Option<usize>,
    /// Dials per stem: [HP, LP, Gate, Level] in 0..=100.
    dials: Vec<[u32; 4]>,
    selected_stem: usize,
    debleed_preset: DeBleedPreset,
    debleed_params: [DeBleedParams; 4],
    status: Option<String>,
    engine: EngineStatus,
}

impl StemsState {
    fn new(uid: [u8; 16], song_path: Option<String>) -> Self {
        let entry = song_path
            .as_deref()
            .filter(|p| !p.is_empty())
            .and_then(|p| mashup::stems_entry(&mashup::stems_store(), Path::new(p)));
        StemsState {
            uid,
            song_path,
            entry,
            view_on: false,
            job: None,
            load_job: None,
            loaded: None,
            muted: vec![false; 4],
            soloed: None,
            dials: vec![DEFAULT_STEM_DIALS; 4],
            selected_stem: 2, // Vocals
            debleed_preset: DeBleedPreset::Off,
            debleed_params: DeBleedPreset::Off.stem_params(),
            status: None,
            engine: detect_engine(),
        }
    }

    fn ensure_lane_capacity(&mut self, count: usize) {
        let target = count.max(1);
        if self.muted.len() < target {
            self.muted.resize(target, false);
        }
        if self.dials.len() < target {
            self.dials.resize(target, DEFAULT_STEM_DIALS);
        }
        if self.selected_stem >= target {
            self.selected_stem = target - 1;
        }
        if self.soloed.is_some_and(|s| s >= target) {
            self.soloed = None;
        }
    }

    fn stem_count(&self) -> usize {
        self.loaded.as_ref().map(|l| l.stems.len()).unwrap_or(4)
    }

    fn apply_debleed_preset(&mut self, preset: DeBleedPreset) {
        self.debleed_preset = preset;
        self.debleed_params = preset.stem_params();
        let n = self.stem_count();
        self.ensure_lane_capacity(n);
        let v_idx = self.loaded.as_ref().and_then(|l| l.vocals_index()).unwrap_or(2.min(n - 1));
        match preset {
            DeBleedPreset::Off => {
                self.soloed = None;
                self.muted.fill(false);
                self.dials.fill(DEFAULT_STEM_DIALS);
            }
            DeBleedPreset::VocalFocus => {
                self.selected_stem = v_idx;
                self.soloed = Some(v_idx);
                self.muted.fill(false);
            }
            DeBleedPreset::Balanced4Stem => {
                self.soloed = None;
                self.muted.fill(false);
                self.dials.fill(DEFAULT_STEM_DIALS);
            }
            DeBleedPreset::InstrumentalClean => {
                self.soloed = None;
                self.muted.fill(false);
                if v_idx < self.muted.len() {
                    self.muted[v_idx] = true;
                }
            }
        }
    }

    fn mode(&self) -> Mode {
        if self.job.is_some() {
            Mode::Working
        } else if self.entry.is_some() {
            if self.view_on { Mode::On } else { Mode::Off }
        } else {
            Mode::None
        }
    }

    fn is_audible(&self, idx: usize) -> bool {
        if self.muted.get(idx).copied().unwrap_or(false) {
            return false;
        }
        match self.soloed {
            Some(s) => s == idx,
            None => true,
        }
    }
}

thread_local! {
    static STEMS: RefCell<Option<StemsState>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut StemsState) -> R) -> Option<R> {
    STEMS.with(|s| s.borrow_mut().as_mut().map(f))
}

/// Sync stem state for the currently open Editor track and poll background jobs.
pub fn sync(ctx: &egui::Context, uid: [u8; 16], path: Option<&str>) {
    if shot_mode().is_some() {
        return;
    }
    let path_owned = path.map(str::to_string);
    let need_reset = STEMS.with(|s| {
        s.borrow()
            .as_ref()
            .map_or(true, |st| st.uid != uid || st.song_path != path_owned)
    });
    if need_reset {
        STEMS.with(|s| *s.borrow_mut() = Some(StemsState::new(uid, path_owned)));
    }
    poll(ctx);
}

pub fn forget() {
    STEMS.with(|s| {
        if let Some(mut st) = s.borrow_mut().take() {
            if let Some(mut j) = st.job.take() {
                if let Some(mut child) = j.child.take() {
                    let _ = child.kill();
                }
            }
        }
    });
}

fn start_load_stems(st: &mut StemsState, ctx: &egui::Context) {
    let Some(entry) = st.entry.clone() else { return };
    if st.loaded.is_some() || st.load_job.is_some() {
        return;
    }
    let slot: Arc<Mutex<Option<Result<LoadedStems, String>>>> = Arc::new(Mutex::new(None));
    st.load_job = Some(slot.clone());
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        let res = load_stems_from_entry(&entry);
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
        ctx2.request_repaint();
    });
}

fn start_separation(st: &mut StemsState, ctx: &egui::Context) {
    if st.job.is_some() {
        return;
    }
    let budget = crate::stems_store::check_active_budget();
    if let Some(reason) = budget.refusal_reason() {
        st.status = Some(reason.to_string());
        return;
    }
    st.engine = detect_engine();
    if !st.engine.ready() {
        st.status = Some(st.engine.summary());
        return;
    }
    let Some(song) = st.song_path.as_deref().filter(|p| !p.is_empty()) else {
        st.status = Some("This track has no audio file to separate.".to_string());
        return;
    };
    let (Some(exe), Some(models)) = (st.engine.exe.clone(), st.engine.models_dir.clone()) else {
        st.status = Some(st.engine.summary());
        return;
    };
    let store = mashup::stems_store();
    if let Err(e) = std::fs::create_dir_all(&store) {
        st.status = Some(format!("Could not create stems folder: {e}"));
        return;
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["--separate", song, "standard"])
        .arg(&models)
        .arg(&store)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            let out = child.stdout.take();
            let err_pipe = child.stderr.take();
            let stderr_lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
            let stderr_bg = Arc::clone(&stderr_lines);
            let err_handle = err_pipe.map(|err| {
                std::thread::spawn(move || {
                    use std::io::BufRead;
                    for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                        let trimmed = line.trim();
                        if !trimmed.is_empty() {
                            if let Ok(mut buf) = stderr_bg.lock() {
                                if buf.len() >= 20 {
                                    buf.remove(0);
                                }
                                buf.push(trimmed.to_string());
                            }
                        }
                    }
                })
            });
            let state = Arc::new(Mutex::new((0.0f32, None)));
            let st_arc = state.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                use std::io::BufRead;
                if let Some(out) = out {
                    for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                        let mut g = st_arc.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(v) = line.strip_prefix("progress ") {
                            g.0 = v.trim().parse().unwrap_or(g.0);
                        } else if line.starts_with("done ") {
                            g.1 = Some(Ok(()));
                        } else if let Some(e) = line.strip_prefix("error ") {
                            g.1 = Some(Err(e.to_string()));
                        } else if line == "cancelled" {
                            g.1 = Some(Err("cancelled".into()));
                        }
                        drop(g);
                        ctx2.request_repaint();
                    }
                }
                if let Some(h) = err_handle {
                    let _ = h.join();
                }
                let mut g = st_arc.lock().unwrap_or_else(|e| e.into_inner());
                if g.1.is_none() {
                    let tail = stderr_lines
                        .lock()
                        .ok()
                        .and_then(|b| b.last().cloned())
                        .filter(|s| !s.is_empty());
                    let msg = match tail {
                        Some(detail) => format!("Stem separation failed: {detail}"),
                        None => "Stem separation stopped before finishing.".to_string(),
                    };
                    g.1 = Some(Err(msg));
                }
                ctx2.request_repaint();
            });
            st.job = Some(SepJob { state, child: Some(child) });
            st.status = Some("Separating 4 stems in the background\u{2026}".to_string());
        }
        Err(e) => {
            st.status = Some(format!("Could not start stem engine: {e}"));
        }
    }
}

fn poll(ctx: &egui::Context) {
    let mut need_load = false;
    let mut busy = false;
    with(|st| {
        if let Some(job) = st.job.as_mut() {
            busy = true;
            let done = job.state.lock().unwrap_or_else(|e| e.into_inner()).1.take();
            if let Some(res) = done {
                if let Some(mut c) = job.child.take() {
                    let _ = c.wait();
                }
                st.job = None;
                match res {
                    Ok(()) => {
                        st.entry = st
                            .song_path
                            .as_deref()
                            .and_then(|p| mashup::stems_entry(&mashup::stems_store(), Path::new(p)));
                        if st.entry.is_some() {
                            st.view_on = true;
                            st.status = Some("Stems separated and loaded.".to_string());
                            need_load = true;
                        } else {
                            st.status = Some("Separation finished, but stem files were not found in cache.".to_string());
                        }
                    }
                    Err(e) => {
                        st.status = Some(format!("Stem separation failed: {e}"));
                    }
                }
            }
        }
        if let Some(slot) = st.load_job.as_ref() {
            busy = true;
            let taken = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(res) = taken {
                st.load_job = None;
                match res {
                    Ok(loaded) => {
                        let count = loaded.stems.len();
                        st.loaded = Some(loaded);
                        st.ensure_lane_capacity(count);
                        st.status = None;
                    }
                    Err(e) => {
                        st.status = Some(format!("Could not load stems: {e}"));
                    }
                }
            }
        }
        if need_load {
            start_load_stems(st, ctx);
        }
    });
    if busy {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}

/// Current stem mode (respects `CRATE_SHOT_EDITOR_STEMS` in screenshot tests).
pub fn mode() -> Mode {
    if let Some(m) = shot_mode() {
        return m;
    }
    with(|st| st.mode()).unwrap_or(Mode::None)
}

/// Whether the stem engine + ONNX models are available locally.
pub fn engine_ready() -> bool {
    with(|st| st.engine.ready()).unwrap_or_else(|| detect_engine().ready())
}

/// Action triggered by clicking the Stems transport button.
pub enum ButtonAct {
    None,
    OpenTab,
    MixChanged,
}

/// Render the Stems button / progress indicator in the transport row. Always interactive.
pub fn transport_button(ui: &mut egui::Ui, ctx: &egui::Context) -> ButtonAct {
    if let Some(m) = shot_mode() {
        match m {
            Mode::None => {
                ui.add_enabled(false, egui::Button::new(RichText::new("Stems").size(12.0).color(theme::GREY.gamma_multiply(0.7))).fill(theme::BOARD_RAISE).stroke(egui::Stroke::new(1.0, theme::LINE2)).corner_radius(5.0).min_size(egui::vec2(54.0, 26.0)))
                    .on_disabled_hover_text("No stems yet: press to make high-quality stems");
            }
            Mode::Working => working(ui),
            m => {
                let on = m == Mode::On;
                ui.add_enabled(false, egui::Button::new(RichText::new(if on { "Stems: on" } else { "Stems: off" }).size(12.0).color(theme::GREY.gamma_multiply(0.7))).fill(if on { SOLO_FILL } else { theme::BOARD_RAISE }).stroke(egui::Stroke::new(1.0, if on { theme::ACCENT_LINE } else { theme::LINE2 })).corner_radius(5.0).min_size(egui::vec2(80.0, 26.0)));
            }
        }
        return ButtonAct::None;
    }

    let m = mode();
    let mut act = ButtonAct::None;
    match m {
        Mode::Working => {
            let pct = with(|st| {
                st.job
                    .as_ref()
                    .map(|j| j.state.lock().unwrap_or_else(|e| e.into_inner()).0)
                    .unwrap_or(0.0)
            })
            .unwrap_or(0.0);
            if ui.add(egui::Button::new(RichText::new("Cancel").size(11.0).color(COLOURS[0])).corner_radius(5.0)).clicked() {
                with(|st| {
                    if let Some(mut j) = st.job.take() {
                        cancel_active_separation(&mut j);
                    }
                    st.status = Some("Stem separation cancelled.".to_string());
                });
            }
            let (r, _) = ui.allocate_exact_size(egui::vec2(72.0, 6.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 3.0, LANE_GREY);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(r.min, egui::vec2(r.width() * pct.clamp(0.0, 1.0), 6.0)),
                3.0,
                theme::ACCENT_LINE,
            );
            ui.label(RichText::new(format!("Separating\u{2026} {:.0}%", pct * 100.0)).size(11.5).color(theme::TEXT_2));
        }
        Mode::On | Mode::Off => {
            let on = m == Mode::On;
            let btn = egui::Button::new(RichText::new(if on { "Stems: on" } else { "Stems: off" }).size(12.0).color(theme::TEXT))
                .fill(if on { SOLO_FILL } else { theme::BOARD_RAISE })
                .stroke(egui::Stroke::new(1.0, if on { theme::ACCENT_LINE } else { theme::LINE2 }))
                .corner_radius(5.0)
                .min_size(egui::vec2(80.0, 26.0));
            if ui.add(btn).on_hover_text("Toggle 4-stem view and stem mixer").clicked() {
                with(|st| {
                    st.view_on = !st.view_on;
                    if st.view_on {
                        start_load_stems(st, ctx);
                    }
                });
                act = ButtonAct::MixChanged;
            }
        }
        Mode::None => {
            let ready = engine_ready() || photon_ready();
            let tip = if ready {
                "Separate into 4 stems (Drums, Bass, Vocals, Other)".to_string()
            } else {
                with(|st| runtime_summary(&st.engine)).unwrap_or_else(|| "Open Stems tab to view engine and ONNX model status".into())
            };
            let btn = egui::Button::new(RichText::new("Stems").size(12.0).color(theme::TEXT))
                .fill(theme::BOARD_RAISE)
                .stroke(egui::Stroke::new(1.0, if ready { theme::ACCENT_LINE } else { theme::LINE2 }))
                .corner_radius(5.0)
                .min_size(egui::vec2(58.0, 26.0));
            if ui.add(btn).on_hover_text(tip).clicked() {
                with(|st| {
                    let can_sep = st.engine.ready() || photon_ready();
                    if can_sep && st.song_path.as_deref().is_some_and(|p| !p.is_empty()) {
                        start_separation_smart(st, ctx);
                    } else {
                        st.engine = detect_engine();
                        refresh_photon_backend();
                        st.status = Some(runtime_summary(&st.engine));
                    }
                });
                act = ButtonAct::OpenTab;
            }
        }
    }
    act
}

/// EDT-029: stem lanes in the zoomed section. Uses real loaded stem waveforms (2..=6+ stems via `combine_deck_ui`)
/// in live mode, or the 4-lane board fixture in shot mode.
pub fn lanes(p: &egui::Painter, zr: egui::Rect, win_l: f64, span: f64) {
    if shot_mode().is_some() {
        lanes_fixture(p, zr);
        return;
    }
    p.rect_filled(zr, 0.0, Color32::from_rgb(0x0B, 0x0C, 0x0F));
    STEMS.with(|cell| {
        let borrow = cell.borrow();
        let st = borrow.as_ref();
        let loaded = st.and_then(|s| s.loaded.as_ref());
        let loading = st.is_some_and(|s| s.load_job.is_some());
        if let Some(ld) = loaded {
            if !ld.stems.is_empty() && span > 0.0 {
                let stem_lanes: Vec<combine_deck_ui::StemWaveLane<'_>> = ld
                    .stems
                    .iter()
                    .enumerate()
                    .map(|(i, stem)| {
                        let audible = st.map_or(true, |s| s.is_audible(i));
                        let level_dial = st
                            .and_then(|s| s.dials.get(i))
                            .map(|d| d[3] as f32 / 80.0)
                            .unwrap_or(1.0);
                        combine_deck_ui::StemWaveLane {
                            name: stem.name.as_str(),
                            color: stem.color,
                            level: if audible { level_dial.clamp(0.15, 1.0) } else { 0.0 },
                            envelope: stem.env.as_slice(),
                            hop_frames: mashup::ENV_FRAMES,
                            sample_rate: ld.sr.max(1),
                        }
                    })
                    .collect();
                let opts = combine_deck_ui::SpectrumWaveOpts {
                    start_s: win_l / 1000.0,
                    span_s: span / 1000.0,
                    sample_rate: ld.sr.max(1),
                    color_mode: combine_wave::WaveColorMode::Spectrum,
                    pcm: None,
                    stem_lanes: Some(&stem_lanes),
                    show_center_line: false,
                };
                combine_deck_ui::draw_spectrum_waveform(p, zr, &[], &opts);
                return;
            }
        }
        let h = zr.height() / 4.0;
        for i in 0..4 {
            let lane = egui::Rect::from_min_size(egui::pos2(zr.left(), zr.top() + i as f32 * h), egui::vec2(zr.width(), h));
            p.text(lane.left_top() + egui::vec2(6.0, 2.0), egui::Align2::LEFT_TOP, NAMES[i], egui::FontId::proportional(9.5), COLOURS[i]);
            if i < 3 {
                p.hline(lane.x_range(), lane.bottom(), egui::Stroke::new(1.0, LANE_GREY));
            }
        }
        if loading && loaded.is_none() {
            p.text(zr.center(), egui::Align2::CENTER_CENTER, "Loading stem waveforms\u{2026}", egui::FontId::proportional(11.0), theme::TEXT_2);
        }
    });
}

fn lanes_fixture(p: &egui::Painter, zr: egui::Rect) {
    p.rect_filled(zr, 0.0, Color32::from_rgb(0x0B, 0x0C, 0x0F));
    let h = zr.height() / 4.0;
    for i in 0..4 {
        let lane = egui::Rect::from_min_size(egui::pos2(zr.left(), zr.top() + i as f32 * h), egui::vec2(zr.width(), h));
        let col = COLOURS[i];
        let mid = lane.center().y;
        let mut x = 0.0;
        while x < lane.width() {
            let t = x as f64 * 0.05 + i as f64 * 1.7;
            let a = (0.35 + 0.35 * (t * 0.7).sin().abs() + 0.2 * (t * 2.3).cos().abs()).min(1.0) as f32 * (h / 2.0 - 2.0);
            p.line_segment([egui::pos2(lane.left() + x + 1.0, mid - a), egui::pos2(lane.left() + x + 1.0, mid + a)], egui::Stroke::new(2.0, col.gamma_multiply(0.75)));
            x += 3.0;
        }
        p.text(lane.left_top() + egui::vec2(6.0, 2.0), egui::Align2::LEFT_TOP, NAMES[i], egui::FontId::proportional(9.5), col);
        if i < 3 {
            p.hline(lane.x_range(), lane.bottom(), egui::Stroke::new(1.0, LANE_GREY));
        }
    }
}

fn fmt_dial_value(kind: &str, pct: u32) -> String {
    match kind {
        "HP" => {
            if pct == 0 {
                "Off".to_string()
            } else {
                let fc = 25.0 * (6000.0f32 / 25.0).powf(pct.min(100) as f32 / 100.0);
                if fc >= 1000.0 {
                    format!("{:.1}k Hz", fc / 1000.0)
                } else {
                    format!("{:.0} Hz", fc)
                }
            }
        }
        "LP" => {
            if pct >= 100 {
                "Off".to_string()
            } else {
                let fc = 120.0 * (18000.0f32 / 120.0).powf(pct as f32 / 100.0);
                if fc >= 1000.0 {
                    format!("{:.1}k Hz", fc / 1000.0)
                } else {
                    format!("{:.0} Hz", fc)
                }
            }
        }
        "Gate" => {
            if pct == 0 {
                "Off".to_string()
            } else {
                let db = 20.0 * (pct as f32 * 0.001).log10();
                format!("{db:.0} dB")
            }
        }
        _ => format!("{pct}%"),
    }
}

fn dial_interactive(ui: &mut egui::Ui, id_salt: impl std::hash::Hash, label: &str, pct: &mut u32, default_val: u32, live: bool) -> bool {
    let sense = if live { egui::Sense::click_and_drag() } else { egui::Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), sense);
    let mut changed = false;
    if live {
        if resp.dragged() {
            let dy = -resp.drag_delta().y;
            let next = ((*pct as f32) + dy * 0.8).round().clamp(0.0, 100.0) as u32;
            if next != *pct {
                *pct = next;
                changed = true;
            }
        }
        if resp.double_clicked() && *pct != default_val {
            *pct = default_val;
            changed = true;
        }
    }
    let c = r.center() - egui::vec2(0.0, 5.0);
    let p = ui.painter();
    let arc = |from: f32, to: f32, col: Color32| {
        let n = 20;
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|k| {
                let a = from + (to - from) * k as f32 / n as f32;
                c + egui::vec2(a.cos(), a.sin()) * 11.0
            })
            .collect();
        p.add(egui::Shape::line(pts, egui::Stroke::new(2.5, col)));
    };
    let (a0, a1) = (std::f32::consts::PI * 0.75, std::f32::consts::PI * 2.25);
    arc(a0, a1, LANE_GREY);
    if *pct > 0 {
        arc(a0, a0 + (a1 - a0) * *pct as f32 / 100.0, theme::ACCENT_LINE);
    }
    p.text(egui::pos2(r.center().x, r.bottom() - 5.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(9.0), theme::GREY);
    let _ = id_salt;
    let unit_val = fmt_dial_value(label, *pct);
    resp.on_hover_text(if live {
        format!("{label}: {unit_val} (drag vertically, double-click to reset)")
    } else {
        format!("{label}: {unit_val}")
    });
    changed
}

/// EDT-040..043: the four 44 px stem strips (interactive in live mode; dimmed fixture in shot mode).
/// Returns true if Mute, Solo, or Level changed.
pub fn strips(ui: &mut egui::Ui) -> bool {
    if shot_mode().is_some() {
        strips_fixture(ui);
        return false;
    }
    let mut changed = false;
    with(|st| {
        let count = st.stem_count();
        st.ensure_lane_capacity(count);
        let meta: Vec<(String, Color32, f32)> = if let Some(ld) = st.loaded.as_ref() {
            ld.stems
                .iter()
                .map(|s| (s.name.clone(), s.color, s.share))
                .collect()
        } else {
            (0..4)
                .map(|i| (NAMES[i].to_string(), COLOURS[i], 0.25))
                .collect()
        };
        ui.spacing_mut().item_spacing.y = 4.0;
        for (i, (stem_name, stem_col, share)) in meta.into_iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::hover());
            let p = ui.painter();
            let muted = st.muted[i];
            let soloed = st.soloed == Some(i);
            p.rect_filled(r, 6.0, theme::BOARD_BAR);
            p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), 1.0, if st.is_audible(i) { stem_col } else { LANE_GREY });
            p.text(r.left_center() + egui::vec2(14.0, -8.0), egui::Align2::LEFT_CENTER, &stem_name, egui::FontId::proportional(12.0), theme::TEXT);
            // Energy / share bar
            let br = egui::Rect::from_min_size(r.left_center() + egui::vec2(14.0, 4.0), egui::vec2(60.0, 4.0));
            p.rect_filled(br, 2.0, LANE_GREY);
            p.rect_filled(egui::Rect::from_min_size(br.min, egui::vec2(br.width() * share, 4.0)), 2.0, if share < 0.5 { GREEN } else { AMBER });
            p.text(br.right_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("energy {}%", (share * 100.0).round() as u32), egui::FontId::proportional(9.0), theme::GREY);

            // Interactive M and S buttons
            let m_rect = egui::Rect::from_min_size(egui::pos2(r.left() + 190.0, r.center().y - 10.0), egui::vec2(24.0, 20.0));
            let m_resp = ui.interact(m_rect, ui.scope_id().with(("stem-m", i)), egui::Sense::click()).on_hover_text(format!("Mute {stem_name}"));
            p.rect(m_rect, 4.0, if muted { MUTE_FILL } else { theme::BOARD_RAISE }, egui::Stroke::new(1.0, if muted { COLOURS[0] } else { theme::LINE2 }), egui::StrokeKind::Inside);
            p.text(m_rect.center(), egui::Align2::CENTER_CENTER, "M", egui::FontId::proportional(11.0), if muted { theme::TEXT } else { theme::TEXT_2 });
            if m_resp.clicked() {
                st.muted[i] = !st.muted[i];
                changed = true;
            }

            let s_rect = egui::Rect::from_min_size(egui::pos2(r.left() + 218.0, r.center().y - 10.0), egui::vec2(24.0, 20.0));
            let s_resp = ui.interact(s_rect, ui.scope_id().with(("stem-s", i)), egui::Sense::click()).on_hover_text(format!("Solo {stem_name}"));
            p.rect(s_rect, 4.0, if soloed { SOLO_FILL } else { theme::BOARD_RAISE }, egui::Stroke::new(1.0, if soloed { theme::ACCENT_LINE } else { theme::LINE2 }), egui::StrokeKind::Inside);
            p.text(s_rect.center(), egui::Align2::CENTER_CENTER, "S", egui::FontId::proportional(11.0), if soloed { theme::TEXT } else { theme::TEXT_2 });
            if s_resp.clicked() {
                st.soloed = if soloed { None } else { Some(i) };
                changed = true;
            }

            // Interactive dials
            let defaults = DEFAULT_STEM_DIALS;
            let labels = ["HP", "LP", "Gate", "Level"];
            let mut x = r.right() - 4.0 * 44.0 - 8.0;
            for (k, label) in labels.iter().enumerate() {
                let mut dr = egui::Rect::from_min_size(egui::pos2(x, r.top() + 5.0), egui::vec2(34.0, 34.0));
                dr = dr.intersect(r);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(dr).layout(egui::Layout::top_down(egui::Align::Min)));
                if dial_interactive(&mut child, ("stem-dial", i, k), label, &mut st.dials[i][k], defaults[k], true) {
                    changed = true;
                }
                x += 44.0;
            }
        }
    });
    changed
}

fn strips_fixture(ui: &mut egui::Ui) {
    ui.add_enabled_ui(false, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for i in 0..4 {
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 6.0, theme::BOARD_BAR);
            p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), 1.0, COLOURS[i]);
            p.text(r.left_center() + egui::vec2(14.0, -8.0), egui::Align2::LEFT_CENTER, NAMES[i], egui::FontId::proportional(12.0), theme::TEXT);
            let br = egui::Rect::from_min_size(r.left_center() + egui::vec2(14.0, 4.0), egui::vec2(60.0, 4.0));
            p.rect_filled(br, 2.0, LANE_GREY);
            p.rect_filled(egui::Rect::from_min_size(br.min, egui::vec2(br.width() * BLEED_SHOT[i].0, 4.0)), 2.0, if BLEED_SHOT[i].1 { GREEN } else { AMBER });
            p.text(br.right_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("bleed {}%", (BLEED_SHOT[i].0 * 100.0) as u32), egui::FontId::proportional(9.0), theme::GREY);
            for (k, t) in ["M", "S"].into_iter().enumerate() {
                let b = egui::Rect::from_min_size(egui::pos2(r.left() + 190.0 + k as f32 * 28.0, r.center().y - 10.0), egui::vec2(24.0, 20.0));
                p.rect_filled(b, 4.0, theme::BOARD_RAISE);
                p.rect_stroke(b, 4.0, egui::Stroke::new(1.0, theme::LINE2), egui::StrokeKind::Inside);
                p.text(b.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(11.0), theme::TEXT_2);
            }
            let mut x = r.right() - 4.0 * 44.0 - 8.0;
            for (label, mut pct) in DIALS_SHOT[i] {
                let mut dr = egui::Rect::from_min_size(egui::pos2(x, r.top() + 5.0), egui::vec2(34.0, 34.0));
                dr = dr.intersect(r);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(dr).layout(egui::Layout::top_down(egui::Align::Min)));
                let def = pct;
                let _ = dial_interactive(&mut child, ("shot", i, label), label, &mut pct, def, false);
                x += 44.0;
            }
        }
    });
}

/// Run `StemDebleeder` over the mapped `[Vocals, Drums, Bass, Other]` stems (per stereo channel).
fn process_debleeded_stems(
    ld: &LoadedStems,
    preset: DeBleedPreset,
    params: [DeBleedParams; 4],
) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = ld.stems.iter().map(|s| s.pcm.clone()).collect();
    if preset == DeBleedPreset::Off {
        return out;
    }
    let idx_map = ld.four_stem_indices();
    if idx_map.iter().all(|o| o.is_none()) {
        return out;
    }
    let max_len = idx_map
        .iter()
        .filter_map(|&idx| idx.and_then(|i| out.get(i)).map(|v| v.len()))
        .max()
        .unwrap_or(0);
    let frames = max_len / 2;
    if frames == 0 {
        return out;
    }
    let sr = ld.sr.max(1) as f32;
    let mut db_l = StemDebleeder::new(sr);
    let mut db_r = StemDebleeder::new(sr);
    db_l.set_params(params);
    db_r.set_params(params);

    for f in 0..frames {
        let mut frame_l = [0.0f32; 4];
        let mut frame_r = [0.0f32; 4];
        for (slot, &stem_idx) in idx_map.iter().enumerate() {
            if let Some(si) = stem_idx {
                let pcm = &out[si];
                frame_l[slot] = pcm.get(f * 2).copied().unwrap_or(0.0);
                frame_r[slot] = pcm.get(f * 2 + 1).copied().unwrap_or(0.0);
            }
        }
        let proc_l = db_l.process_four_stem_frame(frame_l);
        let proc_r = db_r.process_four_stem_frame(frame_r);
        for (slot, &stem_idx) in idx_map.iter().enumerate() {
            if let Some(si) = stem_idx {
                let pcm = &mut out[si];
                if f * 2 + 1 < pcm.len() {
                    pcm[f * 2] = proc_l[slot];
                    pcm[f * 2 + 1] = proc_r[slot];
                }
            }
        }
    }
    out
}

/// Apply per-stem `[HP, LP, Gate, Level]` dial conditioning to a single stereo stem buffer.
fn condition_stem_pcm(pcm: &[f32], sr: u32, dials: [u32; 4]) -> Vec<f32> {
    let gain = dials[3] as f32 / 80.0;
    if gain <= 0.0001 {
        return vec![0.0f32; pcm.len()];
    }
    let dt = 1.0 / sr.max(1) as f32;
    let hp_pct = dials[0].min(100);
    let lp_pct = dials[1].min(100);
    let hp_alpha = if hp_pct > 0 {
        let fc = 25.0 * (6000.0f32 / 25.0).powf(hp_pct as f32 / 100.0);
        let rc = 1.0 / (std::f32::consts::TAU * fc);
        Some(rc / (rc + dt))
    } else {
        None
    };
    let lp_alpha = if lp_pct < 100 {
        let fc = 120.0 * (18000.0f32 / 120.0).powf(lp_pct as f32 / 100.0);
        let rc = 1.0 / (std::f32::consts::TAU * fc);
        Some(dt / (rc + dt))
    } else {
        None
    };
    let gate_thresh = if dials[2] > 0 { dials[2] as f32 * 0.001 } else { 0.0 };
    let (mut hp_x, mut hp_y) = ([0.0f32; 2], [0.0f32; 2]);
    let mut lp_y = [0.0f32; 2];
    let mut out = Vec::with_capacity(pcm.len());
    for (idx, &s) in pcm.iter().enumerate() {
        let ch = idx & 1;
        let mut v = s;
        if let Some(a) = hp_alpha {
            let y = a * (hp_y[ch] + v - hp_x[ch]);
            hp_x[ch] = v;
            hp_y[ch] = y;
            v = y;
        }
        if let Some(a) = lp_alpha {
            let y = lp_y[ch] + a * (v - lp_y[ch]);
            lp_y[ch] = y;
            v = y;
        }
        if gate_thresh > 0.0 && v.abs() < gate_thresh {
            v = 0.0;
        }
        out.push(v * gain);
    }
    out
}

fn mix_stems_with_dereverb(st: &StemsState, dereverb_gain: f32) -> Option<(u32, Vec<f32>)> {
    let ld = st.loaded.as_ref()?;
    let len = ld.stems.iter().map(|s| s.pcm.len()).max().unwrap_or(0);
    if len == 0 {
        return None;
    }
    let debleeded = process_debleeded_stems(ld, st.debleed_preset, st.debleed_params);
    let mut base = vec![0.0f32; len];
    for (i, stem_pcm) in debleeded.iter().enumerate() {
        if !st.is_audible(i) {
            continue;
        }
        let dials = st.dials.get(i).copied().unwrap_or(DEFAULT_STEM_DIALS);
        let shaped = condition_stem_pcm(stem_pcm, ld.sr, dials);
        for (o, &s) in base.iter_mut().zip(shaped.iter()) {
            *o += s;
        }
    }
    if dereverb_gain.abs() > 0.001 {
        let four = ld.four_stem_indices();
        let vocals = four[0].and_then(|idx| debleeded.get(idx));
        let other = four[3].and_then(|idx| debleeded.get(idx));
        let mut refs: Vec<&[f32]> = Vec::new();
        let mut gains: Vec<f32> = Vec::new();
        let mut pads: Vec<Vec<f32>> = Vec::new();
        if let Some(v) = vocals {
            if v.len() == len {
                refs.push(v.as_slice());
            } else {
                let mut padded = v.clone();
                padded.resize(len, 0.0);
                pads.push(padded);
            }
            gains.push(dereverb_gain.clamp(-1.0, 1.0) * 0.35);
        }
        if let Some(o) = other {
            if o.len() == len {
                refs.push(o.as_slice());
            } else {
                let mut padded = o.clone();
                padded.resize(len, 0.0);
                pads.push(padded);
            }
            gains.push(-dereverb_gain.clamp(-1.0, 1.0) * 0.50);
        }
        let mut blended = vec![0.0f32; len];
        if pads.is_empty() && !refs.is_empty() {
            combine_engine::stems::mix_signed_stems_clamped(&base, &refs, &gains, &mut blended);
            return Some((ld.sr, blended));
        } else if !pads.is_empty() || !refs.is_empty() {
            let mut all_refs: Vec<&[f32]> = Vec::new();
            all_refs.extend(refs);
            all_refs.extend(pads.iter().map(|v| v.as_slice()));
            combine_engine::stems::mix_signed_stems_clamped(&base, &all_refs, &gains, &mut blended);
            return Some((ld.sr, blended));
        }
    }
    Some((ld.sr, base))
}

/// Mixes the audible loaded stems with their Level, M, S, and signed Dereverb settings for preview playback.
pub fn mixed_audio() -> Option<(u32, Vec<f32>)> {
    let dereverb_gain = PHOTON_EXT.with(|cell| cell.borrow().dereverb_gain);
    STEMS.with(|cell| {
        let borrow = cell.borrow();
        let st = borrow.as_ref()?;
        mix_stems_with_dereverb(st, dereverb_gain)
    })
}

/// EDT-080: the status line under the editor.
pub fn separated_line(ui: &mut egui::Ui) {
    if shot_mode().is_some() {
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 16.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("Stems separated 27 Nov \u{00B7} HT-Demucs \u{00B7} 16-bit FLAC").size(10.0).color(theme::GREY));
        });
        return;
    }
    let line = with(|st| {
        st.loaded
            .as_ref()
            .map(|l| l.meta_line.clone())
            .or_else(|| st.entry.as_ref().map(|_| "Stems ready in cache \u{00B7} HT-Demucs \u{00B7} 16-bit FLAC".to_string()))
    })
    .flatten();
    if let Some(text) = line {
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 16.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(text).size(10.0).color(theme::GREY));
        });
    }
}

/// EDT-035: the working state of the Stems button in shot mode.
pub fn working(ui: &mut egui::Ui) {
    ui.add_enabled_ui(false, |ui| {
        ui.add(egui::Button::new(RichText::new("skip ahead (mock)").size(11.0)).corner_radius(6.0));
        let (r, _) = ui.allocate_exact_size(egui::vec2(80.0, 6.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 3.0, LANE_GREY);
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * 0.62, 6.0)), 3.0, theme::ACCENT_LINE);
        ui.label(RichText::new("Making high-quality stems\u{2026} 62%").size(12.0).color(theme::TEXT_2));
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabAct {
    None,
    ToggleSpectral,
    PlayMix,
    MixChanged,
    CloseToInfo,
}

/// EDT-073..078: the Stems tab. Interactive engine/model detection, stem separation, export, removal, and stem mix checks.
pub fn tab(ui: &mut egui::Ui, ctx: &egui::Context, lib_dir: Option<&Path>, song_title: &str) -> TabAct {
    if shot_mode().is_some() {
        tab_fixture(ui);
        return TabAct::None;
    }

    let mut act = TabAct::None;
    with(|st| {
        let ready = st.engine.ready() || photon_ready();
        let has_entry = st.entry.is_some();
        let has_loaded = st.loaded.is_some();
        let running = st.job.is_some();
        let has_song = st.song_path.as_deref().is_some_and(|p| !p.is_empty());

        // Top actionable status & controls row
        ui.horizontal_wrapped(|ui| {
            let (badge_text, badge_tip, badge_col) = engine_badge_info(&st.engine, has_entry);
            let badge_resp = egui::Frame::new()
                .fill(theme::BOARD_RAISE)
                .stroke(egui::Stroke::new(1.0, badge_col.gamma_multiply(0.65)))
                .corner_radius(11.0)
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (dr, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                        ui.painter().circle_filled(dr.center(), 3.5, badge_col);
                        ui.label(RichText::new(badge_text).size(11.5).color(theme::TEXT));
                    });
                });
            ui.interact(badge_resp.response.rect, ui.scope_id().with("stem-engine-badge"), egui::Sense::hover())
                .on_hover_text(badge_tip);

            if ui.add(egui::Button::new(RichText::new("Re-scan").size(11.0)).corner_radius(5.0)).clicked() {
                st.engine = detect_engine();
                refresh_photon_backend();
                st.entry = st
                    .song_path
                    .as_deref()
                    .and_then(|p| mashup::stems_entry(&mashup::stems_store(), Path::new(p)));
                st.status = Some(runtime_summary(&st.engine));
            }

            if photon_ready() && !running {
                let mut cur_algo = PHOTON_EXT.with(|cell| cell.borrow().algorithm);
                let catalog_hint = PHOTON_EXT.with(|cell| {
                    cell.borrow()
                        .backend
                        .photon
                        .as_ref()
                        .map(|p| {
                            let cats = p.catalog_models();
                            if cats.is_empty() {
                                "Stem separation model".to_string()
                            } else {
                                format!("{} separation models available", cats.len())
                            }
                        })
                        .unwrap_or_else(|| "Stem separation model".to_string())
                });
                egui::ComboBox::from_id_salt("crate_stem_algo")
                    .selected_text(cur_algo.label())
                    .show_ui(ui, |ui| {
                        for &algo in &[
                            combine_engine::stems::StemAlgorithm::Music4Stems,
                            combine_engine::stems::StemAlgorithm::Music4Ultra,
                            combine_engine::stems::StemAlgorithm::Music6Stems,
                            combine_engine::stems::StemAlgorithm::Voice2Stems,
                            combine_engine::stems::StemAlgorithm::Cinema4Stems,
                            combine_engine::stems::StemAlgorithm::DrumSep,
                            combine_engine::stems::StemAlgorithm::VoiceSeparator,
                            combine_engine::stems::StemAlgorithm::VoiceRestore,
                            combine_engine::stems::StemAlgorithm::VoiceEnhance,
                            combine_engine::stems::StemAlgorithm::VoiceEnhanceDesign,
                            combine_engine::stems::StemAlgorithm::HtDemucs4,
                        ] {
                            ui.selectable_value(&mut cur_algo, algo, algo.label());
                        }
                    })
                    .response
                    .on_hover_text(catalog_hint);
                PHOTON_EXT.with(|cell| cell.borrow_mut().algorithm = cur_algo);
            }

            if running {
                let pct = st.job.as_ref().map(|j| j.state.lock().unwrap_or_else(|e| e.into_inner()).0).unwrap_or(0.0);
                ui.label(RichText::new(format!("Separating\u{2026} {:.0}%", pct * 100.0)).size(12.0).color(theme::ACCENT_TEXT));
                if ui.add(egui::Button::new(RichText::new("Cancel").size(11.5).color(COLOURS[0])).corner_radius(5.0)).clicked() {
                    if let Some(mut j) = st.job.take() {
                        cancel_active_separation(&mut j);
                    }
                    st.status = Some("Stem separation cancelled.".to_string());
                }
            } else if !has_entry {
                let can_run = ready && has_song;
                let sep_tip = if photon_ready() {
                    "Run 4-stem separation using Photon BS-Roformer"
                } else {
                    "Run 4-stem separation using HT-Demucs"
                };
                let btn = egui::Button::new(RichText::new("Separate 4 stems").font(theme::semibold(12.0)).color(if can_run { Color32::from_rgb(0x12, 0x12, 0x14) } else { theme::GREY }))
                    .fill(if can_run { theme::ACCENT } else { theme::BOARD_RAISE })
                    .corner_radius(6.0);
                let resp = ui
                    .add_enabled(can_run, btn)
                    .on_hover_text(sep_tip)
                    .on_disabled_hover_text(if !has_song {
                        "This track has no file to separate.".to_string()
                    } else {
                        format!(
                            "Install Photon or DECKS and place onnxruntime.dll + htdemucs.onnx in {}",
                            st.engine.checked_models_dir.display()
                        )
                    });
                if resp.clicked() {
                    start_separation_smart(st, ctx);
                }
            } else {
                if ui.add(egui::Button::new(RichText::new(if st.view_on { "Hide stem lanes" } else { "Show stem lanes" }).size(11.5)).corner_radius(5.0)).clicked() {
                    st.view_on = !st.view_on;
                    if st.view_on {
                        start_load_stems(st, ctx);
                    }
                }
                if has_loaded && ui.add(egui::Button::new(RichText::new("\u{25B6} Play stem mix").size(11.5)).corner_radius(5.0)).clicked() {
                    act = TabAct::PlayMix;
                }
                if let Some(dir) = st.entry.as_ref() {
                    if ui.add(egui::Button::new(RichText::new("Open stems folder").size(11.5)).corner_radius(5.0)).clicked() {
                        let _ = std::process::Command::new("explorer").arg(dir).spawn();
                    }
                }
            }
        });

        ui.add_space(5.0);
        // Audio fidelity & bleed-removal tuning bar (Vocal Focus / De-bleed / Instrumental Clean + selected stem HP/LP/Gate/Level)
        egui::Frame::new()
            .fill(theme::BOARD_RAISE)
            .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("De-bleed DSP:").size(11.5).color(theme::GREY));
                    for &preset in DeBleedPreset::ALL {
                        let active = st.debleed_preset == preset;
                        let btn = egui::Button::new(
                            RichText::new(preset.label())
                                .size(11.0)
                                .color(if active { theme::TEXT } else { theme::TEXT_2 }),
                        )
                        .stroke(egui::Stroke::new(1.0, if active { theme::ACCENT_LINE } else { theme::LINE2 }))
                        .corner_radius(5.0);
                        if ui.add(btn).clicked() {
                            st.apply_debleed_preset(preset);
                            st.status = Some(format!("De-bleed preset: {}", preset.label()));
                            act = TabAct::MixChanged;
                        }
                    }
                    ui.separator();
                    let adv_open = PHOTON_EXT.with(|cell| cell.borrow().show_advanced_dsp);
                    let adv_label = if adv_open {
                        "Vocal & Drum Tuning \u{25BE}"
                    } else {
                        "Vocal & Drum Tuning \u{25B8}"
                    };
                    let adv_btn = egui::Button::new(
                        RichText::new(adv_label)
                            .size(10.5)
                            .color(if adv_open { theme::ACCENT_TEXT } else { theme::TEXT_2 }),
                    )
                    .fill(if adv_open { theme::ACCENT_FILL } else { theme::BOARD_PANEL })
                    .stroke(egui::Stroke::new(1.0, if adv_open { theme::ACCENT_LINE } else { theme::LINE2 }))
                    .corner_radius(11.0);
                    if ui.add(adv_btn).on_hover_text("Adjust de-reverb, voice isolation profile, and drum balance").clicked() {
                        PHOTON_EXT.with(|cell| {
                            let mut ext = cell.borrow_mut();
                            ext.show_advanced_dsp = !ext.show_advanced_dsp;
                        });
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let n_stems = st.stem_count().max(1);
                    st.ensure_lane_capacity(n_stems);
                    let k = st.selected_stem.min(n_stems - 1);
                    let (sel_name, sel_col) = st
                        .loaded
                        .as_ref()
                        .and_then(|l| l.stems.get(k))
                        .map(|s| (s.name.as_str(), s.color))
                        .unwrap_or_else(|| (NAMES[k.min(3)], COLOURS[k.min(3)]));
                    ui.label(RichText::new(format!("{sel_name} tune:")).size(11.0).color(sel_col));
                    for (di, dlabel, unit_key) in [(0usize, "HP (Hz)", "HP"), (1, "LP (Hz)", "LP"), (2, "Gate (dB)", "Gate"), (3, "Level (%)", "Level")] {
                        egui::Frame::new()
                            .fill(theme::BOARD_PANEL)
                            .stroke(egui::Stroke::new(1.0, theme::LINE2))
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::symmetric(5, 2))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.spacing_mut().slider_width = 46.0;
                                let mut val = st.dials[k][di] as f32;
                                ui.label(RichText::new(dlabel).size(10.5).color(theme::GREY));
                                if ui.add(egui::Slider::new(&mut val, 0.0..=100.0).step_by(1.0).show_value(false)).changed() {
                                    st.dials[k][di] = val as u32;
                                    act = TabAct::MixChanged;
                                }
                                ui.add_sized(
                                    [46.0, 14.0],
                                    egui::Label::new(
                                        RichText::new(fmt_dial_value(unit_key, st.dials[k][di]))
                                            .size(10.5)
                                            .color(theme::TEXT_2),
                                    ),
                                );
                            });
                    }
                });
                if PHOTON_EXT.with(|cell| cell.borrow().show_advanced_dsp) {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut dereverb_pct = PHOTON_EXT.with(|cell| cell.borrow().dereverb_gain * 100.0);
                        ui.label(RichText::new("Dereverb / Enhance:").size(11.0).color(theme::GREY));
                        if ui.add(egui::Slider::new(&mut dereverb_pct, -100.0..=100.0).step_by(1.0).suffix("%")).changed() {
                            PHOTON_EXT.with(|cell| cell.borrow_mut().dereverb_gain = dereverb_pct / 100.0);
                            act = TabAct::MixChanged;
                        }
                        ui.separator();
                        let (mut tag, active_key) = PHOTON_EXT.with(|cell| {
                            let ext = cell.borrow();
                            (ext.print_name.clone(), ext.active_print_key.clone())
                        });
                        ui.label(RichText::new("Voice profile:").size(11.0).color(theme::GREY));
                        if ui.add(egui::TextEdit::singleline(&mut tag).desired_width(96.0)).changed() {
                            PHOTON_EXT.with(|cell| cell.borrow_mut().print_name = tag.clone());
                        }
                        let vocal_pcm: Option<Vec<f32>> = st
                            .loaded
                            .as_ref()
                            .and_then(|l| l.vocals_index().and_then(|vi| l.stems.get(vi)))
                            .filter(|s| !s.pcm.is_empty())
                            .map(|s| s.pcm.iter().copied().take(64).collect());
                        if ui.add_enabled(vocal_pcm.is_some() && !tag.trim().is_empty(), egui::Button::new(RichText::new("Save profile").size(10.5)).corner_radius(5.0)).clicked() {
                            if let Some(sample_slice) = vocal_pcm {
                                let clean_key = tag.trim().to_string();
                                match combine_io::stems_runtime::StemChunkCache::open(&crate_stem_cache_path())
                                    .and_then(|c| c.put_print(&clean_key, combine_engine::stems::StemAlgorithm::VoiceSeparator, &sample_slice))
                                {
                                    Ok(()) => PHOTON_EXT.with(|cell| {
                                        let mut ext = cell.borrow_mut();
                                        ext.active_print_key = Some(clean_key.clone());
                                        ext.print_note = Some(format!("Saved voice profile '{clean_key}'"));
                                    }),
                                    Err(e) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(e)),
                                }
                            }
                        }
                        if ui.add_enabled(!tag.trim().is_empty(), egui::Button::new(RichText::new("Load profile").size(10.5)).corner_radius(5.0)).clicked() {
                            let clean_key = tag.trim().to_string();
                            match combine_io::stems_runtime::StemChunkCache::open(&crate_stem_cache_path())
                                .and_then(|c| c.get_print(&clean_key))
                            {
                                Ok(Some(_vec)) => PHOTON_EXT.with(|cell| {
                                    let mut ext = cell.borrow_mut();
                                    ext.active_print_key = Some(clean_key.clone());
                                    ext.print_note = Some(format!("Loaded voice profile '{clean_key}'"));
                                }),
                                Ok(None) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(format!("No voice profile named '{clean_key}' in cache"))),
                                Err(e) => PHOTON_EXT.with(|cell| cell.borrow_mut().print_note = Some(e)),
                            }
                        }
                        if let Some(ref key) = active_key {
                            if ui.add(egui::Button::new(RichText::new(format!("Profile: {key} \u{2715}")).size(10.0).color(theme::ACCENT_TEXT)).corner_radius(5.0)).on_hover_text("Clear active voice profile").clicked() {
                                PHOTON_EXT.with(|cell| {
                                    let mut ext = cell.borrow_mut();
                                    ext.active_print_key = None;
                                    ext.print_note = Some("Voice profile cleared".to_string());
                                });
                            }
                        }
                        if let Some(note) = PHOTON_EXT.with(|cell| cell.borrow().print_note.clone()) {
                            ui.label(RichText::new(note).size(10.5).color(theme::TEXT_2));
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let (mut use_la, mut la_bars, mut ve_preset, mut v_gain, mut s_gain, mut wet, mut drum_in, mut drum_mix, algo, probe_note) =
                            PHOTON_EXT.with(|cell| {
                                let ext = cell.borrow();
                                (
                                    ext.use_bar_lookahead,
                                    ext.lookahead_bars,
                                    ext.voice_enhance_preset,
                                    ext.voice_delta_gain,
                                    ext.suppression_delta_gain,
                                    ext.wet_mix,
                                    ext.drum_input.clone(),
                                    ext.drum_mix,
                                    ext.algorithm,
                                    ext.last_probe_summary.clone(),
                                )
                            });
                        if ui.checkbox(&mut use_la, "Bar lookahead").on_hover_text("Pre-process upcoming bars ahead of playhead").changed() {
                            PHOTON_EXT.with(|cell| cell.borrow_mut().use_bar_lookahead = use_la);
                        }
                        if ui.add_enabled(use_la, egui::DragValue::new(&mut la_bars).range(2..=32).suffix(" bars")).changed() {
                            PHOTON_EXT.with(|cell| cell.borrow_mut().lookahead_bars = la_bars);
                        }
                        ui.separator();
                        ui.label(RichText::new("VoiceEnhance:").size(11.0).color(theme::GREY));
                        let prev_preset = ve_preset;
                        egui::ComboBox::from_id_salt("crate_ve_preset")
                            .selected_text(voice_enhance_preset_label(ve_preset))
                            .width(116.0)
                            .show_ui(ui, |ui| {
                                for preset in VoiceEnhancePreset::ALL {
                                    ui.selectable_value(&mut ve_preset, preset, voice_enhance_preset_label(preset));
                                }
                            });
                        if ve_preset != prev_preset {
                            let cfg = ve_preset.default_config();
                            PHOTON_EXT.with(|cell| {
                                let mut ext = cell.borrow_mut();
                                ext.voice_enhance_preset = ve_preset;
                                ext.suppression_delta_gain = cfg.noise_suppression;
                                ext.wet_mix = cfg.dry_wet;
                            });
                            v_gain = PHOTON_EXT.with(|cell| cell.borrow().voice_delta_gain);
                            s_gain = cfg.noise_suppression;
                            wet = cfg.dry_wet;
                        }
                        if ui.add(egui::Slider::new(&mut s_gain, -1.0..=0.5).step_by(0.05).text("Suppress")).changed() {
                            PHOTON_EXT.with(|cell| cell.borrow_mut().suppression_delta_gain = s_gain);
                        }
                        if ui.add(egui::Slider::new(&mut wet, 0.0..=1.0).step_by(0.05).text("Wet")).changed() {
                            PHOTON_EXT.with(|cell| cell.borrow_mut().wet_mix = wet);
                        }
                        ui.separator();
                        ui.label(RichText::new("Drum parts:").size(11.0).color(theme::GREY));
                        egui::ComboBox::from_id_salt("crate_drum_in")
                            .selected_text(drum_in.as_str())
                            .width(86.0)
                            .show_ui(ui, |ui| {
                                for src in ["mix", "drum-stem"] {
                                    ui.selectable_value(&mut drum_in, src.to_string(), src);
                                }
                            });
                        PHOTON_EXT.with(|cell| cell.borrow_mut().drum_input = drum_in.clone());
                        for ch in DrumSepChannel::ALL {
                            let mut active = !drum_mix.mutes[ch.index()];
                            if ui
                                .selectable_label(active, RichText::new(ch.label()).size(10.5))
                                .on_hover_text(format!("Toggle {} channel", ch.label()))
                                .clicked()
                            {
                                active = !active;
                                drum_mix.mutes[ch.index()] = !active;
                                PHOTON_EXT.with(|cell| cell.borrow_mut().drum_mix = drum_mix);
                            }
                        }
                        if ui.button("Test Stem Pipeline").on_hover_text("Run a quick self-check of the stem processing pipeline with current settings").clicked() {
                            let summary = match run_photon_loopback_probe(
                                algo,
                                124.0,
                                la_bars,
                                ve_preset,
                                v_gain,
                                s_gain,
                                wet,
                                &drum_in,
                            ) {
                                Ok(s) => s,
                                Err(e) => format!("Probe error: {e}"),
                            };
                            PHOTON_EXT.with(|cell| cell.borrow_mut().last_probe_summary = Some(summary));
                        }
                        if let Some(msg) = probe_note {
                            ui.label(RichText::new(msg).size(10.5).color(theme::OK_TEXT));
                        }
                    });
                }
            });

        ui.add_space(5.0);
        let cache_note = if has_entry { "Stems cached locally" } else { "No cached stems yet" };
        let mut cache_items: Vec<&str> = Vec::new();
        if has_entry {
            cache_items.push("Re-separate");
            cache_items.push("Reload cache");
        }
        cache_items.push("Open cache folder");
        cache_items.push("Export stems (WAV)");
        cache_items.push("Remove stems");
        let groups: Vec<(&str, Color32, &str, Vec<&str>, Option<&str>)> = vec![
            ("Clean up", GREEN, "Pick a stem, then solo, mute, or reset it", vec!["Solo selected", "Mute selected", "Reset mixer"], None),
            ("Check", COLOURS[3], "See and hear the result", vec!["Spectrogram", "A/B with original", "Sum check"], None),
            ("Cache", theme::GREY, cache_note, cache_items, Some(cache_note)),
        ];
        let stem_chips: Vec<(usize, String, Color32)> = if let Some(ld) = st.loaded.as_ref() {
            ld.stems
                .iter()
                .enumerate()
                .map(|(k, s)| (k, s.name.clone(), s.color))
                .collect()
        } else {
            NAMES
                .iter()
                .enumerate()
                .map(|(k, &n)| (k, n.to_string(), COLOURS[k]))
                .collect()
        };
        let mut clicked_action: Option<String> = None;
        render_action_strip(
            ui,
            &groups,
            &stem_chips,
            &mut st.selected_stem,
            |it| match it {
                "Re-separate" => ready && has_song && !running,
                "Open cache folder" => mashup::stems_store().exists(),
                "Spectrogram" => has_song,
                _ => has_entry,
            },
            |it| clicked_action = Some(it.to_string()),
        );
        if let Some(it) = clicked_action {
            match it.as_str() {
                "Solo selected" => {
                    let k = st.selected_stem;
                    st.soloed = if st.soloed == Some(k) { None } else { Some(k) };
                    st.view_on = true;
                    start_load_stems(st, ctx);
                    act = TabAct::MixChanged;
                }
                "Mute selected" => {
                    let k = st.selected_stem.min(st.stem_count().saturating_sub(1));
                    st.ensure_lane_capacity(k + 1);
                    st.muted[k] = !st.muted[k];
                    st.view_on = true;
                    start_load_stems(st, ctx);
                    act = TabAct::MixChanged;
                }
                "Reset mixer" => {
                    st.muted.fill(false);
                    st.soloed = None;
                    st.dials.fill(DEFAULT_STEM_DIALS);
                    st.debleed_preset = DeBleedPreset::Off;
                    st.debleed_params = DeBleedPreset::Off.stem_params();
                    st.status = Some("Stem mixer reset to default levels.".into());
                    act = TabAct::MixChanged;
                }
                "Re-separate" => {
                    st.loaded = None;
                    start_separation_smart(st, ctx);
                }
                "Reload cache" => {
                    st.loaded = None;
                    st.entry = st
                        .song_path
                        .as_deref()
                        .and_then(|p| mashup::stems_entry(&mashup::stems_store(), Path::new(p)));
                    start_load_stems(st, ctx);
                }
                "Spectrogram" => {
                    act = TabAct::ToggleSpectral;
                }
                "A/B with original" => {
                    st.view_on = !st.view_on;
                    if st.view_on {
                        start_load_stems(st, ctx);
                    }
                    act = TabAct::MixChanged;
                }
                "Sum check" => {
                    if let Some(ld) = st.loaded.as_ref() {
                        let frames = ld.stems.iter().map(|s| s.pcm.len() / 2).min().unwrap_or(0);
                        let mut peak = 0.0f32;
                        for idx in 0..frames * 2 {
                            let sum: f32 = ld.stems.iter().map(|s| s.pcm[idx]).sum();
                            peak = peak.max(sum.abs());
                        }
                        st.status = Some(format!(
                            "Sum check: {} stems loaded ({} s @ {} Hz), summed peak {:.2} FS.",
                            ld.stems.len(),
                            frames / ld.sr.max(1) as usize,
                            ld.sr,
                            peak
                        ));
                    } else {
                        start_load_stems(st, ctx);
                        st.status = Some("Loading stems for sum check\u{2026}".into());
                    }
                }
                "Open cache folder" => {
                    let _ = std::process::Command::new("explorer").arg(mashup::stems_store()).spawn();
                }
                "Export stems (WAV)" => {
                    if let (Some(ld), Some(lib)) = (st.loaded.as_ref(), lib_dir) {
                        let safe: String = song_title.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
                        let folder_name = if safe.trim().is_empty() { "track".to_string() } else { safe.trim().to_string() };
                        let out_dir = lib.join("Stems").join(folder_name);
                        match std::fs::create_dir_all(&out_dir) {
                            Ok(()) => {
                                let debleeded = process_debleeded_stems(ld, st.debleed_preset, st.debleed_params);
                                let mut err = None;
                                let mut written = 0usize;
                                for (k, stem_meta) in ld.stems.iter().enumerate() {
                                    let dest = out_dir.join(format!("{}.wav", stem_meta.name.to_lowercase()));
                                    let dials = st.dials.get(k).copied().unwrap_or(DEFAULT_STEM_DIALS);
                                    let processed = condition_stem_pcm(&debleeded[k], ld.sr, dials);
                                    let bytes = crate::audio_edit::wav_bytes(&processed, ld.sr, 16);
                                    if let Err(e) = std::fs::write(&dest, bytes) {
                                        err = Some(e.to_string());
                                        break;
                                    }
                                    written += 1;
                                }
                                st.status = Some(match err {
                                    None => format!("Exported {written} stem WAVs ({}) to {}", st.debleed_preset.label(), out_dir.display()),
                                    Some(e) => format!("Export failed: {e}"),
                                });
                            }
                            Err(e) => st.status = Some(format!("Could not create export folder: {e}")),
                        }
                    } else if st.loaded.is_none() {
                        start_load_stems(st, ctx);
                        st.status = Some("Loading stems before export\u{2026}".into());
                    } else {
                        st.status = Some("No library folder available for export.".into());
                    }
                }
                "Remove stems" => {
                    if let Some(dir) = st.entry.take() {
                        // Only remove the cached stems entry inside mashup::stems_store() (never original music files).
                        let store = mashup::stems_store();
                        if dir.starts_with(&store) {
                            let _ = std::fs::remove_dir_all(&dir);
                        }
                        st.loaded = None;
                        st.view_on = false;
                        st.status = Some("Removed cached stems for this track (original file untouched).".into());
                        act = TabAct::CloseToInfo;
                    }
                }
                _ => {}
            }
        }
        if let Some(msg) = &st.status {
            ui.add_space(4.0);
            ui.label(RichText::new(msg).size(11.5).color(theme::TEXT_2));
        }
    });
    act
}

fn render_action_strip(
    ui: &mut egui::Ui,
    groups: &[(&str, Color32, &str, Vec<&str>, Option<&str>)],
    stem_chips: &[(usize, String, Color32)],
    selected_stem: &mut usize,
    is_enabled: impl Fn(&str) -> bool,
    mut on_click: impl FnMut(&str),
) {
    let mut render_group = |ui: &mut egui::Ui, idx: usize| {
        let Some((title, col, desc, items, note)) = groups.get(idx) else { return };
        ui.horizontal_wrapped(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(58.0, 18.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new(*title).font(theme::semibold(11.0)).color(*col))
                        .on_hover_text(*desc);
                },
            );
            if idx == 0 {
                for (k, name, scol) in stem_chips {
                    let on = *selected_stem == *k;
                    if ui
                        .add(
                            egui::Button::new(RichText::new(name).size(10.0).color(if on { theme::TEXT } else { theme::TEXT_2 }))
                                .stroke(egui::Stroke::new(1.0, if on { *scol } else { theme::LINE2 }))
                                .corner_radius(5.0),
                        )
                        .clicked()
                    {
                        *selected_stem = *k;
                    }
                }
            }
            for it in items {
                let red = *it == "Remove stems";
                let enabled = is_enabled(it);
                let b = egui::Button::new(
                    RichText::new(*it)
                        .size(10.5)
                        .color(if !enabled { theme::GREY } else if red { COLOURS[0] } else { theme::TEXT }),
                )
                .corner_radius(5.0);
                if ui.add_enabled(enabled, b).on_hover_text(*desc).clicked() {
                    on_click(it);
                }
            }
            if let Some(n) = note {
                ui.label(RichText::new(*n).size(9.5).color(theme::GREY));
            }
        });
    };

    egui::Frame::new()
        .fill(theme::BOARD_RAISE)
        .stroke(egui::Stroke::new(1.0, theme::BOARD_LINE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
            render_group(ui, 0);
            if groups.len() > 1 {
                ui.add_space(2.0);
                ui.columns(2, |cols| {
                    cols[0].spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                    cols[1].spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                    for i in 1..groups.len() {
                        render_group(&mut cols[(i - 1) % 2], i);
                    }
                });
            }
        });
}

fn tab_fixture(ui: &mut egui::Ui) {
    let groups: Vec<(&str, Color32, &str, Vec<&str>, Option<&str>)> = vec![
        ("Clean up", GREEN, "Pick a stem, then remove what leaked into it", vec!["De-bleed", "De-reverb", "De-noise"], None),
        ("Check", COLOURS[3], "See and hear the result", vec!["Spectrogram", "A/B with original", "Sum check"], None),
        ("Cache", theme::GREY, "Version 2 \u{00B7} cleaned (1 earlier)", vec!["Earlier versions\u{2026}", "Export stems", "Remove stems"], Some("Version 2 \u{00B7} cleaned (1 earlier)")),
    ];
    let stem_chips: Vec<(usize, String, Color32)> = NAMES
        .iter()
        .enumerate()
        .map(|(k, &n)| (k, n.to_string(), COLOURS[k]))
        .collect();
    let mut selected = 2usize;
    ui.add_enabled_ui(false, |ui| {
        render_action_strip(ui, &groups, &stem_chips, &mut selected, |_| true, |_| {});
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_detection_reports_clear_status_without_panicking() {
        let st = detect_engine();
        let summary = st.summary();
        assert!(!summary.is_empty());
        if !st.ready() {
            assert!(summary.contains("Stems not installed") && summary.contains("Combine Package Manager"), "{summary}");
        }
    }

    #[test]
    fn stem_mixer_respects_mute_and_solo() {
        let mut s = StemsState::new([1; 16], None);
        s.loaded = Some(LoadedStems::from_four_pcm(
            44100,
            [
                vec![0.4, 0.4],
                vec![0.2, 0.2],
                vec![0.8, 0.8],
                vec![0.1, 0.1],
            ],
            "test".into(),
        ));
        assert!(s.is_audible(0) && s.is_audible(2));
        s.muted[0] = true;
        assert!(!s.is_audible(0));
        s.soloed = Some(2);
        assert!(!s.is_audible(1) && s.is_audible(2));
    }

    #[test]
    fn signed_dereverb_mix_adjusts_vocal_and_reverb_balance() {
        let mut s = StemsState::new([2; 16], None);
        s.loaded = Some(LoadedStems::from_four_pcm(
            44100,
            [
                vec![0.0, 0.0],
                vec![0.0, 0.0],
                vec![0.5, 0.5],
                vec![0.4, 0.4],
            ],
            "test".into(),
        ));
        let (_, neutral) = mix_stems_with_dereverb(&s, 0.0).unwrap();
        let (_, enhance) = mix_stems_with_dereverb(&s, 1.0).unwrap();
        let (_, dereverb) = mix_stems_with_dereverb(&s, -1.0).unwrap();
        // +1.0 boosts vocals (+0.35*0.5) & cancels diffuse other (-0.50*0.4) -> delta -0.025 vs neutral
        assert!((neutral[0] - 0.9).abs() < 1e-5);
        assert!((enhance[0] - 0.875).abs() < 1e-5);
        assert!(dereverb[0] > neutral[0]);
    }

    #[test]
    fn q8_0_speaker_print_roundtrip_via_crate_cache() {
        let db = std::env::temp_dir().join(format!("crate_q8_print_{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&db);
        let cache = combine_io::stems_runtime::StemChunkCache::open(&db).unwrap();
        let emb: Vec<f32> = (0..64).map(|i| (i as f32 - 32.0) * 0.02).collect();
        cache.put_print("test-dj", combine_engine::stems::StemAlgorithm::VoiceSeparator, &emb).unwrap();
        let loaded = cache.get_print("test-dj").unwrap().unwrap();
        assert_eq!(loaded.len(), 64);
        assert!((loaded[0] - emb[0]).abs() < 0.02);
        drop(cache);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn stem_mixer_applies_hp_and_lp_filters() {
        let sr = 44100u32;
        let frames = 4096usize;
        // 80 Hz low-frequency sine in Drums stem
        let low: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = (std::f32::consts::TAU * 80.0 * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();
        let zeros = vec![0.0f32; frames * 2];
        let mut s = StemsState::new([9; 16], None);
        s.loaded = Some(LoadedStems::from_four_pcm(
            sr,
            [low, zeros.clone(), zeros.clone(), zeros],
            "test".into(),
        ));
        let rms = |v: &[f32]| (v.iter().skip(frames).map(|x| x * x).sum::<f32>() / (v.len() - frames) as f32).sqrt();
        let (_, flat) = mix_stems_with_dereverb(&s, 0.0).unwrap();
        s.dials[0][0] = 75; // High-pass cut well above 80 Hz
        let (_, hp_cut) = mix_stems_with_dereverb(&s, 0.0).unwrap();
        assert!(rms(&hp_cut) < rms(&flat) * 0.35, "HP dial should attenuate 80 Hz");
        s.dials[0][0] = 0;
        s.dials[0][1] = 10; // Low-pass cut near ~200 Hz should keep 80 Hz mostly intact
        let (_, lp_low_keep) = mix_stems_with_dereverb(&s, 0.0).unwrap();
        assert!(rms(&lp_low_keep) > rms(&hp_cut), "LP dial should keep frequencies below cutoff");
    }

    #[test]
    fn variable_stem_count_loads_from_stems_json_manifest() {
        let dir = std::env::temp_dir().join(format!("crate_var_stems_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sr = 44100u32;
        let pcm = vec![0.25f32; 2048 * 2];
        let flac_bytes = combine_io::stems_runtime::encode_flac_16bit_stereo(&pcm, sr).unwrap();
        let stem_names = vec![
            "vocals",
            "drums",
            "bass",
            "guitar",
            "piano",
            "other",
        ];
        for name in &stem_names {
            std::fs::write(dir.join(format!("{name}.flac")), &flac_bytes).unwrap();
        }
        let stems_json = r#"{"schema":1,"key":"test","engine":"photon","algorithm":"Music6Stems","sample_rate":44100,"model_sample_rate":44100,"channels":2,"frames":2048,"format":"flac16","stems":["vocals","drums","bass","guitar","piano","other"]}"#;
        std::fs::write(dir.join("stems.json"), stems_json).unwrap();

        let loaded = load_stems_from_entry(&dir).unwrap();
        assert_eq!(loaded.sr, sr);
        assert_eq!(loaded.stems.len(), 6);
        assert_eq!(loaded.stems[3].name, "Guitar");
        assert_eq!(loaded.stems[4].name, "Piano");
        assert!(loaded.meta_line.contains("6 stems"), "meta={}", loaded.meta_line);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn debleeder_preset_conditions_stem_mix_and_suppresses_rumble() {
        let sr = 48_000u32;
        let frames = 4800usize;
        let sub_vocals: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = 0.5 * (std::f32::consts::TAU * 30.0 * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();
        let zeros = vec![0.0f32; frames * 2];
        let mut s = StemsState::new([12; 16], None);
        s.loaded = Some(LoadedStems::from_four_pcm(
            sr,
            [zeros.clone(), zeros.clone(), sub_vocals, zeros],
            "test".into(),
        ));
        let rms = |v: &[f32]| (v.iter().skip(frames).map(|x| x * x).sum::<f32>() / (v.len() - frames) as f32).sqrt();

        let (_, flat) = mix_stems_with_dereverb(&s, 0.0).unwrap();
        s.apply_debleed_preset(DeBleedPreset::VocalFocus);
        let (_, debleeded) = mix_stems_with_dereverb(&s, 0.0).unwrap();
        assert!(rms(&debleeded) < rms(&flat) * 0.25, "VocalFocus 90Hz HPF must cut 30Hz rumble");
    }

    #[test]
    fn speaker_print_dsp_options_resolve_from_cache_for_voice_separator() {
        let db = std::env::temp_dir().join(format!("crate_dsp_opt_{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&db);
        let cache = combine_io::stems_runtime::StemChunkCache::open(&db).unwrap();
        let emb: Vec<f32> = (0..64).map(|i| i as f32 * 0.01).collect();
        cache.put_print("alice", combine_engine::stems::StemAlgorithm::VoiceSeparator, &emb).unwrap();

        let raw = build_photon_dsp_options(
            combine_engine::stems::StemAlgorithm::VoiceSeparator,
            Some("alice"),
            -0.4,
        );
        assert_eq!(raw.speaker_print_key.as_deref(), Some("alice"));
        assert!((raw.room.unwrap_or(0.0) - 0.4).abs() < 1e-5);
        let resolved = combine_io::stems_runtime::resolve_dsp_options_with_cache(&cache, &raw).unwrap();
        assert!(resolved.speaker_print_bytes.is_some());

        let ignored = build_photon_dsp_options(
            combine_engine::stems::StemAlgorithm::Music4Stems,
            Some("alice"),
            0.0,
        );
        assert!(ignored.speaker_print_key.is_none());

        drop(cache);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn canonical_stem_colours_and_collapsed_advanced_dsp_defaults() {
        assert_eq!(COLOURS[0], Color32::from_rgb(0xE8, 0x60, 0x48));
        assert_eq!(COLOURS[1], Color32::from_rgb(0xE3, 0xB8, 0x4A));
        assert_eq!(COLOURS[2], Color32::from_rgb(0x5C, 0xC9, 0x8A));
        assert_eq!(COLOURS[3], Color32::from_rgb(0xB9, 0x8C, 0xF5));
        assert!(!PhotonRuntimeExt::default().show_advanced_dsp);

        let eng = EngineStatus {
            exe: Some(PathBuf::from(r"C:\DECKS\decks.exe")),
            models_dir: Some(PathBuf::from(r"C:\DECKS\models")),
            has_ort: true,
            has_model: true,
            checked_models_dir: PathBuf::from(r"C:\DECKS\models"),
        };
        let (label, tip, _) = engine_badge_info(&eng, false);
        assert!(label == "Engine: Ready (BS-Roformer)" || label == "Engine: HT-Demucs", "got {label}");
        assert!(tip.contains("models") || tip.contains("Models"), "tip={tip}");
    }

    #[test]
    fn rolling_lookahead_bar_scheduler_advances_chunks_via_photon_loopback() {
        let (sched, stats) = plan_bar_lookahead_schedule(48_000, 120.0, 48_000 * 8, 8, 0);
        assert!(stats.total_chunks >= 1);
        assert_eq!(sched.frames_per_bar(), 96_000);

        let msg = run_photon_loopback_probe(
            combine_engine::stems::StemAlgorithm::Music4Stems,
            120.0,
            8,
            VoiceEnhancePreset::Off,
            0.0,
            0.0,
            1.0,
            "mix",
        )
        .expect("Photon loopback scheduler probe");
        assert!(msg.contains("Probe OK (photon-shm-loopback)"), "{msg}");
        assert!(msg.contains("1/"), "{msg}");
    }

    #[test]
    fn voice_enhance_streamer_and_drum_sep_five_part_wire_via_photon_loopback() {
        let ve_msg = run_photon_loopback_probe(
            combine_engine::stems::StemAlgorithm::VoiceEnhance,
            124.0,
            16,
            VoiceEnhancePreset::IndoorNoisy,
            0.15,
            -0.85,
            1.0,
            "mix",
        )
        .expect("VoiceEnhanceStreamer loopback probe");
        assert!(ve_msg.contains("VoiceEnhance 'Indoor Noisy' processed"), "{ve_msg}");

        let drum_opts = build_photon_dsp_options_ext(
            combine_engine::stems::StemAlgorithm::DrumSep,
            None,
            0.0,
            VoiceEnhancePreset::Off,
            "drum-stem",
        );
        assert_eq!(drum_opts.drum_input.as_deref(), Some("drum-stem"));

        let drum_msg = run_photon_loopback_probe(
            combine_engine::stems::StemAlgorithm::DrumSep,
            124.0,
            8,
            VoiceEnhancePreset::Off,
            0.0,
            0.0,
            1.0,
            "drum-stem",
        )
        .expect("DrumSep 5-part loopback probe");
        assert!(drum_msg.contains("kick") && drum_msg.contains("snare") && drum_msg.contains("cymbals") && drum_msg.contains("toms"), "{drum_msg}");
    }
}
